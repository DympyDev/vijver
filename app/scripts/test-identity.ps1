# AppX stand-ins are scoped to this test. Never register or remove a real package.
$ErrorActionPreference = 'Stop'
$root = Join-Path ([IO.Path]::GetTempPath()) ('vijver-identity-' + [guid]::NewGuid().ToString('N'))
$dir = Join-Path $root 'package'
$null = New-Item -ItemType Directory -Path $dir
$scriptFile = Join-Path $root 'identity.ps1'
$manifest = Join-Path $dir 'AppxManifest.xml'
$events = [Collections.Generic.List[string]]::new()
$state = @{ Fail = $false; Visible = $true }
function Get-AppxPackage([string]$Name) {
    if (!$state.Visible) { return }
    foreach ($case in 'own','other-copy','other-publisher') {
        [pscustomobject]@{
            Name = $Name
            Publisher = if ($case -eq 'other-publisher') { 'CN=Unrelated' } else { 'CN=VijverDev' }
            InstallLocation = if ($case -eq 'other-copy') { "$dir-other" } else { $dir }
            PackageFullName = "$Name-$case"
        }
    }
}
function Add-AppxPackage([string]$Register, [string]$ExternalLocation) {
    if ($Register -ne $manifest -or $ExternalLocation -ne $root) { throw 'Wrong deployment target' }
    $events.Add('register')
    if ($state.Fail) { throw 'Simulated deployment failure' }
}
function Remove-AppxPackage([string]$Package) { $events.Add("remove $Package") }
function Assert-RegistrationFailure([string]$Reason, [string]$ExpectedEvents) {
    $events.Clear()
    $errorText = ''
    try { $null = & $scriptFile } catch { $errorText = $_.Exception.Message }
    if ($errorText -notlike "*$Reason*" -or ($events -join ',') -ne $ExpectedEvents) {
        throw "Expected $Reason with [$ExpectedEvents]. Received $errorText with [$events]"
    }
}
try {
    Copy-Item -LiteralPath "$PSScriptRoot\identity.ps1" -Destination $scriptFile
    Assert-RegistrationFailure 'vijver.exe' ''
    Set-Content -LiteralPath "$root\vijver.exe" -Value fixture
    Assert-RegistrationFailure 'AppxManifest.xml' ''
    Copy-Item -LiteralPath "$PSScriptRoot\..\package\AppxManifest.xml" -Destination $manifest
    Assert-RegistrationFailure 'logo.png' ''
    Set-Content -LiteralPath "$dir\logo.png" -Value fixture
    $xml = [IO.File]::ReadAllText($manifest)
    [IO.File]::WriteAllText($manifest, $xml.Replace('CN=VijverDev','CN=Other'))
    Assert-RegistrationFailure 'Unexpected' ''
    [IO.File]::WriteAllText($manifest, $xml)
    $state.Fail = $true
    Assert-RegistrationFailure 'Simulated deployment failure' 'register'
    $state.Fail = $false
    $state.Visible = $false
    Assert-RegistrationFailure 'did not register' 'register'
    $state.Visible = $true
    $events.Clear()
    $null = & $scriptFile
    if (($events -join ',') -ne 'register,remove VijverNative-own') { throw "Unsafe replacement order $events" }
    $events.Clear()
    [IO.File]::Delete("$root\vijver.exe")
    $null = & $scriptFile -Remove
    if (($events -join ',') -ne 'remove Vijver-own,remove VijverNative-own') { throw "Unsafe removal $events" }
    'Notification identity preflight, deployment failure, replacement and scoped removal passed'
} finally {
    foreach ($path in @($scriptFile, "$root\vijver.exe", $manifest, "$dir\logo.png")) { [IO.File]::Delete($path) }
    [IO.Directory]::Delete($dir)
    [IO.Directory]::Delete($root)
}
