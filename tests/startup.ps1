$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
. (Join-Path $root 'dot_config/terminal-env/powershell/editing.ps1')

foreach ($path in @('normal.txt', 'with space.txt', "apostrophe's.txt", '$($env:USERPROFILE).txt', 'a;b&c[1].txt')) {
    $argument = ConvertTo-TerminalEnvPathArgument $path
    $tokens = $null; $parseErrors = $null
    $ast = [Management.Automation.Language.Parser]::ParseInput("Write-Output $argument", [ref]$tokens, [ref]$parseErrors)
    if ($parseErrors.Count) { throw 'File argument did not parse' }
    $commands = @($ast.FindAll({ param($node) $node -is [Management.Automation.Language.CommandAst] }, $true))
    if ($commands.Count -ne 1 -or $commands[0].CommandElements.Count -ne 2) { throw 'File argument became executable syntax' }
    $literal = $commands[0].CommandElements[1]
    if ($literal -isnot [Management.Automation.Language.StringConstantExpressionAst] -or $literal.Value -cne $path) { throw 'File argument changed the selected filename' }
}
Write-Output 'PowerShell editing behavior: PASS'
