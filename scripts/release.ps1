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

& "$PSScriptRoot\package.ps1" -Tag $tag
$setup = "Setup-Lena-$tag-x64.exe"
if ($Publish) {
    if (!$Notes) { $Notes = "Run $setup to install Lena. Quit Lena from the tray before upgrading." }
    gh release create $tag "dist\$setup" dist\lena.exe dist\SHA256SUMS.txt --title "Lena $tag" --notes $Notes
    if ($LASTEXITCODE -ne 0) { throw "gh release create failed" }
}
