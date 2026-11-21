# Registers the sparse package (needs Developer Mode, no signing for loose-file registration).
# Usage: .\register.ps1            register against target\debug
#        .\register.ps1 -Remove    unregister
param([switch]$Remove)
$ErrorActionPreference = 'Stop'
$name = 'Vijver.NotificationSpike'
Get-AppxPackage -Name $name | Remove-AppxPackage
if ($Remove) { "removed $name"; return }

$root = $PSScriptRoot
$external = Join-Path $root 'target\debug'
if (-not (Test-Path (Join-Path $external 'notifications.exe'))) { throw "build first: cargo build" }
Add-AppxPackage -Register (Join-Path $root 'package\AppxManifest.xml') -ExternalLocation $external
Get-AppxPackage -Name $name | Select-Object PackageFullName, InstallLocation
