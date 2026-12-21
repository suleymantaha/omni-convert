# OmniConvert Windows Hızlı Kurulum Betiği (Yönetici izni gerektirmez)
$ErrorActionPreference = "Stop"

$repo = "suleymantaha/omni-convert"
$installDir = Join-Path $env:LOCALAPPDATA "OmniConvert"
$exePath = Join-Path $installDir "omni-convert.exe"

Write-Host "OmniConvert son sürüm bilgisi alınıyor..." -ForegroundColor Cyan
$release = Invoke-RestMethod -Uri "https://api.github.com/repos/$repo/releases/latest" -Headers @{ "User-Agent" = "OmniConvert-Installer" }
$asset = $release.assets | Where-Object { $_.name -like "*windows-x64.exe" } | Select-Object -First 1

if (-not $asset) {
    throw "Son sürümde Windows x64 .exe dosyası bulunamadı."
}

New-Item -ItemType Directory -Force -Path $installDir | Out-Null
Write-Host "İndiriliyor: $($asset.name) ($($release.tag_name))..." -ForegroundColor Cyan
Invoke-WebRequest -Uri $asset.browser_download_url -OutFile $exePath -UseBasicParsing

# Masaüstü kısayolu oluştur
$desktop = [Environment]::GetFolderPath("Desktop")
$shortcutPath = Join-Path $desktop "OmniConvert.lnk"
$wsh = New-Object -ComObject WScript.Shell
$sc = $wsh.CreateShortcut($shortcutPath)
$sc.TargetPath = $exePath
$sc.WorkingDirectory = $installDir
$sc.Description = "OmniConvert - Ofis, PDF, Görsel ve Veri Dönüştürücü"
$sc.IconLocation = "$exePath,0"
$sc.Save()

# Kullanıcı PATH'ine ekle (yoksa)
$userPath = [Environment]::GetEnvironmentVariable("Path", "User")
if ($null -eq $userPath) { $userPath = "" }
if ($userPath -notlike "*$installDir*") {
    $newPath = if ($userPath.TrimEnd(';') -eq "") { $installDir } else { "$($userPath.TrimEnd(';'));$installDir" }
    [Environment]::SetEnvironmentVariable("Path", $newPath, "User")
    Write-Host "PATH güncellendi: $installDir" -ForegroundColor Green
}

Write-Host ""
Write-Host "Kurulum tamamlandı! ($($release.tag_name))" -ForegroundColor Green
Write-Host "  Uygulama : $exePath"
Write-Host "  Kısayol  : $shortcutPath"
Write-Host "  CLI      : Yeni bir terminalde 'omni-convert --help' yazabilirsiniz."
