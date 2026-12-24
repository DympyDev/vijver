# Packs a release from app\target\release: dist\vijver-<version>-windows-x64.zip and
# its .sha256, with vijver.exe, vijver.com (its command-line face, src/console.rs), the sparse package and identity.ps1 (for the
# notification features), a short read-me and the licences. The release workflow
# (.github/workflows/release.yml) runs it after `cargo build --release`; it runs the same
# locally.
#
#   pwsh app/scripts/package.ps1                 version from Cargo.toml
#   pwsh app/scripts/package.ps1 -Version 0.2.0
param([ValidatePattern('^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$')][string]$Version, [switch]$TestBuild)
$ErrorActionPreference = 'Stop'
$app = Split-Path $PSScriptRoot -Parent
$repo = Split-Path $app -Parent
if (-not $Version) {
    $Version = (Select-String -Path "$app\Cargo.toml" -Pattern '^version = "([^"]+)"').Matches[0].Groups[1].Value
}
$build = if ($TestBuild) { 'debug' } else { 'release' }
$exe = "$app\target\$build\vijver.exe"
if (-not (Test-Path $exe)) { throw "No ${exe}: run cargo build --release first." }
$console = "$app\target\$build\vijver-console.exe"
if (-not (Test-Path $console)) { throw "No ${console}: run cargo build --release first." }

$name = "vijver-$Version-windows-x64"
$dist = if ($TestBuild) { "$app\target\test-package" } else { "$repo\dist" }
$stage = "$dist\$name"
if (Test-Path -LiteralPath $stage) {
    $item = Get-Item -LiteralPath $stage -Force
    if (!$item.PSIsContainer -or $item.LinkType -or $item.Parent.FullName -ne [IO.Path]::GetFullPath($dist)) {
        throw "Unexpected staging directory $stage"
    }
    Remove-Item -LiteralPath $item.FullName -Recurse -Force
}
New-Item -ItemType Directory -Force "$stage\package", "$stage\licenses" | Out-Null

Copy-Item $exe $stage
# A terminal runs vijver.com for "vijver …" (.COM comes before .EXE): it waits for vijver.exe.
Copy-Item $console "$stage\vijver.com"
Copy-Item "$app\package\AppxManifest.xml", "$app\package\logo.png" "$stage\package"
Copy-Item "$app\scripts\identity.ps1" $stage
Copy-Item "$repo\LICENSE" "$stage\LICENSE.txt"
Copy-Item "$repo\third_party\pond-interface\LICENSE" "$stage\licenses\pond-interface.txt"
Copy-Item "$app\assets\icons\LICENSE" "$stage\licenses\phosphor-icons.txt"
Copy-Item "$app\assets\fonts\OFL.txt" "$stage\licenses\fonts-ofl.txt"
@"
Vijver $Version

Windows 11 x64

These downloads are unsigned. Download the MSI or ZIP from the project's GitHub
release and compare its SHA-256 with the matching .sha256 file before use.
Run Get-FileHash -Algorithm SHA256 on the downloaded file in PowerShell.
Stop if the hashes differ or you are unsure of the source.

MSI users can start Vijver from Start.
Portable users can extract the ZIP to a permanent folder and run vijver.exe.
In either edition, use Settings > Information to check for updates and install
them. Vijver verifies the download and restarts. MSI installations receive
stable releases through Windows Installer. You can also run a newer MSI manually.
Open Settings > System to start at sign-in or add the command line to PATH.

Switching from portable to MSI
Quit the portable copy and leave its notification registration in place.
Install the MSI under the same Windows account and open Vijver from Start.
Vijver reuses your settings and widgets. Review backend widgets in Settings >
Sidebar. Vijver tries to move any existing notification registration and may
restart once. Check Settings > Information > Diagnostics for problems and to review an old
portable PATH entry before removing it.

Optional notifications
Quit Vijver, turn on Developer Mode and run pwsh .\identity.ps1 in this folder.
Restart Vijver and allow notification access. Other features work without it.
Only when moving between portable folders, run pwsh .\identity.ps1 -Remove
before the move, then register again from the new folder.

Recovery
Run .\vijver.exe --safe-mode to check config.toml, restore a backup or export
a diagnostic report. Settings and backups are in %APPDATA%\vijver.
In the running shell, open Settings > Information > Diagnostics.

Removal
Quit Vijver. For the MSI, use Windows Settings > Apps > Installed apps.
The uninstaller attempts to remove this copy's notification registration.
For a portable copy, run pwsh .\identity.ps1 -Remove before deleting the folder.
Settings, backups and widgets remain in your user profile.

Guide and troubleshooting at https://vijver-shell.app/start/install/
See LICENSE.txt and the licenses folder for licensing information.
"@ | Set-Content "$stage\README.txt" -Encoding utf8

$zip = "$dist\$name.zip"
if (Test-Path $zip) { Remove-Item $zip }
Compress-Archive -Path "$stage\*" -DestinationPath $zip
$hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
"$hash  $name.zip" | Set-Content "$zip.sha256" -Encoding ascii
Get-Item $zip, "$zip.sha256" | Select-Object Name, Length
