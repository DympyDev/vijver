# Builds Vijver's own widgets (widgets/*) for a release: each backend (backends/*,
# with cargo), then each widget's zip with `vijver widget pack`, as dist\widgets\<id>.zip,
# and its update file dist\widgets\<id>.json. The release attaches both, so
# releases/latest/download/<id>.json always names the newest (the widgets' `updates`,
# and Settings → Sidebar → From Vijver, read it).
#
#   pwsh widgets/build.ps1        after cargo build --release in app/
param([string]$App = "$PSScriptRoot\..\app\target\release")
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
$out = "$repo\dist\widgets"
# The console face, so pack's output and exit code come through (vijver.exe is windowed).
$vijver = Join-Path $App 'vijver-console.exe'
if (-not (Test-Path $vijver)) { throw "No ${vijver}: run cargo build --release in app/ first." }
$repository = (Select-String -Path "$repo\app\Cargo.toml" -Pattern '^repository = "([^"]+)"').Matches[0].Groups[1].Value

# Backends: each crate's exe goes into the widget that runs it.
$backends = @{ 'vijver-claude' = 'claude-code' }
foreach ($crate in $backends.Keys) {
    cargo build --release --locked --manifest-path "$PSScriptRoot\backends\$crate\Cargo.toml"
    if ($LASTEXITCODE) { throw "cargo build failed for $crate" }
    Copy-Item "$PSScriptRoot\backends\$crate\target\release\$crate.exe" "$PSScriptRoot\$($backends[$crate])\"
}

if (Test-Path $out) { Remove-Item $out -Recurse -Force }
New-Item -ItemType Directory -Force $out | Out-Null
foreach ($dir in Get-ChildItem $PSScriptRoot -Directory | Where-Object { Test-Path "$($_.FullName)\widget.json" }) {
    $manifest = Get-Content "$($dir.FullName)\widget.json" -Raw | ConvertFrom-Json
    & $vijver widget pack $dir.FullName --out $out
    if ($LASTEXITCODE) { throw "vijver widget pack failed for $($dir.Name)" }
    # A name that stays the same from release to release, for releases/latest/download.
    Move-Item "$out\$($manifest.id)-$($manifest.version).zip" "$out\$($manifest.id).zip" -Force
    [ordered]@{
        version  = $manifest.version
        sha256   = (Get-FileHash -LiteralPath "$out\$($manifest.id).zip" -Algorithm SHA256).Hash.ToLowerInvariant()
        download = "$repository/releases/latest/download/$($manifest.id).zip"
        notes    = "$($manifest.name) $($manifest.version)"
    } | ConvertTo-Json | Set-Content "$out\$($manifest.id).json" -Encoding utf8
}
Get-ChildItem $out | Select-Object Name, Length
