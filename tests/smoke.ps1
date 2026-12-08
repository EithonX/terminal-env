$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
& (Join-Path $PSScriptRoot 'startup.ps1') | Out-Null

[void](Get-Content -LiteralPath (Join-Path $root 'dot_config\oh-my-posh\velm.omp.json') -Raw | ConvertFrom-Json)
[void](Get-Content -LiteralPath (Join-Path $root 'dot_config\windows-terminal\velm.json') -Raw | ConvertFrom-Json)

$skipPattern = '(?i)[\\/](?:\.git|target|dist|dist-bin|dist-preview|\.local-test|rendered)[\\/]'
$files = @(Get-ChildItem -LiteralPath $root -Recurse -Filter '*.ps1' -File | Where-Object { $_.FullName -notmatch $skipPattern })
$asts = @{}
foreach ($file in $files) {
    $tokens = $null
    $errors = $null
    $ast = [System.Management.Automation.Language.Parser]::ParseFile(
        $file.FullName,
        [ref]$tokens,
        [ref]$errors
    )
    if ($errors.Count) {
        throw "PowerShell parse failed: $($file.FullName): $($errors[0].Message)"
    }
    $asts[$file.FullName] = $ast

    # Inspect actual command ASTs instead of grepping text. This intentionally
    # ignores comments, strings and this validator's own diagnostics.
    $setContentCommands = $ast.FindAll({
        param($node)
        $node -is [System.Management.Automation.Language.CommandAst] -and
            $node.GetCommandName() -eq 'Set-Content'
    }, $true)

    foreach ($command in $setContentCommands) {
        $parameters = @(
            $command.CommandElements |
                Where-Object { $_ -is [System.Management.Automation.Language.CommandParameterAst] } |
                ForEach-Object { $_.ParameterName }
        )
        if (-not (($parameters -contains 'LiteralPath') -or ($parameters -contains 'Path'))) {
            throw "Unsafe positional Set-Content path: $($file.FullName):$($command.Extent.StartLineNumber)"
        }
        if (-not ($parameters -contains 'Value')) {
            throw "Unsafe positional Set-Content value: $($file.FullName):$($command.Extent.StartLineNumber)"
        }
    }
}

$unixTextFiles = @(
    Get-ChildItem -LiteralPath $root -Recurse -File | Where-Object {
        $_.FullName -notmatch $skipPattern -and (
        $_.Name -like '*.sh' -or
        $_.Name -like '*.zsh' -or
        $_.Name -like '*.zsh.tmpl' -or
        $_.Name -like 'executable_*' -or
        $_.FullName -eq (Join-Path $root 'dot_zshenv.tmpl') -or
        $_.FullName -eq (Join-Path $root 'dot_config\zsh\dot_zprofile') -or
        $_.FullName -eq (Join-Path $root 'dot_config\zsh\dot_zshrc')
    ) }
)
foreach ($file in $unixTextFiles) {
    if ([IO.File]::ReadAllBytes($file.FullName) -contains [byte]13) {
        throw "Unix shell source was checked out with CRLF: $($file.FullName)"
    }
}

foreach ($relativePath in 'dot_config\velm\powershell\doctor.ps1','dot_config\velm\powershell\deps.ps1','dot_config\velm\powershell\update.ps1','dot_config\velm\powershell\velm.ps1','dot_config\velm\powershell\theme.ps1') {
    $scriptPath = Join-Path $root $relativePath
    $profileCollisions = @($asts[$scriptPath].FindAll({
        param($node)
        $node -is [System.Management.Automation.Language.VariableExpressionAst] -and
            $node.VariablePath.UserPath -ieq 'PROFILE'
    }, $true))
    if ($profileCollisions.Count) {
        throw "Managed profile state collides with the PowerShell PROFILE automatic variable: $relativePath"
    }
}

$versionMap = @{}
foreach ($line in Get-Content -LiteralPath (Join-Path $root 'versions.env')) {
    if ($line -match '^\s*([^#=\s]+)\s*=(.*)$') {
        $versionMap[$Matches[1]] = $Matches[2].Trim()
    }
}
if ([string]::IsNullOrWhiteSpace($versionMap['ZSH_AUTOSUGGESTIONS_REF'])) { throw 'zsh-autosuggestions pin is missing' }
$profileText = Get-Content -LiteralPath (Join-Path $root 'dot_config\velm\powershell\profile.ps1') -Raw
if ($profileText -notmatch 'RightArrow\s+-Function\s+ForwardChar') { throw 'RightArrow must preserve cursor movement through ForwardChar' }
if ($profileText -notmatch 'Ctrl\+RightArrow\s+-Function\s+ForwardWord') { throw 'Ctrl+RightArrow must preserve word movement through ForwardWord' }
if ($profileText -match 'RightArrow\s+-Function\s+AcceptSuggestion') { throw 'RightArrow must not be prediction-only' }
if ($profileText -match 'Ctrl\+RightArrow\s+-Function\s+AcceptNextSuggestionWord') { throw 'Ctrl+RightArrow must not be prediction-only' }
$ompText = Get-Content -LiteralPath (Join-Path $root 'dot_config\oh-my-posh\velm.omp.json') -Raw
$omp = $ompText | ConvertFrom-Json
$promptTemplates = (($omp.blocks | Where-Object { $_.type -eq 'prompt' } | ForEach-Object { $_.segments } | ForEach-Object { $_.template }) -join "`n")
if ($promptTemplates -cmatch 'ROOT' -or $promptTemplates -cmatch 'ADMIN') { throw 'Elevated-shell prompt is too noisy' }
if ($promptTemplates -notmatch '\{\{ if \.Root \}\}#\{\{ else \}\}❯\{\{ end \}\}') { throw 'Compact elevated-shell prompt indicator is missing' }
if ($omp.PSObject.Properties.Name -contains 'console_title_template') { throw 'velm.omp.json must not define console_title_template; shell hooks own WindowTitle exclusively' }
$updateText = Get-Content -LiteralPath (Join-Path $root 'dot_config\velm\powershell\update.ps1') -Raw
if ($updateText -match 'install\.ps1') { throw 'velm-update must not conflate source updates with dependency installation' }
foreach ($option in '--check','--remote','--branch','--format','--color','--quiet') { if ($updateText -notmatch [regex]::Escape($option)) { throw "PowerShell velm-update does not accept $option" } }
foreach ($pair in @(
    @('update.ps1','velm-update'),
    @('deps.ps1','velm-deps'),
    @('doctor.ps1','velm-doctor'),
    @('rollback.ps1','velm-rollback'),
    @('backup.ps1','velm-backup'),
    @('theme.ps1','velm-theme')
)) {
    $scriptPath = Join-Path $root ("dot_config\velm\powershell\" + $pair[0])
    & $scriptPath '--help' *> $null
    $rejected = $false
    try { & $scriptPath '--velm-invalid-option' *> $null } catch { $rejected = $true }
    if (-not $rejected) { throw "$($pair[1]) accepts unknown options" }
}
function Assert-VelmOutputLines {
    param(
        [Parameter(Mandatory=$true)][AllowEmptyCollection()][object[]]$CapturedOutput,
        [Parameter(Mandatory=$true)][string[]]$RequiredLines,
        [Parameter(Mandatory=$true)][string]$Message
    )
    $helpText = @($CapturedOutput | ForEach-Object { [string]$_ }) -join "`n"
    $helpLines = @($helpText -split '\r?\n' | ForEach-Object { $_.Trim() })
    foreach ($requiredLine in $RequiredLines) {
        if ($helpLines -notcontains $requiredLine) {
            throw "$Message`nMissing help line: $requiredLine`nActual help:`n$helpText"
        }
    }
}

$terminalPath=Join-Path $root 'dot_config\velm\powershell\velm.ps1'
$contextScriptPath=Join-Path $root 'dot_config\velm\powershell\context.ps1'
$terminalFunctionNames=@($asts[$terminalPath].FindAll({param($node) $node -is [System.Management.Automation.Language.FunctionDefinitionAst]},$true) | ForEach-Object Name)
$contextFunctionNames=@($asts[$contextScriptPath].FindAll({param($node) $node -is [System.Management.Automation.Language.FunctionDefinitionAst]},$true) | ForEach-Object Name)
$commandFunctionCollisions=@($terminalFunctionNames | Where-Object { $contextFunctionNames -contains $_ })
if($commandFunctionCollisions.Count){throw "PowerShell command modules collide in the profile scope: $($commandFunctionCollisions -join ', ')"}
$terminalHelp=@(& $terminalPath '--help')
Assert-VelmOutputLines -CapturedOutput $terminalHelp -RequiredLines @('Usage','velm <command> [options]') -Message 'Unified terminal root help is invalid'
$terminalVersionJson=@(& $terminalPath 'version' '--format' 'json' '--color' 'never') -join "`n"
$terminalVersionPayload=$terminalVersionJson|ConvertFrom-Json
if($terminalVersionPayload.command -ne 'version' -or [string]::IsNullOrWhiteSpace([string]$terminalVersionPayload.profile)){throw 'Unified velm version JSON contract is invalid'}
$terminalKeysJson=@(& $terminalPath 'keys' '--format' 'json' '--color' 'never') -join "`n"
$terminalKeysPayload=$terminalKeysJson|ConvertFrom-Json
if($terminalKeysPayload.command -ne 'keys' -or $terminalKeysPayload.keys.Count -lt 6){throw 'Unified velm keys JSON contract is invalid'}
$terminalDoctorHelp=@(& $terminalPath 'doctor' '--help')
Assert-VelmOutputLines -CapturedOutput $terminalDoctorHelp -RequiredLines @('Usage: velm doctor [options]','velm-doctor [options]') -Message 'Unified velm doctor delegation failed'
$terminalDepsCheckHelp=@(& $terminalPath 'deps' 'check' '--help')
Assert-VelmOutputLines -CapturedOutput $terminalDepsCheckHelp -RequiredLines @('Usage: velm deps [status|sync] [options]','velm-deps [status|sync] [options]') -Message 'Unified velm deps check alias failed'
$terminalContextHelp=@(& $terminalPath 'context' '--help')
Assert-VelmOutputLines -CapturedOutput $terminalContextHelp -RequiredLines @('Usage: velm context [options]','velm-context [options]') -Message 'Unified velm context help is inconsistent'
$standaloneContextHelp=@(& $contextScriptPath '--help')
Assert-VelmOutputLines -CapturedOutput $standaloneContextHelp -RequiredLines @('Usage: velm context [options]','velm-context [options]') -Message 'PowerShell velm-context help emitted no usable output'
$standaloneContextJson=@(& $contextScriptPath '--cwd' $root '--format' 'json') -join "`n"
if([string]::IsNullOrWhiteSpace($standaloneContextJson)){throw 'PowerShell velm-context JSON output is empty'}
$standaloneContextPayload=$standaloneContextJson|ConvertFrom-Json
if($standaloneContextPayload.schema_version -ne 1 -or [string]::IsNullOrWhiteSpace([string]$standaloneContextPayload.cwd)){throw 'PowerShell velm-context JSON contract is invalid'}
$unifiedContextJson=@(& $terminalPath 'context' '--cwd' $root '--format' 'json') -join "`n"
if([string]::IsNullOrWhiteSpace($unifiedContextJson)){throw 'Unified velm context JSON output is empty'}
$unifiedContextPayload=$unifiedContextJson|ConvertFrom-Json
if($unifiedContextPayload.schema_version -ne 1 -or [string]::IsNullOrWhiteSpace([string]$unifiedContextPayload.cwd)){throw 'Unified velm context JSON contract is invalid'}
. $terminalPath
. $contextScriptPath
$profileOrderVersionJson=@(Invoke-VelmCommand -CommandArgs @('version','--format','json','--color','never')) -join "`n"
if([string]::IsNullOrWhiteSpace($profileOrderVersionJson)){throw 'Unified velm version output was lost after loading context module'}
$profileOrderVersionPayload=$profileOrderVersionJson|ConvertFrom-Json
if($profileOrderVersionPayload.command -ne 'version' -or [string]::IsNullOrWhiteSpace([string]$profileOrderVersionPayload.profile)){throw 'Unified velm version contract is invalid after profile-order module loading'}
$pwshExecutable=(Get-Command pwsh -ErrorAction Stop).Source
$directContextJson=@(& $pwshExecutable -NoLogo -NoProfile -File $terminalPath 'context' '--cwd' $root '--format' 'json') -join "`n"
if($LASTEXITCODE -ne 0){throw "Unified terminal direct-process success returned exit code $LASTEXITCODE"}
$directContextPayload=$directContextJson|ConvertFrom-Json
if($directContextPayload.schema_version -ne 1){throw 'Unified terminal direct-process JSON contract is invalid'}
$missingContextPath=Join-Path ([IO.Path]::GetTempPath()) ("velm-missing-"+[guid]::NewGuid().ToString('N'))
& $pwshExecutable -NoLogo -NoProfile -File $terminalPath 'context' '--cwd' $missingContextPath '--format' 'json' *> $null
if($LASTEXITCODE -eq 0){throw 'Unified terminal direct-process failure returned exit code 0'}
$themeTestHome = Join-Path ([IO.Path]::GetTempPath()) ('velm-theme-' + [guid]::NewGuid().ToString('N'))
try {
    New-Item -ItemType Directory -Force -Path (Join-Path $themeTestHome '.config\velm') | Out-Null
    Copy-Item -LiteralPath (Join-Path $root 'dot_config\velm\themes') -Destination (Join-Path $themeTestHome '.config\velm\themes') -Recurse -Force
    New-Item -ItemType Directory -Force -Path (Join-Path $themeTestHome '.config\atuin\themes') | Out-Null
    New-Item -ItemType Directory -Force -Path (Join-Path $themeTestHome '.config\lazygit') | Out-Null
    New-Item -ItemType Directory -Force -Path (Join-Path $themeTestHome '.config\yazi') | Out-Null
    $wtFragDir = Join-Path $themeTestHome 'Microsoft\Windows Terminal\Fragments\velm'
    New-Item -ItemType Directory -Force -Path $wtFragDir | Out-Null
    Copy-Item -LiteralPath (Join-Path $root 'dot_config\windows-terminal\velm.json') -Destination (Join-Path $wtFragDir 'velm.json') -Force
    $savedThemeHome = $env:HOME; $savedThemeUserProfile = $env:USERPROFILE; $savedThemeLocal = $env:LOCALAPPDATA
    try {
        $env:HOME = $themeTestHome; $env:USERPROFILE = $themeTestHome; $env:LOCALAPPDATA = $themeTestHome
        $themeScript = Join-Path $root 'dot_config\velm\powershell\theme.ps1'
        $listJson = @(& $pwshExecutable -NoLogo -NoProfile -File $themeScript 'list' '--format=json' '--color=never') -join "`n"
        $listPayload = $listJson | ConvertFrom-Json
        $expectedThemeCount = @(Get-ChildItem -LiteralPath (Join-Path $root 'dot_config\velm\themes') -File -Filter '*.json').Count
        if ($LASTEXITCODE -ne 0 -or $listPayload.themes.Count -ne $expectedThemeCount) { throw 'PowerShell theme list contract failed' }
        $setJson = @(& $pwshExecutable -NoLogo -NoProfile -File $themeScript 'alabaster-slate' '--format=json' '--color=never') -join "`n"
        $setPayload = $setJson | ConvertFrom-Json
        if ($LASTEXITCODE -ne 0 -or $setPayload.status -ne 'applied' -or $setPayload.appearance -ne 'light') { throw 'PowerShell theme apply contract failed' }
        $wtUpdated = Get-Content -LiteralPath (Join-Path $wtFragDir 'velm.json') -Raw | ConvertFrom-Json
        if ($wtUpdated.schemes[0].background -ne '#F6F8FA') { throw 'Windows Terminal fragment did not update to alabaster-slate' }
        $wtProfUpdated = @($wtUpdated.profiles | Where-Object { $_.guid -eq '{f4fcbca4-728d-4e4d-a520-45a0e623d5ff}' })[0]
        if ($wtProfUpdated.tabColor -ne '#F6F8FA') { throw 'Windows Terminal tabColor did not update to alabaster-slate' }
        $lightAccent = (Get-Content -LiteralPath (Join-Path $root 'dot_config\velm\themes\alabaster-slate.json') -Raw | ConvertFrom-Json).accent
        if ((Get-Content -LiteralPath (Join-Path $themeTestHome '.config\lazygit\config.yml') -Raw) -notmatch [regex]::Escape($lightAccent)) { throw 'lazygit config did not update to alabaster-slate' }
        if ((Get-Content -LiteralPath (Join-Path $themeTestHome '.config\yazi\theme.toml') -Raw) -notmatch [regex]::Escape($lightAccent)) { throw 'yazi theme did not update to alabaster-slate' }
    } finally {
        $env:HOME = $savedThemeHome; $env:USERPROFILE = $savedThemeUserProfile; $env:LOCALAPPDATA = $savedThemeLocal
    }
} finally {
    Remove-Item -LiteralPath $themeTestHome -Recurse -Force -ErrorAction SilentlyContinue
}
$profileTerminalFunctions=@($asts[(Join-Path $root 'dot_config\velm\powershell\profile.ps1')].FindAll({param($node) $node -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $node.Name -eq 'velm'},$true))
if($profileTerminalFunctions.Count -ne 1){throw 'PowerShell profile does not expose unified velm command'}
$depsText = Get-Content -LiteralPath (Join-Path $root 'dot_config\velm\powershell\deps.ps1') -Raw
if ($depsText -notmatch '\$installArgs\s*=\s*@\{[^}]*Profile\s*=\s*\$targetProfile[^}]*Force\s*=\s*\$true[^}]*\}' -or $depsText -notmatch '@installArgs') { throw 'PowerShell velm-deps sync must use named parameter splatting' }
if ($depsText.Contains("@('-Profile'") -or $depsText -match '\$LASTEXITCODE[^\r\n]*Dependency sync failed') { throw 'PowerShell velm-deps sync uses invalid script invocation status handling' }
if (-not (Test-Path -LiteralPath (Join-Path $root 'dot_config\windows-terminal\velm.png'))) { throw 'Windows Terminal icon velm.png is missing' }
if (-not (Test-Path -LiteralPath (Join-Path $root 'dot_config\velm\powershell\deps.ps1'))) { throw 'PowerShell velm-deps implementation is missing' }
$wt = Get-Content -LiteralPath (Join-Path $root 'dot_config\windows-terminal\velm.json') -Raw | ConvertFrom-Json
$hiddenUpdates = @($wt.profiles | Where-Object { $_.PSObject.Properties.Name -contains 'updates' -and $_.hidden })
foreach ($guid in '{574e775e-4f2a-5b96-ac1e-a2962a402336}','{5fb123f1-af88-5b5c-8953-d14a8def1978}') {
    if (-not ($hiddenUpdates | Where-Object updates -eq $guid)) { throw "Windows Terminal generated PowerShell profile is not hidden: $guid" }
}
$installPath = Join-Path $root 'install.ps1'
$installText = Get-Content -LiteralPath $installPath -Raw
$installAst = $asts[$installPath]
$installParameters=@($installAst.ParamBlock.Parameters | ForEach-Object { $_.Name.VariablePath.UserPath })
foreach($parameter in 'Format','Color','Quiet'){
    if($installParameters -notcontains $parameter){throw "Windows installer is missing output parameter: $parameter"}
}
$installFunctions = @($installAst.FindAll({ param($node) $node -is [System.Management.Automation.Language.FunctionDefinitionAst] }, $true))
$stopFunction = @($installFunctions | Where-Object Name -eq 'Stop-ManagedOhMyPosh')
if ($stopFunction.Count -ne 1) { throw 'Windows installer is missing the managed Oh My Posh lock handler' }
if ($installText -notmatch '\$env:GITHUB_TOKEN' -or $installText -notmatch '\$env:GH_TOKEN') { throw 'Windows GitHub release lookup does not support authenticated API requests' }
if ($installText -notmatch 'already installed' -or $installText -notmatch 'ConvertFrom-Json') { throw 'Windows dependency provisioning is not idempotent' }
foreach ($functionName in 'Install-Portable','Restore-Transaction') {
    $functionAst = @($installFunctions | Where-Object Name -eq $functionName)
    if ($functionAst.Count -ne 1) { throw "Windows installer function is missing: $functionName" }
    $stopCalls = @($functionAst[0].FindAll({
        param($node)
        $node -is [System.Management.Automation.Language.CommandAst] -and $node.GetCommandName() -eq 'Stop-ManagedOhMyPosh'
    }, $true))
    if ($stopCalls.Count -eq 0) { throw "$functionName does not stop the managed renderer" }
}
if ($installText -notmatch '\$installError\s*=\s*\$_[\s\S]*throw\s+\$installError') { throw 'Windows installer can mask the original error during rollback' }
if ($installText -notmatch 'Monaspace\.tar\.xz' -or $installText -match 'Monaspace\.zip') { throw 'Windows font provisioning must use the compact tar.xz asset' }
foreach ($face in 'Regular','Bold','Italic','BoldItalic') { if ($installText -notmatch [regex]::Escape($face)) { throw "Windows font provisioning is missing RIBBI face: $face" } }
if ($installText -notmatch 'Get-AppxPackage -Name Microsoft\.PowerShell') { throw 'PowerShell bootstrap does not support the WinGet MSIX layout' }
if ($installText -notmatch 'Microsoft\\WindowsApps\\pwsh\.exe') { throw 'PowerShell bootstrap is missing the MSIX app-execution-alias fallback' }
if ($installText -notmatch 'backups\\transactions') { throw 'Windows transaction backups are not separated from manual backups' }
if ($installText -notmatch 'Prune-TransactionBackups\s+3') { throw 'Windows transaction retention policy is missing' }
if ($installText -notmatch '\$winGoArch') { throw 'Windows installer does not select native Arm64 portable binaries where available' }
if ($installText -notmatch 'function\s+Get-PinnedAssetSha256') { throw 'Windows installer is missing local pinned checksum support' }
$wtPatchFunc = @($installFunctions | Where-Object Name -eq 'Set-WindowsTerminalDefaultProfile')
if ($wtPatchFunc.Count -ne 1) { throw 'Windows installer is missing JSONC-aware Windows Terminal settings patcher' }
. ([scriptblock]::Create($wtPatchFunc[0].Extent.Text))
$wtGuid = '{f4fcbca4-728d-4e4d-a520-45a0e623d5ff}'
$wtCommented = "// `"defaultProfile`": `"{old}`"`n{`n    `"theme`": `"dark`"`n}"
$wtCommentedOut = Set-WindowsTerminalDefaultProfile -Raw $wtCommented -Guid $wtGuid
if ($wtCommentedOut -notmatch '// "defaultProfile": "\{old\}"' -or ($wtCommentedOut | ConvertFrom-Json).defaultProfile -ne $wtGuid) { throw 'JSONC patcher corrupted commented defaultProfile' }
$wtEmptyOut = Set-WindowsTerminalDefaultProfile -Raw '{}' -Guid $wtGuid
if (($wtEmptyOut | ConvertFrom-Json).defaultProfile -ne $wtGuid) { throw 'JSONC patcher failed on empty settings object' }
$wtNested = "{`n    `"nested`": { `"defaultProfile`": `"{inner}`" },`n    `"theme`": `"dark`"`n}"
$wtNestedObj = (Set-WindowsTerminalDefaultProfile -Raw $wtNested -Guid $wtGuid) | ConvertFrom-Json
if ($wtNestedObj.defaultProfile -ne $wtGuid -or $wtNestedObj.nested.defaultProfile -ne '{inner}') { throw 'JSONC patcher clobbered nested defaultProfile' }
$wtExisting = "/* header */`n{`n    `"defaultProfile`": `"{old}`",`n    `"theme`": `"dark`"`n}"
$wtExistingOut = Set-WindowsTerminalDefaultProfile -Raw $wtExisting -Guid $wtGuid
if ($wtExistingOut -notmatch '/\* header \*/' -or ($wtExistingOut | ConvertFrom-Json).defaultProfile -ne $wtGuid) { throw 'JSONC patcher failed to replace existing defaultProfile' }
if ($profileText -notmatch 'GIT_PAGER' -or $profileText -notmatch 'function la ' -or $profileText -notmatch 'function \.\. ') { throw 'PowerShell profile is missing Zsh ergonomics parity (GIT_PAGER, la, ..)' }
if ($profileText -notmatch 'function Get-VelmCachedInitScript' -or $profileText -notmatch '--preview-window=right,55%,border-left') { throw 'PowerShell profile is missing init caching or fzf previews' }
if ($profileText -notmatch 'Register-ArgumentCompleter' -or $profileText -notmatch 'Formatting\.TableHeader') { throw 'PowerShell profile is missing velm tab completion or PSStyle.Formatting theming' }
if ($profileText -notmatch 'function global:Set-PoshContext' -or $profileText -notmatch 'RawUI\.WindowTitle') { throw 'PowerShell profile must define global:Set-PoshContext directly and set RawUI.WindowTitle' }
if ($profileText -notmatch 'VelmPrevAddToHistoryHandler\.Invoke\(' -or $profileText -notmatch 'VelmInstalledAddToHistoryHandler') { throw 'PowerShell AddToHistoryHandler must invoke .NET Func delegates via .Invoke() and guard against re-sourcing' }
$profileAst = $asts[(Join-Path $root 'dot_config\velm\powershell\profile.ps1')]
$titleFolderFn = @($profileAst.FindAll({param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -eq 'global:Get-VelmTitleFolder'}, $true))
$titleCmdFn = @($profileAst.FindAll({param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -eq 'global:Get-VelmCommandTitle'}, $true))
if ($titleFolderFn.Count -ne 1 -or $titleCmdFn.Count -ne 1) { throw 'PowerShell profile is missing dynamic tab title functions' }
. ([scriptblock]::Create($titleFolderFn[0].Extent.Text))
. ([scriptblock]::Create($titleCmdFn[0].Extent.Text))
if ((Get-VelmCommandTitle 'ssh -p 2222 -i C:\key root@prod-01.internal') -ne 'ssh · prod-01.internal') { throw 'PowerShell dynamic title did not extract SSH target' }
if ((Get-VelmCommandTitle ' yy') -ne '') { throw 'PowerShell dynamic title leaked leading-space command' }
if (-not (Get-VelmCommandTitle 'yy').StartsWith('yazi · ')) { throw 'PowerShell dynamic title did not map yy to yazi' }
if ((Get-VelmCommandTitle 'cd ..') -ne '') { throw 'PowerShell dynamic title should ignore trivial cd' }
if ((Get-Content -LiteralPath (Join-Path $root 'uninstall.ps1') -Raw) -notmatch '\.cache\\velm') { throw 'Windows uninstaller does not clean .cache\velm' }
$ctxText = Get-Content -LiteralPath $contextScriptPath -Raw
if ($ctxText -notmatch 'function Get-VelmContextFingerprint') { throw 'PowerShell context resolver is missing change-driven manifest fingerprinting' }
$fpRepo = Join-Path ([IO.Path]::GetTempPath()) ('velm-fp-' + [guid]::NewGuid().ToString('N'))
try {
    $fpSub = Join-Path $fpRepo 'apps\api'
    New-Item -ItemType Directory -Force -Path $fpSub | Out-Null
    New-Item -ItemType Directory -Force -Path (Join-Path $fpRepo '.git') | Out-Null
    Set-Content -LiteralPath (Join-Path $fpRepo '.git\HEAD') -Value 'ref: refs/heads/main' -Encoding utf8NoBOM
    $fp1 = Get-VelmContextFingerprint -Dir $fpSub
    Set-Content -LiteralPath (Join-Path $fpRepo '.nvmrc') -Value '22' -Encoding utf8NoBOM
    $fp2 = Get-VelmContextFingerprint -Dir $fpSub
    if ($fp1 -ceq $fp2) { throw 'PowerShell context fingerprint did not detect parent-directory manifest change' }
} finally {
    Remove-Item -LiteralPath $fpRepo -Recurse -Force -ErrorAction SilentlyContinue
}
$dryInstallJson=@(& $installPath -Profile minimal -DryRun -NoFont -NoTerminalConfig -Format json -Color never) -join "`n"
$dryInstallPayload=$dryInstallJson | ConvertFrom-Json
if($dryInstallPayload.command -ne 'install' -or $dryInstallPayload.status -ne 'dry-run' -or -not $dryInstallPayload.dry_run){throw 'Windows installer JSON dry-run contract is invalid'}
$dryInstallHuman=@(& $installPath -Profile minimal -DryRun -NoFont -NoTerminalConfig -Format human -Color never)
Assert-VelmOutputLines -CapturedOutput $dryInstallHuman -RequiredLines @('Preflight','Plan','Finish') -Message 'Windows installer human output is missing a required stage'
$dryInstallQuiet=@(& $installPath -Profile minimal -DryRun -NoFont -NoTerminalConfig -Quiet)
if($dryInstallQuiet.Count){throw 'Windows installer quiet dry-run emitted stdout'}
$uninstallPath=Join-Path $root 'uninstall.ps1'
$uninstallAst=$asts[$uninstallPath]
$uninstallStop=@($uninstallAst.FindAll({param($node) $node -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $node.Name -eq 'Stop-ManagedOhMyPosh'},$true))
if($uninstallStop.Count -ne 1){throw 'Windows uninstaller is missing Stop-ManagedOhMyPosh lock handler'}
$uninstallHelp=@(& $uninstallPath '--help')
Assert-VelmOutputLines -CapturedOutput $uninstallHelp -RequiredLines @('Usage: ./uninstall.ps1 [options]') -Message 'Windows uninstall help is invalid'
$uninstallHelpText=@($uninstallHelp | ForEach-Object { [string]$_ }) -join "`n"
if($uninstallHelpText -notmatch '--no-restore'){throw 'Windows uninstall help is missing --no-restore'}
$uninstallRejected=$false
try{& $uninstallPath '--velm-invalid-option' *> $null}catch{$uninstallRejected=$true}
if(-not $uninstallRejected){throw 'Windows uninstall accepts unknown options'}
$dryUninstallJson=@(& $uninstallPath '--no-restore' '--dry-run' '--format=json' '--color=never') -join "`n"
$dryUninstallPayload=$dryUninstallJson|ConvertFrom-Json
if($dryUninstallPayload.command -ne 'uninstall' -or $dryUninstallPayload.status -ne 'planned' -or $dryUninstallPayload.restore_requested){throw 'Windows uninstall JSON dry-run contract is invalid'}
$dryUninstallHuman=@(& $uninstallPath '--no-restore' '--dry-run' '--format=human' '--color=never')
Assert-VelmOutputLines -CapturedOutput $dryUninstallHuman -RequiredLines @('velm · uninstall','Plan') -Message 'Windows uninstall human dry-run contract is invalid'
$dryUninstallQuiet=@(& $uninstallPath '--no-restore' '--dry-run' '--quiet')
if($dryUninstallQuiet.Count){throw 'Windows uninstall quiet dry-run emitted stdout'}
$uninstallConfirmationRejected=$false
try{& $uninstallPath '--no-restore' '--no-input' '--format=human' *> $null}catch{$uninstallConfirmationRejected=$true}
if(-not $uninstallConfirmationRejected){throw 'Windows uninstall mutates without explicit noninteractive confirmation'}
$bootstrapPath=Join-Path $root 'bootstrap.ps1'
$bootstrapText = Get-Content -LiteralPath $bootstrapPath -Raw
$bootstrapAst=$asts[$bootstrapPath]
$bootstrapParameters=@($bootstrapAst.ParamBlock.Parameters | ForEach-Object { $_.Name.VariablePath.UserPath })
foreach($parameter in 'Format','Color','Quiet'){
    if($bootstrapParameters -notcontains $parameter){throw "Windows bootstrap is missing installer output parameter: $parameter"}
}
if ($bootstrapText -notmatch 'https://github.com/EithonX/velm\.git') { throw 'Windows bootstrap repository is incorrect' }
if ($bootstrapText -notmatch 'VELM_REPO') { throw 'Windows bootstrap repository override is missing' }
if ($bootstrapText -notmatch 'Repair-WinGetPackageManager -Force -Latest') { throw 'Windows bootstrap cannot repair WinGet' }
if ($bootstrapText -notmatch 'function\s+Test-WinGet' -or $bootstrapText -notmatch 'git\.exe[\s\S]*--version') { throw 'Windows bootstrap does not validate prerequisite executables' }
if (-not $bootstrapText.Contains("'-ExecutionPolicy','Bypass'")) { throw 'Windows bootstrap does not use process-scoped execution-policy bypass for the local installer' }
if ($bootstrapText -notmatch 'clone --quiet --depth 1 --single-branch --branch') { throw 'Windows bootstrap does not create an updateable Git-backed install source' }
$readmeText = Get-Content -LiteralPath (Join-Path $root 'README.md') -Raw
if ($readmeText -notmatch [regex]::Escape('irm https://raw.githubusercontent.com/EithonX/velm/master/bootstrap.ps1 | iex')) { throw 'README Windows bootstrap command is not compact' }
if ($readmeText -notmatch [regex]::Escape('curl -fsSL https://raw.githubusercontent.com/EithonX/velm/master/bootstrap.sh | bash')) { throw 'README Unix bootstrap command is not compact' }
$backupText = Get-Content -LiteralPath (Join-Path $root 'dot_config\velm\powershell\backup.ps1') -Raw
if ($backupText -notmatch 'backups\\manual') { throw 'Windows manual backups are not isolated from transaction retention' }

& (Join-Path $root 'tests\context_resolver.ps1')

$outputScript=Join-Path $root 'dot_config\velm\powershell\output.ps1'
. $outputScript
$oldNoColor=$env:NO_COLOR;$oldColumns=$env:COLUMNS
try{
    $env:NO_COLOR='1';$env:COLUMNS='50'
    Initialize-VelmUI -Format human -ColorMode auto
    $row=@(Write-VelmRow 'PowerShell' '7.6.6') -join "`n"
    if($row -ne "  PowerShell`n    7.6.6"){throw 'PowerShell renderer narrow-row layout is incorrect'}
    $attention=@(Write-VelmAttention warn 'PowerShell' 'mixed provenance') -join "`n"
    if($attention -ne "  PowerShell`n    warning · mixed provenance"){throw 'PowerShell renderer attention layout is incorrect'}
    if((Format-VelmStyle warning 'warning') -match "`e\["){throw 'PowerShell renderer ignores NO_COLOR'}
    $unsafe="ok`e[31m red`e[0m`nnext"
    $clean=Get-VelmSafeText $unsafe
    if($clean -match "`e" -or $clean -match "`n" -or $clean -ne 'ok red next'){throw "PowerShell renderer did not strip CSI cleanly: $clean"}
}finally{
    $env:NO_COLOR=$oldNoColor;$env:COLUMNS=$oldColumns
}

$doctorWarnHome = Join-Path ([IO.Path]::GetTempPath()) ('velm-docwarn-' + [guid]::NewGuid().ToString('N'))
try {
    New-Item -ItemType Directory -Force -Path (Join-Path $doctorWarnHome '.config\oh-my-posh') | Out-Null
    New-Item -ItemType Directory -Force -Path (Join-Path $doctorWarnHome '.config\velm\powershell') | Out-Null
    New-Item -ItemType Directory -Force -Path (Join-Path $doctorWarnHome '.local\state\velm') | Out-Null
    Copy-Item -LiteralPath (Join-Path $root 'dot_config\oh-my-posh\velm.omp.json') -Destination (Join-Path $doctorWarnHome '.config\oh-my-posh\velm.omp.json')
    Set-Content -LiteralPath (Join-Path $doctorWarnHome '.config\velm\powershell\profile.ps1') -Value '# fixture' -Encoding utf8NoBOM
    Set-Content -LiteralPath (Join-Path $doctorWarnHome '.local\state\velm\profile') -Value 'workstation' -NoNewline -Encoding utf8NoBOM
    $fakeAtuinDir = Join-Path $doctorWarnHome 'fakebin'
    New-Item -ItemType Directory -Force -Path $fakeAtuinDir | Out-Null
    Set-Content -LiteralPath (Join-Path $fakeAtuinDir 'atuin.cmd') -Value "@echo off`r`nif `"%1`"==`"--version`" (echo atuin 18.22.0 & exit /b 0)`r`nexit /b 1" -Encoding ascii
    $savedHome = $env:HOME; $savedUserProfile = $env:USERPROFILE; $savedLocalAppData = $env:LOCALAPPDATA; $savedPath = $env:PATH
    try {
        $env:HOME = $doctorWarnHome; $env:USERPROFILE = $doctorWarnHome; $env:LOCALAPPDATA = $doctorWarnHome; $env:PATH = "$fakeAtuinDir$([IO.Path]::PathSeparator)$savedPath"
        $doctorScript = Join-Path $root 'dot_config\velm\powershell\doctor.ps1'
        & $pwshExecutable -NoLogo -NoProfile -File $doctorScript '--quick' '--quiet' *> $null
        if ($LASTEXITCODE -ne 0) { throw "doctor.ps1 leaked non-zero exit code ($LASTEXITCODE) on warning-only run" }
    } finally {
        $env:HOME = $savedHome; $env:USERPROFILE = $savedUserProfile; $env:LOCALAPPDATA = $savedLocalAppData; $env:PATH = $savedPath
    }
} finally {
    Remove-Item -LiteralPath $doctorWarnHome -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Host 'smoke: PASS' -ForegroundColor Green
exit 0
