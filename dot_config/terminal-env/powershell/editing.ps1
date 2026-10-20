function ConvertTo-TerminalEnvPathArgument {
    param([string]$Path)
    # Quote every filename, including $, ;, &, brackets, and apostrophes.
    return "'" + $Path.Replace("'", "''") + "'"
}
