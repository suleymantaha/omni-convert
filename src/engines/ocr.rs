use crate::engines::hide_console;
use anyhow::{anyhow, Context, Result};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Sistemde yüklü Windows WinRT OCR dillerini döndürür (ör. ["tr", "en-US"]).
pub fn detect_ocr_languages() -> Vec<String> {
    #[cfg(windows)]
    {
        let script = r#"$ProgressPreference = 'SilentlyContinue'
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$null = [Windows.Media.Ocr.OcrEngine, Windows.Foundation, ContentType=WindowsRuntime]
$langs = @([Windows.Media.Ocr.OcrEngine]::AvailableRecognizerLanguages | ForEach-Object { $_.LanguageTag })
$json = $langs | ConvertTo-Json -Compress
if (-not $json) { $json = '[]' }
if (-not $json.StartsWith('[')) { $json = "[$json]" }
Write-Output ("OCR_LANGS:" + $json)
exit 0"#;
        if let Ok(out) = run_ps_encoded(script, 12) {
            for line in out.lines() {
                if let Some(json) = line.trim().strip_prefix("OCR_LANGS:") {
                    if let Ok(list) = serde_json::from_str::<Vec<String>>(json) {
                        return list;
                    }
                }
            }
        }
        Vec::new()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Tek bir görsel üzerinde çevrimdışı Windows WinRT OCR çalıştırır.
pub fn ocr_image_single(path: &Path, preferred_lang: Option<&str>, timeout_secs: u64) -> Result<String> {
    let mut results = ocr_images_batch(&[path.to_path_buf()], preferred_lang, timeout_secs)?;
    Ok(results.pop().unwrap_or_default())
}

/// Birden fazla görsel üzerinde tek PowerShell WinRT oturumunda toplu OCR çalıştırır (çok hızlı).
pub fn ocr_images_batch(
    image_paths: &[PathBuf],
    preferred_lang: Option<&str>,
    timeout_secs: u64,
) -> Result<Vec<String>> {
    if image_paths.is_empty() {
        return Ok(Vec::new());
    }
    #[cfg(not(windows))]
    {
        let _ = (preferred_lang, timeout_secs);
        return Err(anyhow!("Yerleşik WinRT OCR yalnızca Windows 10/11'de kullanılabilir"));
    }
    #[cfg(windows)]
    {
        // WinRT BitmapDecoder her formatı (WebP/ICO/GIF vb.) doğrudan açamadığı için
        // güvenli geçici PNG dosyalarına normalize et.
        let tmp_dir = std::env::temp_dir().join(format!("omni_ocr_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp_dir)?;
        let mut normalized: Vec<String> = Vec::with_capacity(image_paths.len());
        for (i, p) in image_paths.iter().enumerate() {
            let ext = p
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "bmp") {
                let abs = std::fs::canonicalize(p).unwrap_or_else(|_| p.clone());
                normalized.push(strip_verbatim(&abs));
            } else {
                let img = image::open(p)
                    .with_context(|| format!("OCR için görsel açılamadı: {}", p.display()))?;
                let out_png = tmp_dir.join(format!("ocr_{i:04}.png"));
                img.save(&out_png)?;
                normalized.push(strip_verbatim(&out_png));
            }
        }

        let paths_json = serde_json::to_string(&normalized)?;
        let paths_b64 = B64.encode(paths_json.as_bytes());
        let lang_literal = match preferred_lang {
            Some(l) if !l.trim().is_empty() => format!("'{}'", l.replace('\'', "''")),
            _ => "''".to_string(),
        };

        let script = format!(
            r#"$ProgressPreference = 'SilentlyContinue'
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$null = [Windows.Media.Ocr.OcrEngine, Windows.Foundation, ContentType=WindowsRuntime]
$null = [Windows.Graphics.Imaging.BitmapDecoder, Windows.Foundation, ContentType=WindowsRuntime]
$null = [Windows.Storage.StorageFile, Windows.Storage, ContentType=WindowsRuntime]
$null = [Windows.Globalization.Language, Windows.Foundation, ContentType=WindowsRuntime]

$asTaskGeneric = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {{
    $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1'
}})[0]
function Await($WinRtTask, $ResultType) {{
    $asTask = $asTaskGeneric.MakeGenericMethod($ResultType)
    $netTask = $asTask.Invoke($null, @($WinRtTask))
    $netTask.Wait(-1) | Out-Null
    $netTask.Result
}}

$pref = {lang_literal}
$engine = $null
if ($pref) {{
    try {{
        $lang = New-Object Windows.Globalization.Language($pref)
        if ([Windows.Media.Ocr.OcrEngine]::IsLanguageSupported($lang)) {{
            $engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromLanguage($lang)
        }}
    }} catch {{}}
}}
if (-not $engine) {{
    foreach ($candidate in @('tr', 'tr-TR', 'en-US', 'en')) {{
        try {{
            $lang = New-Object Windows.Globalization.Language($candidate)
            if ([Windows.Media.Ocr.OcrEngine]::IsLanguageSupported($lang)) {{
                $engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromLanguage($lang)
                if ($engine) {{ break }}
            }}
        }} catch {{}}
    }}
}}
if (-not $engine) {{
    $engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromUserProfileLanguages()
}}
if (-not $engine) {{
    throw 'Sistemde kullanılabilir OCR dil paketi bulunamadı.'
}}

$rawJson = [System.Text.Encoding]::UTF8.GetString([System.Convert]::FromBase64String('{paths_b64}'))
$paths = ConvertFrom-Json $rawJson
$results = @()
foreach ($p in $paths) {{
    $file = Await ([Windows.Storage.StorageFile]::GetFileFromPathAsync($p)) ([Windows.Storage.StorageFile])
    $stream = Await ($file.OpenAsync([Windows.Storage.FileAccessMode]::Read)) ([Windows.Storage.Streams.IRandomAccessStream])
    try {{
        $decoder = Await ([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($stream)) ([Windows.Graphics.Imaging.BitmapDecoder])
        $bitmap = Await ($decoder.GetSoftwareBitmapAsync()) ([Windows.Graphics.Imaging.SoftwareBitmap])
        $ocrResult = Await ($engine.RecognizeAsync($bitmap)) ([Windows.Media.Ocr.OcrResult])
        # Kelimeleri görsel Y satırlarına ve X sütun sırasına göre diz (tablo hizalaması korunur!)
        $words = @()
        foreach ($ln in $ocrResult.Lines) {{
            foreach ($w in $ln.Words) {{
                $r = $w.BoundingRect
                $words += [PSCustomObject]@{{
                    Text = $w.Text
                    X = [double]$r.X
                    Y = [double]$r.Y
                    W = [double]$r.Width
                    H = [double]$r.Height
                    YC = [double]($r.Y + $r.Height * 0.5)
                }}
            }}
        }}
        $lines = @()
        if ($words.Count -gt 0) {{
            $sorted = $words | Sort-Object YC, X
            $rows = New-Object System.Collections.ArrayList
            foreach ($w in $sorted) {{
                $placed = $false
                foreach ($row in $rows) {{
                    $refY = $row[0].YC
                    $tol = [Math]::Max($row[0].H, $w.H) * 0.55
                    if ([Math]::Abs($w.YC - $refY) -le $tol) {{
                        [void]$row.Add($w)
                        $placed = $true
                        break
                    }}
                }}
                if (-not $placed) {{
                    $newRow = New-Object System.Collections.ArrayList
                    [void]$newRow.Add($w)
                    [void]$rows.Add($newRow)
                }}
            }}
            foreach ($row in $rows) {{
                $ordered = $row | Sort-Object X
                $sb = ''
                $prevRight = $null
                $prevH = 12.0
                foreach ($w in $ordered) {{
                    if ($null -ne $prevRight) {{
                        $gap = $w.X - $prevRight
                        if ($gap -gt ($prevH * 1.4)) {{
                            $sb += '   '
                        }} else {{
                            $sb += ' '
                        }}
                    }}
                    $sb += $w.Text
                    $prevRight = $w.X + $w.W
                    $prevH = [Math]::Max($w.H, 8.0)
                }}
                $lines += $sb
            }}
        }}
        $results += ($lines -join "`n")
        $bitmap.Dispose()
    }} finally {{
        $stream.Dispose()
    }}
}}

$outJson = ConvertTo-Json -InputObject @($results) -Compress
$outB64 = [System.Convert]::ToBase64String([System.Text.Encoding]::UTF8.GetBytes($outJson))
Write-Output ("OCR_B64:" + $outB64)
exit 0"#
        );

        let res = run_ps_encoded(&script, timeout_secs.max(30));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        let stdout = res?;

        for line in stdout.lines() {
            if let Some(b64) = line.trim().strip_prefix("OCR_B64:") {
                let bytes = B64
                    .decode(b64)
                    .context("OCR çıktısı Base64 çözülemedi")?;
                let parsed: Vec<String> =
                    serde_json::from_slice(&bytes).context("OCR JSON çözülemedi")?;
                return Ok(parsed);
            }
        }
        Err(anyhow!("WinRT OCR beklenen çıktıyı döndürmedi"))
    }
}

#[cfg(windows)]
fn run_ps_encoded(script: &str, timeout_secs: u64) -> Result<String> {
    let utf16: Vec<u8> = script
        .encode_utf16()
        .flat_map(|u| u.to_le_bytes())
        .collect();
    let encoded = B64.encode(utf16);

    let mut cmd = Command::new("powershell.exe");
    hide_console(&mut cmd);
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-STA",
        "-EncodedCommand",
        &encoded,
    ]);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd.spawn().context("PowerShell başlatılamadı (OCR)")?;
    let _pid_guard = crate::core::sys::ChildGuard::track(child.id());
    let deadline = Instant::now() + Duration::from_secs(timeout_secs.max(10));
    loop {
        if let Some(status) = child.try_wait().context("OCR süreç durumu okunamadı")? {
            let out = child.wait_with_output()?;
            if status.success() {
                return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
            } else {
                let err = String::from_utf8_lossy(&out.stderr);
                return Err(anyhow!("WinRT OCR hatası: {}", err.trim()));
            }
        }
        if Instant::now() >= deadline {
            let pid = child.id();
            let mut killer = Command::new("taskkill");
            hide_console(&mut killer);
            let _ = killer.args(["/T", "/F", "/PID", &pid.to_string()]).status();
            let _ = child.kill();
            let _ = child.wait();
            return Err(anyhow!("WinRT OCR {timeout_secs} sn zaman aşımına uğradı"));
        }
        std::thread::sleep(Duration::from_millis(120));
    }
}

#[cfg(windows)]
fn strip_verbatim(p: &Path) -> String {
    let s = p.display().to_string();
    s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()
}
