# Managed Terminal Environment PowerShell profile. Optional integrations fail open.
$env:TERMINAL_ENV_VERSION = '8'
$localBin = Join-Path $HOME '.local\bin'
if (-not ($env:PATH -split [IO.Path]::PathSeparator | Where-Object { $_ -eq $localBin })) { $env:PATH = "$localBin$([IO.Path]::PathSeparator)$env:PATH" }
try { $utf8=[Text.UTF8Encoding]::new($false); [Console]::InputEncoding=$utf8; [Console]::OutputEncoding=$utf8; $global:OutputEncoding=$utf8 } catch {}
$terminalEnvPlain = [bool]($env:NO_COLOR -or $env:TERM -eq 'dumb')

function global:Get-TerminalEnvThemeTokens {
    $tokens = @{
        name = 'obsidian-slate'; appearance = 'dark'
        bg = '#0A0E13'; surface = '#151B22'; surface_active = '#1B232D'; line = '#28323D'
        text = '#E6EBF0'; soft = '#A2ACB7'; muted = '#707C88'
        accent = '#7CC4E4'; warning = '#D6A85F'; danger = '#E07880'; success = '#8BB594'
        diff_plus_bg = '#12241C'; diff_plus_emph = '#1B3B2C'; diff_minus_bg = '#28161A'; diff_minus_emph = '#442128'
    }
    $stateThemeFile = Join-Path $HOME '.local\state\terminal-env\theme'
    if (Test-Path -LiteralPath $stateThemeFile -PathType Leaf) {
        try {
            $savedName = ([string](Get-Content -LiteralPath $stateThemeFile -Raw -ErrorAction Stop)).Trim()
            if ($savedName) { $tokens.name = $savedName }
        } catch {}
    }
    $catalogPath = Join-Path $HOME ".config\terminal-env\themes\$($tokens.name).json"
    $fallbackPath = Join-Path $HOME '.config\terminal-env\theme.json'
    $loadPath = if (Test-Path -LiteralPath $catalogPath -PathType Leaf) { $catalogPath } elseif (Test-Path -LiteralPath $fallbackPath -PathType Leaf) { $fallbackPath } else { '' }
    if ($loadPath) {
        try {
            $loaded = Get-Content -LiteralPath $loadPath -Raw -ErrorAction Stop | ConvertFrom-Json -ErrorAction Stop
            foreach ($k in @($tokens.Keys)) {
                if ($loaded.PSObject.Properties.Name -contains $k -and $loaded.$k) { $tokens[$k] = [string]$loaded.$k }
            }
        } catch {}
    }
    return $tokens
}

function global:ConvertFrom-TerminalEnvHexRgb([string]$Hex) {
    $h = $Hex.TrimStart('#')
    return @([Convert]::ToInt32($h.Substring(0,2),16), [Convert]::ToInt32($h.Substring(2,2),16), [Convert]::ToInt32($h.Substring(4,2),16))
}

function global:Invoke-TerminalEnvApplySessionTheme {
    $plain = [bool]($env:NO_COLOR -or $env:TERM -eq 'dumb')
    $t = Get-TerminalEnvThemeTokens
    $env:TERMINAL_ENV_THEME = $t.name
    $env:TERMINAL_ENV_APPEARANCE = $t.appearance
    $rgbAccent = ConvertFrom-TerminalEnvHexRgb $t.accent
    $rgbSoft = ConvertFrom-TerminalEnvHexRgb $t.soft
    $rgbText = ConvertFrom-TerminalEnvHexRgb $t.text
    $rgbMuted = ConvertFrom-TerminalEnvHexRgb $t.muted
    $rgbWarn = ConvertFrom-TerminalEnvHexRgb $t.warning
    $rgbDanger = ConvertFrom-TerminalEnvHexRgb $t.danger
    $rgbActive = ConvertFrom-TerminalEnvHexRgb $t.surface_active

    try {
        if ($plain) {
            $PSStyle.FileInfo.Directory = ''
            $PSStyle.FileInfo.SymbolicLink = ''
            $PSStyle.FileInfo.Executable = ''
            foreach ($ext in '.zip','.7z','.tar','.gz','.tgz','.rar','.ps1','.psm1','.psd1','.json','.toml','.yaml','.yml','.md') { $PSStyle.FileInfo.Extension[$ext] = '' }
        } else {
            $PSStyle.FileInfo.Directory = $PSStyle.Foreground.FromRgb($rgbAccent[0], $rgbAccent[1], $rgbAccent[2]) + $PSStyle.Bold
            $PSStyle.FileInfo.SymbolicLink = $PSStyle.Foreground.FromRgb($rgbSoft[0], $rgbSoft[1], $rgbSoft[2])
            $PSStyle.FileInfo.Executable = $PSStyle.Foreground.FromRgb($rgbText[0], $rgbText[1], $rgbText[2]) + $PSStyle.Bold
            foreach ($ext in '.zip','.7z','.tar','.gz','.tgz','.rar','.ps1','.psm1','.psd1','.json','.toml','.yaml','.yml','.md') {
                $PSStyle.FileInfo.Extension[$ext] = $PSStyle.Foreground.FromRgb($rgbSoft[0], $rgbSoft[1], $rgbSoft[2])
            }
        }
    } catch {}

    if (Get-Module PSReadLine) {
        try {
            if ($plain) {
                Set-PSReadLineOption -Colors @{
                    Default = $PSStyle.Reset; Comment = $PSStyle.Reset; Keyword = $PSStyle.Reset; String = $PSStyle.Reset; Operator = $PSStyle.Reset; Variable = $PSStyle.Reset
                    Command = $PSStyle.Reset; Parameter = $PSStyle.Reset; Type = $PSStyle.Reset; Number = $PSStyle.Reset; Member = $PSStyle.Reset; Emphasis = $PSStyle.Reset; Error = $PSStyle.Reset
                    ContinuationPrompt = $PSStyle.Reset; InlinePrediction = $PSStyle.Reset; ListPrediction = $PSStyle.Reset; ListPredictionSelected = $PSStyle.Reset
                }
            } else {
                $fgText = $PSStyle.Foreground.FromRgb($rgbText[0], $rgbText[1], $rgbText[2])
                $fgSoft = $PSStyle.Foreground.FromRgb($rgbSoft[0], $rgbSoft[1], $rgbSoft[2])
                $fgMuted = $PSStyle.Foreground.FromRgb($rgbMuted[0], $rgbMuted[1], $rgbMuted[2])
                $fgAccent = $PSStyle.Foreground.FromRgb($rgbAccent[0], $rgbAccent[1], $rgbAccent[2])
                $fgDanger = $PSStyle.Foreground.FromRgb($rgbDanger[0], $rgbDanger[1], $rgbDanger[2])
                $bgActive = $PSStyle.Background.FromRgb($rgbActive[0], $rgbActive[1], $rgbActive[2])
                Set-PSReadLineOption -Colors @{
                    Default = $fgText; Comment = $fgMuted; Keyword = $fgSoft; String = $fgText; Operator = $fgMuted; Variable = $fgSoft
                    Command = $fgAccent; Parameter = $fgSoft; Type = $fgSoft; Number = $fgText; Member = $fgSoft; Emphasis = $fgAccent; Error = $fgDanger
                    ContinuationPrompt = $fgMuted; InlinePrediction = $fgMuted; ListPrediction = $fgSoft; ListPredictionSelected = $bgActive + $fgText
                }
            }
        } catch {}
    }

    $fzfBase = ' --style=minimal --height=~60% --min-height=10+ --layout=reverse --info=inline-right --no-separator --pointer=› --marker=+'
    $fzfColor = if ($plain) {
        ' --no-color'
    } else {
        " --color=bg+:$($t.surface.ToLowerInvariant()),bg:$($t.bg.ToLowerInvariant()),spinner:$($t.muted.ToLowerInvariant()),hl:$($t.accent.ToLowerInvariant()),fg:$($t.text.ToLowerInvariant()),header:$($t.muted.ToLowerInvariant()),info:$($t.muted.ToLowerInvariant()),pointer:$($t.accent.ToLowerInvariant()),marker:$($t.accent.ToLowerInvariant()),prompt:$($t.accent.ToLowerInvariant()),hl+:$($t.accent.ToLowerInvariant()),border:$($t.line.ToLowerInvariant()),label:$($t.soft.ToLowerInvariant())"
    }
    if ($env:TERMINAL_ENV_FZF_OPTS -and $env:FZF_DEFAULT_OPTS) { $env:FZF_DEFAULT_OPTS = $env:FZF_DEFAULT_OPTS.Replace($env:TERMINAL_ENV_FZF_OPTS, '') }
    $env:TERMINAL_ENV_FZF_OPTS = $fzfBase + $fzfColor
    $env:FZF_DEFAULT_OPTS = $env:FZF_DEFAULT_OPTS + $env:TERMINAL_ENV_FZF_OPTS

    $a = $rgbAccent -join ';'; $s = $rgbSoft -join ';'; $tx = $rgbText -join ';'; $m = $rgbMuted -join ';'; $w = $rgbWarn -join ';'
    $env:EZA_COLORS = "di=1;38;2;${a}:ln=38;2;${s}:ex=1;38;2;${tx}:da=38;2;${m}:sn=38;2;${m}:uu=38;2;${w}:gu=38;2;${w}:ur=38;2;${s}:uw=38;2;${w}:ux=1;38;2;${tx}:gr=38;2;${m}:gw=38;2;${w}:gx=1;38;2;${tx}:tr=38;2;${tx}:tw=38;2;${w}:tx=1;38;2;${tx}:fi=38;2;${tx}"

    if ((Get-Command delta -ErrorAction SilentlyContinue) -and (-not $env:GIT_PAGER -or $env:GIT_PAGER -eq $global:TerminalEnvManagedGitPager)) {
        if ($plain) {
            $global:TerminalEnvManagedGitPager = 'delta --color-only --no-gitconfig'
        } else {
            $deltaMode = if ($t.appearance -eq 'light') { '--light' } else { '--dark' }
            $global:TerminalEnvManagedGitPager = "delta $deltaMode --line-numbers --navigate --syntax-theme=ansi --plus-style='syntax $($t.diff_plus_bg.ToLowerInvariant())' --plus-emph-style='syntax $($t.diff_plus_emph.ToLowerInvariant())' --minus-style='syntax $($t.diff_minus_bg.ToLowerInvariant())' --minus-emph-style='syntax $($t.diff_minus_emph.ToLowerInvariant())' --file-style='$($t.text.ToLowerInvariant()) bold' --file-decoration-style='$($t.line.ToLowerInvariant()) ul' --hunk-header-style='file line-number syntax' --hunk-header-decoration-style='$($t.line.ToLowerInvariant()) ul' --line-numbers-left-style='$($t.muted.ToLowerInvariant())' --line-numbers-right-style='$($t.muted.ToLowerInvariant())' --line-numbers-minus-style='$($t.danger.ToLowerInvariant())' --line-numbers-plus-style='$($t.success.ToLowerInvariant())' --line-numbers-zero-style='$($t.muted.ToLowerInvariant())'"
        }
        $env:GIT_PAGER = $global:TerminalEnvManagedGitPager
    }
}

if (-not (Get-Module PSReadLine)) {
    try { Import-Module PSReadLine -ErrorAction Stop } catch {}
}
if (Get-Module PSReadLine) {
    Set-PSReadLineOption -EditMode Windows -HistorySearchCursorMovesToEnd -BellStyle None
    try { Set-PSReadLineOption -PredictionSource HistoryAndPlugin -PredictionViewStyle InlineView } catch { try { Set-PSReadLineOption -PredictionSource History -PredictionViewStyle InlineView } catch {} }
    try { Set-PSReadLineKeyHandler -Key RightArrow -Function ForwardChar } catch {}
    try { Set-PSReadLineKeyHandler -Chord Ctrl+RightArrow -Function ForwardWord } catch {}
    try { Set-PSReadLineKeyHandler -Key UpArrow -Function HistorySearchBackward } catch {}
    try { Set-PSReadLineKeyHandler -Key DownArrow -Function HistorySearchForward } catch {}
}
Invoke-TerminalEnvApplySessionTheme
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
            if (([string](Get-Content -LiteralPath $cacheStamp -Raw -ErrorAction Stop)).Trim() -ceq $stamp) {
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
if ($env:TERMINAL_ENV_MISE_ACTIVATE -ne '0') {
    $cachedInit = Get-TerminalEnvCachedInitScript -Name 'mise' -InitArgs @('activate','pwsh')
    if ($cachedInit) {
        try {
            if ($cachedInit.Path) { . $cachedInit.Path }
            elseif ($cachedInit.Code) { Invoke-Expression $cachedInit.Code }
        } catch {}
    }
}
Remove-Variable cachedInit -ErrorAction SilentlyContinue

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
$env:EZA_ICONS_AUTO = '1'
$terminalEnvEzaColor = if ($terminalEnvPlain) { 'never' } else { 'auto' }
function l { if (Get-Command eza -ErrorAction SilentlyContinue) { eza --icons=auto --group-directories-first "--color=$terminalEnvEzaColor" @args } else { Get-ChildItem @args } }
function la { if (Get-Command eza -ErrorAction SilentlyContinue) { eza -a --icons=auto --group-directories-first "--color=$terminalEnvEzaColor" @args } else { Get-ChildItem -Force @args } }
function ll { if (Get-Command eza -ErrorAction SilentlyContinue) { eza -lah --icons=auto --group-directories-first --git "--color=$terminalEnvEzaColor" @args } else { Get-ChildItem -Force @args } }
function lt { if (Get-Command eza -ErrorAction SilentlyContinue) { eza --tree --icons=auto --group-directories-first "--color=$terminalEnvEzaColor" @args } else { Get-ChildItem -Recurse @args } }
function .. { Set-Location '..' }
function ... { Set-Location '..\..' }
function .... { Set-Location '..\..\..' }
function mkcd([Parameter(Mandatory=$true)][string]$Path) { New-Item -ItemType Directory -Force -Path $Path | Out-Null; Set-Location $Path }
if ((Get-Command lazygit -ErrorAction SilentlyContinue) -and -not $env:LG_CONFIG_FILE) {
    $lgCfg = Join-Path $HOME '.config\lazygit\config.yml'
    if (Test-Path -LiteralPath $lgCfg -PathType Leaf) { $env:LG_CONFIG_FILE = $lgCfg }
    Remove-Variable lgCfg -ErrorAction SilentlyContinue
}
if (Get-Command yazi -ErrorAction SilentlyContinue) {
    if (-not $env:YAZI_CONFIG_HOME) { $env:YAZI_CONFIG_HOME = Join-Path $HOME '.config\yazi' }
    function yy {
        $tmp = [IO.Path]::GetTempFileName()
        try {
            & yazi @args --cwd-file="$tmp"
            if (Test-Path -LiteralPath $tmp -PathType Leaf) {
                $cwd = ([string](Get-Content -LiteralPath $tmp -Raw -ErrorAction SilentlyContinue)).Trim()
                if ($cwd -and $cwd -ne (Get-Location).Path -and (Test-Path -LiteralPath $cwd -PathType Container)) {
                    Set-Location -LiteralPath $cwd
                }
            }
        } finally {
            Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue
        }
    }
}
function terminal-doctor { & (Join-Path $HOME '.config\terminal-env\powershell\doctor.ps1') @args }
function terminal-update { & (Join-Path $HOME '.config\terminal-env\powershell\update.ps1') @args }
function terminal-rollback { & (Join-Path $HOME '.config\terminal-env\powershell\rollback.ps1') @args }
function terminal-backup { & (Join-Path $HOME '.config\terminal-env\powershell\backup.ps1') @args }
function terminal-deps { & (Join-Path $HOME '.config\terminal-env\powershell\deps.ps1') @args }
function terminal-theme { & (Join-Path $HOME '.config\terminal-env\powershell\theme.ps1') @args }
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
$script:TerminalEnvIsElevated = $false
try {
    if ($IsWindows -and ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { $script:TerminalEnvIsElevated = $true }
} catch {}
$script:TerminalEnvFallbackMarker = if ($script:TerminalEnvIsElevated) { '#' } else { '❯' }

function global:Get-TerminalEnvTitleFolder {
    $cwd = $executionContext.SessionState.Path.CurrentLocation.ProviderPath
    if (-not $cwd) { return '' }
    $homeNorm = $HOME.TrimEnd('\','/')
    $cwdNorm = $cwd.TrimEnd('\','/')
    if ($cwdNorm.Equals($homeNorm, [StringComparison]::OrdinalIgnoreCase)) { return '~' }
    $leaf = Split-Path -Leaf $cwdNorm
    if ($leaf) { return $leaf }
    return $cwd
}

function global:Get-TerminalEnvIdleTitle {
    $folder = Get-TerminalEnvTitleFolder
    if (-not $folder) { $folder = 'Terminal' }
    $title = if ($env:SSH_CONNECTION -or $env:SSH_TTY) { "$([Environment]::MachineName) · $folder" } else { $folder }
    if ($script:TerminalEnvIsElevated) { $title += ' · admin' }
    return $title
}

function global:Get-TerminalEnvCommandTitle([string]$Line) {
    if ([string]::IsNullOrEmpty($Line) -or [char]::IsWhiteSpace($Line[0])) { return '' }
    $tokens = @([regex]::Matches($Line, '("([^"\\]|\\.)*"|''[^'']*''|\S+)') | ForEach-Object { $_.Value.Trim('"', "'") })
    if ($tokens.Count -eq 0) { return '' }
    $idx = 0
    while ($idx -lt $tokens.Count -and $tokens[$idx] -in @('sudo','gsudo','&','.')) { $idx++ }
    if ($idx -ge $tokens.Count) { return '' }
    $cmd = ([IO.Path]::GetFileNameWithoutExtension($tokens[$idx])).ToLowerInvariant()
    if (-not $cmd -or $cmd -in @('cd','sl','set-location','z','zi','..','...','....','clear','cls','clear-host','exit')) { return '' }

    if ($cmd -in @('ssh','mosh')) {
        $valueFlags = @('-b','-c','-D','-E','-e','-F','-I','-i','-J','-L','-l','-m','-O','-o','-p','-Q','-R','-S','-W','-w')
        $target = ''
        for ($i = $idx + 1; $i -lt $tokens.Count; $i++) {
            $arg = $tokens[$i]
            if ($arg -eq '--') {
                if (($i + 1) -lt $tokens.Count) { $target = $tokens[$i + 1] }
                break
            }
            if ($arg -cin $valueFlags) { $i++; continue }
            if ($arg.StartsWith('-')) { continue }
            $target = $arg
            break
        }
        if ($target) {
            if ($target.Contains('@')) { $target = $target.Substring($target.LastIndexOf('@') + 1) }
            if ($target.Contains(':')) { $target = $target.Substring(0, $target.IndexOf(':')) }
            return "$cmd · $target"
        }
    }

    if ($cmd -eq 'yy') { $cmd = 'yazi' }
    $folder = Get-TerminalEnvTitleFolder
    if ($folder) { return "$cmd · $folder" }
    return $cmd
}

function global:Set-TerminalEnvWindowTitle([string]$Title) {
    if (-not $Title -or $env:TERM -eq 'dumb') { return }
    try { if ([Console]::IsOutputRedirected) { return } } catch { return }
    $safe = [regex]::Replace($Title, '[\x00-\x1F\x7F]', ' ').Trim()
    if (-not $safe) { return }
    try { [Console]::Write("`e]0;$safe`a") } catch {}
}

function global:Set-TerminalEnvTerminalCwd {
    if (-not $env:WT_SESSION -or $env:TERM -eq 'dumb') { return }
    try { if ([Console]::IsOutputRedirected) { return } } catch { return }
    $loc = $executionContext.SessionState.Path.CurrentLocation
    if ($loc.Provider.Name -eq 'FileSystem' -and $loc.ProviderPath) {
        try { [Console]::Write("`e]9;9;$($loc.ProviderPath)`a") } catch {}
    }
}

function global:Update-TerminalEnvJobsCount {
    $runningJobs = 0
    try { $runningJobs = @(Get-Job -State Running -ErrorAction SilentlyContinue).Count } catch {}
    $env:TERMINAL_ENV_JOBS = if ($runningJobs -gt 0) { [string]$runningJobs } else { '' }
}
function global:Set-TerminalEnvPoshContext([bool]$originalStatus) {
    $terminalEnvSavedExitCode = $global:LASTEXITCODE
    try {
        Set-TerminalEnvTerminalCwd
        Set-TerminalEnvWindowTitle (Get-TerminalEnvIdleTitle)
        Update-TerminalEnvJobsCount
        if (Get-Command Update-TerminalEnvProjectContext -ErrorAction SilentlyContinue) { Update-TerminalEnvProjectContext }
    } catch {}
    finally { $global:LASTEXITCODE = $terminalEnvSavedExitCode }
}
New-Alias -Name 'Set-PoshContext' -Value 'Set-TerminalEnvPoshContext' -Scope Global -Force

if (Get-Module PSReadLine) {
    try {
        $prevHistoryHandler = (Get-PSReadLineOption).AddToHistoryHandler
        Set-PSReadLineOption -AddToHistoryHandler {
            param([string]$line)
            if (-not [string]::IsNullOrEmpty($line) -and [char]::IsWhiteSpace($line[0])) { return $false }
            try {
                $cmdTitle = Get-TerminalEnvCommandTitle $line
                if ($cmdTitle) { Set-TerminalEnvWindowTitle $cmdTitle }
            } catch {}
            if ($null -ne $prevHistoryHandler) { return [bool](& $prevHistoryHandler $line) }
            return $true
        }.GetNewClosure()
    } catch {}
    Remove-Variable prevHistoryHandler -ErrorAction SilentlyContinue
}

$localProfile = Join-Path $HOME '.config\terminal-env\local.ps1'; if (Test-Path $localProfile) { . $localProfile }
$ompTheme = Join-Path $HOME '.config\oh-my-posh\terminal.omp.json'
function global:prompt {
    $terminalEnvSavedExitCode = $global:LASTEXITCODE
    try {
        Set-TerminalEnvTerminalCwd
        Set-TerminalEnvWindowTitle (Get-TerminalEnvIdleTitle)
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
