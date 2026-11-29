# Packs a release from native\target\release: dist\vijver-<version>-windows-x64.zip and
# its .sha256, with vijver-rs.exe, the sparse package and identity.ps1 (for the
# notification features), a short read-me and the licences. The release workflow
# (.github/workflows/release.yml) runs it after `cargo build --release`; it runs the same
# locally.
#
#   pwsh native/scripts/package.ps1                 version from Cargo.toml
#   pwsh native/scripts/package.ps1 -Version 0.2.0
param([string]$Version)
$ErrorActionPreference = 'Stop'
$native = Split-Path $PSScriptRoot -Parent
$repo = Split-Path $native -Parent
if (-not $Version) {
    $Version = (Select-String -Path "$native\Cargo.toml" -Pattern '^version = "([^"]+)"').Matches[0].Groups[1].Value
}
$exe = "$native\target\release\vijver-rs.exe"
if (-not (Test-Path $exe)) { throw "No ${exe}: run cargo build --release first." }

$name = "vijver-$Version-windows-x64"
# In GitHub Actions, the repository the release belongs to.
$site = if ($env:GITHUB_REPOSITORY) { "https://github.com/$env:GITHUB_REPOSITORY" } else { "the project's repository" }
$dist = "$repo\dist"
$stage = "$dist\$name"
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Force "$stage\package", "$stage\licenses" | Out-Null

Copy-Item $exe $stage
Copy-Item "$native\package\AppxManifest.xml", "$native\package\logo.png" "$stage\package"
Copy-Item "$native\scripts\identity.ps1" $stage
Copy-Item "$repo\LICENSE" "$stage\LICENSE.txt"
Copy-Item "$repo\third_party\pond-interface\LICENSE" "$stage\licenses\pond-interface.txt"
Copy-Item "$native\assets\icons\LICENSE" "$stage\licenses\phosphor-icons.txt"
Copy-Item "$native\assets\fonts\OFL.txt" "$stage\licenses\fonts-ofl.txt"
@"
Vijver $Version

A Pond-inspired desktop shell for Windows 11. Start vijver-rs.exe; it runs from any
folder. To start it at sign-in: Settings > System > Start with Windows.

Unsigned build: on first launch Windows SmartScreen may say it protected your PC.
Choose "More info", then "Run anyway".

Notifications (the card, the center and toasts) need package identity. Turn on
Developer Mode (Settings > System > For developers), then in this folder run:

    pwsh .\identity.ps1

and restart Vijver. Everything else works without it. Run it again after moving the
folder, and "pwsh .\identity.ps1 -Remove" undoes it.

Configuration, themes and widgets: the README and docs at $site.
Licence: MIT (LICENSE.txt); bundled third-party parts in licenses\.
"@ | Set-Content "$stage\README.txt" -Encoding utf8

$zip = "$dist\$name.zip"
if (Test-Path $zip) { Remove-Item $zip }
Compress-Archive -Path "$stage\*" -DestinationPath $zip
$hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
"$hash  $name.zip" | Set-Content "$zip.sha256" -Encoding ascii
Get-Item $zip, "$zip.sha256" | Select-Object Name, Length
