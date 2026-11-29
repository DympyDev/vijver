# Cuts a release: sets the version in native/Cargo.toml, Cargo.lock and the sparse
# package's manifest, turns CHANGELOG.md's "Unreleased" section into this version,
# commits "Release <version>" and tags it v<version>. It pushes nothing: push the commit
# and the tag yourself, and the release workflow builds and publishes it.
#
#   pwsh native/scripts/release.ps1 0.2.0
#   pwsh native/scripts/release.ps1 0.3.0-beta.1     a pre-release
param([Parameter(Mandatory)][string]$Version)
$ErrorActionPreference = 'Stop'
$native = Split-Path $PSScriptRoot -Parent
$repo = Split-Path $native -Parent
$Version = $Version.TrimStart('v')

if ($Version -notmatch '^(\d+)\.(\d+)\.(\d+)(-[0-9A-Za-z.-]+)?$') { throw "Not a version: $Version (like 0.2.0 or 0.3.0-beta.1)." }
$numeric = "$($Matches[1]).$($Matches[2]).$($Matches[3])"
$tag = "v$Version"
if (git -C $repo tag -l $tag) { throw "Tag $tag exists already." }
# Only untracked files may be around (.claude/): the release commit holds the bump alone.
if (git -C $repo status --porcelain --untracked-files=no) { throw "Commit or stash your changes first." }

# CHANGELOG.md: "## [Unreleased]" must have something in it; it becomes this version.
$changelog = "$repo\CHANGELOG.md"
$text = (Get-Content $changelog -Raw) -replace "`r`n", "`n"
# From the heading line to the next version's heading (at a line start) or the end.
$m = [regex]::Match($text, '(?sm)^## \[Unreleased\][^\n]*\n(.*?)(?=^## \[|\z)')
if (-not $m.Success -or -not $m.Groups[1].Value.Trim()) { throw "CHANGELOG.md has nothing under ## [Unreleased]." }
$date = Get-Date -Format 'yyyy-MM-dd'
$rest = $text.Substring($m.Index + $m.Length)
$text = $text.Substring(0, $m.Index) + "## [Unreleased]`n`n## [$Version] - $date`n`n" + $m.Groups[1].Value.Trim() + "`n" + $(if ($rest) { "`n$rest" } else { '' })
[IO.File]::WriteAllText($changelog, $text.TrimEnd() + "`n")

function Set-First($file, $pattern, $replacement) {
    $content = Get-Content $file -Raw
    $re = [regex]::new($pattern, 'Multiline')
    if (-not $re.IsMatch($content)) { throw "No match for $pattern in $file" }
    Set-Content $file $re.Replace($content, $replacement, 1) -NoNewline
}
Set-First "$native\Cargo.toml" '^version = "[^"]+"' "version = `"$Version`""
Set-First "$native\Cargo.lock" '(name = "vijver-native"\r?\nversion = )"[^"]+"' "`${1}`"$Version`""
# Windows package versions are four numbers, with no pre-release part.
Set-First "$native\package\AppxManifest.xml" '(<Identity [^>]*Version=")[^"]+(")' "`${1}$numeric.0`${2}"

git -C $repo add CHANGELOG.md native/Cargo.toml native/Cargo.lock native/package/AppxManifest.xml
git -C $repo commit -q -m "Release $Version"
git -C $repo tag -a $tag -m "Vijver $Version"
git -C $repo log --oneline -1
"Tagged $tag. To publish it:"
"    git push"
"    git push origin $tag"
