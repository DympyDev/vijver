# Embedded by self_update.rs and run by Windows PowerShell, outside the
# installation. Never accept a command line or restart target from the feed.
function Get-VijverMsiProduct($Installer, $Path, $Version) {
    $db = $Installer.OpenDatabase($Path, 0)
    $view = $null
    try {
        $view = $db.OpenView('SELECT * FROM Property')
        # COM methods can emit nulls into the pipeline. Return only the product code.
        $null = $view.Execute()
        $properties = @{}
        while ($record = $view.Fetch()) {
            try { $properties[$record.StringData(1)] = $record.StringData(2) }
            finally { $null = [Runtime.InteropServices.Marshal]::FinalReleaseComObject($record) }
        }
        $null = $view.Close()
        if ($properties.UpgradeCode -ne '{8531828F-F855-43BD-97CA-9F6725BC61C0}' -or
            $properties.ProductVersion -ne $Version -or !$properties.ProductCode) {
            throw 'The downloaded MSI does not match the offered Vijver release.'
        }
        return $properties.ProductCode
    } finally {
        # Closing the query alone leaves a reference to the package on disk.
        if ($view) { $null = [Runtime.InteropServices.Marshal]::FinalReleaseComObject($view) }
        $null = [Runtime.InteropServices.Marshal]::FinalReleaseComObject($db)
    }
}

function Install-VijverMsi($Path) {
    $arguments = '/i "{0}" /qn /norestart' -f $Path
    $process = Start-Process -FilePath "$env:SystemRoot\System32\msiexec.exe" -ArgumentList $arguments -WindowStyle Hidden -PassThru -Wait
    return $process.ExitCode
}

function Get-VijverInstalledVersion($Installer, $Product) {
    $Installer.ProductInfo($Product, 'VersionString')
}

function Start-VijverShell($Exe, $Updated) {
    $options = @{ FilePath = $Exe; WorkingDirectory = [IO.Path]::GetDirectoryName($Exe); PassThru = $true }
    if ($Updated) { $options.ArgumentList = 'after-update 0' }
    $shell = Start-Process @options
    if ($shell.WaitForExit(3000) -and $shell.ExitCode -ne 0) {
        throw ('Vijver exited during startup ({0}).' -f $shell.ExitCode)
    }
}

function Show-VijverFailure($Message) {
    Add-Type -AssemblyName System.Windows.Forms
    $null = [Windows.Forms.MessageBox]::Show($Message, 'Vijver update')
}

function Get-VijverParent {
    $parent = [Diagnostics.Process]::GetProcessById([int]$env:VIJVER_MSI_PARENT)
    $installed = Get-ItemPropertyValue -LiteralPath 'HKCU:\Software\Vijver\Installer' -Name Path
    if (!$installed -or $parent.MainModule.FileName -ne [IO.Path]::Combine($installed, 'vijver.exe')) {
        throw 'This copy does not match the Windows Installer registration.'
    }
    return $parent
}

function Invoke-VijverMsiUpdate($Msi, $Version, $Hash, $Report) {
    $ErrorActionPreference = 'Stop'
    $dir = [IO.Path]::GetDirectoryName($msi)
    $ready = [IO.Path]::Combine($dir, 'ready')
    $lock = $null
    # Before signalling readiness the shell owns cleanup and displays any failure.
    try {
        # Keep a read lock across validation, shell shutdown and installation.
        $lock = [IO.File]::Open($msi, 'Open', 'Read', 'Read')
        $sha = [Security.Cryptography.SHA256]::Create()
        try { $actual = [BitConverter]::ToString($sha.ComputeHash($lock)).Replace('-', '') }
        finally { $sha.Dispose() }
        if ($actual -ne $Hash) {
            throw 'The MSI changed after download.'
        }
        $parent = Get-VijverParent
        $exe = $parent.MainModule.FileName
        $installer = New-Object -ComObject WindowsInstaller.Installer
        $product = Get-VijverMsiProduct $installer $msi $Version
        [IO.File]::WriteAllText($ready, 'ready')
    } catch {
        if ($lock) { $lock.Dispose() }
        [IO.File]::WriteAllText([IO.Path]::Combine($dir, 'error.txt'), $_.Exception.Message)
        throw
    }

    $updated = $false
    $problem = $null
    try {
        if (!$parent.WaitForExit(30000)) {
            throw 'Vijver did not close in time. No installation was attempted.'
        }
        $code = Install-VijverMsi $msi
        if ($code -eq 3010 -or $code -eq 1641) {
            $problem = 'Windows Installer needs a Windows restart to finish updating Vijver.'
        } elseif ($code -ne 0) {
            throw ('Windows Installer returned {0}. Try the update again or run the MSI manually.' -f $code)
        } elseif ((Get-VijverInstalledVersion $installer $product) -ne $Version) {
            throw 'Windows Installer could not confirm the requested Vijver version.'
        } else {
            $updated = $true
        }
    } catch {
        $problem = $_.Exception.Message
    } finally {
        $lock.Dispose()
        # Only remove files from this download, never other pending updates.
        try {
            [IO.File]::Delete($msi)
            [IO.File]::Delete($ready)
            [IO.Directory]::Delete($dir)
        } catch { Write-Warning $_.Exception.Message }
    }

    if ($problem) {
        try { [IO.File]::WriteAllText($report, $problem) } catch { Show-VijverFailure $problem }
    }
    if (!$parent.HasExited) { Show-VijverFailure $problem; return }
    try {
        # On error relaunch what Windows Installer left in place, without a
        # success announcement. Never replace or restore MSI files by hand.
        Start-VijverShell $exe $updated
    } catch {
        $message = ('{0} {1} Open Vijver from Start or run the latest MSI to repair it.' -f $problem, $_.Exception.Message).Trim()
        try { [IO.File]::WriteAllText($report, $message) } catch { }
        Show-VijverFailure $message
        throw
    }
}
