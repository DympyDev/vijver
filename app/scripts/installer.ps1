# Build the per-user MSI from the portable staging directory. Stable versions
# only, since Windows Installer compares only three numeric version fields.
param(
    [Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+$')][string]$Version,
    [string]$Wix = 'wix',
    [string]$Dist = "$PSScriptRoot\..\..\dist"
)
$ErrorActionPreference = 'Stop'
$dist = (Resolve-Path -LiteralPath $Dist).Path
$stage = Join-Path $dist "vijver-$Version-windows-x64"
$out = "$stage.msi"
$marker = Join-Path $dist 'installer.txt'
'Windows Installer manages this copy. Update in Settings > Information or run a newer MSI.' | Set-Content -LiteralPath $marker
$options = @('build', "$PSScriptRoot\..\package\vijver.wxs", '-arch', 'x64',
    '-d', "AppIcon=$PSScriptRoot\..\assets\app\vijver.ico",
    '-d', "Stage=$stage", '-d', "Version=$Version", '-d', "Marker=$marker", '-o', $out)
if ($Wix.EndsWith('.dll')) {
    & dotnet --roll-forward Major $Wix @options
} else {
    & $Wix @options
}
if ($LASTEXITCODE) { throw 'WiX failed to build the installer.' }
$hash = (Get-FileHash -LiteralPath $out -Algorithm SHA256).Hash.ToLowerInvariant()
"$hash  $(Split-Path $out -Leaf)" | Set-Content -LiteralPath "$out.sha256" -Encoding ascii
Get-Item -LiteralPath $out, "$out.sha256" | Select-Object Name, Length
