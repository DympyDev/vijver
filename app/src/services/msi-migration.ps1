# Windows determines package identity when a process starts. Run in the
# inbox Windows PowerShell, outside Vijver, and relaunch even on failure.
function Register-ExistingVijverIdentity($Root) {
    $manifest = [IO.Path]::Combine($Root, 'package', 'AppxManifest.xml')
    foreach ($file in @('installer.txt', 'vijver.exe', 'package\logo.png', 'package\AppxManifest.xml')) {
        $item = Get-Item -LiteralPath ([IO.Path]::Combine($Root, $file)) -ErrorAction Stop
        if ($item.PSIsContainer -or !$item.Length) { throw 'Incomplete MSI installation.' }
    }
    [xml]$xml = [IO.File]::ReadAllText($manifest)
    if ($xml.Package.Identity.Name -ne 'Vijver' -or $xml.Package.Identity.Publisher -ne 'CN=VijverDev' -or
        $xml.Package.Applications.Application.Executable -ne 'vijver.exe') {
        throw 'Unexpected Vijver package manifest.'
    }
    # Recheck after the old process exits. Never re-enable a registration
    # the user has just removed, or remove one before a deploy succeeds.
    foreach ($name in 'Vijver','VijverNative') {
        $existing = Get-AppxPackage -Name $name -ErrorAction Stop | Where-Object {
            $_.Publisher -eq 'CN=VijverDev' -and $_.Name -eq $name
        }
        if ($existing) {
            Add-AppxPackage -Register $manifest -ExternalLocation $Root -ErrorAction Stop
            return
        }
    }
    throw 'No existing Vijver notification package.'
}

function Show-VijverRestartFailure {
    Add-Type -AssemblyName System.Windows.Forms
    $null = [Windows.Forms.MessageBox]::Show('Vijver could not restart. Open it from Start and check Diagnostics.', 'Vijver')
}

function Complete-VijverMigration($Parent, $Exe) {
    if (!$Parent.WaitForExit(30000)) { return }
    $root = [IO.Path]::GetDirectoryName($Exe)
    $arguments = '--after-msi-migration'
    try {
        Register-ExistingVijverIdentity $root
    } catch {
        # Pass only the numeric failure code. Deployment errors may contain
        # paths or arbitrary text that does not belong on a command line.
        $arguments += ' {0:X8}' -f $_.Exception.HResult
    }
    # Verify both paths in a fresh process. The flag prevents a restart loop.
    try {
        Start-Process -FilePath $Exe -WorkingDirectory $root -ArgumentList $arguments -ErrorAction Stop
    } catch {
        Show-VijverRestartFailure
    }
}

function Invoke-VijverMigration($Parent) {
    $ErrorActionPreference = 'Stop'
    $exe = $Parent.MainModule.FileName
    $root = Get-ItemPropertyValue -LiteralPath 'HKCU:\Software\Vijver\Installer' -Name Path
    if (!$root -or $exe -ne [IO.Path]::Combine($root, 'vijver.exe')) { throw 'Unexpected installation path.' }
    $event = [Threading.EventWaitHandle]::OpenExisting(('Local\VijverIdentity-{0}' -f $Parent.Id))
    try { $null = $event.Set() } finally { $event.Dispose() }
    Complete-VijverMigration $Parent $exe
}
