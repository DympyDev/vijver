# Gives vijver.exe package identity by registering the sparse package in
# src-tauri/package against the folder the exe was built into. Needed for the
# notification mirror (UserNotificationListener). Requires Developer Mode; the loose
# files are registered unsigned. Only one registration exists at a time.
#
#   pnpm identity              register against target\debug (pnpm tauri dev)
#   pnpm identity -Release     register against target\release
#   pnpm identity -Remove      unregister
#
# Restart Vijver afterwards: identity is decided when the process starts.
param([switch]$Release, [switch]$Remove)
$ErrorActionPreference = 'Stop'
$name = 'Vijver'
Get-AppxPackage -Name $name | Remove-AppxPackage
if ($Remove) { "Removed the $name package."; return }

$root = Split-Path $PSScriptRoot -Parent
$external = Join-Path $root ("src-tauri\target\" + $(if ($Release) { 'release' } else { 'debug' }))
if (-not (Test-Path (Join-Path $external 'vijver.exe'))) { throw "No vijver.exe in $external yet: build it first." }
Add-AppxPackage -Register (Join-Path $root 'src-tauri\package\AppxManifest.xml') -ExternalLocation $external
Get-AppxPackage -Name $name | Select-Object PackageFullName, InstallLocation
"Registered. Restart Vijver to pick up the identity."
