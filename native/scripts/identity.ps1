# Gives vijver-rs.exe package identity by registering the sparse package in
# native/package against the folder it was built into, as scripts/identity.ps1 does
# for the Tauri app. Its own package ("VijverNative"), so the Tauri app's "Vijver"
# registration stays. Needed for the notification mirror (UserNotificationListener).
# Requires Developer Mode; the loose files are registered unsigned.
#
#   pwsh native/scripts/identity.ps1              register against native\target\debug
#   pwsh native/scripts/identity.ps1 -Release     register against native\target\release
#   pwsh native/scripts/identity.ps1 -Remove      unregister
#   pwsh .\identity.ps1                           in an unzipped release: register against that folder
#
# Restart vijver-rs afterwards: identity is decided when the process starts.
param([switch]$Release, [switch]$Remove)
$ErrorActionPreference = 'Stop'
$name = 'VijverNative'
Get-AppxPackage -Name $name | Remove-AppxPackage
if ($Remove) { "Removed the $name package."; return }

if (Test-Path (Join-Path $PSScriptRoot 'vijver-rs.exe')) {
    # An unzipped release: vijver-rs.exe and package\ sit next to this script.
    $root = $PSScriptRoot
    $external = $PSScriptRoot
} else {
    $root = Split-Path $PSScriptRoot -Parent
    $external = Join-Path $root ("target\" + $(if ($Release) { 'release' } else { 'debug' }))
}
if (-not (Test-Path (Join-Path $external 'vijver-rs.exe'))) { throw "No vijver-rs.exe in $external yet: build it first." }
Add-AppxPackage -Register (Join-Path $root 'package\AppxManifest.xml') -ExternalLocation $external
Get-AppxPackage -Name $name | Select-Object PackageFullName, InstallLocation
"Registered. Restart vijver-rs to pick up the identity."
