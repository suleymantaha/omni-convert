use crate::engines::hide_console;
use anyhow::{anyhow, Context, Result};
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Copy)]
pub struct OptionalEngineSpec {
    pub id: &'static str,
    pub display_name: &'static str,
    pub winget_id: Option<&'static str>,
    pub description: &'static str,
    pub approx_size: &'static str,
    pub include_in_bulk: bool,
}

pub const OPTIONAL_ENGINES: &[OptionalEngineSpec] = &[
    OptionalEngineSpec {
        id: "ocr",
        display_name: "Windows Yerel OCR (Türkçe)",
        winget_id: None,
        description: "Windows Ayarları → Dil bölümünden Türkçe OCR dil paketini açar",
        approx_size: "~50 MB",
        include_in_bulk: false,
    },
    OptionalEngineSpec {
        id: "libreoffice",
        display_name: "LibreOffice Headless",
        winget_id: Some("TheDocumentFoundation.LibreOffice"),
        description: "Office / ODF belgeleri için ücretsiz yedek dönüşüm motoru",
        approx_size: "~340 MB",
        include_in_bulk: true,
    },
    OptionalEngineSpec {
        id: "pandoc",
        display_name: "Pandoc",
        winget_id: Some("JohnMacFarlane.Pandoc"),
        description: "Markdown, DOCX, HTML, LaTeX ve EPUB arası zengin dönüşüm",
        approx_size: "~35 MB",
        include_in_bulk: true,
    },
    OptionalEngineSpec {
        id: "ffmpeg",
        display_name: "FFmpeg",
        winget_id: Some("Gyan.FFmpeg"),
        description: "Gelecek ses ve video dönüşümleri için medya motoru",
        approx_size: "~140 MB",
        include_in_bulk: true,
    },
    OptionalEngineSpec {
        id: "imagemagick",
        display_name: "ImageMagick",
        winget_id: Some("ImageMagick.ImageMagick"),
        description: "Gelişmiş görsel ve profesyonel format dönüşüm motoru",
        approx_size: "~60 MB",
        include_in_bulk: true,
    },
    OptionalEngineSpec {
        id: "poppler",
        display_name: "Poppler (pdftoppm)",
        winget_id: Some("oschwartz10612.Poppler"),
        description: "Yüksek hızlı PDF → görsel oluşturma aracı",
        approx_size: "~25 MB",
        include_in_bulk: true,
    },
    OptionalEngineSpec {
        id: "ollama",
        display_name: "Ollama (Yerel AI Sunucusu)",
        winget_id: Some("Ollama.Ollama"),
        description: "Yerel VLM / AI modellerini çalıştırmak için sunucu",
        approx_size: "~200 MB",
        include_in_bulk: false,
    },
    OptionalEngineSpec {
        id: "vlm_model",
        display_name: "Qwen3-VL-8B Modeli",
        winget_id: None,
        description: "Faturadan JSON, akıllı tablo ve görsel yorumlama modeli (12 GB VRAM)",
        approx_size: "~6 GB",
        include_in_bulk: false,
    },
];

pub fn find_spec(id: &str) -> Option<&'static OptionalEngineSpec> {
    OPTIONAL_ENGINES.iter().find(|s| s.id.eq_ignore_ascii_case(id))
}

/// Motor özet satırındaki (`summary_rows`) başlığı kurulum kimliğine (`id`) eşler.
pub fn spec_id_for_row_name(name: &str) -> Option<&'static str> {
    if name.contains("Windows Yerel OCR") {
        Some("ocr")
    } else if name.contains("LibreOffice") {
        Some("libreoffice")
    } else if name.contains("Pandoc") {
        Some("pandoc")
    } else if name.contains("FFmpeg") {
        Some("ffmpeg")
    } else if name.contains("ImageMagick") {
        Some("imagemagick")
    } else if name.contains("Poppler") {
        Some("poppler")
    } else if name.contains("Yerel AI / VLM") {
        Some("ollama")
    } else {
        None
    }
}

pub fn has_winget() -> bool {
    let mut cmd = Command::new("winget");
    hide_console(&mut cmd);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .arg("--version")
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// İsteğe bağlı bir motoru sessizce kurar; ilerleme satırlarını `on_log` geri çağrısına iletir.
pub fn install_engine(id: &str, model_override: Option<&str>, on_log: &dyn Fn(String)) -> Result<String> {
    let spec = find_spec(id).ok_or_else(|| anyhow!("Bilinmeyen motor kimliği: {id}"))?;
    match spec.id {
        "ocr" => open_ocr_language_settings(on_log),
        "vlm_model" => {
            let model = model_override
                .filter(|m| !m.trim().is_empty())
                .unwrap_or("qwen3-vl:8b");
            pull_ollama_model(model, on_log)
        }
        "ollama" => {
            let msg = run_winget_install("Ollama.Ollama", spec.display_name, on_log)?;
            let _ = try_start_ollama_service(on_log);
            Ok(msg)
        }
        _ => {
            let pkg = spec
                .winget_id
                .ok_or_else(|| anyhow!("{} için otomatik paket tanımlı değil", spec.display_name))?;
            run_winget_install(pkg, spec.display_name, on_log)
        }
    }
}

fn open_ocr_language_settings(on_log: &dyn Fn(String)) -> Result<String> {
    on_log("Windows Dil & OCR ayarları açılıyor...".into());
    #[cfg(windows)]
    {
        open::that_detached("ms-settings:regionlanguage")
            .context("Windows Dil ayarları açılamadı")?;
    }
    Ok("Windows Ayarları açıldı: Türkçe → Seçenekler → Optik Karakter Tanıma paketini ekleyin, ardından 'Yeniden Tara'ya tıklayın.".into())
}

fn run_winget_install(pkg_id: &str, display_name: &str, on_log: &dyn Fn(String)) -> Result<String> {
    if !has_winget() {
        return Err(anyhow!(
            "winget bulunamadı. Lütfen Windows Uygulama Yükleyicisi (App Installer) kurun."
        ));
    }
    on_log(format!("{display_name} indiriliyor ve kuruluyor ({pkg_id})..."));

    let mut cmd = Command::new("winget");
    hide_console(&mut cmd);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .args([
            "install",
            "--id",
            pkg_id,
            "--exact",
            "--silent",
            "--accept-package-agreements",
            "--accept-source-agreements",
            "--disable-interactivity",
        ]);

    let mut child = cmd
        .spawn()
        .with_context(|| format!("winget başlatılamadı: {pkg_id}"))?;
    let _pid_guard = crate::core::sys::ChildGuard::track(child.id());

    let mut last_line = String::new();
    if let Some(stdout) = child.stdout.take() {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            let clean = line.trim().trim_matches('\r');
            if !clean.is_empty() && clean.chars().count() > 2 && !clean.chars().all(|c| "-\\|/█▒▓ ".contains(c)) {
                last_line = clean.to_string();
                on_log(clean.to_string());
            }
        }
    }

    let status = child.wait().context("winget sonucu okunamadı")?;
    // 0 = başarı, -1978335189 (0x8A15002B) = zaten kurulu ve güncel
    if status.success() || status.code() == Some(-1978335189) {
        Ok(format!("{display_name} kuruldu ve kullanıma hazır."))
    } else {
        Err(anyhow!(
            "{display_name} kurulumu başarısız oldu (kod: {:?}) {}",
            status.code(),
            last_line
        ))
    }
}

pub fn try_start_ollama_service(on_log: &dyn Fn(String)) -> Result<()> {
    let exe = find_ollama_exe()
        .ok_or_else(|| anyhow!("ollama.exe bulunamadı"))?;
    on_log("Ollama servisi arka planda başlatılıyor...".into());
    let mut cmd = Command::new(exe);
    hide_console(&mut cmd);
    cmd.arg("serve")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let _ = cmd.spawn();
    std::thread::sleep(std::time::Duration::from_millis(1200));
    Ok(())
}

fn pull_ollama_model(model: &str, on_log: &dyn Fn(String)) -> Result<String> {
    let exe = find_ollama_exe()
        .ok_or_else(|| anyhow!("Ollama kurulu değil. Önce Ollama kurun."))?;
    let _ = try_start_ollama_service(on_log);
    on_log(format!("{model} modeli indiriliyor (boyuta göre birkaç dakika sürebilir)..."));

    let mut cmd = Command::new(exe);
    hide_console(&mut cmd);
    cmd.args(["pull", model])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd.spawn().context("ollama pull başlatılamadı")?;
    let _pid_guard = crate::core::sys::ChildGuard::track(child.id());
    if let Some(stderr) = child.stderr.take() {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            let clean = line.trim();
            if !clean.is_empty() {
                on_log(clean.to_string());
            }
        }
    }
    let status = child.wait()?;
    if status.success() {
        Ok(format!("{model} modeli indirildi ve hazır."))
    } else {
        Err(anyhow!("{model} indirilemedi (kod: {:?})", status.code()))
    }
}

pub fn find_ollama_exe() -> Option<std::path::PathBuf> {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let candidate = std::path::PathBuf::from(local).join(r"Programs\Ollama\ollama.exe");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join("ollama.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}
