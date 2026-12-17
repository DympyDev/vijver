# Default to administrative extraction only. -Install exercises the real
# per-user install and removal on a clean Windows CI account.
param([Parameter(Mandatory)][string]$Msi, [switch]$Install)
$ErrorActionPreference = 'Stop'
$file = Get-Item -LiteralPath $Msi
$checksum = (Get-Content -LiteralPath "$($file.FullName).sha256" -Raw).Split(' ')[0]
if ((Get-FileHash -LiteralPath $file.FullName).Hash -ne $checksum) { throw 'MSI checksum mismatch' }
$stage = Join-Path $file.DirectoryName $file.BaseName
$work = Join-Path $file.DirectoryName ("installer-test-" + [guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $work

function Invoke-VijverMsi([string]$Action, [string]$Extra = '') {
    $argsList = @("/$Action", ('"{0}"' -f $file.FullName), '/qn', '/norestart', '/l*v', ('"{0}\{1}.log"' -f $work,$Action))
    if ($Extra) { $argsList += $Extra }
    $result = Start-Process msiexec.exe -ArgumentList $argsList -WindowStyle Hidden -PassThru -Wait
    if ($result.ExitCode -ne 0) { throw "msiexec /$Action failed ($($result.ExitCode)). See $work\$Action.log" }
}

function Assert-VijverFiles([string]$Folder) {
    foreach ($source in Get-ChildItem -LiteralPath $stage -File -Recurse) {
        $relative = [IO.Path]::GetRelativePath($stage, $source.FullName)
        $dest = Join-Path $Folder $relative
        if ((Get-FileHash -LiteralPath $dest).Hash -ne (Get-FileHash -LiteralPath $source.FullName).Hash) {
            throw "Incorrect installer payload for $relative"
        }
    }
    if (!(Test-Path -LiteralPath (Join-Path $Folder 'installer.txt'))) { throw 'Missing MSI update marker' }
}

if (!$Install) {
    Invoke-VijverMsi 'a' ('TARGETDIR="{0}\image"' -f $work)
    $exe = @(Get-ChildItem -LiteralPath "$work\image" -Recurse -File -Filter vijver.exe)
    if ($exe.Count -ne 1) { throw 'Expected one Vijver executable' }
    Assert-VijverFiles $exe[0].DirectoryName
    Write-Output 'MSI extraction and payload hashes passed'
    return
}

$folder = Join-Path $env:LOCALAPPDATA 'Programs\Vijver Desktop'
$entry = 'HKCU:\Software\Vijver\Installer'
$shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'Vijver.lnk'
foreach ($path in @($folder, $entry, $shortcut)) {
    if (Test-Path -LiteralPath $path) { throw "A clean test account is required. Found $path" }
}
Invoke-VijverMsi 'i'
try {
    Assert-VijverFiles $folder
    if (!(Test-Path -LiteralPath $shortcut) -or !(Test-Path -LiteralPath $entry)) { throw 'Missing Start shortcut or installation record' }
    $sentinel = Join-Path $folder 'unrelated.txt'
    'preserve' | Set-Content -LiteralPath $sentinel
} finally {
    Invoke-VijverMsi 'x'
}
if ((Get-Content -LiteralPath $sentinel) -ne 'preserve') { throw 'Uninstall removed an unrelated file' }
foreach ($path in @("$folder\vijver.exe", "$folder\vijver.com", "$folder\installer.txt", $shortcut, $entry)) {
    if (Test-Path -LiteralPath $path) { throw "Uninstall left $path" }
}
[IO.File]::Delete($sentinel)
[IO.Directory]::Delete($folder)
Write-Output 'Per-user install and uninstall passed'
