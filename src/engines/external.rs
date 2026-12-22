use crate::engines::{hide_console, DetectedEngines};
use anyhow::{anyhow, Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Edge / Chrome Headless ile HTML (veya SVG) dosyasını yüksek kaliteli PDF'ye yazdırır
pub fn html_to_pdf_browser(
    engines: &DetectedEngines,
    html_path: &Path,
    pdf_path: &Path,
) -> Result<()> {
    let browser = engines
        .edge_or_chrome
        .as_ref()
        .ok_or_else(|| anyhow!("Edge veya Chrome bulunamadı"))?;
    if let Some(parent) = pdf_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let html_abs = std::fs::canonicalize(html_path).unwrap_or_else(|_| html_path.to_path_buf());
    let html_str = html_abs.display().to_string();
    let clean = html_str.strip_prefix(r"\\?\").unwrap_or(&html_str);
    let url = format!("file:///{}", clean.replace('\\', "/"));

    let out_abs = if pdf_path.is_absolute() {
        pdf_path.to_path_buf()
    } else {
        std::env::current_dir()?.join(pdf_path)
    };

    let mut cmd = Command::new(browser);
    hide_console(&mut cmd);
    cmd.args([
        "--headless=new",
        "--disable-gpu",
        "--no-pdf-header-footer",
        &format!("--print-to-pdf={}", out_abs.display()),
        &url,
    ]);
    let out = crate::core::sys::run_command_output(&mut cmd).context("Tarayıcı PDF baskı başarısız")?;
    if !out_abs.exists() {
        // Eski headless bayrağıyla bir kez daha dene
        let mut cmd2 = Command::new(browser);
        hide_console(&mut cmd2);
        cmd2.args([
            "--headless",
            "--disable-gpu",
            "--print-to-pdf-no-header",
            &format!("--print-to-pdf={}", out_abs.display()),
            &url,
        ]);
        let _ = crate::core::sys::run_command_output(&mut cmd2);
    }
    if !out_abs.exists() {
        return Err(anyhow!(
            "Edge/Chrome PDF üretemedi: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(())
}

/// LibreOffice Headless ile dönüştürme (sistemde kuruluysa)
pub fn convert_with_libreoffice(
    engines: &DetectedEngines,
    input: &Path,
    out_dir: &Path,
    target_ext: &str,
) -> Result<PathBuf> {
    let soffice = engines
        .libreoffice
        .as_ref()
        .ok_or_else(|| anyhow!("LibreOffice kurulu değil"))?;
    let _ = std::fs::create_dir_all(out_dir);

    let mut cmd = Command::new(soffice);
    hide_console(&mut cmd);
    cmd.args([
        "--headless",
        "--convert-to",
        target_ext,
        "--outdir",
        &out_dir.display().to_string(),
        &input.display().to_string(),
    ]);
    let out = crate::core::sys::run_command_output(&mut cmd).context("LibreOffice çalıştırılamadı")?;
    if !out.status.success() {
        return Err(anyhow!(
            "LibreOffice hatası: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let stem = input
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("dosya");
    let expected = out_dir.join(format!("{stem}.{target_ext}"));
    if !expected.exists() {
        return Err(anyhow!("LibreOffice çıktı dosyasını oluşturmadı"));
    }
    Ok(expected)
}

/// Pandoc ile dönüştürme (sistemde kuruluysa)
pub fn convert_with_pandoc(
    engines: &DetectedEngines,
    input: &Path,
    output: &Path,
) -> Result<()> {
    let pandoc = engines
        .pandoc
        .as_ref()
        .ok_or_else(|| anyhow!("Pandoc kurulu değil"))?;
    if let Some(parent) = output.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut cmd = Command::new(pandoc);
    hide_console(&mut cmd);
    cmd.args([
        &input.display().to_string(),
        "-o",
        &output.display().to_string(),
    ]);
    let out = crate::core::sys::run_command_output(&mut cmd).context("Pandoc çalıştırılamadı")?;
    if !out.status.success() || !output.exists() {
        return Err(anyhow!(
            "Pandoc hatası: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(())
}

/// Poppler pdftoppm ile PDF -> PNG (sistemde kuruluysa)
pub fn render_pdf_pdftoppm(
    engines: &DetectedEngines,
    input: &Path,
    out_dir: &Path,
    dpi: u32,
) -> Result<Vec<PathBuf>> {
    let pdftoppm = engines
        .pdftoppm
        .as_ref()
        .ok_or_else(|| anyhow!("pdftoppm kurulu değil"))?;
    let _ = std::fs::create_dir_all(out_dir);
    let prefix = out_dir.join("page");
    let mut cmd = Command::new(pdftoppm);
    hide_console(&mut cmd);
    cmd.args([
        "-png",
        "-r",
        &dpi.clamp(72, 600).to_string(),
        &input.display().to_string(),
        &prefix.display().to_string(),
    ]);
    let out = crate::core::sys::run_command_output(&mut cmd).context("pdftoppm çalıştırılamadı")?;
    if !out.status.success() {
        return Err(anyhow!(
            "pdftoppm hatası: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    collect_sorted_pngs(out_dir)
}

pub fn collect_sorted_pngs(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .and_then(|s| s.to_str())
                .map(|s| s.eq_ignore_ascii_case("png"))
                .unwrap_or(false)
        })
        .collect();
    files.sort();
    Ok(files)
}
