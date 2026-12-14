param(
    [switch]$Publish,
    [string]$Notes = ""
)

$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root

$cargoToml = Get-Content "Cargo.toml" -Raw
if ($cargoToml -match 'version\s*=\s*"([^"]+)"') {
    $version = $Matches[1]
} else {
    throw "Could not read version from Cargo.toml"
}
$tag = "v$version"

Write-Host "==> Running tests for Lena $tag..." -ForegroundColor Cyan
cargo test --locked
if ($LASTEXITCODE -ne 0) { throw "cargo test failed" }

Write-Host "==> Building optimized release binary..." -ForegroundColor Cyan
cargo build --release --locked
if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed" }

$dist = Join-Path $root "dist"
$stage = Join-Path $dist "stage"
if (Test-Path $dist) { Remove-Item $dist -Recurse -Force }
New-Item -ItemType Directory -Path (Join-Path $stage "tools") -Force | Out-Null

Copy-Item "target\release\lena.exe" (Join-Path $dist "lena.exe")
Copy-Item "target\release\lena.exe" (Join-Path $stage "lena.exe")
Copy-Item "LICENSE" (Join-Path $stage "LICENSE.txt")

foreach ($tool in @("ffmpeg.exe", "ffprobe.exe", "ffplay.exe")) {
    $src = Join-Path $root "tools\$tool"
    if (-not (Test-Path $src)) {
        throw "Missing $src — place FFmpeg binaries in tools\ before packaging"
    }
    Copy-Item $src (Join-Path $stage "tools\$tool")
}

$zipName = "Lena-$tag-windows-x64.zip"
$zipPath = Join-Path $dist $zipName
Write-Host "==> Packaging $zipName..." -ForegroundColor Cyan
Compress-Archive -Path (Join-Path $stage "*") -DestinationPath $zipPath -CompressionLevel Optimal -Force

$exeHash = (Get-FileHash (Join-Path $dist "lena.exe") -Algorithm SHA256).Hash.ToLower()
$zipHash = (Get-FileHash $zipPath -Algorithm SHA256).Hash.ToLower()
$sumsPath = Join-Path $dist "SHA256SUMS.txt"
@(
    "$exeHash  lena.exe"
    "$zipHash  $zipName"
) | Set-Content -Path $sumsPath -Encoding ASCII

Write-Host "`nRelease artifacts ready in dist\:" -ForegroundColor Green
Write-Host "  lena.exe       $exeHash"
Write-Host "  $zipName  $zipHash"
Write-Host "  SHA256SUMS.txt"

if ($Publish) {
    $body = if ($Notes -ne "") {
        $Notes
    } else {
        "### Quick Install (Windows 11 x64)`n1. Download **$zipName** below.`n2. Extract anywhere and run **lena.exe**.`n3. Future updates install automatically inside Lena (Settings -> Updates)."
    }
    Write-Host "`n==> Publishing GitHub Release $tag..." -ForegroundColor Cyan
    gh release create $tag `
        (Join-Path $dist "lena.exe") `
        $zipPath `
        $sumsPath `
        --title "Lena $tag" `
        --notes $body
    if ($LASTEXITCODE -ne 0) { throw "gh release create failed" }
}
