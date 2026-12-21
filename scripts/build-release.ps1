# Yerel sürüm derleme ve paketleme betiği
param(
    [string]$Version = "1.0.0"
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root

try {
    Write-Host "Testler çalıştırılıyor..." -ForegroundColor Cyan
    cargo test
    if ($LASTEXITCODE -ne 0) { throw "Testler başarısız oldu." }

    Write-Host "Release derleniyor..." -ForegroundColor Cyan
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "Derleme başarısız oldu." }

    $dist = Join-Path $root "outputs\release"
    if (Test-Path $dist) { Remove-Item $dist -Recurse -Force }
    New-Item -ItemType Directory -Force -Path $dist | Out-Null

    $exeName = "OmniConvert-v$Version-windows-x64.exe"
    $zipName = "OmniConvert-v$Version-windows-x64-portable.zip"
    $exeOut = Join-Path $dist $exeName
    $zipOut = Join-Path $dist $zipName
    $stage = Join-Path $dist "stage"

    Copy-Item "target\release\omni-convert.exe" $exeOut -Force
    New-Item -ItemType Directory -Force -Path $stage | Out-Null
    Copy-Item $exeOut (Join-Path $stage "omni-convert.exe") -Force
    Copy-Item "README.md" $stage -Force
    Copy-Item "LICENSE" $stage -Force
    Compress-Archive -Path "$stage\*" -DestinationPath $zipOut -Force
    Remove-Item $stage -Recurse -Force

    $hashes = @(
        "$((Get-FileHash $exeOut -Algorithm SHA256).Hash.ToLower())  $exeName",
        "$((Get-FileHash $zipOut -Algorithm SHA256).Hash.ToLower())  $zipName"
    )
    $hashes | Set-Content -Path (Join-Path $dist "SHA256SUMS.txt") -Encoding ascii

    Write-Host "Paketler hazır: $dist" -ForegroundColor Green
    Get-ChildItem $dist | Select-Object Name, Length
}
finally {
    Pop-Location
}
