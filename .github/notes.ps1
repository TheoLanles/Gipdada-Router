# Passage de CHANGELOG.md pour une version. Échoue s'il manque.
param([string]$Version)
$t = [IO.File]::ReadAllText("$PSScriptRoot/../CHANGELOG.md").Replace("`r`n", "`n")
$m = [regex]::Match($t, "(?ms)^## $([regex]::Escape($Version))\b[^\n]*\n(.*?)(?=^## |\z)")
if (-not $m.Success -or -not $m.Groups[1].Value.Trim()) { throw "CHANGELOG.md : rien pour la version $Version" }
$m.Groups[1].Value.Trim()
