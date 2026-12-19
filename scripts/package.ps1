param([Parameter(Mandatory)][string]$Tag)
$ErrorActionPreference = "Stop"
Set-Location (Split-Path $PSScriptRoot -Parent)
$version = (Get-Content Cargo.toml | Select-String '^version\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value
if ($Tag -cne "v$version") { throw "Tag $Tag does not match v$version" }
$compiler = @(
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
    "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
    (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source
) | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1
if (!$compiler) { throw "Install Inno Setup 6 to package Lena" }
$license = Get-ChildItem tools\ffmpeg-*\LICENSE -File | Select-Object -First 1
if (Test-Path tools\LICENSE) { $license = Get-Item tools\LICENSE }
if (!$license) { throw "Missing FFmpeg license. Copy it to tools\LICENSE" }
New-Item -ItemType Directory -Path dist -Force | Out-Null
Copy-Item target\release\lena.exe dist\lena.exe -Force
& $compiler /Qp "/DVersion=$version" "/DFFLicense=$($license.FullName)" scripts\lena.iss
if ($LASTEXITCODE -ne 0) { throw "Installer compilation failed" }
$names = @("lena.exe", "Setup-Lena-$Tag-x64.exe")
$names | ForEach-Object {
    $hash = (Get-FileHash "dist\$_" -Algorithm SHA256).Hash.ToLower()
    "$hash  $_"
} | Set-Content dist\SHA256SUMS.txt -Encoding ASCII
