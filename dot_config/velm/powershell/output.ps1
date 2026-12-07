$script:VelmBrand = 'velm'
$script:VelmUiUseAnsi = $false
$script:VelmUiWidth = 80
$script:VelmUiTheme = @{
    text = '#E6EBF0'
    soft = '#A2ACB7'
    muted = '#707C88'
    accent = '#7CC4E4'
    warning = '#D6A85F'
    danger = '#E07880'
    success = '#8BB594'
}

$themePath = Join-Path (Split-Path -Parent $PSScriptRoot) 'theme.json'
if (Test-Path -LiteralPath $themePath) {
    try {
        $theme = Get-Content -LiteralPath $themePath -Raw | ConvertFrom-Json
        foreach ($name in @($script:VelmUiTheme.Keys)) {
            if ($theme.PSObject.Properties.Name -contains $name) {
                $script:VelmUiTheme[$name] = [string]$theme.$name
            }
        }
    } catch {}
}

function Get-VelmSafeText {
    param([AllowNull()][object]$Text)
    if ($null -eq $Text) { return '' }
    $value = [string]$Text
    $value = [regex]::Replace($value, "`e\[[0-?]*[ -/]*[@-~]", '')
    $value = [regex]::Replace($value, '[\x00-\x1F\x7F]', ' ')
    return $value
}

function Initialize-VelmUI {
    param(
        [ValidateSet('human','plain','json')][string]$Format = 'human',
        [ValidateSet('auto','always','never')][string]$ColorMode = 'auto'
    )
    $script:VelmUiUseAnsi = $false
    if ($Format -eq 'human') {
        if ($ColorMode -eq 'always') {
            $script:VelmUiUseAnsi = $true
        } elseif ($ColorMode -eq 'auto') {
            $redirected = $true
            try { $redirected = [Console]::IsOutputRedirected } catch {}
            if (-not $redirected -and -not $env:NO_COLOR -and $env:TERM -ne 'dumb') {
                $script:VelmUiUseAnsi = $true
            }
        }
    }

    $width = 0
    if ($env:COLUMNS -match '^\d+$') { $width = [int]$env:COLUMNS }
    if ($width -le 0) {
        try { $width = [int]$Host.UI.RawUI.WindowSize.Width } catch { $width = 80 }
    }
    if ($width -le 0) { $width = 80 }
    $script:VelmUiWidth = $width
}

function Format-VelmStyle {
    param([string]$Role, [AllowNull()][object]$Text)
    $value = Get-VelmSafeText $Text
    if (-not $script:VelmUiUseAnsi) { return $value }
    if ($Role -eq 'title') { return "`e[1m$value`e[0m" }
    if (-not $script:VelmUiTheme.ContainsKey($Role)) { return $value }
    $hex = $script:VelmUiTheme[$Role].TrimStart('#')
    if ($hex.Length -ne 6) { return $value }
    $r = [Convert]::ToInt32($hex.Substring(0,2),16)
    $g = [Convert]::ToInt32($hex.Substring(2,2),16)
    $b = [Convert]::ToInt32($hex.Substring(4,2),16)
    return "`e[38;2;${r};${g};${b}m$value`e[0m"
}

function Write-VelmTitle {
    param([string]$Command)
    Write-Output (Format-VelmStyle title "$script:VelmBrand · $Command")
}

function Write-VelmMeta {
    param([string]$Text)
    Write-Output (Format-VelmStyle muted $Text)
}

function Write-VelmSection {
    param([string]$Name)
    Write-Output ''
    Write-Output (Format-VelmStyle title $Name)
}

function Write-VelmRow {
    param([string]$Label, [string]$Value, [string]$Tone = 'text')
    if ($script:VelmUiWidth -lt 72) {
        Write-Output ('  ' + (Format-VelmStyle soft $Label))
        Write-Output ('    ' + (Format-VelmStyle $Tone $Value))
        return
    }
    $width = if ($script:VelmUiWidth -ge 100) { 20 } else { 16 }
    $left = $Label.PadRight($width)
    Write-Output ('  ' + (Format-VelmStyle soft $left) + '  ' + (Format-VelmStyle $Tone $Value))
}

function Write-VelmAttention {
    param([string]$Status, [string]$Label, [string]$Message)
    if ($Status -eq 'fail' -or $Status -eq 'failure') { $word='failure'; $tone='danger' }
    else { $word='warning'; $tone='warning' }
    if ($script:VelmUiWidth -lt 72) {
        Write-Output ('  ' + (Format-VelmStyle soft $Label))
        Write-Output ('    ' + (Format-VelmStyle $tone $word) + ' · ' + (Get-VelmSafeText $Message))
        return
    }
    $width = if ($script:VelmUiWidth -ge 100) { 20 } else { 16 }
    Write-Output ('  ' + (Format-VelmStyle soft $Label.PadRight($width)) + '  ' + (Format-VelmStyle $tone $word) + ' · ' + (Get-VelmSafeText $Message))
}

function Write-VelmOutcome {
    param([string]$Tone, [string]$Text)
    Write-Output ''
    Write-Output (Format-VelmStyle $Tone $Text)
}
