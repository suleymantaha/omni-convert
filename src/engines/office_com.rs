use crate::engines::hide_console;
use crate::core::types::FileFormat;
use anyhow::{anyhow, Context, Result};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Office COM otomasyonu tek iş parçacığında seri çalıştırılmalıdır (çakışma önlemi)
static COM_LOCK: Mutex<()> = Mutex::new(());

fn run_powershell_encoded(script: &str, timeout_secs: u64) -> Result<String> {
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

    let mut child = cmd
        .spawn()
        .context("PowerShell başlatılamadı (Office COM köprüsü)")?;
    let _pid_guard = crate::core::sys::ChildGuard::track(child.id());

    let deadline = Instant::now() + Duration::from_secs(timeout_secs.max(15));
    loop {
        if let Some(status) = child.try_wait().context("PowerShell durumu okunamadı")? {
            let out = child.wait_with_output()?;
            if status.success() {
                return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
            } else {
                let err = String::from_utf8_lossy(&out.stderr);
                let stdout = String::from_utf8_lossy(&out.stdout);
                return Err(anyhow!(
                    "Office COM hatası: {} {}",
                    err.trim(),
                    stdout.trim()
                ));
            }
        }
        if Instant::now() >= deadline {
            let pid = child.id();
            let mut killer = Command::new("taskkill");
            hide_console(&mut killer);
            let _ = killer.args(["/T", "/F", "/PID", &pid.to_string()]).status();
            let _ = child.kill();
            let _ = child.wait();
            return Err(anyhow!(
                "Office COM işlemi {timeout_secs} sn zaman aşımına uğradı ve sonlandırıldı"
            ));
        }
        std::thread::sleep(Duration::from_millis(150));
    }
}

fn ps_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// Word COM: DOC/DOCX/RTF/ODT/HTML/TXT/PDF -> PDF/DOCX/DOC/RTF/ODT/HTML/TXT/XML
pub fn convert_with_word(
    input: &Path,
    output: &Path,
    target: FileFormat,
    timeout_secs: u64,
) -> Result<()> {
    let _guard = COM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let in_abs = std::fs::canonicalize(input).unwrap_or_else(|_| input.to_path_buf());
    if let Some(parent) = output.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let out_str = abs_like_string(output);
    let in_str = strip_verbatim(&in_abs);

    // WdSaveFormat enum değerleri
    let wd_fmt = match target {
        FileFormat::Doc => 0,
        FileFormat::Txt => 2,
        FileFormat::Rtf => 6,
        FileFormat::Html => 10, // Filtered HTML
        FileFormat::Xml => 11,
        FileFormat::Docx => 16,
        FileFormat::Pdf => 17,
        FileFormat::Odt => 23,
        _ => return Err(anyhow!("Word bu hedef formatı desteklemiyor: {:?}", target)),
    };

    let script = format!(
        r#"$ProgressPreference = 'SilentlyContinue'
$ErrorActionPreference = 'Stop'
$inPath = {in_p}
$outPath = {out_p}
$beforePids = @([System.Diagnostics.Process]::GetProcessesByName('WINWORD') | ForEach-Object {{ $_.Id }})
$word = $null
$doc = $null
$spawnedPid = $null
$ok = $false
try {{
  $word = New-Object -ComObject Word.Application
  $afterPids = @([System.Diagnostics.Process]::GetProcessesByName('WINWORD') | ForEach-Object {{ $_.Id }})
  $spawnedPid = ($afterPids | Where-Object {{ $beforePids -notcontains $_ }} | Select-Object -First 1)
  $word.Visible = $false
  $word.DisplayAlerts = 0
  $word.AutomationSecurity = 3
  try {{ $word.Options.ConfirmConversions = $false }} catch {{}}
  $doc = $word.Documents.Open($inPath, $false, $true, $false)
  if ({wd_fmt} -eq 17) {{
    $doc.ExportAsFixedFormat($outPath, 17)
  }} else {{
    if ({wd_fmt} -eq 10) {{ try {{ $doc.WebOptions.Encoding = 65001 }} catch {{}} }}
    $doc.SaveAs([ref]$outPath, [ref]{wd_fmt})
  }}
  $ok = $true
  Write-Output 'OK'
}} finally {{
  $ErrorActionPreference = 'SilentlyContinue'
  if ($doc -ne $null) {{ try {{ $doc.Close([ref]$false) }} catch {{ try {{ $doc.Close() }} catch {{}} }}; [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($doc) }}
  if ($word -ne $null) {{ try {{ $word.Quit([ref]$false) }} catch {{ try {{ $word.Quit() }} catch {{}} }}; [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($word) }}
  [GC]::Collect(); [GC]::WaitForPendingFinalizers()
  if ($spawnedPid) {{
    [System.Threading.Thread]::Sleep(250)
    try {{
      $proc = [System.Diagnostics.Process]::GetProcessById($spawnedPid)
      if (-not $proc.HasExited) {{ $proc.Kill() }}
    }} catch {{}}
  }}
}}
if ($ok) {{ exit 0 }} else {{ exit 1 }}"#,
        in_p = ps_single_quote(&in_str),
        out_p = ps_single_quote(&out_str),
        wd_fmt = wd_fmt,
    );

    run_powershell_encoded(&script, timeout_secs)?;
    if !output.exists() {
        return Err(anyhow!("Word çıktı dosyasını oluşturmadı: {}", output.display()));
    }
    // Word TXT/HTML çıktısı Windows-1254 ANSI olabilir -> UTF-8'e normalize et
    if matches!(target, FileFormat::Txt | FileFormat::Html) {
        if let Ok(bytes) = std::fs::read(output) {
            let text = match std::str::from_utf8(&bytes) {
                Ok(s) => s.to_string(),
                Err(_) => {
                    let (decoded, _, _) = encoding_rs::WINDOWS_1254.decode(&bytes);
                    decoded.into_owned()
                }
            };
            let final_text = if target == FileFormat::Html {
                normalize_word_html(&text)
            } else {
                text
            };
            let _ = std::fs::write(output, final_text.as_bytes());
        }
    }
    Ok(())
}

/// Excel COM: XLSX/XLSM/XLSB/XLS/ODS/CSV/TSV -> PDF/XLSX/XLSM/XLS/ODS/CSV/TXT/HTML
pub fn convert_with_excel(
    input: &Path,
    output: &Path,
    target: FileFormat,
    timeout_secs: u64,
) -> Result<()> {
    let _guard = COM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let in_abs = std::fs::canonicalize(input).unwrap_or_else(|_| input.to_path_buf());
    if let Some(parent) = output.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let out_str = abs_like_string(output);
    let in_str = strip_verbatim(&in_abs);

    // XlFileFormat enum değerleri
    let xl_fmt = match target {
        FileFormat::Pdf => 0, // ExportAsFixedFormat
        FileFormat::Txt => 20,
        FileFormat::Csv => 62, // xlCSVUTF8
        FileFormat::Html => 44,
        FileFormat::Xlsx => 51,
        FileFormat::Xlsm => 52,
        FileFormat::Xlsb => 50,
        FileFormat::Xls => 56,
        FileFormat::Ods => 60,
        _ => return Err(anyhow!("Excel bu hedef formatı desteklemiyor: {:?}", target)),
    };

    let script = format!(
        r#"$ProgressPreference = 'SilentlyContinue'
$ErrorActionPreference = 'Stop'
$inPath = {in_p}
$outPath = {out_p}
$beforePids = @([System.Diagnostics.Process]::GetProcessesByName('EXCEL') | ForEach-Object {{ $_.Id }})
$xl = $null
$wb = $null
$spawnedPid = $null
$ok = $false
try {{
  $xl = New-Object -ComObject Excel.Application
  $afterPids = @([System.Diagnostics.Process]::GetProcessesByName('EXCEL') | ForEach-Object {{ $_.Id }})
  $spawnedPid = ($afterPids | Where-Object {{ $beforePids -notcontains $_ }} | Select-Object -First 1)
  $xl.Visible = $false
  $xl.DisplayAlerts = $false
  $xl.ScreenUpdating = $false
  try {{ $xl.EnableEvents = $false }} catch {{}}
  try {{ $xl.AskToUpdateLinks = $false }} catch {{}}
  $wb = $xl.Workbooks.Open($inPath, 0, $true)
  try {{ $wb.CheckCompatibility = $false }} catch {{}}
  if ({xl_fmt} -eq 0) {{
    $wb.ExportAsFixedFormat(0, $outPath)
  }} else {{
    $wb.SaveAs($outPath, {xl_fmt})
  }}
  $ok = $true
  Write-Output 'OK'
}} finally {{
  $ErrorActionPreference = 'SilentlyContinue'
  if ($wb -ne $null) {{ try {{ $wb.Close($false) }} catch {{}} }}
  if ($xl -ne $null) {{ try {{ $xl.Quit() }} catch {{}} }}
  if ($spawnedPid) {{
    [System.Threading.Thread]::Sleep(250)
    try {{
      $proc = [System.Diagnostics.Process]::GetProcessById($spawnedPid)
      if (-not $proc.HasExited) {{ $proc.Kill() }}
    }} catch {{}}
  }}
  if ($wb -ne $null) {{ [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($wb) }}
  if ($xl -ne $null) {{ [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($xl) }}
  [GC]::Collect(); [GC]::WaitForPendingFinalizers()
}}
if ($ok) {{ exit 0 }} else {{ exit 1 }}"#,
        in_p = ps_single_quote(&in_str),
        out_p = ps_single_quote(&out_str),
        xl_fmt = xl_fmt,
    );

    run_powershell_encoded(&script, timeout_secs)?;
    if !output.exists() {
        return Err(anyhow!("Excel çıktı dosyasını oluşturmadı: {}", output.display()));
    }
    Ok(())
}

/// PowerPoint COM: PPT/PPTX/PPSX/ODP -> PDF/PPTX/PPT/PPSX/ODP/PNG/JPG/RTF
pub fn convert_with_powerpoint(
    input: &Path,
    output: &Path,
    target: FileFormat,
    timeout_secs: u64,
) -> Result<()> {
    let _guard = COM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let in_abs = std::fs::canonicalize(input).unwrap_or_else(|_| input.to_path_buf());
    if let Some(parent) = output.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let out_str = abs_like_string(output);
    let in_str = strip_verbatim(&in_abs);

    // PpSaveAsFileType enum değerleri
    let pp_fmt = match target {
        FileFormat::Ppt => 1,
        FileFormat::Rtf => 6,
        FileFormat::Jpg => 17,
        FileFormat::Png => 18,
        FileFormat::Pptx => 24,
        FileFormat::Ppsx => 28,
        FileFormat::Pdf => 32,
        FileFormat::Odp => 35,
        _ => return Err(anyhow!("PowerPoint bu hedef formatı desteklemiyor: {:?}", target)),
    };

    let script = format!(
        r#"$ProgressPreference = 'SilentlyContinue'
$ErrorActionPreference = 'Stop'
$inPath = {in_p}
$outPath = {out_p}
$beforePids = @([System.Diagnostics.Process]::GetProcessesByName('POWERPNT') | ForEach-Object {{ $_.Id }})
$ppt = $null
$pres = $null
$spawnedPid = $null
$ok = $false
try {{
  $ppt = New-Object -ComObject PowerPoint.Application
  $afterPids = @([System.Diagnostics.Process]::GetProcessesByName('POWERPNT') | ForEach-Object {{ $_.Id }})
  $spawnedPid = ($afterPids | Where-Object {{ $beforePids -notcontains $_ }} | Select-Object -First 1)
  $pres = $ppt.Presentations.Open($inPath, 1, 0, 0)
  $pres.SaveAs($outPath, {pp_fmt})
  $ok = $true
  Write-Output 'OK'
}} finally {{
  $ErrorActionPreference = 'SilentlyContinue'
  if ($pres -ne $null) {{ try {{ $pres.Close() }} catch {{}}; [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($pres) }}
  if ($ppt -ne $null) {{ try {{ $ppt.Quit() }} catch {{}}; [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($ppt) }}
  [GC]::Collect(); [GC]::WaitForPendingFinalizers()
  if ($spawnedPid) {{
    [System.Threading.Thread]::Sleep(250)
    try {{
      $proc = [System.Diagnostics.Process]::GetProcessById($spawnedPid)
      if (-not $proc.HasExited) {{ $proc.Kill() }}
    }} catch {{}}
  }}
}}
if ($ok) {{ exit 0 }} else {{ exit 1 }}"#,
        in_p = ps_single_quote(&in_str),
        out_p = ps_single_quote(&out_str),
        pp_fmt = pp_fmt,
    );

    run_powershell_encoded(&script, timeout_secs)?;
    Ok(())
}

/// Windows 10/11 yerleşik WinRT Windows.Data.Pdf API ile PDF sayfalarını PNG'ye render eder (sıfır kurulum yedeği!)
pub fn render_pdf_winrt(
    input: &Path,
    out_dir: &Path,
    dpi: u32,
    timeout_secs: u64,
) -> Result<Vec<std::path::PathBuf>> {
    let _ = std::fs::create_dir_all(out_dir);
    let in_abs = std::fs::canonicalize(input).unwrap_or_else(|_| input.to_path_buf());
    let in_str = strip_verbatim(&in_abs);
    let out_str = abs_like_string(out_dir);
    let scale = (dpi as f64 / 96.0).clamp(1.0, 4.0);

    let script = format!(
        r#"$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$null = [Windows.Data.Pdf.PdfDocument, Windows.Data.Pdf, ContentType=WindowsRuntime]
$null = [Windows.Storage.StorageFile, Windows.Storage, ContentType=WindowsRuntime]
$null = [Windows.Storage.StorageFolder, Windows.Storage, ContentType=WindowsRuntime]
$null = [Windows.Storage.CreationCollisionOption, Windows.Storage, ContentType=WindowsRuntime]
$null = [Windows.Data.Pdf.PdfPageRenderOptions, Windows.Data.Pdf, ContentType=WindowsRuntime]
$asTaskGeneric = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {{ $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' }})[0]
function Await($WinRtTask, $ResultType) {{
  $asTask = $asTaskGeneric.MakeGenericMethod($ResultType)
  $netTask = $asTask.Invoke($null, @($WinRtTask))
  $netTask.Wait(-1) | Out-Null
  $netTask.Result
}}
function AwaitAction($WinRtAction) {{
  $asTask = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {{ $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncAction' }})[0]
  $netTask = $asTask.Invoke($null, @($WinRtAction))
  $netTask.Wait(-1) | Out-Null
}}
$file = Await ([Windows.Storage.StorageFile]::GetFileFromPathAsync({in_p})) ([Windows.Storage.StorageFile])
$pdf = Await ([Windows.Data.Pdf.PdfDocument]::LoadFromFileAsync($file)) ([Windows.Data.Pdf.PdfDocument])
$folder = Await ([Windows.Storage.StorageFolder]::GetFolderFromPathAsync({out_p})) ([Windows.Storage.StorageFolder])
for ($i = 0; $i -lt $pdf.PageCount; $i++) {{
  $page = $pdf.GetPage([uint32]$i)
  $name = ('page_{{0:D4}}.png' -f ($i + 1))
  $outFile = Await ($folder.CreateFileAsync($name, [Windows.Storage.CreationCollisionOption]::ReplaceExisting)) ([Windows.Storage.StorageFile])
  $stream = Await ($outFile.OpenAsync([Windows.Storage.FileAccessMode]::ReadWrite)) ([Windows.Storage.Streams.IRandomAccessStream])
  $opts = New-Object Windows.Data.Pdf.PdfPageRenderOptions
  $opts.DestinationWidth = [uint32]([Math]::Round($page.Size.Width * {scale}))
  $opts.DestinationHeight = [uint32]([Math]::Round($page.Size.Height * {scale}))
  AwaitAction ($page.RenderToStreamAsync($stream, $opts))
  $stream.Dispose()
  $page.Dispose()
  Write-Output $outFile.Path
}}"#,
        in_p = ps_single_quote(&in_str),
        out_p = ps_single_quote(&out_str),
        scale = format!("{scale:.3}"),
    );

    let stdout = run_powershell_encoded(&script, timeout_secs)?;
    let mut files: Vec<std::path::PathBuf> = stdout
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(std::path::PathBuf::from)
        .filter(|p| p.exists())
        .collect();
    files.sort();
    if files.is_empty() {
        return Err(anyhow!("WinRT PDF render hiçbir sayfa üretemedi"));
    }
    Ok(files)
}

fn abs_like_string(p: &Path) -> String {
    if p.is_absolute() {
        strip_verbatim(p)
    } else {
        std::env::current_dir()
            .map(|c| strip_verbatim(&c.join(p)))
            .unwrap_or_else(|_| p.display().to_string())
    }
}

fn strip_verbatim(p: &Path) -> String {
    let s = p.display().to_string();
    s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()
}

fn normalize_word_html(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let needle = "charset=windows-1254";
    if !lower.contains(needle) {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut rest_lower = lower.as_str();
    while let Some(pos) = rest_lower.find(needle) {
        out.push_str(&rest[..pos]);
        out.push_str("charset=utf-8");
        rest = &rest[pos + needle.len()..];
        rest_lower = &rest_lower[pos + needle.len()..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_word_html_windows_1254_charset() {
        let src = r#"<meta http-equiv=Content-Type content="text/html; charset=Windows-1254">"#;
        let out = normalize_word_html(src);
        assert_eq!(
            out,
            r#"<meta http-equiv=Content-Type content="text/html; charset=utf-8">"#
        );
        assert_eq!(normalize_word_html("<meta charset=utf-8>"), "<meta charset=utf-8>");
    }
}
