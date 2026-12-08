function Show-VelmRootHelp {
    Write-Output @'
velm

Usage
  velm <command> [options]

Commands
  ui          Open interactive command palette & live Theme Studio (Alt+V)
  status      Show workbench overview, theme, and active workspace
  doctor      Check the environment
  update      Update managed configuration
  deps        Inspect or synchronize dependencies
  context     Explain project context and toolchains
  ws          Discover, pin, and switch project workspaces
  ssh         Launch SSH hosts with guardrails and sync remote preferences
  run         Discover and execute repository tasks
  diff        Inspect drift in managed configuration files
  backup      Create a manual backup
  rollback    Restore a previous managed revision
  theme       Inspect or switch the active color theme
  keys        Show daily keybindings and shortcuts
  version     Show installed source identity

Run `velm <command> --help` for details.
'@
}

function Resolve-VelmNativeBinary {
    if ($env:VELM_BACKEND -eq 'script') { return $null }
    $candidate = if ($env:VELM_BIN) { $env:VELM_BIN } else { Join-Path $HOME '.local\bin\velm.exe' }
    if ($candidate -and (Test-Path -LiteralPath $candidate -PathType Leaf)) { return $candidate }
    return $null
}

function Invoke-VelmNativeCommand {
    param(
        [Parameter(Mandatory=$true)][string]$Binary,
        [string[]]$CommandArgs = @()
    )
    $global:LASTEXITCODE = 0
    & $Binary @CommandArgs
    $script:VelmCommandExitCode = if ($LASTEXITCODE -is [int]) { [int]$LASTEXITCODE } else { 0 }
    if (-not $env:VELM_DIRECTIVE_FILE -and $script:VelmCommandExitCode -eq 0 -and $CommandArgs.Count -ge 2 -and $CommandArgs[0] -eq 'theme' -and $CommandArgs[1] -notin @('status','list','check','layout','-h','--help')) {
        if (Get-Command Invoke-VelmApplySessionTheme -ErrorAction SilentlyContinue) {
            try { Invoke-VelmApplySessionTheme } catch {}
        }
    }
}

function Invoke-VelmStatusCommand {
    param([string[]]$CommandArgs)
    $nativeBin = Resolve-VelmNativeBinary
    if ($nativeBin) { Invoke-VelmNativeCommand -Binary $nativeBin -CommandArgs (@('status') + $CommandArgs); return }
    $format='human';$color='auto';$quiet=$false
    for($i=0;$i -lt $CommandArgs.Count;$i++){
        $arg=[string]$CommandArgs[$i]
        if($arg -in @('-h','--help','-?')){
            Write-Output @'
Usage: velm status [options]

Options:
  --cwd PATH              Inspect workspace context for PATH.
  --format human|plain|json
  --color auto|always|never
  --quiet                 Print no result output.
  -h, --help              Show this help.
'@
            return
        }
        if($arg -in @('--quiet','-Quiet')){$quiet=$true;continue}
        if($arg -in @('--cwd','-Cwd')){if($i+1 -ge $CommandArgs.Count){throw "Missing value for $arg."};$i++;continue}
        if($arg -like '--cwd=*'){continue}
        if($arg -in @('--format','-Format')){if($i+1 -ge $CommandArgs.Count){throw "Missing value for $arg."};$i++;$format=[string]$CommandArgs[$i];continue}
        if($arg -like '--format=*'){$format=$arg.Substring(9);continue}
        if($arg -in @('--color','-Color')){if($i+1 -ge $CommandArgs.Count){throw "Missing value for $arg."};$i++;$color=[string]$CommandArgs[$i];continue}
        if($arg -like '--color=*'){$color=$arg.Substring(8);continue}
        throw "Unknown option: $arg"
    }
    $format=$format.ToLowerInvariant();$color=$color.ToLowerInvariant()
    if($format -notin @('human','plain','json')){throw "Invalid format: $format"}
    if($color -notin @('auto','always','never')){throw "Invalid color mode: $color"}
    if($quiet){return}
    . (Join-Path $PSScriptRoot 'output.ps1')
    Initialize-VelmUI -Format $format -ColorMode $color
    $state=Join-Path $HOME '.local\state\velm'
    $source=Join-Path $HOME '.local\share\velm\source'
    $managedProfile=if(Test-Path -LiteralPath (Join-Path $state 'profile')){([string](Get-Content -LiteralPath (Join-Path $state 'profile') -Raw)).Trim()}else{'unknown'}
    $activeTheme=if(Test-Path -LiteralPath (Join-Path $state 'theme')){([string](Get-Content -LiteralPath (Join-Path $state 'theme') -Raw)).Trim()}else{'obsidian-slate'}
    $release=if(Test-Path -LiteralPath (Join-Path $source 'VERSION')){([string](Get-Content -LiteralPath (Join-Path $source 'VERSION') -Raw)).Trim()}else{''}
    $depsPending=Test-Path -LiteralPath (Join-Path $state 'deps-pending')
    if($format -eq 'json'){
        [pscustomobject]@{command='status';profile=$managedProfile;release=$release;theme=$activeTheme;deps_pending=[bool]$depsPending}|ConvertTo-Json -Compress
    }elseif($format -eq 'plain'){
        Write-Output "status`tenv`t$managedProfile`t$release`t$activeTheme"
    }else{
        Write-VelmTitle status
        Write-VelmRow Profile $managedProfile
        if($release){Write-VelmRow Release $release accent}
        Write-VelmRow Theme $activeTheme
        if($depsPending){Write-VelmAttention warn Dependencies 'manifest changed; run velm deps sync'}
        else{Write-VelmRow Dependencies synchronized success}
    }
}

function Resolve-VelmCommandScript {
    param([Parameter(Mandatory=$true)][string]$Name)
    $path = Join-Path $PSScriptRoot "$Name.ps1"
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { throw "Managed command is missing: velm-$Name" }
    return $path
}

$script:VelmCommandExitCode = 0

function Invoke-VelmDelegatedCommand {
    param(
        [Parameter(Mandatory=$true)][string]$Name,
        [string[]]$CommandArgs = @()
    )
    $path = Resolve-VelmCommandScript $Name
    $global:LASTEXITCODE = 0
    & $path @CommandArgs
    $succeeded = $?
    $childExitCode = $global:LASTEXITCODE
    if ($childExitCode -is [int] -and $childExitCode -ne 0) { $script:VelmCommandExitCode = [int]$childExitCode }
    elseif ($succeeded) { $script:VelmCommandExitCode = 0 }
    else { $script:VelmCommandExitCode = 1 }
}

function Invoke-VelmVersionCommand {
    param([string[]]$CommandArgs)
    $format='human';$color='auto';$quiet=$false
    for($i=0;$i -lt $CommandArgs.Count;$i++){
        $arg=[string]$CommandArgs[$i]
        if($arg -in @('-h','--help','-?')){
            Write-Output @'
Usage: velm version [options]

Options:
  --format human|plain|json
  --color auto|always|never
  --quiet                 Print no result output.
  -h, --help              Show this help.
'@
            return
        }
        if($arg -in @('--quiet','-Quiet')){$quiet=$true;continue}
        if($arg -in @('--format','-Format')){if($i+1 -ge $CommandArgs.Count){throw "Missing value for $arg."};$i++;$format=[string]$CommandArgs[$i];continue}
        if($arg -like '--format=*'){$format=$arg.Substring(9);continue}
        if($arg -in @('--color','-Color')){if($i+1 -ge $CommandArgs.Count){throw "Missing value for $arg."};$i++;$color=[string]$CommandArgs[$i];continue}
        if($arg -like '--color=*'){$color=$arg.Substring(8);continue}
        throw "Unknown option: $arg"
    }
    $format=$format.ToLowerInvariant();$color=$color.ToLowerInvariant()
    if($format -notin @('human','plain','json')){throw "Invalid format: $format"}
    if($color -notin @('auto','always','never')){throw "Invalid color mode: $color"}
    if($quiet){return}

    . (Join-Path $PSScriptRoot 'output.ps1')
    Initialize-VelmUI -Format $format -ColorMode $color
    $source=Join-Path $HOME '.local\share\velm\source'
    $state=Join-Path $HOME '.local\state\velm'
    $managedProfile=if(Test-Path -LiteralPath (Join-Path $state 'profile')){([string](Get-Content -LiteralPath (Join-Path $state 'profile') -Raw)).Trim()}else{'unknown'}
    $schema=if(Test-Path -LiteralPath (Join-Path $state 'schema-version')){([string](Get-Content -LiteralPath (Join-Path $state 'schema-version') -Raw)).Trim()}else{''}
    $release=if(Test-Path -LiteralPath (Join-Path $source 'VERSION')){([string](Get-Content -LiteralPath (Join-Path $source 'VERSION') -Raw)).Trim()}else{''}
    $revision='';$branch='';$sourceKind='static'
    $git=Get-Command git -ErrorAction SilentlyContinue
    if($git -and (Test-Path -LiteralPath (Join-Path $source '.git'))){
        $revision=(& $git.Source -C $source rev-parse HEAD 2>$null | Out-String).Trim()
        if($LASTEXITCODE -eq 0 -and $revision){
            $sourceKind='git'
            $branch=(& $git.Source -C $source symbolic-ref --quiet --short HEAD 2>$null | Out-String).Trim()
            if($LASTEXITCODE -ne 0){$branch=''}
        }else{$revision=''}
        $global:LASTEXITCODE=0
    }
    $managedProfile=Get-VelmSafeText $managedProfile;$revision=Get-VelmSafeText $revision;$branch=Get-VelmSafeText $branch;$release=Get-VelmSafeText $release;$schema=Get-VelmSafeText $schema
    if($format -eq 'json'){
        [pscustomobject]@{command='version';release=$release;source_kind=$sourceKind;revision=$revision;branch=$branch;profile=$managedProfile;schema=$schema}|ConvertTo-Json -Compress
    }elseif($format -eq 'plain'){
        Write-Output "version`t$sourceKind`t$revision`t$branch`t$managedProfile`t$release"
    }else{
        Write-VelmTitle version
        if($release){Write-VelmRow Release $release accent}
        Write-VelmRow Source $(if($revision){$revision.Substring(0,[Math]::Min(12,$revision.Length))}else{'static checkout'})
        if($branch){Write-VelmRow Branch $branch}
        Write-VelmRow Profile $managedProfile
        if($schema){Write-VelmRow Schema $schema}
    }
}

function Invoke-VelmKeysCommand {
    param([string[]]$CommandArgs)
    $format='human';$color='auto';$quiet=$false
    for($i=0;$i -lt $CommandArgs.Count;$i++){
        $arg=[string]$CommandArgs[$i]
        if($arg -in @('-h','--help','-?')){
            Write-Output @'
Usage: velm keys [options]

Options:
  --format human|plain|json
  --color auto|always|never
  --quiet                 Print no result output.
  -h, --help              Show this help.
'@
            return
        }
        if($arg -in @('--quiet','-Quiet')){$quiet=$true;continue}
        if($arg -in @('--format','-Format')){if($i+1 -ge $CommandArgs.Count){throw "Missing value for $arg."};$i++;$format=[string]$CommandArgs[$i];continue}
        if($arg -like '--format=*'){$format=$arg.Substring(9);continue}
        if($arg -in @('--color','-Color')){if($i+1 -ge $CommandArgs.Count){throw "Missing value for $arg."};$i++;$color=[string]$CommandArgs[$i];continue}
        if($arg -like '--color=*'){$color=$arg.Substring(8);continue}
        throw "Unknown option: $arg"
    }
    $format=$format.ToLowerInvariant();$color=$color.ToLowerInvariant()
    if($format -notin @('human','plain','json')){throw "Invalid format: $format"}
    if($color -notin @('auto','always','never')){throw "Invalid color mode: $color"}
    if($quiet){return}

    . (Join-Path $PSScriptRoot 'output.ps1')
    Initialize-VelmUI -Format $format -ColorMode $color
    $entries = @(
        [pscustomobject]@{ section='Editing'; binding='Left / Right'; action='Move cursor; Right at end-of-line accepts inline suggestion' },
        [pscustomobject]@{ section='Editing'; binding='Ctrl+Left / Right'; action='Move by word; Ctrl+Right accepts next suggested word' },
        [pscustomobject]@{ section='History & Search'; binding='Up / Down'; action='Prefix-aware shell history search' },
        [pscustomobject]@{ section='History & Search'; binding='Ctrl+R'; action='Atuin fuzzy command history search' },
        [pscustomobject]@{ section='History & Search'; binding='Ctrl+T'; action='Fuzzy file insertion with bat preview' },
        [pscustomobject]@{ section='History & Search'; binding='Alt+C'; action='Fuzzy directory jump with eza tree preview' },
        [pscustomobject]@{ section='Navigation'; binding='z <query>'; action='Frecency directory jump via zoxide' },
        [pscustomobject]@{ section='Navigation'; binding='l / la / ll / lt'; action='Styled eza listings (native ls/dir stay unchanged)' },
        [pscustomobject]@{ section='Navigation'; binding='.. / ... / ....'; action='Quick parent directory traversal' },
        [pscustomobject]@{ section='Workbench'; binding='Alt+V'; action='Open velm interactive palette & live Theme Studio' },
        [pscustomobject]@{ section='Workbench'; binding='yy'; action='Open Yazi file manager and cd on exit' },
        [pscustomobject]@{ section='Workbench'; binding='lazygit'; action='Open themed Git TUI' }
    )
    if($format -eq 'json'){
        [pscustomobject]@{ command='keys'; keys=$entries } | ConvertTo-Json -Depth 4 -Compress
    }elseif($format -eq 'plain'){
        foreach($e in $entries){ Write-Output "key`t$($e.section)`t$($e.binding)`t$($e.action)" }
    }else{
        Write-VelmTitle keys
        $lastSection=''
        foreach($e in $entries){
            if($e.section -ne $lastSection){ Write-VelmSection $e.section; $lastSection=$e.section }
            Write-VelmRow $e.binding $e.action
        }
    }
}

function Write-VelmCompactVersion {
    $source=Join-Path $HOME '.local\share\velm\source'
    $release=if(Test-Path -LiteralPath (Join-Path $source 'VERSION')){([string](Get-Content -LiteralPath (Join-Path $source 'VERSION') -Raw)).Trim()}else{''}
    $revision='static'
    $git=Get-Command git -ErrorAction SilentlyContinue
    if($git -and (Test-Path -LiteralPath (Join-Path $source '.git'))){
        $candidate=(& $git.Source -C $source rev-parse --short=12 HEAD 2>$null | Out-String).Trim()
        if($LASTEXITCODE -eq 0 -and $candidate){$revision=$candidate}
        $global:LASTEXITCODE=0
    }
    if($release){Write-Output "velm $release ($revision)"}else{Write-Output "velm $revision"}
}

function Invoke-VelmCommand {
    param([string[]]$CommandArgs)
    $script:VelmCommandExitCode = 0
    if($CommandArgs.Count -eq 0){Show-VelmRootHelp;return}
    $command=[string]$CommandArgs[0]
    $rest=@()
    if($CommandArgs.Count -gt 1){$rest=@($CommandArgs[1..($CommandArgs.Count-1)])}
    switch($command){
        '-h' {Show-VelmRootHelp;return}
        '--help' {Show-VelmRootHelp;return}
        'help' {Show-VelmRootHelp;return}
        '-V' {
            $nativeBin = Resolve-VelmNativeBinary
            if($nativeBin){Invoke-VelmNativeCommand -Binary $nativeBin -CommandArgs @('-V')}
            else{Write-VelmCompactVersion}
            return
        }
        '--version' {
            $nativeBin = Resolve-VelmNativeBinary
            if($nativeBin){Invoke-VelmNativeCommand -Binary $nativeBin -CommandArgs @('--version')}
            else{Write-VelmCompactVersion}
            return
        }
        'status' {Invoke-VelmStatusCommand -CommandArgs $rest;return}
        'keys' {
            $nativeBin = Resolve-VelmNativeBinary
            if($nativeBin){Invoke-VelmNativeCommand -Binary $nativeBin -CommandArgs (@('keys')+$rest)}
            else{Invoke-VelmKeysCommand -CommandArgs $rest}
            return
        }
        'version' {
            $nativeBin = Resolve-VelmNativeBinary
            if($nativeBin){Invoke-VelmNativeCommand -Binary $nativeBin -CommandArgs (@('version')+$rest)}
            else{Invoke-VelmVersionCommand -CommandArgs $rest}
            return
        }
        'deps' {
            if($rest.Count -eq 0){$rest=@('status')}
            elseif($rest[0] -eq 'check'){
                $tail=@()
                if($rest.Count -gt 1){$tail=@($rest[1..($rest.Count-1)])}
                $rest=@('status')+$tail
            }
            $nativeBin = Resolve-VelmNativeBinary
            if($nativeBin){Invoke-VelmNativeCommand -Binary $nativeBin -CommandArgs (@('deps')+$rest)}
            else{Invoke-VelmDelegatedCommand -Name deps -CommandArgs $rest}
            return
        }
        {$_ -in @('doctor','update','backup','rollback','context','theme')} {
            $nativeBin = Resolve-VelmNativeBinary
            if($nativeBin){Invoke-VelmNativeCommand -Binary $nativeBin -CommandArgs (@($command)+$rest)}
            else{Invoke-VelmDelegatedCommand -Name $command -CommandArgs $rest}
            return
        }
        {$_ -in @('ui','ws','ssh','run','diff')} {
            $nativeBin = Resolve-VelmNativeBinary
            if($nativeBin){Invoke-VelmNativeCommand -Binary $nativeBin -CommandArgs (@($command)+$rest)}
            else{throw "velm $command requires the compiled native binary (~/.local/bin/velm.exe or `$env:VELM_BIN)."}
            return
        }
        default {throw "Unknown command: $command`nRun 'velm --help' for usage."}
    }
}

if($MyInvocation.InvocationName -ne '.'){
    try{
        $script:VelmCommandExitCode = 0
        Invoke-VelmCommand -CommandArgs @($args)
        exit $script:VelmCommandExitCode
    }catch{[Console]::Error.WriteLine($_.Exception.Message);exit 2}
}
