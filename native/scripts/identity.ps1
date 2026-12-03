# Gives vijver.exe package identity by registering the sparse package in package\
# against the folder vijver.exe is in. Identity is what reading Windows' notification
# center (UserNotificationListener) needs. Requires Developer Mode; the loose files are
# registered unsigned.
#
#   pwsh .\identity.ps1                           in an unzipped release: register against that folder
#   pwsh native/scripts/identity.ps1              in the repo: register against native\target\debug
#   pwsh native/scripts/identity.ps1 -Release     in the repo: register against native\target\release
#   pwsh .\identity.ps1 -Remove                   unregister
#
# Restart Vijver afterwards: identity is decided when the process starts.
param([switch]$Release, [switch]$Remove)
$ErrorActionPreference = 'Stop'
$name = 'Vijver'
# VijverNative: the package's name up to Vijver 0.3.
foreach ($n in $name, 'VijverNative') { Get-AppxPackage -Name $n | Remove-AppxPackage }
if ($Remove) { "Removed the $name package."; return }

if (Test-Path (Join-Path $PSScriptRoot 'vijver.exe')) {
    # An unzipped release: vijver.exe and package\ sit next to this script.
    $root = $PSScriptRoot
    $external = $PSScriptRoot
} else {
    $root = Split-Path $PSScriptRoot -Parent
    $external = Join-Path $root ("target\" + $(if ($Release) { 'release' } else { 'debug' }))
}
if (-not (Test-Path (Join-Path $external 'vijver.exe'))) { throw "No vijver.exe in $external yet: build it first." }
Add-AppxPackage -Register (Join-Path $root 'package\AppxManifest.xml') -ExternalLocation $external
Get-AppxPackage -Name $name | Select-Object PackageFullName, InstallLocation
"Registered. Restart Vijver to pick up the identity."
