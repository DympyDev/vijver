# Makes native\.nsh: NSH at the rev Cargo.toml pins, with patches\*.patch applied.
# Run once after cloning (and again after changing the rev or a patch).
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$rev = (Select-String -Path "$root\Cargo.toml" -Pattern 'rev = "([0-9a-f]+)"').Matches[0].Groups[1].Value
$dir = "$root\.nsh"
if (-not (Test-Path $dir)) { git clone https://github.com/longbridge/nsh $dir }
git -C $dir fetch origin $rev
git -C $dir checkout --force $rev
foreach ($p in Get-ChildItem "$root\patches\*.patch") { git -C $dir apply $p.FullName; Write-Output "applied $($p.Name)" }
