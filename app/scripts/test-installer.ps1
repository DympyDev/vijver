# Default to administrative extraction. Use -Install on a disposable account.
param([Parameter(Mandatory)][string]$Msi, [string]$PreviousMsi, [switch]$Install)
$ErrorActionPreference = 'Stop'

$upgradeCode = '{8531828F-F855-43BD-97CA-9F6725BC61C0}'
function Test-VijverMsiTables([string]$Path, [version]$Version) {
    $installer = New-Object -ComObject WindowsInstaller.Installer
    $db = $installer.OpenDatabase($Path, 0)
    $tables = @{}
    foreach ($table in @('Property', 'Upgrade', 'LaunchCondition', 'InstallExecuteSequence', 'CustomAction')) {
        $view = $db.OpenView("SELECT * FROM $table")
        $null = $view.Execute()
        $tables[$table] = @{}
        while ($record = $view.Fetch()) {
            $key = if ($table -eq 'Upgrade') { $record.StringData(7) } else { $record.StringData(1) }
            $tables[$table][$key] = $record
        }
        $null = $view.Close()
    }
    $product = $tables.Property
    $upgrade = $tables.Upgrade.WIX_UPGRADE_DETECTED
    $downgrade = $tables.Upgrade.WIX_DOWNGRADE_DETECTED
    if ($product.UpgradeCode.StringData(2) -ne $upgradeCode -or $product.ProductVersion.StringData(2) -ne $Version.ToString() -or
        $upgrade.StringData(1) -ne $upgradeCode -or $upgrade.StringData(3) -ne $Version.ToString() -or
        $downgrade.StringData(1) -ne $upgradeCode -or $downgrade.StringData(2) -ne $Version.ToString() -or
        !([int]$downgrade.StringData(5) -band 2) -or !$tables.LaunchCondition['NOT WIX_DOWNGRADE_DETECTED']) {
        throw "Incorrect MSI upgrade or downgrade rules in $Path"
    }
    $sequence = $tables.InstallExecuteSequence
    $cleanup = $sequence.CleanOwnedEntries
    if (!$sequence.RemoveExistingProducts -or
        [int]$sequence.RemoveExistingProducts.StringData(3) -le [int]$sequence.InstallInitialize.StringData(3) -or
        [int]$sequence.RemoveExistingProducts.StringData(3) -ge [int]$sequence.InstallFinalize.StringData(3) -or
        $cleanup.StringData(2) -ne 'REMOVE="ALL" AND NOT UPGRADINGPRODUCTCODE' -or
        [int]$cleanup.StringData(3) -ge [int]$sequence.RemoveFiles.StringData(3) -or
        $tables.CustomAction.CleanOwnedEntries.StringData(4) -ne '--uninstall-cleanup') {
        throw "Cleanup must run only on removal and before removing the executable in $Path"
    }
    $product.ProductCode.StringData(2)
}

function Get-VijverBuild([string]$Path) {
    $file = Get-Item -LiteralPath $Path
    $checksum = (Get-Content -LiteralPath "$($file.FullName).sha256" -Raw).Split(' ')[0]
    if ((Get-FileHash -LiteralPath $file.FullName).Hash -ne $checksum) { throw "MSI checksum mismatch for $Path" }
    if ($file.BaseName -notmatch '^vijver-(\d+\.\d+\.\d+)-windows-x64$') { throw "Unexpected MSI name $Path" }
    $version = [version]$Matches[1]
    $stage = Join-Path $file.DirectoryName $file.BaseName
    if (!(Test-Path -LiteralPath "$stage\vijver.exe" -PathType Leaf)) { throw "Missing staging folder $stage" }
    $readme = Get-Content -LiteralPath "$stage\README.txt" -Raw
    foreach ($term in @('SHA-256', '--safe-mode', 'identity.ps1 -Remove', 'Installed apps')) {
        if (!$readme.Contains($term)) { throw "Missing packaged guidance for $term" }
    }
    if ($readme -match 'Run anyway') { throw 'Packaged guidance should not bypass SmartScreen' }
    $code = Test-VijverMsiTables $file.FullName $version
    [pscustomobject]@{ File = $file.FullName; Folder = $stage; Version = $version; Product = $code }
}

$current = Get-VijverBuild $Msi
$previous = if ($PreviousMsi) { Get-VijverBuild $PreviousMsi }
if ($previous -and $previous.Version -ge $current.Version) { throw 'PreviousMsi must have a lower version' }
if ($previous -and $previous.Product -eq $current.Product) { throw 'A major upgrade needs a new product code' }
$work = Join-Path (Split-Path $current.File) ("installer-test-" + [guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $work

function Invoke-VijverMsi($Build, [string]$Action, [string]$Extra = '', [switch]$Downgrade) {
    $log = Join-Path $work "$($Build.Version)-$Action-$Downgrade.log"
    $argsList = @("/$Action", ('"{0}"' -f $Build.File), '/qn', '/norestart', '/l*v', ('"{0}"' -f $log))
    if ($Extra) { $argsList += $Extra }
    $result = Start-Process msiexec.exe -ArgumentList $argsList -WindowStyle Hidden -PassThru -Wait
    if ($Downgrade) {
        if ($result.ExitCode -ne 1603 -or !(Select-String -LiteralPath $log -SimpleMatch 'A newer version of Vijver is already installed.')) {
            throw "Expected a blocked downgrade, got $($result.ExitCode). See $log"
        }
    } elseif ($result.ExitCode -ne 0) { throw "msiexec /$Action failed ($($result.ExitCode)). See $log" }
}

function Assert-VijverFiles($Build, [string]$Folder) {
    foreach ($source in Get-ChildItem -LiteralPath $Build.Folder -File -Recurse) {
        $relative = [IO.Path]::GetRelativePath($Build.Folder, $source.FullName)
        $dest = Join-Path $Folder $relative
        if ((Get-FileHash -LiteralPath $dest).Hash -ne (Get-FileHash -LiteralPath $source.FullName).Hash) {
            throw "Incorrect installer payload for $relative"
        }
    }
    if (!(Test-Path -LiteralPath (Join-Path $Folder 'installer.txt'))) { throw 'Missing MSI update marker' }
}

# Query Windows Installer directly. Per-user products do not always appear in
# the same registry view as the process running this test.
if (!('VijverTest.Msi' -as [type])) {
    Add-Type -Namespace VijverTest -Name Msi -MemberDefinition '
        [System.Runtime.InteropServices.DllImport("msi.dll", CharSet=System.Runtime.InteropServices.CharSet.Unicode)]
        public static extern uint MsiEnumRelatedProducts(string upgrade, uint reserved, uint index, System.Text.StringBuilder product);
        [System.Runtime.InteropServices.DllImport("msi.dll", CharSet=System.Runtime.InteropServices.CharSet.Unicode)]
        public static extern uint MsiGetProductInfo(string product, string key, System.Text.StringBuilder value, ref uint length);'
}
function Get-VijverProduct {
    for ($i=0; ; $i++) {
        $product = [Text.StringBuilder]::new(39)
        $rc = [VijverTest.Msi]::MsiEnumRelatedProducts($upgradeCode, 0, $i, $product)
        if ($rc -eq 259) { break }
        if ($rc) { throw "Product enumeration failed ($rc)" }
        $version = [Text.StringBuilder]::new(64)
        $length = [uint32]$version.Capacity
        $rc = [VijverTest.Msi]::MsiGetProductInfo($product.ToString(), 'VersionString', $version, [ref]$length)
        if ($rc) { throw "Product lookup failed ($rc)" }
        [pscustomobject]@{ DisplayVersion = $version.ToString(); Product = $product.ToString() }
    }
}

# Use the embedded worker with a stand-in shell. The normal test cannot
# install anything. Only the disposable-account upgrade uses real msiexec.
function Test-VijverUpdateWorker($Build, [ValidateSet('Failure','Success','Upgrade')][string]$Mode) {
    . "$PSScriptRoot\..\src\services\msi-update.ps1"
    $target = Join-Path $work 'test shell\vijver.exe'
    $fixture = [pscustomobject]@{
        MainModule = @{ FileName = $target }
        HasExited = $false
        Restart = $null
        Called = $false
    }
    $fixture | Add-Member -MemberType ScriptMethod -Name WaitForExit -Value {
        if (!(Test-Path -LiteralPath (Join-Path $stage 'ready'))) { throw 'Installer started before the handoff' }
        $this.HasExited = $true
        return $true
    }
    function Get-VijverParent { $fixture }
    function Start-VijverShell($Exe, $Updated) {
        if ($Exe -ne $target -or !$fixture.HasExited) { throw 'Incorrect restart target or order' }
        $fixture.Restart = $Updated
    }
    function Show-VijverFailure($Message) { throw $Message }
    if ($Mode -ne 'Upgrade') {
        function Install-VijverMsi($Path) {
            if (!$fixture.HasExited -or !(Test-Path -LiteralPath $Path)) { throw 'Incorrect installer handoff' }
            $fixture.Called = $true
            if ($Mode -eq 'Failure') { return 1603 }
            return 0
        }
        function Get-VijverInstalledVersion($Installer, $Product) {
            if (!$fixture.Called -or $Product -isnot [string] -or $Product -ne $Build.Product) { throw 'Incorrect installed product lookup' }
            $Build.Version.ToString()
        }
    }
    $stage = Join-Path $work "worker $Mode"
    $null = New-Item -ItemType Directory -Path $stage
    $file = Join-Path $stage 'download.msi'
    Copy-Item -LiteralPath $Build.File -Destination $file
    $hash = (Get-FileHash -LiteralPath $file).Hash
    $report = Join-Path $work "recovery-$Mode.txt"
    if ($Mode -eq 'Failure') {
        try {
            Invoke-VijverMsiUpdate $file 'invalid' $hash $report
            throw 'Accepted an unexpected MSI version'
        } catch {
            if ($_.Exception.Message -notlike '*does not match the offered*') { throw }
        }
        if ($fixture.HasExited -or $fixture.Called) { throw 'Rejected upgrade stopped the shell' }
        [IO.File]::Delete((Join-Path $stage 'error.txt'))
    }
    Invoke-VijverMsiUpdate $file $Build.Version.ToString() $hash $report
    if (Test-Path -LiteralPath $stage) { throw 'Staged update was not cleaned up' }
    if ($Mode -ne 'Failure') {
        if ($fixture.Restart -ne $true -or (Test-Path -LiteralPath $report)) {
            throw "Upgrade did not restart successfully. Check $report"
        }
    } elseif (!$fixture.Called -or $fixture.Restart -ne $false -or [IO.File]::ReadAllText($report) -notmatch '1603') {
        throw 'Failed MSI should report its error and restart without announcing success'
    }
}

Test-VijverUpdateWorker $current Failure
Test-VijverUpdateWorker $current Success
Write-Output 'MSI version validation, shutdown, failure recovery and successful restart requests passed'
if (!$Install) {
    $before = @(Get-VijverProduct | Select-Object -ExpandProperty Product | Sort-Object)
    foreach ($build in @($previous, $current)) {
        if (!$build) { continue }
        $image = Join-Path $work "image-$($build.Version)"
        Invoke-VijverMsi $build 'a' ('TARGETDIR="{0}"' -f $image)
        $exe = @(Get-ChildItem -LiteralPath $image -Recurse -File -Filter vijver.exe)
        if ($exe.Count -ne 1) { throw 'Expected one Vijver executable' }
        Assert-VijverFiles $build $exe[0].DirectoryName
    }
    $after = @(Get-VijverProduct | Select-Object -ExpandProperty Product | Sort-Object)
    if (($before -join ',') -ne ($after -join ',')) {throw 'Administrative extraction changed installed products'}
    Write-Output 'MSI upgrade tables, removal sequencing, extraction and payload hashes passed'
    return
}

$folder = Join-Path $env:LOCALAPPDATA 'Programs\Vijver Desktop'
$entry = 'HKCU:\Software\Vijver\Installer'
$shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'Vijver.lnk'
$sentinel = Join-Path $folder 'unrelated.txt'
function Assert-VijverInstalled($Build) {
    Assert-VijverFiles $Build $folder
    $products = @(Get-VijverProduct)
    if ($products.Count -ne 1 -or $products[0].Product -ne $Build.Product -or [version]$products[0].DisplayVersion -ne $Build.Version) {
        throw "Expected just one installed product at $($Build.Version)"
    }
    $target = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut).TargetPath
    if ($target -ne "$folder\vijver.exe" -or (Get-ItemPropertyValue -LiteralPath $entry -Name Path).TrimEnd('\') -ne $folder) {
        throw 'Incorrect Start shortcut or installation record'
    }
}
foreach ($path in @($folder, $entry, $shortcut)) {
    if (Test-Path -LiteralPath $path) { throw "A clean test account is required. Found $path" }
}
if (Get-VijverProduct) { throw 'A clean test account is required. Vijver already installed.' }
$first = if ($previous) { $previous } else { $current }
Invoke-VijverMsi $first 'i'
try {
    Assert-VijverInstalled $first
    'preserve' | Set-Content -LiteralPath $sentinel
    if ($previous) {
        Test-VijverUpdateWorker $current Upgrade
        Assert-VijverInstalled $current
        Invoke-VijverMsi $previous 'i' -Downgrade
        Assert-VijverInstalled $current
        Write-Output 'Major upgrade and blocked downgrade passed'
    }
} finally {
    # If an assertion failed, uninstall whichever of the two test builds remains.
    foreach ($build in @($current, $previous)) {
        if ($build -and (Get-VijverProduct | Where-Object { $_.Product -eq $build.Product })) {
            Invoke-VijverMsi $build 'x'
        }
    }
}
if (Get-VijverProduct) { throw 'Uninstall left a product registration' }
if ((Get-Content -LiteralPath $sentinel) -ne 'preserve') { throw 'Uninstall removed an unrelated file' }
foreach ($path in @($shortcut, $entry)) {
    if (Test-Path -LiteralPath $path) { throw "Uninstall left $path" }
}
[IO.File]::Delete($sentinel)
# Nonrecursive deletion also catches any unexpected files or empty subfolders.
[IO.Directory]::Delete($folder)
Write-Output 'Per-user install and uninstall passed'
