# Managed Terminal Environment PowerShell profile. Optional integrations fail open.
$env:TERMINAL_ENV_VERSION = '8'
$localBin = Join-Path $HOME '.local\bin'
if (-not ($env:PATH -split [IO.Path]::PathSeparator | Where-Object { $_ -eq $localBin })) { $env:PATH = "$localBin$([IO.Path]::PathSeparator)$env:PATH" }
try { $utf8=[Text.UTF8Encoding]::new($false); [Console]::InputEncoding=$utf8; [Console]::OutputEncoding=$utf8; $global:OutputEncoding=$utf8 } catch {}
$terminalEnvPlain = [bool]($env:NO_COLOR -or $env:TERM -eq 'dumb')

try {
    if ($terminalEnvPlain) {
        $PSStyle.FileInfo.Directory = ''
        $PSStyle.FileInfo.SymbolicLink = ''
        $PSStyle.FileInfo.Executable = ''
        foreach ($ext in '.zip','.7z','.tar','.gz','.tgz','.rar','.ps1','.psm1','.psd1','.json','.toml','.yaml','.yml','.md') { $PSStyle.FileInfo.Extension[$ext] = '' }
    } else {
        $PSStyle.FileInfo.Directory = $PSStyle.Foreground.FromRgb(124, 196, 228) + $PSStyle.Bold
        $PSStyle.FileInfo.SymbolicLink = $PSStyle.Foreground.FromRgb(162, 172, 183)
        $PSStyle.FileInfo.Executable = $PSStyle.Foreground.FromRgb(230, 235, 240) + $PSStyle.Bold
        foreach ($ext in '.zip','.7z','.tar','.gz','.tgz','.rar') { $PSStyle.FileInfo.Extension[$ext] = $PSStyle.Foreground.FromRgb(162, 172, 183) }
        foreach ($ext in '.ps1','.psm1','.psd1','.json','.toml','.yaml','.yml','.md') { $PSStyle.FileInfo.Extension[$ext] = $PSStyle.Foreground.FromRgb(162, 172, 183) }
    }
} catch {}

if (-not (Get-Module PSReadLine)) {
    try { Import-Module PSReadLine -ErrorAction Stop } catch {}
}
if (Get-Module PSReadLine) {
    Set-PSReadLineOption -EditMode Windows -HistorySearchCursorMovesToEnd -BellStyle None
    try {
        if ($terminalEnvPlain) {
            Set-PSReadLineOption -Colors @{
                Default = $PSStyle.Reset; Comment = $PSStyle.Reset; Keyword = $PSStyle.Reset; String = $PSStyle.Reset; Operator = $PSStyle.Reset; Variable = $PSStyle.Reset
                Command = $PSStyle.Reset; Parameter = $PSStyle.Reset; Type = $PSStyle.Reset; Number = $PSStyle.Reset; Member = $PSStyle.Reset; Emphasis = $PSStyle.Reset; Error = $PSStyle.Reset
                ContinuationPrompt = $PSStyle.Reset; InlinePrediction = $PSStyle.Reset; ListPrediction = $PSStyle.Reset; ListPredictionSelected = $PSStyle.Reset
            }
        } else {
            Set-PSReadLineOption -Colors @{
                Default = $PSStyle.Foreground.FromRgb(230, 235, 240)
                Comment = $PSStyle.Foreground.FromRgb(112, 124, 136)
                Keyword = $PSStyle.Foreground.FromRgb(162, 172, 183)
                String = $PSStyle.Foreground.FromRgb(230, 235, 240)
                Operator = $PSStyle.Foreground.FromRgb(112, 124, 136)
                Variable = $PSStyle.Foreground.FromRgb(162, 172, 183)
                Command = $PSStyle.Foreground.FromRgb(124, 196, 228)
                Parameter = $PSStyle.Foreground.FromRgb(162, 172, 183)
                Type = $PSStyle.Foreground.FromRgb(162, 172, 183)
                Number = $PSStyle.Foreground.FromRgb(230, 235, 240)
                Member = $PSStyle.Foreground.FromRgb(162, 172, 183)
                Emphasis = $PSStyle.Foreground.FromRgb(124, 196, 228)
                Error = $PSStyle.Foreground.FromRgb(224, 120, 128)
                ContinuationPrompt = $PSStyle.Foreground.FromRgb(112, 124, 136)
                InlinePrediction = $PSStyle.Foreground.FromRgb(112, 124, 136)
                ListPrediction = $PSStyle.Foreground.FromRgb(162, 172, 183)
                ListPredictionSelected = $PSStyle.Background.FromRgb(27, 35, 45) + $PSStyle.Foreground.FromRgb(230, 235, 240)
            }
        }
    } catch {}
    try { Set-PSReadLineOption -PredictionSource HistoryAndPlugin -PredictionViewStyle InlineView } catch { try { Set-PSReadLineOption -PredictionSource History -PredictionViewStyle InlineView } catch {} }
    try { Set-PSReadLineKeyHandler -Key RightArrow -Function ForwardChar } catch {}
    try { Set-PSReadLineKeyHandler -Chord Ctrl+RightArrow -Function ForwardWord } catch {}
    try { Set-PSReadLineKeyHandler -Key UpArrow -Function HistorySearchBackward } catch {}
    try { Set-PSReadLineKeyHandler -Key DownArrow -Function HistorySearchForward } catch {}
}
try { . (Join-Path $PSScriptRoot 'editing.ps1') } catch {}
function Get-TerminalEnvCachedInitScript {
    param(
        [Parameter(Mandatory=$true)][string]$Name,
        [Parameter(Mandatory=$true)][string[]]$InitArgs
    )
    $cmd = Get-Command $Name -ErrorAction SilentlyContinue
    if (-not $cmd -or -not $cmd.Source) { return $null }
    $cacheDir = Join-Path $HOME '.cache\terminal-env\pwsh'
    $cacheScript = Join-Path $cacheDir "$Name.ps1"
    $cacheStamp = Join-Path $cacheDir "$Name.stamp"
    $stamp = ''
    try {
        $item = Get-Item -LiteralPath $cmd.Source -ErrorAction Stop
        $stamp = "$($item.FullName)|$($item.Length)|$($item.LastWriteTimeUtc.Ticks)|$($InitArgs -join ' ')"
    } catch {}
    if ($stamp -and (Test-Path -LiteralPath $cacheScript -PathType Leaf) -and (Test-Path -LiteralPath $cacheStamp -PathType Leaf)) {
        try {
            if ((Get-Content -LiteralPath $cacheStamp -Raw -ErrorAction Stop).Trim() -ceq $stamp) {
                return [pscustomobject]@{ Path = $cacheScript; Code = '' }
            }
        } catch {}
    }
    try {
        $initCode = (& $cmd.Source @InitArgs 2>$null | Out-String)
        if ($LASTEXITCODE -eq 0 -and -not [string]::IsNullOrWhiteSpace($initCode)) {
            if ($stamp) {
                try {
                    New-Item -ItemType Directory -Force -Path $cacheDir | Out-Null
                    $tmpScript = "$cacheScript.tmp.$PID"
                    Set-Content -LiteralPath $tmpScript -Value $initCode -Encoding utf8NoBOM -NoNewline
                    Move-Item -LiteralPath $tmpScript -Destination $cacheScript -Force
                    Set-Content -LiteralPath $cacheStamp -Value $stamp -Encoding utf8NoBOM -NoNewline
                    return [pscustomobject]@{ Path = $cacheScript; Code = '' }
                } catch {}
            }
            return [pscustomobject]@{ Path = ''; Code = $initCode }
        }
    } catch {}
    return $null
}

$cachedInit = Get-TerminalEnvCachedInitScript -Name 'atuin' -InitArgs @('init','powershell','--disable-up-arrow','--disable-ai')
if ($cachedInit) {
    try {
        if ($cachedInit.Path) { . $cachedInit.Path }
        elseif ($cachedInit.Code) { Invoke-Expression $cachedInit.Code }
    } catch {}
}
$cachedInit = Get-TerminalEnvCachedInitScript -Name 'zoxide' -InitArgs @('init','powershell')
if ($cachedInit) {
    try {
        if ($cachedInit.Path) { . $cachedInit.Path }
        elseif ($cachedInit.Code) { Invoke-Expression $cachedInit.Code }
    } catch {}
}
Remove-Variable cachedInit -ErrorAction SilentlyContinue

$fzfTerminalEnvBase = ' --style=minimal --height=~60% --min-height=10+ --layout=reverse --info=inline-right --no-separator --pointer=› --marker=+'
$fzfTerminalEnvColor = if ($terminalEnvPlain) { ' --no-color' } else { ' --color=bg+:#151b22,bg:#0a0e13,spinner:#707c88,hl:#7cc4e4,fg:#e6ebf0,header:#707c88,info:#707c88,pointer:#7cc4e4,marker:#7cc4e4,prompt:#7cc4e4,hl+:#7cc4e4,border:#28323d,label:#a2acb7' }
if ($env:TERMINAL_ENV_FZF_OPTS -and $env:FZF_DEFAULT_OPTS) { $env:FZF_DEFAULT_OPTS = $env:FZF_DEFAULT_OPTS.Replace($env:TERMINAL_ENV_FZF_OPTS, '') }
$env:TERMINAL_ENV_FZF_OPTS = $fzfTerminalEnvBase + $fzfTerminalEnvColor
$env:FZF_DEFAULT_OPTS = $env:FZF_DEFAULT_OPTS + $env:TERMINAL_ENV_FZF_OPTS
Remove-Variable fzfTerminalEnvBase, fzfTerminalEnvColor -ErrorAction SilentlyContinue
if ((Get-Command fzf -ErrorAction SilentlyContinue) -and (Get-Command fd -ErrorAction SilentlyContinue) -and (Get-Module PSReadLine)) {
    $script:TerminalEnvFzfPreviewColor = if ($terminalEnvPlain) { 'never' } else { 'always' }
    $script:TerminalEnvHasBat = [bool](Get-Command bat -ErrorAction SilentlyContinue)
    $script:TerminalEnvHasEza = [bool](Get-Command eza -ErrorAction SilentlyContinue)
    try { Set-PSReadLineKeyHandler -Chord Ctrl+t -ScriptBlock {
        $fzfArgs = @()
        if ($script:TerminalEnvHasBat) {
            $fzfArgs += '--preview-window=right,55%,border-left'
            $fzfArgs += '--preview'
            $fzfArgs += "bat --style=numbers --color=$($script:TerminalEnvFzfPreviewColor) --line-range=:200 -- {}"
        }
        $picked = (& fd --type f --hidden --exclude .git 2>$null | & fzf @fzfArgs)
        if ($LASTEXITCODE -eq 0 -and $picked) {
            $insert = (@($picked) | ForEach-Object { ConvertTo-TerminalEnvPathArgument ([string]$_) }) -join ' '
            [Microsoft.PowerShell.PSConsoleReadLine]::Insert($insert)
        }
    } } catch {}
    try { Set-PSReadLineKeyHandler -Chord Alt+c -ScriptBlock {
        $fzfArgs = @('--no-multi')
        if ($script:TerminalEnvHasEza) {
            $fzfArgs += '--preview-window=right,55%,border-left'
            $fzfArgs += '--preview'
            $fzfArgs += "eza --tree --level=2 --icons=auto --group-directories-first --color=$($script:TerminalEnvFzfPreviewColor) -- {}"
        }
        $picked = (& fd --type d --hidden --exclude .git 2>$null | & fzf @fzfArgs)
        if ($LASTEXITCODE -eq 0 -and $picked) {
            Set-Location -LiteralPath ([string]$picked)
            [Microsoft.PowerShell.PSConsoleReadLine]::InvokePrompt()
        }
    } } catch {}
}
$env:BAT_THEME = 'ansi'
$env:BAT_STYLE = 'numbers,changes,header'
if ((Get-Command delta -ErrorAction SilentlyContinue) -and -not $env:GIT_PAGER) {
    if ($terminalEnvPlain) {
        $env:GIT_PAGER = 'delta --color-only --no-gitconfig'
    } else {
        $env:GIT_PAGER = "delta --dark --line-numbers --navigate --syntax-theme=ansi --plus-style='syntax #12241c' --plus-emph-style='syntax #1b3b2c' --minus-style='syntax #28161a' --minus-emph-style='syntax #442128' --file-style='#e6ebf0 bold' --file-decoration-style='#28323d ul' --hunk-header-style='file line-number syntax' --hunk-header-decoration-style='#28323d ul' --line-numbers-left-style='#707c88' --line-numbers-right-style='#707c88' --line-numbers-minus-style='#e07880' --line-numbers-plus-style='#8bb594' --line-numbers-zero-style='#707c88'"
    }
}
$env:EZA_ICONS_AUTO = '1'
$env:EZA_COLORS = 'di=1;38;2;124;196;228:ln=38;2;162;172;183:ex=1;38;2;230;235;240:da=38;2;112;124;136:sn=38;2;112;124;136:uu=38;2;214;168;95:gu=38;2;214;168;95:ur=38;2;162;172;183:uw=38;2;214;168;95:ux=1;38;2;230;235;240:gr=38;2;112;124;136:gw=38;2;214;168;95:gx=1;38;2;230;235;240:tr=38;2;230;235;240:tw=38;2;214;168;95:tx=1;38;2;230;235;240:fi=38;2;230;235;240'
$terminalEnvEzaColor = if ($terminalEnvPlain) { 'never' } else { 'auto' }
function l { if (Get-Command eza -ErrorAction SilentlyContinue) { eza --icons=auto --group-directories-first "--color=$terminalEnvEzaColor" @args } else { Get-ChildItem @args } }
function la { if (Get-Command eza -ErrorAction SilentlyContinue) { eza -a --icons=auto --group-directories-first "--color=$terminalEnvEzaColor" @args } else { Get-ChildItem -Force @args } }
function ll { if (Get-Command eza -ErrorAction SilentlyContinue) { eza -lah --icons=auto --group-directories-first --git "--color=$terminalEnvEzaColor" @args } else { Get-ChildItem -Force @args } }
function lt { if (Get-Command eza -ErrorAction SilentlyContinue) { eza --tree --icons=auto --group-directories-first "--color=$terminalEnvEzaColor" @args } else { Get-ChildItem -Recurse @args } }
function .. { Set-Location '..' }
function ... { Set-Location '..\..' }
function .... { Set-Location '..\..\..' }
function mkcd([Parameter(Mandatory=$true)][string]$Path) { New-Item -ItemType Directory -Force -Path $Path | Out-Null; Set-Location $Path }
function terminal-doctor { & (Join-Path $HOME '.config\terminal-env\powershell\doctor.ps1') @args }
function terminal-update { & (Join-Path $HOME '.config\terminal-env\powershell\update.ps1') @args }
function terminal-rollback { & (Join-Path $HOME '.config\terminal-env\powershell\rollback.ps1') @args }
function terminal-backup { & (Join-Path $HOME '.config\terminal-env\powershell\backup.ps1') @args }
function terminal-deps { & (Join-Path $HOME '.config\terminal-env\powershell\deps.ps1') @args }
$terminalCommandScript = Join-Path $HOME '.config\terminal-env\powershell\terminal.ps1'
if (Test-Path -LiteralPath $terminalCommandScript) {
    try { . $terminalCommandScript } catch {}
}
function terminal {
    if (Get-Command Invoke-TerminalEnvCommand -ErrorAction SilentlyContinue) { Invoke-TerminalEnvCommand -CommandArgs @($args) }
    else { throw 'Unified Terminal Environment command is unavailable; run terminal doctor.' }
}
$terminalContextScript = Join-Path $HOME '.config\terminal-env\powershell\context.ps1'
if (Test-Path -LiteralPath $terminalContextScript) {
    try { . $terminalContextScript } catch {}
}
function terminal-context { & $terminalContextScript @args }
function global:Update-TerminalEnvJobsCount {
    $runningJobs = 0
    try { $runningJobs = @(Get-Job -State Running -ErrorAction SilentlyContinue).Count } catch {}
    $env:TERMINAL_ENV_JOBS = if ($runningJobs -gt 0) { [string]$runningJobs } else { '' }
}
function global:Set-TerminalEnvPoshContext([bool]$originalStatus) {
    $terminalEnvSavedExitCode = $global:LASTEXITCODE
    try {
        Update-TerminalEnvJobsCount
        if (Get-Command Update-TerminalEnvProjectContext -ErrorAction SilentlyContinue) { Update-TerminalEnvProjectContext }
    } catch {}
    finally { $global:LASTEXITCODE = $terminalEnvSavedExitCode }
}
New-Alias -Name 'Set-PoshContext' -Value 'Set-TerminalEnvPoshContext' -Scope Global -Force
$localProfile = Join-Path $HOME '.config\terminal-env\local.ps1'; if (Test-Path $localProfile) { . $localProfile }
$ompTheme = Join-Path $HOME '.config\oh-my-posh\terminal.omp.json'
$script:TerminalEnvFallbackMarker = '❯'
try {
    if ($IsWindows -and ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { $script:TerminalEnvFallbackMarker = '#' }
} catch {}
function global:prompt {
    $terminalEnvSavedExitCode = $global:LASTEXITCODE
    try {
        Update-TerminalEnvJobsCount
        if (Get-Command Update-TerminalEnvProjectContext -ErrorAction SilentlyContinue) { Update-TerminalEnvProjectContext }
    } catch {}
    finally { $global:LASTEXITCODE = $terminalEnvSavedExitCode }
    $terminalEnvProjectPart = if ($env:TERMINAL_ENV_PROJECT_CONTEXT) { "  $($env:TERMINAL_ENV_PROJECT_CONTEXT)" } else { "" }
    $terminalEnvJobsPart = if ($env:TERMINAL_ENV_JOBS) { "  &$($env:TERMINAL_ENV_JOBS)" } else { "" }
    "$($executionContext.SessionState.Path.CurrentLocation)$terminalEnvProjectPart$terminalEnvJobsPart │ $script:TerminalEnvFallbackMarker "
}
if ($env:TERM -ne 'dumb' -and (Get-Command oh-my-posh -ErrorAction SilentlyContinue) -and (Test-Path -LiteralPath $ompTheme)) {
    try {
        $ompInit = (& oh-my-posh init pwsh --strict --config $ompTheme 2>$null | Out-String)
        if ($LASTEXITCODE -eq 0 -and -not [string]::IsNullOrWhiteSpace($ompInit)) { Invoke-Expression $ompInit }
    } catch {}
    Remove-Variable ompInit -ErrorAction SilentlyContinue
}
