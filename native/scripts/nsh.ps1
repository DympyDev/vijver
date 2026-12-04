# Makes native\.nsh\nsh-platform-windows: that NSH crate at the version Cargo.toml asks
# for, from crates.io, with patches\*.patch applied (Cargo.toml's [patch.crates-io] uses
# it). The other NSH crates come from crates.io as they are. Run once after cloning, and
# again after changing NSH's version or a patch.
#
#   pwsh scripts/nsh.ps1
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$crate = 'nsh-platform-windows'
$version = (Select-String -Path "$root\Cargo.toml" -Pattern "^$crate = \{ version = `"([^`"]+)`"").Matches[0].Groups[1].Value
if (-not $version) { throw "Cargo.toml names no version for $crate" }
$dir = "$root\.nsh"
$target = "$dir\$crate"

# Before 0.6, .nsh was a git checkout of all of NSH: start over.
if (Test-Path "$dir\.git") { Remove-Item $dir -Recurse -Force }
New-Item -ItemType Directory -Force $dir | Out-Null

$archive = "$dir\$crate-$version.crate"
if (-not (Test-Path $archive)) {
    Invoke-WebRequest "https://static.crates.io/crates/$crate/$crate-$version.crate" -OutFile $archive -UserAgent 'vijver-build (https://github.com/DympyDev/vijver)'
}
if (Test-Path $target) { Remove-Item $target -Recurse -Force }
tar -xzf $archive -C $dir
if ($LASTEXITCODE) { throw "couldn't unpack $archive" }
Rename-Item "$dir\$crate-$version" $crate

# The patches are diffs against NSH's repository (crates/nsh-platform-windows/…): -p3
# makes their paths the crate's own. .nsh is inside Vijver's repository, so git is kept
# from finding it (a ceiling at .nsh): it then applies them to the folder as it is.
$env:GIT_CEILING_DIRECTORIES = $dir
Push-Location $target
try {
    foreach ($p in Get-ChildItem "$root\patches\*.patch") {
        git apply -p3 --whitespace=nowarn $p.FullName
        if ($LASTEXITCODE) { throw "$($p.Name) doesn't apply to $crate $version" }
        Write-Output "applied $($p.Name)"
    }
}
finally {
    Pop-Location
    Remove-Item Env:GIT_CEILING_DIRECTORIES
}
Write-Output "$crate $version with Vijver's patches in $target"
