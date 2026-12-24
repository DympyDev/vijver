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
    if ($state.Migration) {
        if ($Name -eq $state.Name) {
            # A stale sparse package can have no resolvable InstallLocation.
            [pscustomobject]@{ Name = $Name; Publisher = $state.Publisher; InstallLocation = '' }
        }
        return
    }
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
function Test-VijverMigration {
    . "$PSScriptRoot\..\src\services\msi-migration.ps1"
    $state.Migration = $true
    $state.Name = 'Vijver'
    $state.Publisher = 'CN=VijverDev'
    $parent = [pscustomobject]@{ Closed = $true; Id = $PID; MainModule = @{ FileName = "$root\vijver.exe" } }
    function Get-ItemPropertyValue($LiteralPath, $Name) {
        if ($LiteralPath -ne 'HKCU:\Software\Vijver\Installer' -or $Name -ne 'Path') { throw 'Wrong installer key' }
        return $state.Installed
    }
    $parent | Add-Member -MemberType ScriptMethod -Name WaitForExit -Value {
        $events.Add('wait')
        $this.Closed
    }
    function Show-VijverRestartFailure { $events.Add('restart-error') }
    function Start-Process($FilePath, $WorkingDirectory, $ArgumentList) {
        if ($state.BlockRestart) { throw 'Simulated restart failure' }
        if ($FilePath -ne "$root\vijver.exe" -or $WorkingDirectory -ne $root) { throw 'Wrong relaunch target' }
        if ($ArgumentList -eq '--after-msi-migration') { $events.Add('restart') }
        elseif ($ArgumentList -match '^--after-msi-migration [A-F0-9]{8}$') { $events.Add('failed') }
        else { throw 'Unguarded relaunch' }
    }
    function Assert-Migration([string]$Expected) {
        $events.Clear()
        Complete-VijverMigration $parent "$root\vijver.exe"
        if (($events -join ',') -ne $Expected) { throw "Expected $Expected, got $events" }
    }
    Assert-Migration 'wait,failed' # No installer marker
    Set-Content -LiteralPath "$root\installer.txt" -Value fixture
    $ready = [Threading.EventWaitHandle]::new($false, 'AutoReset', "Local\VijverIdentity-$PID")
    try {
        $events.Clear()
        $state.Installed = "$root-other"
        try { Invoke-VijverMigration $parent; throw 'Accepted another installation' }
        catch { if ($_.Exception.Message -ne 'Unexpected installation path.') { throw } }
        if ($ready.WaitOne(0) -or $events.Count) { throw 'Signalled a mismatched installation' }
        $state.Installed = "$root\"
        Invoke-VijverMigration $parent
        if (!$ready.WaitOne(0) -or ($events -join ',') -ne 'wait,register,restart') { throw 'MSI handoff failed' }
    } finally { $ready.Dispose() }
    $state.Name = 'VijverNative'
    Assert-Migration 'wait,register,restart'
    $state.BlockRestart = $true
    Assert-Migration 'wait,register,restart-error'
    $state.BlockRestart = $false
    $state.Fail = $true
    Assert-Migration 'wait,register,failed'
    $state.Fail = $false
    $state.Publisher = 'CN=Other'
    Assert-Migration 'wait,failed'
    $state.Visible = $false
    Assert-Migration 'wait,failed'
    $parent.Closed = $false
    Assert-Migration 'wait'
    $state.Migration = $false
    $state.Visible = $true
    'MSI migration checks passed with simulated registrations and restart'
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
    Test-VijverMigration
    $events.Clear()
    [IO.File]::Delete("$root\vijver.exe")
    $null = & $scriptFile -Remove
    if (($events -join ',') -ne 'remove Vijver-own,remove VijverNative-own') { throw "Unsafe removal $events" }
    'Notification identity preflight, deployment failure, replacement and scoped removal passed'
} finally {
    foreach ($path in @($scriptFile, "$root\vijver.exe", "$root\installer.txt", $manifest, "$dir\logo.png")) { [IO.File]::Delete($path) }
    [IO.Directory]::Delete($dir)
    [IO.Directory]::Delete($root)
}
