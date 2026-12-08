$Action='status'
$ActionSet=$false
$Target=''
$Format='human'
$Color='auto'
$Quiet=$false

function Show-Usage {
    Write-Output @'
Usage: velm theme [status|list|set <name>|<name>] [options]
       velm-theme [status|list|set <name>|<name>] [options]

Actions:
  status                   Show the active theme and palette summary.
  list                     List all installed and user-local themes.
  <name>, set <name>       Apply a theme across managed terminal surfaces.

Options:
  --format human|plain|json
  --color auto|always|never
  --quiet                  Print no result output.
  -h, --help               Show this help.
'@
}

for($i=0;$i -lt $args.Count;$i++){
    $arg=[string]$args[$i]
    if($arg -in @('-h','--help','-?')){Show-Usage;exit 0}
    if($arg -in @('--quiet','-Quiet')){$Quiet=$true;continue}
    if($arg -in @('--format','-Format')){if($i+1 -ge $args.Count){throw "Missing value for $arg."};$i++;$Format=[string]$args[$i];continue}
    if($arg -like '--format=*'){$Format=$arg.Substring(9);continue}
    if($arg -in @('--color','-Color')){if($i+1 -ge $args.Count){throw "Missing value for $arg."};$i++;$Color=[string]$args[$i];continue}
    if($arg -like '--color=*'){$Color=$arg.Substring(8);continue}
    if($arg.StartsWith('-')){throw "Unknown option: $arg`nUsage: velm theme [status|list|set <name>|<name>] [options]"}
    if($arg -in @('status','list')){
        if($ActionSet){throw "Unexpected argument: $arg"}
        $Action=$arg;$ActionSet=$true;continue
    }
    if($arg -eq 'set'){
        if($ActionSet){throw "Unexpected argument: $arg"}
        if($i+1 -ge $args.Count){throw 'Missing theme name for set.'}
        $i++;$Action='set';$Target=[string]$args[$i];$ActionSet=$true;continue
    }
    if($ActionSet){throw "Unexpected argument: $arg"}
    $Action='set';$Target=$arg;$ActionSet=$true
}
$Format=$Format.ToLowerInvariant();$Color=$Color.ToLowerInvariant()
if($Format -notin @('human','plain','json')){throw "Invalid format: $Format"}
if($Color -notin @('auto','always','never')){throw "Invalid color mode: $Color"}

. (Join-Path $PSScriptRoot 'output.ps1')
Initialize-VelmUI -Format $Format -ColorMode $Color
$ErrorActionPreference='Stop'

$configRoot=Join-Path $HOME '.config'
$state=Join-Path $HOME '.local\state\velm'
$themesDir=Join-Path $configRoot 'velm\themes'
$localThemesDir=Join-Path $configRoot 'velm\local-themes'
if(-not(Test-Path -LiteralPath $themesDir -PathType Container)){
    $sourceThemes=Join-Path $HOME '.local\share\velm\source\dot_config\velm\themes'
    if(Test-Path -LiteralPath $sourceThemes -PathType Container){$themesDir=$sourceThemes}
}

function Resolve-ThemeFile([string]$Name) {
    $localFile=Join-Path $localThemesDir "$Name.json"
    if(Test-Path -LiteralPath $localFile -PathType Leaf){return $localFile}
    $managedFile=Join-Path $themesDir "$Name.json"
    if(Test-Path -LiteralPath $managedFile -PathType Leaf){return $managedFile}
    return $null
}

function Get-ActiveThemeName {
    $themeState=Join-Path $state 'theme'
    if(Test-Path -LiteralPath $themeState -PathType Leaf){
        $saved=([string](Get-Content -LiteralPath $themeState -Raw -ErrorAction SilentlyContinue)).Trim()
        if($saved){return $saved}
    }
    return 'obsidian-slate'
}

function Get-ThemeCatalog {
    $byName=[ordered]@{}
    foreach($dir in @($themesDir,$localThemesDir)){
        if(-not(Test-Path -LiteralPath $dir -PathType Container)){continue}
        foreach($file in @(Get-ChildItem -LiteralPath $dir -File -Filter '*.json' -ErrorAction SilentlyContinue | Sort-Object Name)){
            try {
                $data=Get-Content -LiteralPath $file.FullName -Raw | ConvertFrom-Json -ErrorAction Stop
                $key=if($data.name){[string]$data.name}else{$file.BaseName}
                $byName[$key]=[pscustomobject]@{
                    name=$key; label=[string]$data.label; appearance=[string]$data.appearance
                    description=[string]$data.description; local=($dir -eq $localThemesDir)
                }
            } catch {}
        }
    }
    return @($byName.Values | Sort-Object name)
}

function Write-AtomicFile([string]$Path,[string]$Content) {
    $parent=Split-Path -Parent $Path
    if($parent){New-Item -ItemType Directory -Force -Path $parent | Out-Null}
    $tmp="$Path.tmp.$PID"
    Set-Content -LiteralPath $tmp -Value $Content -Encoding utf8NoBOM -NoNewline
    Move-Item -LiteralPath $tmp -Destination $Path -Force
}

function Write-VelmLiveOsc([object]$ThemeData) {
    if ($Quiet -or $Format -ne 'human' -or $env:NO_COLOR -or $env:TERM -eq 'dumb' -or $env:VELM_LIVE_OSC -eq '0') { return }
    try { if ([Console]::IsOutputRedirected) { return } } catch { return }
    try {
        $sb = [Text.StringBuilder]::new()
        [void]$sb.Append("`e]11;$($ThemeData.bg)`a`e]10;$($ThemeData.text)`a`e]12;$($ThemeData.accent)`a")
        for ($idx = 0; $idx -lt 16; $idx++) {
            $slot = "ansi_$idx"
            if ($ThemeData.PSObject.Properties.Name -contains $slot -and $ThemeData.$slot) {
                [void]$sb.Append("`e]4;$idx;$($ThemeData.$slot)`a")
            }
        }
        [Console]::Write($sb.ToString())
    } catch {}
}

$active=Get-ActiveThemeName

if($Action -eq 'list'){
    $catalog=Get-ThemeCatalog
    if(-not $Quiet){
        if($Format -eq 'json'){
            $out=@($catalog | ForEach-Object {
                [pscustomobject]@{
                    name=[string]$_.name; label=[string]$_.label; appearance=[string]$_.appearance
                    active=([string]$_.name -eq $active); description=[string]$_.description
                }
            })
            [pscustomobject]@{command='theme';action='list';active=$active;themes=$out} | ConvertTo-Json -Depth 5 -Compress
        }elseif($Format -eq 'plain'){
            foreach($t in $catalog){
                $isActive=if([string]$t.name -eq $active){1}else{0}
                Write-Output "theme`t$(Get-VelmSafeText $t.name)`t$(Get-VelmSafeText $t.label)`t$(Get-VelmSafeText $t.appearance)`t$isActive`t$(Get-VelmSafeText $t.description)"
            }
        }else{
            Write-VelmTitle themes
            Write-VelmSection Available
            foreach($t in $catalog){
                $origin=if($t.local){' · local'}else{''}
                if([string]$t.name -eq $active){Write-VelmRow ([string]$t.name) "active · $($t.appearance)$origin · $($t.description)" accent}
                else{Write-VelmRow ([string]$t.name) "$($t.appearance)$origin · $($t.description)"}
            }
        }
    }
    exit 0
}

if($Action -eq 'status'){
    $file=Resolve-ThemeFile $active
    $label=$active;$appearance='dark';$desc='';$bg='';$accent=''
    if($file){
        try {
            $data=Get-Content -LiteralPath $file -Raw | ConvertFrom-Json
            $label=[string]$data.label;$appearance=[string]$data.appearance;$desc=[string]$data.description
            $bg=[string]$data.bg;$accent=[string]$data.accent
        } catch {}
    }
    if(-not $Quiet){
        if($Format -eq 'json'){
            [pscustomobject]@{command='theme';action='status';theme=$active;label=$label;appearance=$appearance;description=$desc} | ConvertTo-Json -Compress
        }elseif($Format -eq 'plain'){
            Write-Output "theme`tstatus`t$(Get-VelmSafeText $active)`t$(Get-VelmSafeText $label)`t$(Get-VelmSafeText $appearance)"
        }else{
            Write-VelmTitle theme
            Write-VelmRow Active "$active ($label)" accent
            Write-VelmRow Appearance $appearance
            if($bg -and $accent){Write-VelmRow Palette "bg $bg · accent $accent"}
            if($desc){Write-VelmMeta $desc}
        }
    }
    exit 0
}

if($Target -notmatch '^[a-z0-9][a-z0-9-]*$'){throw "Invalid theme name: $Target"}
$themeFile=Resolve-ThemeFile $Target
if(-not $themeFile){
    throw "Unknown theme: $Target`nRun 'velm theme list' to view available themes."
}
$t=Get-Content -LiteralPath $themeFile -Raw | ConvertFrom-Json
foreach($role in 'bg','surface','surface_active','line','text','soft','muted','accent','warning','danger','success'){
    if([string]$t.$role -notmatch '^#[0-9A-Fa-f]{6}$'){throw "Malformed theme manifest: $themeFile"}
}
$dp=if($t.diff_plus_bg){[string]$t.diff_plus_bg}else{[string]$t.surface}
$dpe=if($t.diff_plus_emph){[string]$t.diff_plus_emph}else{[string]$t.surface_active}
$dm=if($t.diff_minus_bg){[string]$t.diff_minus_bg}else{[string]$t.surface}
$dme=if($t.diff_minus_emph){[string]$t.diff_minus_emph}else{[string]$t.surface_active}

$updatedSurfaces=[Collections.Generic.List[string]]::new()

$semantic=[ordered]@{
    bg=[string]$t.bg; surface=[string]$t.surface; surface_active=[string]$t.surface_active; line=[string]$t.line
    text=[string]$t.text; soft=[string]$t.soft; muted=[string]$t.muted; accent=[string]$t.accent
    warning=[string]$t.warning; danger=[string]$t.danger; success=[string]$t.success
}
Write-AtomicFile (Join-Path $configRoot 'velm\theme.json') (($semantic | ConvertTo-Json -Depth 3) + "`n")
$updatedSurfaces.Add('theme.json')

$ompFile=Join-Path $configRoot 'oh-my-posh\velm.omp.json'
if(Test-Path -LiteralPath $ompFile -PathType Leaf){
    try {
        $omp=Get-Content -LiteralPath $ompFile -Raw | ConvertFrom-Json
        $omp.palette=[pscustomobject]$semantic
        Write-AtomicFile $ompFile (($omp | ConvertTo-Json -Depth 12) + "`n")
        $updatedSurfaces.Add('oh-my-posh')
    } catch {}
}

$atuinDir=Join-Path $configRoot 'atuin'
if(Test-Path -LiteralPath $atuinDir -PathType Container){
    $atuinToml=@"
[theme]
name = "velm"
parent = "default"

[colors]
AlertInfo = "$($t.accent)"
AlertWarn = "$($t.warning)"
AlertError = "$($t.danger)"
Annotation = "$($t.muted)"
Base = "$($t.text)"
Guidance = "$($t.soft)"
Important = "$($t.accent)"
Title = "$($t.text)"
Muted = "$($t.muted)"
SyntaxCommand = "$($t.accent)"
SyntaxFlag = "$($t.soft)"
SyntaxString = "$($t.text)"
SyntaxVariable = "$($t.soft)"
SyntaxOperator = "$($t.muted)"
SyntaxComment = "$($t.muted)"

"@
    Write-AtomicFile (Join-Path $atuinDir 'themes\velm.toml') ($atuinToml.Replace("`r`n","`n"))
    $updatedSurfaces.Add('atuin')
}

if($env:LOCALAPPDATA){
    $fragFile=Join-Path $env:LOCALAPPDATA 'Microsoft\Windows Terminal\Fragments\velm\velm.json'
    if(Test-Path -LiteralPath $fragFile -PathType Leaf){
        try {
            $wt=Get-Content -LiteralPath $fragFile -Raw | ConvertFrom-Json
            foreach($prof in @($wt.profiles)){
                if($prof.guid -eq '{f4fcbca4-728d-4e4d-a520-45a0e623d5ff}'){
                    $prof | Add-Member -NotePropertyName tabColor -NotePropertyValue ([string]$t.bg) -Force
                }
            }
            $schemes=@($wt.schemes)
            if($schemes.Count -gt 0){
                $s=$schemes[0]
                $s.background=[string]$t.bg; $s.foreground=[string]$t.text
                $s.cursorColor=[string]$t.accent; $s.selectionBackground=[string]$t.surface_active
                if($t.ansi_0){$s.black=[string]$t.ansi_0}; if($t.ansi_1){$s.red=[string]$t.ansi_1}; if($t.ansi_2){$s.green=[string]$t.ansi_2}; if($t.ansi_3){$s.yellow=[string]$t.ansi_3}
                if($t.ansi_4){$s.blue=[string]$t.ansi_4}; if($t.ansi_5){$s.purple=[string]$t.ansi_5}; if($t.ansi_6){$s.cyan=[string]$t.ansi_6}; if($t.ansi_7){$s.white=[string]$t.ansi_7}
                if($t.ansi_8){$s.brightBlack=[string]$t.ansi_8}; if($t.ansi_9){$s.brightRed=[string]$t.ansi_9}; if($t.ansi_10){$s.brightGreen=[string]$t.ansi_10}; if($t.ansi_11){$s.brightYellow=[string]$t.ansi_11}
                if($t.ansi_12){$s.brightBlue=[string]$t.ansi_12}; if($t.ansi_13){$s.brightPurple=[string]$t.ansi_13}; if($t.ansi_14){$s.brightCyan=[string]$t.ansi_14}; if($t.ansi_15){$s.brightWhite=[string]$t.ansi_15}
                Write-AtomicFile $fragFile (($wt | ConvertTo-Json -Depth 6) + "`n")
                $updatedSurfaces.Add('windows-terminal')
            }
        } catch {}
    }
}

$lgDir=Join-Path $configRoot 'lazygit'
if(Test-Path -LiteralPath $lgDir -PathType Container){
    $lgPager=''
    if(Get-Command delta -ErrorAction SilentlyContinue){
        $deltaMode=if([string]$t.appearance -eq 'light'){'--light'}else{'--dark'}
        $lgPager="git:`n  pagers:`n    - colorArg: always`n      pager: delta $deltaMode --paging=never --line-numbers --syntax-theme=ansi --plus-style='syntax $($dp.ToLowerInvariant())' --plus-emph-style='syntax $($dpe.ToLowerInvariant())' --minus-style='syntax $($dm.ToLowerInvariant())' --minus-emph-style='syntax $($dme.ToLowerInvariant())' --file-style='$(([string]$t.text).ToLowerInvariant()) bold' --file-decoration-style='$(([string]$t.line).ToLowerInvariant()) ul' --hunk-header-style='file line-number syntax' --hunk-header-decoration-style='$(([string]$t.line).ToLowerInvariant()) ul' --line-numbers-left-style='$(([string]$t.muted).ToLowerInvariant())' --line-numbers-right-style='$(([string]$t.muted).ToLowerInvariant())' --line-numbers-minus-style='$(([string]$t.danger).ToLowerInvariant())' --line-numbers-plus-style='$(([string]$t.success).ToLowerInvariant())' --line-numbers-zero-style='$(([string]$t.muted).ToLowerInvariant())'`n"
    }
    $lgYml=@"
gui:
  nerdFontsVersion: "3"
  showFileTree: true
  showRandomTip: false
  showCommandLog: false
  border: single
  theme:
    activeBorderColor:
      - "$($t.accent)"
      - bold
    inactiveBorderColor:
      - "$($t.line)"
    searchingActiveBorderColor:
      - "$($t.warning)"
      - bold
    optionsTextColor:
      - "$($t.accent)"
    selectedLineBgColor:
      - "$($t.surface_active)"
    inactiveViewSelectedLineBgColor:
      - "$($t.surface)"
    cherryPickedCommitBgColor:
      - "$($t.surface_active)"
    cherryPickedCommitFgColor:
      - "$($t.accent)"
    markedBaseCommitBgColor:
      - "$($t.surface_active)"
    markedBaseCommitFgColor:
      - "$($t.warning)"
    unstagedChangesColor:
      - "$($t.danger)"
    defaultFgColor:
      - "$($t.text)"

"@
    Write-AtomicFile (Join-Path $lgDir 'config.yml') ($lgYml.Replace("`r`n","`n") + $lgPager)
    $updatedSurfaces.Add('lazygit')
}

$yaziDir=Join-Path $configRoot 'yazi'
if(Test-Path -LiteralPath $yaziDir -PathType Container){
    $yaziToml=@"
[mgr]
cwd = { fg = "$($t.accent)", bold = true }
hovered = { fg = "$($t.text)", bg = "$($t.surface_active)", bold = true }
preview_hovered = { underline = true }
find_keyword = { fg = "$($t.warning)", bold = true, underline = true }
find_position = { fg = "$($t.soft)", bg = "reset" }
marker_copied = { fg = "$($t.success)", bg = "$($t.success)" }
marker_cut = { fg = "$($t.danger)", bg = "$($t.danger)" }
marker_marked = { fg = "$($t.accent)", bg = "$($t.accent)" }
marker_selected = { fg = "$($t.warning)", bg = "$($t.warning)" }
border_symbol = "│"
border_style = { fg = "$($t.line)" }

[tabs]
active = { fg = "$($t.bg)", bg = "$($t.accent)", bold = true }
inactive = { fg = "$($t.soft)", bg = "$($t.surface)" }

[mode]
normal_main = { fg = "$($t.bg)", bg = "$($t.accent)", bold = true }
normal_alt = { fg = "$($t.text)", bg = "$($t.surface)" }
select_main = { fg = "$($t.bg)", bg = "$($t.warning)", bold = true }
select_alt = { fg = "$($t.text)", bg = "$($t.surface)" }
unset_main = { fg = "$($t.bg)", bg = "$($t.danger)", bold = true }
unset_alt = { fg = "$($t.text)", bg = "$($t.surface)" }

[status]
overall = { fg = "$($t.soft)", bg = "$($t.surface)" }
sep_left = { open = "", close = "" }
sep_right = { open = "", close = "" }
progress_label = { fg = "$($t.text)", bold = true }
progress_normal = { fg = "$($t.accent)", bg = "$($t.surface_active)" }
progress_error = { fg = "$($t.danger)", bg = "$($t.surface_active)" }
perm_type = { fg = "$($t.accent)" }
perm_read = { fg = "$($t.soft)" }
perm_write = { fg = "$($t.warning)" }
perm_exec = { fg = "$($t.success)" }
perm_sep = { fg = "$($t.muted)" }

[input]
border = { fg = "$($t.accent)" }
title = { fg = "$($t.text)" }
value = { fg = "$($t.text)" }
selected = { bg = "$($t.surface_active)" }

[pick]
border = { fg = "$($t.accent)" }
active = { fg = "$($t.accent)", bold = true }
inactive = { fg = "$($t.soft)" }

[confirm]
border = { fg = "$($t.warning)" }
title = { fg = "$($t.text)", bold = true }
content = { fg = "$($t.soft)" }
btn_yes = { fg = "$($t.bg)", bg = "$($t.accent)", bold = true }
btn_no = { fg = "$($t.text)", bg = "$($t.surface_active)" }

[which]
mask = { bg = "$($t.bg)" }
cand = { fg = "$($t.accent)" }
rest = { fg = "$($t.muted)" }
desc = { fg = "$($t.soft)" }
separator = " · "
separator_style = { fg = "$($t.line)" }

[notify]
title_info = { fg = "$($t.accent)" }
title_warn = { fg = "$($t.warning)" }
title_error = { fg = "$($t.danger)" }

[help]
on = { fg = "$($t.accent)" }
run = { fg = "$($t.soft)" }
desc = { fg = "$($t.text)" }
hovered = { fg = "$($t.text)", bg = "$($t.surface_active)", bold = true }
footer = { fg = "$($t.muted)", bg = "$($t.surface)" }

"@
    Write-AtomicFile (Join-Path $yaziDir 'theme.toml') ($yaziToml.Replace("`r`n","`n"))
    $updatedSurfaces.Add('yazi')
}

New-Item -ItemType Directory -Force -Path $state | Out-Null
Write-AtomicFile (Join-Path $state 'theme') "$Target"
$env:VELM_THEME = $Target
if(Get-Command Invoke-VelmApplySessionTheme -ErrorAction SilentlyContinue){
    try { Invoke-VelmApplySessionTheme; $updatedSurfaces.Add('powershell') } catch {}
}

Write-VelmLiveOsc $t

. (Join-Path $PSScriptRoot 'output.ps1')
Initialize-VelmUI -Format $Format -ColorMode $Color

if(-not $Quiet){
    if($Format -eq 'json'){
        [pscustomobject]@{
            command='theme'; action='set'; status='applied'; theme=$Target
            label=[string]$t.label; appearance=[string]$t.appearance; surfaces=@($updatedSurfaces)
        } | ConvertTo-Json -Compress
    }elseif($Format -eq 'plain'){
        Write-Output "theme`tapplied`t$(Get-VelmSafeText $Target)`t$(Get-VelmSafeText $t.label)`t$(Get-VelmSafeText $t.appearance)"
    }else{
        Write-VelmTitle theme
        Write-VelmSection Applied
        Write-VelmRow Theme "$Target ($($t.label))" accent
        Write-VelmRow Appearance ([string]$t.appearance)
        Write-VelmRow Updated ($updatedSurfaces -join ', ')
        Write-VelmOutcome success "Theme set · $Target"
    }
}
exit 0
