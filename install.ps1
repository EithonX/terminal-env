[CmdletBinding()]
param(
    [ValidateSet('auto','workstation','minimal')][string]$Profile = 'auto',
    [switch]$DryRun,
    [switch]$NoFont,
    [switch]$NoTerminalConfig,
    [switch]$Force,
    [ValidateSet('human','plain','json')][string]$Format = 'human',
    [ValidateSet('auto','always','never')][string]$Color = 'auto',
    [switch]$Quiet
)
$ErrorActionPreference = 'Stop'
if($Quiet -and $PSBoundParameters.ContainsKey('Verbose')){throw '-Quiet and -Verbose cannot be used together.'}
if($env:OS -ne 'Windows_NT'){ throw 'install.ps1 supports Windows only. Use install.sh on macOS or Linux.' }
if([Environment]::OSVersion.Version.Build -lt 17763){ throw 'Windows 10 version 1809 (build 17763) or newer is required.' }
$Root = Split-Path -Parent $MyInvocation.MyCommand.Path
$Versions = @{}
Get-Content (Join-Path $Root 'versions.env') | Where-Object { $_ -match '^[A-Z0-9_]+=' } | ForEach-Object {
    $k,$v = $_ -split '=',2; $Versions[$k.Trim()]=$v.Trim()
}
$script:WingetExe=$null
function Test-WinGet([string]$Path) {
    if(-not $Path -or -not(Test-Path -LiteralPath $Path -PathType Leaf)){ return $false }
    try { & $Path --version *> $null; return $LASTEXITCODE -eq 0 } catch { return $false }
}
function Resolve-WinGet([switch]$Repair) {
    if($script:WingetExe -and (Test-WinGet $script:WingetExe)){ return $script:WingetExe }
    $cmd=Get-Command winget.exe -ErrorAction SilentlyContinue
    if($cmd -and (Test-WinGet $cmd.Source)){ $script:WingetExe=$cmd.Source; return $script:WingetExe }
    $alias=Join-Path $env:LOCALAPPDATA 'Microsoft\WindowsApps\winget.exe'
    if(Test-WinGet $alias){ $script:WingetExe=$alias; return $script:WingetExe }
    if(-not $Repair){ return $null }
    try { Add-AppxPackage -RegisterByFamilyName -MainPackage Microsoft.DesktopAppInstaller_8wekyb3d8bbwe -ErrorAction Stop } catch {}
    $cmd=Get-Command winget.exe -ErrorAction SilentlyContinue
    if($cmd -and (Test-WinGet $cmd.Source)){ $script:WingetExe=$cmd.Source; return $script:WingetExe }
    if(Test-WinGet $alias){ $script:WingetExe=$alias; return $script:WingetExe }
    try {
        $protocol=[Net.ServicePointManager]::SecurityProtocol
        [Net.ServicePointManager]::SecurityProtocol=$protocol -bor [Net.SecurityProtocolType]::Tls12
        Install-PackageProvider -Name NuGet -Force -Scope CurrentUser | Out-Null
        Install-Module -Name Microsoft.WinGet.Client -Force -Repository PSGallery -Scope CurrentUser -AllowClobber | Out-Null
        Import-Module Microsoft.WinGet.Client -Force
        Repair-WinGetPackageManager -Force -Latest | Out-Null
        [Net.ServicePointManager]::SecurityProtocol=$protocol
    } catch {
        if($null -ne $protocol){ [Net.ServicePointManager]::SecurityProtocol=$protocol }
    }
    $cmd=Get-Command winget.exe -ErrorAction SilentlyContinue
    if($cmd -and (Test-WinGet $cmd.Source)){ $script:WingetExe=$cmd.Source; return $script:WingetExe }
    if(Test-WinGet $alias){ $script:WingetExe=$alias; return $script:WingetExe }
    throw 'WinGet could not be registered or repaired. Install Microsoft App Installer and rerun the installer.'
}
function Resolve-PowerShell7 {
    $candidates=@()
    $cmd=Get-Command pwsh.exe -ErrorAction SilentlyContinue
    if($cmd){ $candidates+=$cmd.Source }
    try {
        $appx=Get-AppxPackage -Name Microsoft.PowerShell -ErrorAction Stop | Sort-Object Version -Descending | Select-Object -First 1
        if($appx -and $appx.InstallLocation){ $candidates+=(Join-Path $appx.InstallLocation 'pwsh.exe') }
    } catch {}
    $candidates+=(Join-Path $env:LOCALAPPDATA 'Microsoft\WindowsApps\pwsh.exe')
    $candidates+=(Join-Path $env:ProgramFiles 'PowerShell\7\pwsh.exe')
    foreach($candidate in @($candidates | Select-Object -Unique)){
        if(-not $candidate -or -not(Test-Path -LiteralPath $candidate -PathType Leaf)){ continue }
        try {
            $major=(& $candidate -NoLogo -NoProfile -Command '$PSVersionTable.PSVersion.Major' 2>$null | Select-Object -First 1)
            if($LASTEXITCODE -eq 0 -and [int]$major -ge 7){ return $candidate }
        } catch {}
    }
    return $null
}
if ($PSVersionTable.PSVersion.Major -lt 7) {
    $pwsh=Resolve-PowerShell7
    if(-not $pwsh){
        if ($DryRun) {
            if(-not $Quiet){
                if($Format -eq 'json'){
                    [pscustomobject]@{command='install';status='dry-run';phase='bootstrap';profile=$Profile;dry_run=$true;requires='PowerShell 7'} | ConvertTo-Json -Compress
                }elseif($Format -eq 'plain'){
                    Write-Output "install`tdry-run`tbootstrap`t$Profile`tPowerShell 7"
                }else{
                    Write-Output 'velm · install'
                    Write-Output ''
                    Write-Output 'Preflight'
                    Write-Output '  PowerShell 7      required'
                    Write-Output ''
                    Write-Output 'Dry run complete · PowerShell 7 would be installed first'
                }
            }
            exit 0
        }
        $winget=Resolve-WinGet -Repair
        if(-not $Quiet){[Console]::Error.WriteLine('Preparing PowerShell 7...')}
        $bootstrapOutput=@(& $winget install --id Microsoft.PowerShell --exact --source winget --silent --accept-package-agreements --accept-source-agreements --disable-interactivity 2>&1)
        $bootstrapExit=$LASTEXITCODE
        if($PSBoundParameters.ContainsKey('Verbose') -and -not $Quiet){foreach($line in $bootstrapOutput){[Console]::Error.WriteLine([string]$line)}}
        if ($bootstrapExit -ne 0) { throw 'PowerShell 7 installation failed.' }
        $pwsh=Resolve-PowerShell7
        if(-not $pwsh){ throw 'PowerShell 7 installed but pwsh.exe could not be resolved.' }
    }
    $forward=@('-NoProfile','-ExecutionPolicy','Bypass','-File',$PSCommandPath,'-Profile',$Profile,'-Format',$Format,'-Color',$Color)
    if($DryRun){$forward+='-DryRun'}; if($NoFont){$forward+='-NoFont'}; if($NoTerminalConfig){$forward+='-NoTerminalConfig'}; if($Force){$forward+='-Force'}; if($Quiet){$forward+='-Quiet'}; if($PSBoundParameters.ContainsKey('Verbose')){$forward+='-Verbose'}
    & $pwsh @forward; exit $LASTEXITCODE
}
if ($Profile -eq 'auto') { $Profile='workstation' }
if($Profile -eq 'workstation' -and -not $NoTerminalConfig -and [Environment]::OSVersion.Version.Build -lt 19041){ throw 'Windows Terminal requires Windows 10 version 2004 (build 19041) or newer.' }
$osArch=[Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString().ToLowerInvariant()
if($osArch -eq 'arm64' -and [Environment]::OSVersion.Version.Build -lt 22000){ throw 'Windows 10 on Arm cannot run the x64 portable dependencies required by velm. Windows 11 or newer is required on Arm64.' }
if($osArch -notin @('x64','arm64')){ throw "Unsupported Windows architecture: $osArch" }
$State = Join-Path $HOME '.local\state\velm'
$Source = Join-Path $HOME '.local\share\velm\source'
$Bin = Join-Path $HOME '.local\bin'
$Transactions = Join-Path $State 'backups\transactions'
$Backup = Join-Path $Transactions ('install-' + (Get-Date).ToUniversalTime().ToString('yyyyMMddTHHmmssZ'))
$PreviousLastBackup = if(Test-Path (Join-Path $State 'last-install-backup')){([string](Get-Content -LiteralPath (Join-Path $State 'last-install-backup') -Raw)).Trim()}else{''}
$PreviousNoFont = if(Test-Path (Join-Path $State 'no-font')){([string](Get-Content -LiteralPath (Join-Path $State 'no-font') -Raw)).Trim()}else{''}
$PreviousNoTerminalConfig = if(Test-Path (Join-Path $State 'no-terminal-config')){([string](Get-Content -LiteralPath (Join-Path $State 'no-terminal-config') -Raw)).Trim()}else{''}
$PreviousSchema = if(Test-Path (Join-Path $State 'schema-version')){([string](Get-Content -LiteralPath (Join-Path $State 'schema-version') -Raw)).Trim()}else{''}
$PreviousDepsPending = if(Test-Path -LiteralPath (Join-Path $State 'deps-pending') -PathType Leaf){([string](Get-Content -LiteralPath (Join-Path $State 'deps-pending') -Raw)).Trim()}else{''}
$SchemaVersion = '10'
$Config = Join-Path $HOME '.config\velm\chezmoi.toml'
$SameSource = ([IO.Path]::GetFullPath($Root).TrimEnd('\') -eq [IO.Path]::GetFullPath($Source).TrimEnd('\'))
$InstallActive = $false
$UiPath=Join-Path $Root 'dot_config\velm\powershell\output.ps1'
if(-not(Test-Path -LiteralPath $UiPath -PathType Leaf)){throw "velm output library is missing: $UiPath"}
. $UiPath
Initialize-VelmUI -Format $Format -ColorMode $Color
$script:InstallVerbose=$PSBoundParameters.ContainsKey('Verbose')
if(-not $script:InstallVerbose){$ProgressPreference='SilentlyContinue'}

function Write-InstallProgress([string]$Text) {
    if($Quiet -or -not $script:InstallVerbose){return}
    [Console]::Error.WriteLine((Get-VelmSafeText $Text))
}
function Info([string]$s) { Write-InstallProgress $s }
function Warn([string]$s) { [Console]::Error.WriteLine("Warning: $(Get-VelmSafeText $s)") }
function Write-InstallStage([string]$Name) {
    if(-not $Quiet -and $Format -eq 'human'){Write-VelmSection $Name}
}
function Write-InstallResult([string]$Status) {
    if($Quiet){return}
    $nextAction=if($Profile -eq 'workstation' -and -not $NoTerminalConfig){'Open a new Windows Terminal tab using the velm profile.'}else{'Open a new PowerShell 7 session.'}
    $backupValue=if($Status -eq 'installed'){Get-VelmSafeText $Backup}else{$null}
    if($Format -eq 'json'){
        [pscustomobject]@{
            command='install';status=$Status;profile=Get-VelmSafeText $Profile;platform='Windows';arch=Get-VelmSafeText $osArch
            dry_run=[bool]$DryRun;transaction_backup=$backupValue;next_action=$nextAction
        } | ConvertTo-Json -Compress
    }elseif($Format -eq 'plain'){
        Write-Output "install`t$Status`t$(Get-VelmSafeText $Profile)`tWindows`t$(Get-VelmSafeText $osArch)`t$backupValue"
    }elseif($Status -eq 'dry-run'){
        Write-VelmOutcome accent 'Dry run complete · no files were changed'
    }else{
        Write-VelmOutcome success "Installed · $Profile"
        Write-VelmMeta "Transaction backup: $Backup"
        Write-VelmMeta $nextAction
    }
}
function Ensure-Directory([string]$p) { if (-not $DryRun) { New-Item -ItemType Directory -Force -Path $p | Out-Null } }
function Prune-TransactionBackups([int]$Keep=3) {
    $root=Join-Path $State 'backups\transactions'
    if(-not(Test-Path -LiteralPath $root)){ return }
    $original=if(Test-Path -LiteralPath (Join-Path $State 'original-backup') -PathType Leaf){([string](Get-Content -LiteralPath (Join-Path $State 'original-backup') -Raw)).Trim()}else{''}
    $kept=0
    foreach($dir in @(Get-ChildItem -LiteralPath $root -Directory -Filter 'install-*' -ErrorAction SilentlyContinue | Sort-Object Name -Descending)){
        if(-not(Test-Path -LiteralPath (Join-Path $dir.FullName '.complete'))){ continue }
        if($original -and $dir.FullName.Equals($original,[StringComparison]::OrdinalIgnoreCase)){ continue }
        $kept++
        if($kept -le $Keep){ continue }
        Remove-Item -LiteralPath $dir.FullName -Recurse -Force -ErrorAction SilentlyContinue
    }
    $legacyRoot=Join-Path $State 'backups'
    foreach($dir in @(Get-ChildItem -LiteralPath $legacyRoot -Directory -ErrorAction SilentlyContinue | Where-Object { $_.Name -notin @('transactions','manual') -and ($_.Name -like 'install-*' -or $_.Name -match '^20\d{6}T\d{6}Z') })) {
        if($original -and $dir.FullName.Equals($original,[StringComparison]::OrdinalIgnoreCase)){ continue }
        Remove-Item -LiteralPath $dir.FullName -Recurse -Force -ErrorAction SilentlyContinue
    }
}
function Cleanup-FailedTransaction([string]$Path) {
    if(-not(Test-Path -LiteralPath $Path)){ return }
    $original=if(Test-Path -LiteralPath (Join-Path $State 'original-backup') -PathType Leaf){([string](Get-Content -LiteralPath (Join-Path $State 'original-backup') -Raw)).Trim()}else{''}
    if(-not $original -or -not [IO.Path]::GetFullPath($Path).Equals([IO.Path]::GetFullPath($original),[StringComparison]::OrdinalIgnoreCase)){
        Remove-Item -LiteralPath $Path -Recurse -Force -ErrorAction SilentlyContinue
    }
}
function Stop-ManagedOhMyPosh([switch]$Quiet) {
    # Oh My Posh streaming keeps a persistent renderer process alive on Windows.
    # Windows locks the running image, so stop only renderer processes executing
    # our managed binary before replacing or restoring that binary. The existing
    # shell module restarts its renderer from the same path on the next prompt.
    $managed = Join-Path $Bin 'oh-my-posh.exe'
    if (-not (Test-Path -LiteralPath $managed -PathType Leaf)) { return }
    $managedFull = [IO.Path]::GetFullPath($managed)
    $matched = 0
    $failed = @()
    foreach ($process in @(Get-Process -Name 'oh-my-posh' -ErrorAction SilentlyContinue)) {
        try {
            $processPath = $process.Path
            if (-not $processPath) { continue }
            $processFull = [IO.Path]::GetFullPath($processPath)
            if (-not $processFull.Equals($managedFull, [StringComparison]::OrdinalIgnoreCase)) { continue }
            $matched++
            Stop-Process -Id $process.Id -Force -ErrorAction Stop
            try { Wait-Process -Id $process.Id -Timeout 3 -ErrorAction SilentlyContinue } catch {}
        } catch {
            $failed += $process.Id
        }
    }
    if ($failed.Count) {
        throw "Could not stop managed Oh My Posh renderer process(es): $($failed -join ', '). Close velm tabs and retry."
    }
    if ($matched -and -not $Quiet) { Info "Stopped $matched managed Oh My Posh renderer process(es) for upgrade." }
}
function Install-ManagedFonts {
    if($NoFont -or $Profile -ne 'workstation'){ return }
    $version=$Versions.NERD_FONTS_VERSION
    $fontState=Join-Path $State 'fonts'
    $fontVersion=Join-Path $fontState 'version'
    $fontManifest=Join-Path $fontState 'current.json'
    if((Test-Path -LiteralPath $fontVersion -PathType Leaf) -and (Test-Path -LiteralPath $fontManifest -PathType Leaf)){
        try {
            $installedVersion=([string](Get-Content -LiteralPath $fontVersion -Raw)).Trim()
            $records=@(Get-Content -LiteralPath $fontManifest -Raw | ConvertFrom-Json)
            $missing=@($records | Where-Object { -not $_.path -or -not(Test-Path -LiteralPath $_.path -PathType Leaf) })
            if($installedVersion -eq $version -and $records.Count -eq 4 -and $missing.Count -eq 0){ Info "Monaspice Neon Nerd Font $version already installed"; return }
        } catch {}
    }
    if($DryRun){ Info "Would install Monaspice Neon Nerd Font $version"; return }
    $tar=Get-Command tar -ErrorAction SilentlyContinue
    if(-not $tar){ throw 'Windows tar.exe is required to install the compact Nerd Font package.' }
    $tmp=Join-Path ([IO.Path]::GetTempPath()) ("terminal-font-"+[guid]::NewGuid())
    New-Item -ItemType Directory -Path $tmp | Out-Null
    try {
        $archive=Join-Path $tmp 'Monaspace.tar.xz'
        Get-GitHubAsset ryanoasis/nerd-fonts ("v"+$version) 'Monaspace.tar.xz' $archive
        $entries=@(& $tar.Source -tf $archive)
        if($LASTEXITCODE){ throw 'Could not list Monaspace.tar.xz' }
        $members=@()
        foreach($style in 'Regular','Bold','Italic','BoldItalic'){
            $member=$entries | Where-Object { [IO.Path]::GetFileName($_) -eq "MonaspiceNeNerdFont-$style.otf" } | Select-Object -First 1
            if(-not $member){ $member=$entries | Where-Object { [IO.Path]::GetFileName($_) -eq "MonaspiceNeNerdFont-$style.ttf" } | Select-Object -First 1 }
            if(-not $member){ throw "Monaspace archive is missing Monaspice Neon $style" }
            $members += $member
        }
        $extract=Join-Path $tmp 'font'; New-Item -ItemType Directory -Path $extract | Out-Null
        & $tar.Source -xf $archive -C $extract @members
        if($LASTEXITCODE){ throw 'Could not extract selected Monaspice Neon font faces' }

        $fontDir=Join-Path $env:LOCALAPPDATA 'Microsoft\Windows\Fonts'
        New-Item -ItemType Directory -Force $fontDir | Out-Null
        New-Item -ItemType Directory -Force $fontState | Out-Null
        $reg='HKCU:\Software\Microsoft\Windows NT\CurrentVersion\Fonts'; New-Item -Path $reg -Force | Out-Null
        $external=Join-Path $Backup 'external'; New-Item -ItemType Directory -Force $external | Out-Null
        $regBackup=Join-Path $external 'font-registry.json'
        $oldFontBackup=Join-Path $external 'font-old-files'
        $legacyRegBackup=@{}
        $regNames=@{}
        foreach($style in 'Regular','Bold','Italic','BoldItalic'){
            $name="velm Monaspice Neon $style (TrueType)"
            try { $regNames[$name]=Get-ItemPropertyValue -LiteralPath $reg -Name $name -ErrorAction Stop } catch { $regNames[$name]=$null }
        }
        Set-Content -LiteralPath $regBackup -Value ($regNames | ConvertTo-Json) -Encoding utf8NoBOM

        $safeVersion=($version -replace '[^0-9A-Za-z._-]','_')
        $records=@(); $newFiles=@()
        foreach($member in $members){
            $src=Join-Path $extract $member
            $leaf=[IO.Path]::GetFileName($member)
            $style=([IO.Path]::GetFileNameWithoutExtension($leaf) -replace '^MonaspiceNeNerdFont-','')
            $srcHash=(Get-FileHash -Algorithm SHA256 -LiteralPath $src).Hash
            $legacy=Join-Path $fontDir $leaf; $dest=$null; $owned=$false
            if(Test-Path -LiteralPath $legacy -PathType Leaf){
                try { if((Get-FileHash -Algorithm SHA256 -LiteralPath $legacy).Hash -eq $srcHash){ $dest=$legacy } } catch {}
            }
            if(-not $dest){
                $ext=[IO.Path]::GetExtension($leaf); $base=[IO.Path]::GetFileNameWithoutExtension($leaf)
                $dest=Join-Path $fontDir "$base.velm-$safeVersion$ext"; $owned=$true
                if(Test-Path -LiteralPath $dest -PathType Leaf){
                    $destHash=$null; try{$destHash=(Get-FileHash -Algorithm SHA256 -LiteralPath $dest).Hash}catch{}
                    if($destHash -ne $srcHash){ $dest=Join-Path $fontDir "$base.velm-$safeVersion-$($srcHash.Substring(0,12).ToLowerInvariant())$ext" }
                }
                if(-not(Test-Path -LiteralPath $dest -PathType Leaf)){
                    Copy-Item -LiteralPath $src -Destination $dest
                    $newFiles += $dest
                }
            }
            $regName="velm Monaspice Neon $style (TrueType)"
            New-ItemProperty -LiteralPath $reg -Name $regName -Value $dest -PropertyType String -Force | Out-Null
            $records += [pscustomobject]@{ style=$style; path=$dest; sha256=$srcHash; owned=$owned }
        }
        Set-Content -LiteralPath (Join-Path $fontState 'current.json') -Value ($records | ConvertTo-Json -Depth 3) -Encoding utf8NoBOM
        if($newFiles.Count){ Set-Content -LiteralPath (Join-Path $Backup 'external\font-new-files.txt') -Value $newFiles -Encoding utf8NoBOM }
        Set-Content -LiteralPath (Join-Path $fontState 'version') -Value $version -NoNewline -Encoding utf8NoBOM

        $current=@($records | ForEach-Object { [IO.Path]::GetFullPath($_.path) })
        $stale=@()
        foreach($file in @(Get-ChildItem -LiteralPath $fontDir -File -ErrorAction SilentlyContinue | Where-Object { $_.Name -match '^MonaspiceNeNerdFont-.*\.velm-.*\.(otf|ttf)$' })){
            if($current -contains [IO.Path]::GetFullPath($file.FullName)){ continue }
            New-Item -ItemType Directory -Force $oldFontBackup | Out-Null
            Copy-Item -LiteralPath $file.FullName -Destination (Join-Path $oldFontBackup $file.Name) -Force
            try { Remove-Item -LiteralPath $file.FullName -Force -ErrorAction Stop } catch { $stale += $file.FullName }
        }
        # Early development builds copied every Monaspice Neon variant under the upstream
        # filename and registered it as '<BaseName> (TrueType)'. That exact
        # registry/path fingerprint is sufficient to clean its surplus faces
        # without touching unrelated user fonts. Reused RIBBI files stay put.
        foreach($file in @(Get-ChildItem -LiteralPath $fontDir -File -ErrorAction SilentlyContinue | Where-Object { $_.Name -match '^MonaspiceNeNerdFont.*\.(otf|ttf)$' -and $_.Name -notmatch '\.velm-' })){
            $full=[IO.Path]::GetFullPath($file.FullName)
            if($current -contains $full){ continue }
            $legacyReg=$file.BaseName+' (TrueType)'; $legacyValue=$null
            try { $legacyValue=Get-ItemPropertyValue -LiteralPath $reg -Name $legacyReg -ErrorAction Stop } catch {}
            if(-not $legacyValue -or -not [IO.Path]::GetFullPath([string]$legacyValue).Equals($full,[StringComparison]::OrdinalIgnoreCase)){ continue }
            New-Item -ItemType Directory -Force $oldFontBackup | Out-Null
            Copy-Item -LiteralPath $file.FullName -Destination (Join-Path $oldFontBackup $file.Name) -Force
            $legacyRegBackup[$legacyReg]=[string]$legacyValue
            Remove-ItemProperty -LiteralPath $reg -Name $legacyReg -Force -ErrorAction SilentlyContinue
            try { Remove-Item -LiteralPath $file.FullName -Force -ErrorAction Stop } catch { $stale += $file.FullName }
        }
        if($legacyRegBackup.Count){ Set-Content -LiteralPath (Join-Path $external 'font-legacy-registry.json') -Value ($legacyRegBackup | ConvertTo-Json) -Encoding utf8NoBOM }
        if(Test-Path -LiteralPath (Join-Path $fontState 'stale.txt')){
            foreach($old in Get-Content -LiteralPath (Join-Path $fontState 'stale.txt')){
                if($old -and (Test-Path -LiteralPath $old) -and -not($stale -contains $old)){ try{Remove-Item -LiteralPath $old -Force -ErrorAction Stop}catch{$stale += $old} }
            }
        }
        if($stale.Count){ Set-Content -LiteralPath (Join-Path $fontState 'stale.txt') -Value $stale -Encoding utf8NoBOM; Warn "$($stale.Count) old managed font file(s) are still locked; cleanup will retry on the next dependency sync." }
        else { Remove-Item -LiteralPath (Join-Path $fontState 'stale.txt') -Force -ErrorAction SilentlyContinue }
        Info "Monaspice Neon Nerd Font ${version}: four RIBBI faces registered; temporary archive removed after install."
    } finally { Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue }
}

function Install-Winget([string]$Id,[string]$Command,[switch]$Required) {
    Info "Ensuring $Id"
    if($Command -and (Get-Command $Command -ErrorAction SilentlyContinue)){ return }
    $winget=Resolve-WinGet -Repair:(-not $DryRun)
    if($DryRun){ return }
    if(-not $winget){ if($Required){ throw 'winget is required on Windows 10/11.' }; Warn "winget unavailable; skipped $Id"; return }
    $listed=(& $winget list --id $Id --exact --accept-source-agreements --disable-interactivity 2>$null | Out-String)
    if($LASTEXITCODE -eq 0 -and $listed -match [regex]::Escape($Id)){ return }
    $installOutput=@(& $winget install --id $Id --exact --source winget --silent --accept-package-agreements --accept-source-agreements --disable-interactivity 2>&1)
    $installExit=$LASTEXITCODE
    if($script:InstallVerbose -and -not $Quiet){foreach($line in $installOutput){[Console]::Error.WriteLine([string]$line)}}
    if($installExit -ne 0){ if($Required){ throw "Failed to install $Id" } else { Warn "Optional package failed: $Id" } }
}
function Get-PinnedAssetSha256([string]$AssetName) {
    $manifest = if($env:VELM_CHECKSUMS){ $env:VELM_CHECKSUMS } else { Join-Path $Root 'checksums.env' }
    if(-not(Test-Path -LiteralPath $manifest -PathType Leaf)){ return $null }
    foreach($rawLine in Get-Content -LiteralPath $manifest){
        $line = $rawLine.Trim()
        if(-not $line -or $line.StartsWith('#')){ continue }
        $eq = $line.IndexOf('=')
        if($eq -lt 1){ continue }
        $k = $line.Substring(0, $eq).Trim()
        $v = $line.Substring($eq + 1).Trim()
        if($k -ceq $AssetName -and $v -match '^[0-9a-fA-F]{64}$'){ return $v.ToLowerInvariant() }
    }
    return $null
}
function Set-WindowsTerminalDefaultProfile([string]$Raw,[string]$Guid) {
    $len = $Raw.Length
    $i = 0
    $depth = 0
    $rootOpen = -1
    $valStart = -1
    $valEnd = -1

    function Skip-JsoncTrivia([string]$Text,[int]$Pos) {
        $n = $Text.Length
        while($Pos -lt $n){
            $ch = $Text[$Pos]
            if([char]::IsWhiteSpace($ch)){ $Pos++; continue }
            if($ch -eq '/' -and ($Pos + 1) -lt $n){
                $next = $Text[$Pos + 1]
                if($next -eq '/'){
                    $Pos += 2
                    while($Pos -lt $n -and $Text[$Pos] -ne "`n"){ $Pos++ }
                    continue
                }
                if($next -eq '*'){
                    $Pos += 2
                    while(($Pos + 1) -lt $n -and -not ($Text[$Pos] -eq '*' -and $Text[$Pos + 1] -eq '/')){ $Pos++ }
                    if(($Pos + 1) -lt $n){ $Pos += 2 } else { $Pos = $n }
                    continue
                }
            }
            break
        }
        return $Pos
    }
    function Read-JsonStringEnd([string]$Text,[int]$Start) {
        $n = $Text.Length
        $p = $Start + 1
        $esc = $false
        while($p -lt $n){
            $ch = $Text[$p]
            if($esc){ $esc = $false; $p++; continue }
            if($ch -eq '\'){ $esc = $true; $p++; continue }
            if($ch -eq '"'){ return $p }
            $p++
        }
        return -1
    }

    while($i -lt $len){
        $i = Skip-JsoncTrivia $Raw $i
        if($i -ge $len){ break }
        $ch = $Raw[$i]
        if($ch -eq '{'){
            if($depth -eq 0 -and $rootOpen -lt 0){ $rootOpen = $i }
            $depth++; $i++; continue
        }
        if($ch -eq '}'){
            if($depth -gt 0){ $depth-- }
            $i++; continue
        }
        if($ch -eq '"'){
            $strEnd = Read-JsonStringEnd $Raw $i
            if($strEnd -lt 0){ throw 'Unterminated string in Windows Terminal settings.json.' }
            $token = $Raw.Substring($i + 1, $strEnd - $i - 1)
            $afterKey = Skip-JsoncTrivia $Raw ($strEnd + 1)
            if($depth -eq 1 -and $token -ceq 'defaultProfile' -and $afterKey -lt $len -and $Raw[$afterKey] -eq ':'){
                $afterColon = Skip-JsoncTrivia $Raw ($afterKey + 1)
                if($afterColon -lt $len -and $Raw[$afterColon] -eq '"'){
                    $vEnd = Read-JsonStringEnd $Raw $afterColon
                    if($vEnd -lt 0){ throw 'Unterminated defaultProfile value in Windows Terminal settings.json.' }
                    $valStart = $afterColon; $valEnd = $vEnd; break
                } elseif(($afterColon + 4) -le $len -and $Raw.Substring($afterColon, 4) -ceq 'null'){
                    $valStart = $afterColon; $valEnd = $afterColon + 3; break
                }
            }
            $i = $strEnd + 1; continue
        }
        $i++
    }

    if($valStart -ge 0){
        $updated = $Raw.Substring(0, $valStart) + ('"' + $Guid + '"') + $Raw.Substring($valEnd + 1)
    } elseif($rootOpen -ge 0){
        $afterBrace = Skip-JsoncTrivia $Raw ($rootOpen + 1)
        $isEmpty = ($afterBrace -lt $len -and $Raw[$afterBrace] -eq '}')
        $newline = if($Raw.Contains("`r`n")){ "`r`n" } else { "`n" }
        $insertion = if($isEmpty){
            "$newline    `"defaultProfile`": `"$Guid`"$newline"
        } else {
            "$newline    `"defaultProfile`": `"$Guid`","
        }
        $updated = $Raw.Substring(0, $rootOpen + 1) + $insertion + $Raw.Substring($rootOpen + 1)
    } else {
        throw 'Windows Terminal settings.json does not contain a root JSON object.'
    }

    try { $null = ($updated | ConvertFrom-Json -ErrorAction Stop) }
    catch { throw "Patched Windows Terminal settings.json is not valid JSON: $($_.Exception.Message)" }
    return $updated
}
function Get-GitHubAsset([string]$Repo,[string]$Tag,[string]$Name,[string]$Out) {
    $downloadHeaders=@{ 'User-Agent'='velm-installer' }
    $url="https://github.com/$Repo/releases/download/$Tag/$Name"
    $digest=Get-PinnedAssetSha256 $Name
    if(-not $digest){
        $apiHeaders=@{ 'User-Agent'='velm-installer'; 'Accept'='application/vnd.github+json' }
        $token=if($env:GITHUB_TOKEN){$env:GITHUB_TOKEN}elseif($env:GH_TOKEN){$env:GH_TOKEN}else{$null}
        if($token){$apiHeaders.Authorization="Bearer $token"}
        try {
            $release=Invoke-RestMethod -Headers $apiHeaders -Uri "https://api.github.com/repos/$Repo/releases/tags/$Tag"
            $asset=$release.assets | Where-Object name -eq $Name | Select-Object -First 1
            if($asset){
                if($asset.browser_download_url){$url=$asset.browser_download_url}
                if($asset.digest -and $asset.digest.StartsWith('sha256:')){$digest=$asset.digest.Substring(7).ToLowerInvariant()}
            }
        } catch {
            Warn "GitHub release metadata unavailable for $Name; using the deterministic HTTPS release URL."
        }
    }
    if($env:VELM_REQUIRE_CHECKSUM -eq '1' -and -not $digest){
        throw "No SHA-256 digest available for $Name and VELM_REQUIRE_CHECKSUM=1 is set."
    }
    Info "Downloading $Name"
    Invoke-WebRequest -Headers $downloadHeaders -Uri $url -OutFile $Out
    if($digest){
        $actual=(Get-FileHash -Algorithm SHA256 $Out).Hash.ToLowerInvariant()
        if($actual -ne $digest){ throw "SHA-256 mismatch: $Name" }
    }
}
function Install-Portable([string]$Repo,[string]$Tag,[string]$Asset,[string]$Binary,[string]$Name,[string]$Version) {
    $dest=Join-Path $Bin "$Binary.exe"
    if(Test-Path -LiteralPath $dest -PathType Leaf){
        try {
            $actual=(& $dest --version 2>$null | Select-Object -First 1)
            if($LASTEXITCODE -eq 0 -and $actual -match ("(?<![0-9])v?"+[regex]::Escape($Version)+"(?![0-9])")){ Info "$Name $Version already installed"; return }
        } catch {}
    }
    if($DryRun){ Info "Would install $Name $Tag"; return }
    if($Binary -eq 'oh-my-posh'){ Stop-ManagedOhMyPosh }
    $tmp=Join-Path ([IO.Path]::GetTempPath()) ("velm-"+[guid]::NewGuid())
    New-Item -ItemType Directory -Path $tmp | Out-Null
    try {
        $archive=Join-Path $tmp $Asset; Get-GitHubAsset $Repo $Tag $Asset $archive
        if($Asset.EndsWith('.exe')){ $stage="$dest.new.$PID"; Copy-Item -Force $archive $stage; Move-Item -Force $stage $dest; return }
        if($Asset.EndsWith('.zip')){ Expand-Archive -Force $archive (Join-Path $tmp 'x') }
        else { tar -xf $archive -C $tmp }
        $found=Get-ChildItem $tmp -Recurse -File | Where-Object { $_.Name -eq $Binary -or $_.Name -eq "$Binary.exe" } | Select-Object -First 1
        if(-not $found){ throw "$Binary not found in $Asset" }
        $stage="$dest.new.$PID"; Copy-Item -Force $found.FullName $stage; Move-Item -Force $stage $dest
    } finally { Remove-Item -Force -Recurse $tmp -ErrorAction SilentlyContinue }
}
function Move-VelmBinaryIntoPlace([string]$SourceFile,[string]$DestFile) {
    $stage = "$DestFile.new.$PID"
    $oldDest = "$DestFile.old.$PID"
    Copy-Item -LiteralPath $SourceFile -Destination $stage -Force
    if (Test-Path -LiteralPath $DestFile -PathType Leaf) {
        try { Move-Item -LiteralPath $DestFile -Destination $oldDest -Force } catch {}
    }
    Move-Item -LiteralPath $stage -Destination $DestFile -Force
    foreach ($staleOld in @(Get-ChildItem -LiteralPath (Split-Path -Parent $DestFile) -File -Filter 'velm.exe.old*' -ErrorAction SilentlyContinue)) {
        Remove-Item -LiteralPath $staleOld.FullName -Force -ErrorAction SilentlyContinue
    }
}
function Install-VelmBinary([string]$WinGoArch) {
    $dest = Join-Path $Bin 'velm.exe'
    if ($env:VELM_LOCAL_BIN -and (Test-Path -LiteralPath $env:VELM_LOCAL_BIN -PathType Leaf)) {
        if ($DryRun) { Info "Would install native velm.exe from $($env:VELM_LOCAL_BIN)"; return }
        Move-VelmBinaryIntoPlace -SourceFile $env:VELM_LOCAL_BIN -DestFile $dest
        Info "Installed native velm.exe from $($env:VELM_LOCAL_BIN)"
        return
    }
    $want = [string]$Versions['VELM_BIN_VERSION']
    if ([string]::IsNullOrWhiteSpace($want)) { return }
    if (Test-Path -LiteralPath $dest -PathType Leaf) {
        try {
            $actual = [string](& $dest --version 2>$null | Select-Object -First 1)
            if ($LASTEXITCODE -eq 0 -and $actual -match ("(?<![0-9A-Za-z.-])v?" + [regex]::Escape($want) + "(?![0-9A-Za-z.-])")) {
                Info "velm native binary $want already installed"
                return
            }
        } catch {}
    }
    if ($DryRun) { Info "Would install native velm.exe v$want"; return }
    $tmp = Join-Path ([IO.Path]::GetTempPath()) ("velm-bin-" + [guid]::NewGuid())
    New-Item -ItemType Directory -Path $tmp | Out-Null
    try {
        $asset = "velm-v$want-windows-$WinGoArch.zip"
        $archive = Join-Path $tmp $asset
        Get-GitHubAsset 'EithonX/velm' ("v" + $want) $asset $archive
        Expand-Archive -Force $archive (Join-Path $tmp 'x')
        $found = Get-ChildItem (Join-Path $tmp 'x') -Recurse -File | Where-Object Name -eq 'velm.exe' | Select-Object -First 1
        if (-not $found) { throw "velm.exe not found in $asset" }
        Move-VelmBinaryIntoPlace -SourceFile $found.FullName -DestFile $dest
    } finally { Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue }
}
function Backup-Path([string]$Path) {
    if(Test-Path $Path){
        $homeFull=[IO.Path]::GetFullPath($HOME).TrimEnd('\\')
        $pathFull=[IO.Path]::GetFullPath($Path)
        if($pathFull.StartsWith($homeFull,[StringComparison]::OrdinalIgnoreCase)){
            $rel=[IO.Path]::GetRelativePath($homeFull,$pathFull)
            $dest=Join-Path (Join-Path $Backup 'home') $rel
            New-Item -ItemType Directory -Force (Split-Path $dest) | Out-Null
            Copy-Item -Recurse -Force $Path $dest
        }
    }
}

function Restore-Transaction {
    if(-not $InstallActive -or -not(Test-Path $Backup)){ return }
    Warn 'Installation failed; restoring managed files from the transaction snapshot.'
    try { Stop-ManagedOhMyPosh -Quiet } catch { Warn $_.Exception.Message }
    $targets=@(
      (Join-Path $HOME '.config\velm\chezmoi.toml'),(Join-Path $HOME '.config\velm\theme.json'),(Join-Path $HOME '.config\velm\themes'),(Join-Path $HOME '.config\velm\generated'),(Join-Path $HOME '.config\velm\powershell'),(Join-Path $HOME '.config\oh-my-posh'),(Join-Path $HOME '.config\atuin'),(Join-Path $HOME '.config\lazygit'),(Join-Path $HOME '.config\yazi'),(Join-Path $State 'fonts'),
      (Join-Path $Bin 'oh-my-posh.exe'),(Join-Path $Bin 'atuin.exe'),(Join-Path $Bin 'fzf.exe'),(Join-Path $Bin 'zoxide.exe'),(Join-Path $Bin 'chezmoi.exe'),(Join-Path $Bin 'velm.exe'),(Join-Path $Bin 'velm.exe.old')
    )
    if(-not $SameSource){ $targets += $Source }
    foreach($t in $targets){ Remove-Item -Recurse -Force $t -ErrorAction SilentlyContinue }
    $hb=Join-Path $Backup 'home'; if(Test-Path $hb){ Get-ChildItem -Force $hb | Copy-Item -Destination $HOME -Recurse -Force }
    $ppState=Join-Path $State 'powershell-profile-path'; $oldpp=Join-Path $Backup 'external\PowerShell-profile.ps1'; $ppExisted=Join-Path $Backup 'external\PowerShell-profile-existed'
    foreach ($staleOld in @(Get-ChildItem -LiteralPath $Bin -File -Filter 'velm.exe.old*' -ErrorAction SilentlyContinue)) { Remove-Item -LiteralPath $staleOld.FullName -Force -ErrorAction SilentlyContinue }
    if(Test-Path -LiteralPath $ppState -PathType Leaf){ $pp=([string](Get-Content -LiteralPath $ppState -Raw)).Trim(); if($pp -and (Test-Path -LiteralPath $oldpp -PathType Leaf)){Copy-Item -LiteralPath $oldpp -Destination $pp -Force}elseif($pp -and (Test-Path -LiteralPath $ppExisted -PathType Leaf)-and(([string](Get-Content -LiteralPath $ppExisted -Raw)).Trim()-eq '0')){Remove-Item -LiteralPath $pp -Force -ErrorAction SilentlyContinue} }
    $wtState=Join-Path $State 'windows-terminal-settings-path'; $oldwt=Join-Path $Backup 'external\WindowsTerminal-settings.json'
    if((Test-Path -LiteralPath $wtState -PathType Leaf)-and(Test-Path -LiteralPath $oldwt -PathType Leaf)){ $wtTarget=([string](Get-Content -LiteralPath $wtState -Raw)).Trim(); if($wtTarget){ Copy-Item -LiteralPath $oldwt -Destination $wtTarget -Force } }
    $frag=Join-Path $env:LOCALAPPDATA 'Microsoft\Windows Terminal\Fragments\velm'; $oldfrag=Join-Path $Backup 'external\WindowsTerminal-fragment'
    Remove-Item -Recurse -Force $frag -ErrorAction SilentlyContinue; if(Test-Path $oldfrag){ Copy-Item -Recurse -Force $oldfrag $frag }
    $fontReg=Join-Path $Backup 'external\font-registry.json'
    $fontKey='HKCU:\Software\Microsoft\Windows NT\CurrentVersion\Fonts'
    if(Test-Path -LiteralPath $fontReg){
        $saved=Get-Content -LiteralPath $fontReg -Raw | ConvertFrom-Json
        foreach($style in 'Regular','Bold','Italic','BoldItalic'){
            $name="velm Monaspice Neon $style (TrueType)"
            Remove-ItemProperty -LiteralPath $fontKey -Name $name -Force -ErrorAction SilentlyContinue
            $prop=$saved.PSObject.Properties[$name]
            if($prop -and $null -ne $prop.Value){ New-ItemProperty -LiteralPath $fontKey -Name $name -Value $prop.Value -PropertyType String -Force | Out-Null }
        }
    }
    $newFonts=Join-Path $Backup 'external\font-new-files.txt'
    if(Test-Path -LiteralPath $newFonts){ foreach($f in Get-Content -LiteralPath $newFonts){ Remove-Item -LiteralPath $f -Force -ErrorAction SilentlyContinue } }
    $oldFonts=Join-Path $Backup 'external\font-old-files'
    if(Test-Path -LiteralPath $oldFonts -PathType Container){
        $fontDir=Join-Path $env:LOCALAPPDATA 'Microsoft\Windows\Fonts'
        New-Item -ItemType Directory -Force $fontDir | Out-Null
        Get-ChildItem -LiteralPath $oldFonts -File | Copy-Item -Destination $fontDir -Force
    }
    $legacyFontReg=Join-Path $Backup 'external\font-legacy-registry.json'
    if(Test-Path -LiteralPath $legacyFontReg -PathType Leaf){
        $savedLegacy=Get-Content -LiteralPath $legacyFontReg -Raw | ConvertFrom-Json
        foreach($prop in $savedLegacy.PSObject.Properties){ New-ItemProperty -LiteralPath $fontKey -Name $prop.Name -Value ([string]$prop.Value) -PropertyType String -Force | Out-Null }
    }
    if($PreviousLastBackup){ Set-Content -LiteralPath (Join-Path $State 'last-install-backup') -Value $PreviousLastBackup -NoNewline -Encoding utf8NoBOM }
    else { Remove-Item -LiteralPath (Join-Path $State 'last-install-backup') -Force -ErrorAction SilentlyContinue }
    if($PreviousNoFont){ Set-Content -LiteralPath (Join-Path $State 'no-font') -Value $PreviousNoFont -NoNewline -Encoding utf8NoBOM }
    else { Remove-Item -LiteralPath (Join-Path $State 'no-font') -Force -ErrorAction SilentlyContinue }
    if($PreviousNoTerminalConfig){ Set-Content -LiteralPath (Join-Path $State 'no-terminal-config') -Value $PreviousNoTerminalConfig -NoNewline -Encoding utf8NoBOM }
    else { Remove-Item -LiteralPath (Join-Path $State 'no-terminal-config') -Force -ErrorAction SilentlyContinue }
    if($PreviousSchema){ Set-Content -LiteralPath (Join-Path $State 'schema-version') -Value $PreviousSchema -NoNewline -Encoding utf8NoBOM }
    else { Remove-Item -LiteralPath (Join-Path $State 'schema-version') -Force -ErrorAction SilentlyContinue }
    if($PreviousDepsPending){ Set-Content -LiteralPath (Join-Path $State 'deps-pending') -Value $PreviousDepsPending -NoNewline -Encoding utf8NoBOM }
    else { Remove-Item -LiteralPath (Join-Path $State 'deps-pending') -Force -ErrorAction SilentlyContinue }
    Cleanup-FailedTransaction $Backup
}

if(-not $Quiet -and $Format -eq 'human'){
    Write-VelmTitle install
    Write-VelmMeta "$Profile · Windows $([Environment]::OSVersion.Version) · $osArch"
    Write-InstallStage Preflight
}
if((Test-Path -LiteralPath $Source) -and -not $SameSource -and -not $Force -and -not(Test-Path -LiteralPath (Join-Path $Source '.velm-source'))){
    throw "$Source exists and is not managed by velm. Use -Force only if you intend to replace it."
}
if(-not $Quiet -and $Format -eq 'human'){
    Write-VelmRow Platform "Windows · $osArch"
    Write-VelmRow Profile $Profile
    Write-InstallStage Plan
    Write-VelmRow Mode $(if($DryRun){'dry run'}else{'transactional apply'})
    Write-VelmRow 'Terminal profile' $(if($Profile -eq 'workstation' -and -not $NoTerminalConfig){'managed Windows Terminal fragment'}else{'unchanged'})
    Write-VelmRow Fonts $(if($Profile -eq 'workstation' -and -not $NoFont){'Monaspice Neon NF · 4 faces'}else{'skipped'})
}

try {
    if(-not $DryRun){Write-InstallStage Apply}
    Ensure-Directory $State; Ensure-Directory $Backup; Ensure-Directory $Bin; Ensure-Directory (Split-Path $Config)
    if(-not $DryRun){
        foreach($vSub in 'chezmoi.toml','theme.json','themes','generated','powershell'){ Backup-Path (Join-Path $HOME ('.config\velm\' + $vSub)) }
        Backup-Path (Join-Path $HOME '.config\oh-my-posh')
        Backup-Path (Join-Path $HOME '.config\atuin')
        Backup-Path (Join-Path $HOME '.config\lazygit')
        Backup-Path (Join-Path $HOME '.config\yazi')
        Backup-Path (Join-Path $State 'fonts')
        foreach($b in 'oh-my-posh.exe','atuin.exe','fzf.exe','zoxide.exe','chezmoi.exe','velm.exe'){ Backup-Path (Join-Path $Bin $b) }
        if(-not $SameSource){ Backup-Path $Source }
        Set-Content -LiteralPath (Join-Path $State 'profile') -Value $Profile -NoNewline -Encoding utf8NoBOM
        Set-Content -LiteralPath (Join-Path $State 'no-font') -Value $(if($NoFont){'1'}else{'0'}) -NoNewline -Encoding utf8NoBOM
        Set-Content -LiteralPath (Join-Path $State 'no-terminal-config') -Value $(if($NoTerminalConfig){'1'}else{'0'}) -NoNewline -Encoding utf8NoBOM
        Set-Content -LiteralPath (Join-Path $State 'schema-version') -Value $SchemaVersion -NoNewline -Encoding utf8NoBOM
        Set-Content -LiteralPath (Join-Path $State 'last-install-backup') -Value $Backup -NoNewline -Encoding utf8NoBOM
        if(-not(Test-Path (Join-Path $State 'original-backup'))){ Set-Content -LiteralPath (Join-Path $State 'original-backup') -Value $Backup -NoNewline -Encoding utf8NoBOM }
        $InstallActive = $true
    }

    # Native foundation. Portable CLI versions below are pinned independently.
    Install-Winget Microsoft.PowerShell 'pwsh.exe' -Required
    Install-Winget Git.Git 'git.exe' -Required
    if($Profile -eq 'workstation' -and -not $NoTerminalConfig){ Install-Winget Microsoft.WindowsTerminal 'wt.exe' -Required }
    if($Profile -ne 'minimal'){
        foreach($pkg in @(@('eza-community.eza','eza.exe'),@('sharkdp.bat','bat.exe'),@('BurntSushi.ripgrep.MSVC','rg.exe'),@('sharkdp.fd','fd.exe'),@('dandavison.delta','delta.exe'))){ Install-Winget $pkg[0] $pkg[1] }
        if($Profile -eq 'workstation'){
            foreach($pkg in @(@('JesseDuffield.lazygit','lazygit.exe'),@('sxyazi.yazi','yazi.exe'))){ Install-Winget $pkg[0] $pkg[1] }
        }
    }

    Ensure-Directory $Bin
    $winGoArch = if($osArch -eq 'arm64'){'arm64'}else{'amd64'}
    if($Profile -ne 'minimal'){
        Install-Portable JanDeDobbeleer/oh-my-posh ("v"+$Versions.OH_MY_POSH_VERSION) "posh-windows-$winGoArch.exe" 'oh-my-posh' 'Oh My Posh' $Versions.OH_MY_POSH_VERSION
        Install-Portable atuinsh/atuin ("v"+$Versions.ATUIN_VERSION) 'atuin-x86_64-pc-windows-msvc.zip' 'atuin' 'Atuin' $Versions.ATUIN_VERSION
        Install-Portable junegunn/fzf ("v"+$Versions.FZF_VERSION) ("fzf-"+$Versions.FZF_VERSION+"-windows_$winGoArch.zip") 'fzf' 'fzf' $Versions.FZF_VERSION
        Install-Portable ajeetdsouza/zoxide ("v"+$Versions.ZOXIDE_VERSION) ("zoxide-"+$Versions.ZOXIDE_VERSION+'-x86_64-pc-windows-msvc.zip') 'zoxide' 'zoxide' $Versions.ZOXIDE_VERSION
    }
    Install-Portable twpayne/chezmoi ("v"+$Versions.CHEZMOI_VERSION) ("chezmoi_"+$Versions.CHEZMOI_VERSION+"_windows_$winGoArch.zip") 'chezmoi' 'chezmoi' $Versions.CHEZMOI_VERSION
    Install-VelmBinary $winGoArch

    # Deploy a dedicated chezmoi source so existing dotfile managers are untouched.
    if(-not $DryRun){
        if((Test-Path $Source) -and -not $Force -and -not (Test-Path (Join-Path $Source '.velm-source'))){ throw "$Source exists and is not managed by velm. Use -Force only if you intend to replace it." }
        if(-not $SameSource){
        $new="$Source.new.$PID"; Remove-Item -Recurse -Force $new -ErrorAction SilentlyContinue; New-Item -ItemType Directory -Force -Path $new | Out-Null
        Get-ChildItem -Force $Root | Where-Object Name -ne '.git' | Copy-Item -Destination $new -Recurse -Force
        if(Test-Path (Join-Path $Root '.git')){ Copy-Item -Recurse -Force (Join-Path $Root '.git') (Join-Path $new '.git') }
        New-Item -ItemType File -Force (Join-Path $new '.velm-source') | Out-Null
        Remove-Item -Recurse -Force $Source -ErrorAction SilentlyContinue; Move-Item $new $Source
        }
        Set-Content -LiteralPath $Config -Value "[data]`nprofile = `"$Profile`"`n" -Encoding utf8NoBOM -NoNewline
        $env:PATH="$Bin;$env:PATH"
        $applyOutput=@(& (Join-Path $Bin 'chezmoi.exe') --source $Source --config $Config apply --force 2>&1)
        $applyExit=$LASTEXITCODE
        if($script:InstallVerbose -and -not $Quiet){foreach($line in $applyOutput){[Console]::Error.WriteLine([string]$line)}}
        if($applyExit -ne 0){throw 'chezmoi apply failed.'}
        $atuinMarker=Join-Path $State 'atuin-imported'
        if((Test-Path (Join-Path $Bin 'atuin.exe')) -and -not(Test-Path $atuinMarker)){
            try { & (Join-Path $Bin 'atuin.exe') import powershell | Out-Null; if($LASTEXITCODE -eq 0){ New-Item -ItemType File -Force $atuinMarker | Out-Null } } catch { Warn 'Existing PowerShell history could not be imported into Atuin; it can be imported later.' }
        }
    }

    # Install only the four RIBBI faces from Nerd Fonts' compact tar.xz asset.
    Install-ManagedFonts

    # Hook PowerShell 7 non-destructively by sourcing the managed profile from the user's existing profile.
    if(-not $DryRun){
        $pwsh=Get-Command pwsh -ErrorAction SilentlyContinue
        if($pwsh){
            $profilePath=(& $pwsh.Source -NoLogo -NoProfile -Command '$PROFILE.CurrentUserAllHosts').Trim()
            New-Item -ItemType Directory -Force (Split-Path $profilePath) | Out-Null
            New-Item -ItemType Directory -Force (Join-Path $Backup 'external') | Out-Null
            if(Test-Path $profilePath){ Copy-Item -Force $profilePath (Join-Path $Backup 'external\PowerShell-profile.ps1'); Set-Content -LiteralPath (Join-Path $Backup 'external\PowerShell-profile-existed') -Value '1' -NoNewline -Encoding utf8NoBOM } else { Set-Content -LiteralPath (Join-Path $Backup 'external\PowerShell-profile-existed') -Value '0' -NoNewline -Encoding utf8NoBOM }
            Set-Content -LiteralPath (Join-Path $State 'powershell-profile-path') -Value $profilePath -NoNewline -Encoding utf8NoBOM
            $text=if(Test-Path $profilePath){ Get-Content $profilePath -Raw }else{''}
            $begin='# BEGIN VELM'; $end='# END VELM'
            $block = "`r`n$begin`r`n`$managed = Join-Path `$HOME '.config\velm\powershell\profile.ps1'`r`nif (Test-Path `$managed) { . `$managed }`r`n$end`r`n"
            $pattern='(?s)\r?\n?# BEGIN VELM.*?# END VELM\r?\n?'
            $text=[regex]::Replace($text,$pattern,'').TrimEnd()+$block
            Set-Content -LiteralPath $profilePath -Value $text -Encoding utf8NoBOM -NoNewline
        }
    }

    # Windows Terminal fragment is additive; preserve any pre-existing fragment at our namespace.
    if($Profile -eq 'workstation' -and -not $NoTerminalConfig -and -not $DryRun){
        $fragDir=Join-Path $env:LOCALAPPDATA 'Microsoft\Windows Terminal\Fragments\velm'
        New-Item -ItemType Directory -Force (Join-Path $Backup 'external') | Out-Null
        if(Test-Path $fragDir){ Copy-Item -Recurse -Force $fragDir (Join-Path $Backup 'external\WindowsTerminal-fragment'); Set-Content -LiteralPath (Join-Path $Backup 'external\WindowsTerminal-fragment-existed') -Value '1' -NoNewline -Encoding utf8NoBOM }
        else { Set-Content -LiteralPath (Join-Path $Backup 'external\WindowsTerminal-fragment-existed') -Value '0' -NoNewline -Encoding utf8NoBOM }
        New-Item -ItemType Directory -Force $fragDir | Out-Null
        Copy-Item -Force (Join-Path $Source 'dot_config\windows-terminal\velm.json') (Join-Path $fragDir 'velm.json')
        $wtIcon=Join-Path $Source 'dot_config\windows-terminal\velm.png'
        if(Test-Path -LiteralPath $wtIcon -PathType Leaf){ Copy-Item -Force $wtIcon (Join-Path $fragDir 'velm.png') }
        $settingsCandidates=@(
          (Join-Path $env:LOCALAPPDATA 'Packages\Microsoft.WindowsTerminal_8wekyb3d8bbwe\LocalState\settings.json'),
          (Join-Path $env:LOCALAPPDATA 'Microsoft\Windows Terminal\settings.json')
        )
        $settings=$settingsCandidates | Where-Object { Test-Path $_ } | Select-Object -First 1
        if($settings){
            New-Item -ItemType Directory -Force (Join-Path $Backup 'external') | Out-Null
            Copy-Item -Force $settings (Join-Path $Backup 'external\WindowsTerminal-settings.json')
            Set-Content -LiteralPath (Join-Path $State 'windows-terminal-settings-path') -Value $settings -NoNewline -Encoding utf8NoBOM
            $raw=Get-Content -LiteralPath $settings -Raw; $guid='{f4fcbca4-728d-4e4d-a520-45a0e623d5ff}'
            $raw=Set-WindowsTerminalDefaultProfile -Raw $raw -Guid $guid
            Set-Content -LiteralPath $settings -Value $raw -Encoding utf8NoBOM -NoNewline
        }
    }
    if(-not $DryRun){
        $savedTheme=if(Test-Path -LiteralPath (Join-Path $State 'theme') -PathType Leaf){([string](Get-Content -LiteralPath (Join-Path $State 'theme') -Raw -ErrorAction SilentlyContinue)).Trim()}else{''}
        $targetTheme=if($savedTheme){$savedTheme}elseif($Profile -ne 'minimal'){'obsidian-slate'}else{''}
        if($targetTheme){
            $nativeVelm=Join-Path $Bin 'velm.exe'
            $themeScript=Join-Path $HOME '.config\velm\powershell\theme.ps1'
            if($env:VELM_BACKEND -ne 'script' -and (Test-Path -LiteralPath $nativeVelm -PathType Leaf)){
                try { & $nativeVelm theme $targetTheme '--quiet' *> $null } catch {}
            }elseif(Test-Path -LiteralPath $themeScript -PathType Leaf){
                try { & $themeScript $targetTheme '--quiet' } catch {}
            }
        }
    }

    if($DryRun){
        Write-InstallStage Finish
        Write-InstallResult 'dry-run'
    } else {
        Write-InstallStage Verify
        $terminalPath=Join-Path $HOME '.config\velm\powershell\velm.ps1'
        if(-not(Test-Path -LiteralPath $terminalPath -PathType Leaf)){throw 'Managed velm command was not installed.'}
        $doctorPath=Join-Path $HOME '.config\velm\powershell\doctor.ps1'
        if(-not(Test-Path -LiteralPath $doctorPath -PathType Leaf)){throw 'Managed velm-doctor was not installed.'}
        $global:LASTEXITCODE=0
        & $doctorPath '--quick' '--quiet'
        $doctorOk=$?
        if(-not $doctorOk -or $LASTEXITCODE -ne 0){throw 'velm-doctor verification failed.'}
        Remove-Item -LiteralPath (Join-Path $State 'deps-pending') -Force -ErrorAction SilentlyContinue
        if($Profile -ne 'minimal'){
            $depsPath=Join-Path $HOME '.config\velm\powershell\deps.ps1'
            if(-not(Test-Path -LiteralPath $depsPath -PathType Leaf)){throw 'Managed velm-deps was not installed.'}
            $global:LASTEXITCODE=0
            $depsOut=@(& $depsPath 'status' '--format' 'plain' 2>&1)
            $depsOk=$?
            if(-not $depsOk -or $LASTEXITCODE -ne 0){
                $details=@($depsOut | Where-Object { $_ -match '^(dependency\tmismatch|state\tpending)\t' } | ForEach-Object { [string]$_ })
                if($details.Count){ throw ("velm-deps verification failed: " + ($details -join '; ')) }
                throw 'velm-deps verification failed.'
            }
        }
        New-Item -ItemType File -Force -Path (Join-Path $Backup '.complete') | Out-Null
        Prune-TransactionBackups 3
        $InstallActive = $false
        Write-InstallStage Finish
        Write-InstallResult 'installed'
    }
    $InstallActive = $false
} catch {
    $installError = $_
    try { Restore-Transaction } catch { Warn "Rollback encountered an additional error: $($_.Exception.Message)" }
    throw $installError
}
