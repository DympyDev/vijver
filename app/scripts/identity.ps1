# Gives vijver.exe package identity by registering the sparse package in package\
# against the folder vijver.exe is in. Identity is what reading Windows' notification
# center (UserNotificationListener) needs. Requires Developer Mode; the loose files are
# registered unsigned.
#
#   pwsh .\identity.ps1                           in an unzipped release: register against that folder
#   pwsh app/scripts/identity.ps1              in the repo: register against app\target\debug
#   pwsh app/scripts/identity.ps1 -Release     in the repo: register against app\target\release
#   pwsh .\identity.ps1 -Remove                   unregister
#
# Restart Vijver afterwards: identity is decided when the process starts.
param([switch]$Release, [switch]$Remove)
$ErrorActionPreference = 'Stop'
$publisher = 'CN=VijverDev'
# Identify a checkout by its layout. A damaged portable copy must never
# accidentally target a nearby build directory.
if ((Split-Path $PSScriptRoot -Leaf) -eq 'scripts' -and
    (Test-Path -LiteralPath "$PSScriptRoot\..\Cargo.toml" -PathType Leaf) -and
    !(Test-Path -LiteralPath "$PSScriptRoot\package")) {
    $root = Split-Path $PSScriptRoot -Parent
    $external = Join-Path $root ("target\" + $(if ($Release) { 'release' } else { 'debug' }))
} else {
    $root = $external = $PSScriptRoot
}
$packageDir = Join-Path $root 'package'
function Get-VijverRegistration([string]$Name) {
    Get-AppxPackage -Name $Name | Where-Object {
        $_.Name -eq $Name -and $_.Publisher -eq $publisher -and $_.InstallLocation -and
        [IO.Path]::GetFullPath($_.InstallLocation).TrimEnd('\') -eq $packageDir
    }
}
function Remove-VijverRegistration([string]$Name) {
    foreach ($registration in Get-VijverRegistration $Name) {
        Remove-AppxPackage -Package $registration.PackageFullName
    }
}
if ($Remove) {
    Remove-VijverRegistration 'Vijver'
    Remove-VijverRegistration 'VijverNative'
    'Finished removing notification registrations owned by this folder.'
    return
}

$manifest = Join-Path $packageDir 'AppxManifest.xml'
foreach ($file in @("$external\vijver.exe", $manifest, "$packageDir\logo.png")) {
    if (!(Test-Path -LiteralPath $file -PathType Leaf) -or (Get-Item -LiteralPath $file).Length -eq 0) {
        throw "Missing or empty file $file. Build or reinstall Vijver before registering notifications."
    }
}
[xml]$xml = [IO.File]::ReadAllText($manifest)
$id = $xml.Package.Identity
if ($id.Name -ne 'Vijver' -or $id.Publisher -ne $publisher -or
    $xml.Package.Applications.Application.Executable -ne 'vijver.exe') {
    throw 'Unexpected Vijver package manifest. Check the release files.'
}
# Let Windows validate and replace the registration as one deployment.
# Preemptive removal loses working notifications on deployment failures.
Add-AppxPackage -Register $manifest -ExternalLocation $external
$registered = @(Get-VijverRegistration 'Vijver')
if (!$registered.Count) { throw 'Windows did not register this copy of Vijver. Check for an older installation.' }
Remove-VijverRegistration 'VijverNative'
$registered | Select-Object PackageFullName, InstallLocation
'Registered. Restart Vijver to pick up the identity.'
