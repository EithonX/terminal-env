# Managed velm PowerShell profile. Optional integrations fail open.
$env:VELM_SCHEMA_VERSION = '10'
$localBin = Join-Path $HOME '.local\bin'
if (-not ($env:PATH -split [IO.Path]::PathSeparator | Where-Object { $_ -eq $localBin })) { $env:PATH = "$localBin$([IO.Path]::PathSeparator)$env:PATH" }
try { $utf8=[Text.UTF8Encoding]::new($false); [Console]::InputEncoding=$utf8; [Console]::OutputEncoding=$utf8; $global:OutputEncoding=$utf8 } catch {}
$velmPlain = [bool]($env:NO_COLOR -or $env:TERM -eq 'dumb')

function global:Get-VelmThemeTokens {
    $tokens = @{
        name = 'obsidian-slate'; appearance = 'dark'
        bg = '#0A0E13'; surface = '#151B22'; surface_active = '#1B232D'; line = '#28323D'
        text = '#E6EBF0'; soft = '#A2ACB7'; muted = '#707C88'
        accent = '#7CC4E4'; warning = '#D6A85F'; danger = '#E07880'; success = '#8BB594'
        diff_plus_bg = '#12241C'; diff_plus_emph = '#1B3B2C'; diff_minus_bg = '#28161A'; diff_minus_emph = '#442128'
    }
    $stateThemeFile = Join-Path $HOME '.local\state\velm\theme'
    if (Test-Path -LiteralPath $stateThemeFile -PathType Leaf) {
        try {
            $savedName = ([string](Get-Content -LiteralPath $stateThemeFile -Raw -ErrorAction Stop)).Trim()
            if ($savedName) { $tokens.name = $savedName }
        } catch {}
    }
    $localThemePath = Join-Path $HOME ".config\velm\local-themes\$($tokens.name).json"
    $catalogPath = Join-Path $HOME ".config\velm\themes\$($tokens.name).json"
    $fallbackPath = Join-Path $HOME '.config\velm\theme.json'
    $loadPath = if (Test-Path -LiteralPath $localThemePath -PathType Leaf) { $localThemePath } elseif (Test-Path -LiteralPath $catalogPath -PathType Leaf) { $catalogPath } elseif (Test-Path -LiteralPath $fallbackPath -PathType Leaf) { $fallbackPath } else { '' }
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

function global:ConvertFrom-VelmHexRgb([string]$Hex) {
    $h = $Hex.TrimStart('#')
    return @([Convert]::ToInt32($h.Substring(0,2),16), [Convert]::ToInt32($h.Substring(2,2),16), [Convert]::ToInt32($h.Substring(4,2),16))
}

function global:Invoke-VelmApplySessionTheme {
    $plain = [bool]($env:NO_COLOR -or $env:TERM -eq 'dumb')
    $t = Get-VelmThemeTokens
    $env:VELM_THEME = $t.name
    $env:VELM_APPEARANCE = $t.appearance
    $rgbAccent = ConvertFrom-VelmHexRgb $t.accent
    $rgbSoft = ConvertFrom-VelmHexRgb $t.soft
    $rgbText = ConvertFrom-VelmHexRgb $t.text
    $rgbMuted = ConvertFrom-VelmHexRgb $t.muted
    $rgbWarn = ConvertFrom-VelmHexRgb $t.warning
    $rgbDanger = ConvertFrom-VelmHexRgb $t.danger
    $rgbSuccess = ConvertFrom-VelmHexRgb $t.success
    $rgbActive = ConvertFrom-VelmHexRgb $t.surface_active
    $script:VelmFzfPreviewColor = if ($plain) { 'never' } else { 'always' }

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
            $PSStyle.Formatting.TableHeader = $PSStyle.Foreground.FromRgb($rgbAccent[0], $rgbAccent[1], $rgbAccent[2]) + $PSStyle.Bold
            $PSStyle.Formatting.FormatAccent = $PSStyle.Foreground.FromRgb($rgbAccent[0], $rgbAccent[1], $rgbAccent[2])
            $PSStyle.Formatting.ErrorAccent = $PSStyle.Foreground.FromRgb($rgbDanger[0], $rgbDanger[1], $rgbDanger[2])
            $PSStyle.Formatting.Error = $PSStyle.Foreground.FromRgb($rgbDanger[0], $rgbDanger[1], $rgbDanger[2])
            $PSStyle.Formatting.Warning = $PSStyle.Foreground.FromRgb($rgbWarn[0], $rgbWarn[1], $rgbWarn[2])
            $PSStyle.Formatting.Verbose = $PSStyle.Foreground.FromRgb($rgbSoft[0], $rgbSoft[1], $rgbSoft[2])
            $PSStyle.Formatting.Debug = $PSStyle.Foreground.FromRgb($rgbMuted[0], $rgbMuted[1], $rgbMuted[2])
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
    if ($env:VELM_FZF_OPTS -and $env:FZF_DEFAULT_OPTS) { $env:FZF_DEFAULT_OPTS = $env:FZF_DEFAULT_OPTS.Replace($env:VELM_FZF_OPTS, '') }
    $env:VELM_FZF_OPTS = $fzfBase + $fzfColor
    $env:FZF_DEFAULT_OPTS = $env:FZF_DEFAULT_OPTS + $env:VELM_FZF_OPTS

    $a = $rgbAccent -join ';'; $s = $rgbSoft -join ';'; $tx = $rgbText -join ';'; $m = $rgbMuted -join ';'; $w = $rgbWarn -join ';'; $g = $rgbSuccess -join ';'
    $env:EZA_COLORS = "di=1;38;2;${a}:ln=38;2;${a}:ex=1;38;2;${g}:da=38;2;${m}:sn=38;2;${m}:uu=38;2;${w}:gu=38;2;${w}:ur=38;2;${s}:uw=38;2;${w}:ux=1;38;2;${g}:gr=38;2;${m}:gw=38;2;${w}:gx=1;38;2;${g}:tr=38;2;${tx}:tw=38;2;${w}:tx=1;38;2;${g}:fi=38;2;${tx}"

    $batThemeMarker = Join-Path $HOME '.config\velm\generated\bat-theme'
    $syntaxTheme = if ($plain) {
        'ansi'
    } elseif (Test-Path -LiteralPath $batThemeMarker -PathType Leaf) {
        $v = ([string](Get-Content -LiteralPath $batThemeMarker -Raw -ErrorAction SilentlyContinue)).Trim()
        if ($v) { $v } else { 'ansi' }
    } else { 'ansi' }
    $env:BAT_THEME = $syntaxTheme

    if ((Get-Command delta -ErrorAction SilentlyContinue) -and (-not $env:GIT_PAGER -or $env:GIT_PAGER -eq $global:VelmManagedGitPager)) {
        if ($plain) {
            $global:VelmManagedGitPager = 'delta --color-only --no-gitconfig'
        } else {
            $deltaMode = if ($t.appearance -eq 'light') { '--light' } else { '--dark' }
            $global:VelmManagedGitPager = "delta $deltaMode --line-numbers --navigate --syntax-theme=$syntaxTheme --plus-style='syntax $($t.diff_plus_bg.ToLowerInvariant())' --plus-emph-style='syntax $($t.diff_plus_emph.ToLowerInvariant())' --minus-style='syntax $($t.diff_minus_bg.ToLowerInvariant())' --minus-emph-style='syntax $($t.diff_minus_emph.ToLowerInvariant())' --file-style='$($t.text.ToLowerInvariant()) bold' --file-decoration-style='$($t.line.ToLowerInvariant()) ul' --hunk-header-style='file line-number syntax' --hunk-header-decoration-style='$($t.line.ToLowerInvariant()) ul' --line-numbers-left-style='$($t.muted.ToLowerInvariant())' --line-numbers-right-style='$($t.muted.ToLowerInvariant())' --line-numbers-minus-style='$($t.danger.ToLowerInvariant())' --line-numbers-plus-style='$($t.success.ToLowerInvariant())' --line-numbers-zero-style='$($t.muted.ToLowerInvariant())'"
        }
        $env:GIT_PAGER = $global:VelmManagedGitPager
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
    try { Set-PSReadLineKeyHandler -Chord Alt+v -ScriptBlock {
        if (Get-Command Invoke-VelmUiInteractive -ErrorAction SilentlyContinue) {
            try { Invoke-VelmUiInteractive } catch {}
            [Microsoft.PowerShell.PSConsoleReadLine]::InvokePrompt()
        }
    } } catch {}
}
Invoke-VelmApplySessionTheme
try { . (Join-Path $PSScriptRoot 'editing.ps1') } catch {}
function Get-VelmCachedInitScript {
    param(
        [Parameter(Mandatory=$true)][string]$Name,
        [Parameter(Mandatory=$true)][string[]]$InitArgs
    )
    $cmd = Get-Command $Name -ErrorAction SilentlyContinue
    if (-not $cmd -or -not $cmd.Source) { return $null }
    $cacheDir = Join-Path $HOME '.cache\velm\pwsh'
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

$cachedInit = Get-VelmCachedInitScript -Name 'atuin' -InitArgs @('init','powershell','--disable-up-arrow','--disable-ai')
if ($cachedInit) {
    try {
        if ($cachedInit.Path) { . $cachedInit.Path }
        elseif ($cachedInit.Code) { Invoke-Expression $cachedInit.Code }
    } catch {}
}
$cachedInit = Get-VelmCachedInitScript -Name 'zoxide' -InitArgs @('init','powershell')
if ($cachedInit) {
    try {
        if ($cachedInit.Path) { . $cachedInit.Path }
        elseif ($cachedInit.Code) { Invoke-Expression $cachedInit.Code }
    } catch {}
}
if ($env:VELM_MISE_ACTIVATE -ne '0') {
    $cachedInit = Get-VelmCachedInitScript -Name 'mise' -InitArgs @('activate','pwsh')
    if ($cachedInit) {
        try {
            if ($cachedInit.Path) { . $cachedInit.Path }
            elseif ($cachedInit.Code) { Invoke-Expression $cachedInit.Code }
        } catch {}
    }
}
Remove-Variable cachedInit -ErrorAction SilentlyContinue

if ((Get-Command fzf -ErrorAction SilentlyContinue) -and (Get-Command fd -ErrorAction SilentlyContinue) -and (Get-Module PSReadLine)) {
    $script:VelmFzfPreviewColor = if ($velmPlain) { 'never' } else { 'always' }
    $script:VelmHasBat = [bool](Get-Command bat -ErrorAction SilentlyContinue)
    $script:VelmHasEza = [bool](Get-Command eza -ErrorAction SilentlyContinue)
    try { Set-PSReadLineKeyHandler -Chord Ctrl+t -ScriptBlock {
        $fzfArgs = @()
        if ($script:VelmHasBat) {
            $fzfArgs += '--preview-window=right,55%,border-left'
            $fzfArgs += '--preview'
            $fzfArgs += "bat --style=numbers --color=$($script:VelmFzfPreviewColor) --line-range=:200 -- {}"
        }
        $picked = (& fd --type f --hidden --exclude .git 2>$null | & fzf @fzfArgs)
        if ($LASTEXITCODE -eq 0 -and $picked) {
            $insert = (@($picked) | ForEach-Object { ConvertTo-VelmPathArgument ([string]$_) }) -join ' '
            [Microsoft.PowerShell.PSConsoleReadLine]::Insert($insert)
        }
    } } catch {}
    try { Set-PSReadLineKeyHandler -Chord Alt+c -ScriptBlock {
        $fzfArgs = @('--no-multi')
        if ($script:VelmHasEza) {
            $fzfArgs += '--preview-window=right,55%,border-left'
            $fzfArgs += '--preview'
            $fzfArgs += "eza --tree --level=2 --icons=auto --group-directories-first --color=$($script:VelmFzfPreviewColor) -- {}"
        }
        $picked = (& fd --type d --hidden --exclude .git 2>$null | & fzf @fzfArgs)
        if ($LASTEXITCODE -eq 0 -and $picked) {
            Set-Location -LiteralPath ([string]$picked)
            [Microsoft.PowerShell.PSConsoleReadLine]::InvokePrompt()
        }
    } } catch {}
}
$velmBatMarker = Join-Path $HOME '.config\velm\generated\bat-theme'
$env:BAT_THEME = if (Test-Path -LiteralPath $velmBatMarker -PathType Leaf) { $v = ([string](Get-Content -LiteralPath $velmBatMarker -Raw -ErrorAction SilentlyContinue)).Trim(); if ($v) { $v } else { 'ansi' } } else { 'ansi' }
Remove-Variable velmBatMarker -ErrorAction SilentlyContinue
$env:BAT_STYLE = 'numbers,changes,header'
$env:EZA_ICONS_AUTO = '1'
$velmEzaColor = if ($velmPlain) { 'never' } else { 'auto' }
function l { if (Get-Command eza -ErrorAction SilentlyContinue) { eza --icons=auto --group-directories-first "--color=$velmEzaColor" @args } else { Get-ChildItem @args } }
function la { if (Get-Command eza -ErrorAction SilentlyContinue) { eza -a --icons=auto --group-directories-first "--color=$velmEzaColor" @args } else { Get-ChildItem -Force @args } }
function ll { if (Get-Command eza -ErrorAction SilentlyContinue) { eza -lah --icons=auto --group-directories-first --git "--color=$velmEzaColor" @args } else { Get-ChildItem -Force @args } }
function lt { if (Get-Command eza -ErrorAction SilentlyContinue) { eza --tree --icons=auto --group-directories-first "--color=$velmEzaColor" @args } else { Get-ChildItem -Recurse @args } }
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
function velm-doctor { & (Join-Path $HOME '.config\velm\powershell\doctor.ps1') @args }
function velm-update { & (Join-Path $HOME '.config\velm\powershell\update.ps1') @args }
function velm-rollback { & (Join-Path $HOME '.config\velm\powershell\rollback.ps1') @args }
function velm-backup { & (Join-Path $HOME '.config\velm\powershell\backup.ps1') @args }
function velm-deps { & (Join-Path $HOME '.config\velm\powershell\deps.ps1') @args }
function velm-theme { & (Join-Path $HOME '.config\velm\powershell\theme.ps1') @args }
$velmCommandScript = Join-Path $HOME '.config\velm\powershell\velm.ps1'
if (Test-Path -LiteralPath $velmCommandScript) {
    try { . $velmCommandScript } catch {}
}
function global:Invoke-VelmUiInteractive {
    $nativeBin = if ($env:VELM_BIN) { $env:VELM_BIN } else { Join-Path $HOME '.local\bin\velm.exe' }
    if (-not $nativeBin -or -not (Test-Path -LiteralPath $nativeBin -PathType Leaf)) { return }
    $dfile = Join-Path ([IO.Path]::GetTempPath()) ('velm-dir-' + [guid]::NewGuid().ToString('N'))
    try {
        # Launch directly with unredirected console handles so ratatui/crossterm sees a real TTY inside PSReadLine.
        $psi = [Diagnostics.ProcessStartInfo]::new($nativeBin, 'ui')
        $psi.UseShellExecute = $false
        $loc = Get-Location
        if ($loc.Provider.Name -eq 'FileSystem' -and $loc.ProviderPath) {
            $psi.WorkingDirectory = $loc.ProviderPath
        }
        $psi.Environment['VELM_DIRECTIVE_FILE'] = $dfile
        $proc = [Diagnostics.Process]::Start($psi)
        if ($null -ne $proc) {
            $proc.WaitForExit()
            if ($proc.ExitCode -eq 0 -and (Test-Path -LiteralPath $dfile -PathType Leaf)) {
                foreach ($line in Get-Content -LiteralPath $dfile -ErrorAction SilentlyContinue) {
                    $parts = $line -split "`t", 2
                    $kind = $parts[0]
                    $val = if ($parts.Count -gt 1) { $parts[1] } else { '' }
                    switch ($kind) {
                        'cd' { if ($val -and (Test-Path -LiteralPath $val -PathType Container)) { Set-Location -LiteralPath $val } }
                        'reload-theme' { if (Get-Command Invoke-VelmApplySessionTheme -ErrorAction SilentlyContinue) { try { Invoke-VelmApplySessionTheme } catch {} } }
                        'title' { if ($val -and (Get-Command Set-VelmWindowTitle -ErrorAction SilentlyContinue)) { Set-VelmWindowTitle $val } }
                    }
                }
            }
        }
    } finally {
        Remove-Item -LiteralPath $dfile -Force -ErrorAction SilentlyContinue
    }
}
function velm {
    if (-not (Get-Command Invoke-VelmCommand -ErrorAction SilentlyContinue)) {
        throw 'Unified velm command is unavailable; run velm doctor.'
    }
    $sub = if ($args.Count -gt 0) { [string]$args[0] } else { '' }
    if ($sub -in @('theme','ws','ssh','ui')) {
        $dfile = Join-Path ([IO.Path]::GetTempPath()) ('velm-dir-' + [guid]::NewGuid().ToString('N'))
        $prevDirective = $env:VELM_DIRECTIVE_FILE
        try {
            $env:VELM_DIRECTIVE_FILE = $dfile
            $global:LASTEXITCODE = 0
            $global:VelmCommandExitCode = 0
            Invoke-VelmCommand -CommandArgs @($args)
            $global:LASTEXITCODE = $global:VelmCommandExitCode
            if ($global:VelmCommandExitCode -eq 0 -and (Test-Path -LiteralPath $dfile -PathType Leaf)) {
                foreach ($line in Get-Content -LiteralPath $dfile -ErrorAction SilentlyContinue) {
                    $parts = $line -split "`t", 2
                    $kind = $parts[0]
                    $val = if ($parts.Count -gt 1) { $parts[1] } else { '' }
                    switch ($kind) {
                        'cd' { if ($val -and (Test-Path -LiteralPath $val -PathType Container)) { Set-Location -LiteralPath $val } }
                        'reload-theme' { if (Get-Command Invoke-VelmApplySessionTheme -ErrorAction SilentlyContinue) { try { Invoke-VelmApplySessionTheme } catch {} } }
                        'title' { if ($val -and (Get-Command Set-VelmWindowTitle -ErrorAction SilentlyContinue)) { Set-VelmWindowTitle $val } }
                    }
                }
            }
        } finally {
            if ($null -eq $prevDirective) { Remove-Item Env:VELM_DIRECTIVE_FILE -ErrorAction SilentlyContinue }
            else { $env:VELM_DIRECTIVE_FILE = $prevDirective }
            Remove-Item -LiteralPath $dfile -Force -ErrorAction SilentlyContinue
        }
    } else {
        $global:VelmCommandExitCode = 0
        Invoke-VelmCommand -CommandArgs @($args)
        $global:LASTEXITCODE = $global:VelmCommandExitCode
    }
}
try {
    Register-ArgumentCompleter -CommandName 'velm' -ScriptBlock {
        param($wordToComplete, $commandAst, $cursorPosition)
        $tokens = @($commandAst.CommandElements | ForEach-Object { $_.Extent.Text })
        $sub = if ($tokens.Count -ge 2) { $tokens[1] } else { '' }
        $candidates = @()
        if ($tokens.Count -le 2 -and ($tokens.Count -eq 1 -or $wordToComplete)) {
            $candidates = @('ui','status','doctor','update','deps','context','ws','ssh','run','diff','theme','keys','backup','rollback','version')
        } elseif ($sub -eq 'theme') {
            $candidates = @('status','list','set','pick','auto','layout','check')
            foreach ($dir in @(
                (Join-Path $HOME '.config\velm\themes'),
                (Join-Path $HOME '.config\velm\local-themes')
            )) {
                if (Test-Path -LiteralPath $dir -PathType Container) {
                    $candidates += @(Get-ChildItem -LiteralPath $dir -File -Filter '*.json' -ErrorAction SilentlyContinue | ForEach-Object BaseName)
                }
            }
            $candidates = @($candidates | Select-Object -Unique | Sort-Object)
        } elseif ($sub -eq 'ui') {
            $candidates = @('workspaces','tasks','ssh','themes','system','--cwd','--help')
        } elseif ($sub -eq 'ws') {
            $candidates = @('list','open','pin','unpin','trust','untrust','--name','--yes','--format','--color','--quiet')
        } elseif ($sub -eq 'ssh') {
            $candidates = @('list','connect','sync','--bootstrap','--tag','--dry-run','--yes','--format','--color','--quiet')
        } elseif ($sub -eq 'deps') {
            $candidates = @('status','sync','check','--dry-run','--verbose','--format','--color','--quiet')
        } else {
            $candidates = @('--format','--color','--quiet','--help')
        }
        $candidates | Where-Object { $_ -like "$wordToComplete*" } | ForEach-Object {
            [Management.Automation.CompletionResult]::new($_, $_, 'ParameterValue', $_)
        }
    }
} catch {}
$velmContextScript = Join-Path $HOME '.config\velm\powershell\context.ps1'
if (Test-Path -LiteralPath $velmContextScript) {
    try { . $velmContextScript } catch {}
}
function velm-context { & $velmContextScript @args }
$script:VelmIsElevated = $false
try {
    if ($IsWindows -and ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { $script:VelmIsElevated = $true }
} catch {}
$script:VelmFallbackMarker = if ($script:VelmIsElevated) { '#' } else { '❯' }

function global:Get-VelmTitleFolder {
    $cwd = ''
    try { $cwd = (Get-Location).ProviderPath } catch {}
    if (-not $cwd) { return '' }
    $homeNorm = $HOME.TrimEnd('\','/')
    $cwdNorm = $cwd.TrimEnd('\','/')
    if ($cwdNorm.Equals($homeNorm, [StringComparison]::OrdinalIgnoreCase)) { return '~' }
    $leaf = Split-Path -Leaf $cwdNorm
    if ($leaf) { return $leaf }
    return $cwd
}

function global:Get-VelmIdleTitle {
    $folder = Get-VelmTitleFolder
    if (-not $folder) { $folder = 'velm' }
    $title = if ($env:SSH_CONNECTION -or $env:SSH_TTY) { "$([Environment]::MachineName) · $folder" } else { $folder }
    if ($script:VelmIsElevated) { $title += ' · admin' }
    return $title
}

function global:Get-VelmCommandTitle([string]$Line) {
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
    $folder = Get-VelmTitleFolder
    if ($folder) { return "$cmd · $folder" }
    return $cmd
}

function global:Set-VelmWindowTitle([string]$Title) {
    if (-not $Title -or $env:TERM -eq 'dumb') { return }
    try { if ([Console]::IsOutputRedirected) { return } } catch { return }
    $safe = [regex]::Replace($Title, '[\x00-\x1F\x7F]', ' ').Trim()
    if (-not $safe) { return }
    $applied = $false
    try {
        if ($Host -and $Host.UI -and $Host.UI.RawUI) {
            $Host.UI.RawUI.WindowTitle = $safe
            $applied = $true
        }
    } catch {}
    if (-not $applied) {
        try { [Console]::Write("`e]0;$safe`a") } catch {}
    }
}

function global:Set-VelmTerminalCwd {
    if (-not $env:WT_SESSION -or $env:TERM -eq 'dumb') { return }
    try { if ([Console]::IsOutputRedirected) { return } } catch { return }
    $loc = Get-Location
    if ($loc.Provider.Name -eq 'FileSystem' -and $loc.ProviderPath) {
        try { [Console]::Write("`e]9;9;$($loc.ProviderPath)`a") } catch {}
    }
}

function global:Update-VelmJobsCount {
    $runningJobs = 0
    try { $runningJobs = @(Get-Job -State Running -ErrorAction SilentlyContinue).Count } catch {}
    $env:VELM_JOBS = if ($runningJobs -gt 0) { [string]$runningJobs } else { '' }
}

function global:Set-PoshContext {
    $velmSavedExitCode = $global:LASTEXITCODE
    try {
        Set-VelmTerminalCwd
        Set-VelmWindowTitle (Get-VelmIdleTitle)
        Update-VelmJobsCount
        if (Get-Command Update-VelmProjectContext -ErrorAction SilentlyContinue) { Update-VelmProjectContext }
    } catch {}
    finally { $global:LASTEXITCODE = $velmSavedExitCode }
}

if (Get-Module PSReadLine) {
    try {
        $currentHistoryHandler = (Get-PSReadLineOption).AddToHistoryHandler
        if ($null -ne $currentHistoryHandler -and $currentHistoryHandler -ne $global:VelmInstalledAddToHistoryHandler) {
            $global:VelmPrevAddToHistoryHandler = $currentHistoryHandler
        }
        Set-PSReadLineOption -AddToHistoryHandler {
            param([string]$line)
            if (-not [string]::IsNullOrEmpty($line) -and [char]::IsWhiteSpace($line[0])) { return $false }
            try {
                $cmdTitle = Get-VelmCommandTitle $line
                if ($cmdTitle) { Set-VelmWindowTitle $cmdTitle }
            } catch {}
            if ($null -ne $global:VelmPrevAddToHistoryHandler) {
                try {
                    if ($global:VelmPrevAddToHistoryHandler -is [scriptblock]) {
                        return (& $global:VelmPrevAddToHistoryHandler $line)
                    }
                    return $global:VelmPrevAddToHistoryHandler.Invoke($line)
                } catch {}
            }
            return $true
        }
        $global:VelmInstalledAddToHistoryHandler = (Get-PSReadLineOption).AddToHistoryHandler
        Remove-Variable currentHistoryHandler -ErrorAction SilentlyContinue
    } catch {}
}

if (-not $velmPlain -and $env:VELM_NO_WELCOME -ne '1') {
    $velmStateDir = Join-Path $HOME '.local\state\velm'
    $velmProfileMarker = Join-Path $velmStateDir 'profile'
    $velmWelcomedMarker = Join-Path $velmStateDir 'welcomed'
    if ((Test-Path -LiteralPath $velmProfileMarker -PathType Leaf) -and -not (Test-Path -LiteralPath $velmWelcomedMarker -PathType Leaf)) {
        $velmProfileName = ([string](Get-Content -LiteralPath $velmProfileMarker -Raw -ErrorAction SilentlyContinue)).Trim()
        $redirected = $true
        try { $redirected = [Console]::IsOutputRedirected } catch {}
        if (-not $redirected -and $velmProfileName -ne 'minimal') {
            try {
                [Console]::WriteLine("velm · ready  (velm keys · velm theme list · velm doctor)")
                Set-Content -LiteralPath $velmWelcomedMarker -Value '1' -NoNewline -Encoding utf8NoBOM
            } catch {}
        }
    }
    Remove-Variable velmStateDir, velmProfileMarker, velmWelcomedMarker, velmProfileName, redirected -ErrorAction SilentlyContinue
}
$localProfile = Join-Path $HOME '.config\velm\local.ps1'; if (Test-Path $localProfile) { . $localProfile }
$ompTheme = Join-Path $HOME '.config\oh-my-posh\velm.omp.json'
function global:prompt {
    $velmSavedExitCode = $global:LASTEXITCODE
    try {
        Set-VelmTerminalCwd
        Set-VelmWindowTitle (Get-VelmIdleTitle)
        Update-VelmJobsCount
        if (Get-Command Update-VelmProjectContext -ErrorAction SilentlyContinue) { Update-VelmProjectContext }
    } catch {}
    finally { $global:LASTEXITCODE = $velmSavedExitCode }
    $velmProjectPart = if ($env:VELM_PROJECT_CONTEXT) { "  $($env:VELM_PROJECT_CONTEXT)" } else { "" }
    $velmJobsPart = if ($env:VELM_JOBS) { "  &$($env:VELM_JOBS)" } else { "" }
    "$($executionContext.SessionState.Path.CurrentLocation)$velmProjectPart$velmJobsPart │ $script:VelmFallbackMarker "
}
if ($env:TERM -ne 'dumb' -and (Get-Command oh-my-posh -ErrorAction SilentlyContinue) -and (Test-Path -LiteralPath $ompTheme)) {
    try {
        $ompInit = (& oh-my-posh init pwsh --strict --config $ompTheme 2>$null | Out-String)
        if ($LASTEXITCODE -eq 0 -and -not [string]::IsNullOrWhiteSpace($ompInit)) { Invoke-Expression $ompInit }
    } catch {}
    Remove-Variable ompInit -ErrorAction SilentlyContinue
}
Set-VelmWindowTitle (Get-VelmIdleTitle)
