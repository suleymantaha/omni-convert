use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn hide_console(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DetectedEngines {
    pub has_word_com: bool,
    pub has_excel_com: bool,
    pub has_powerpoint_com: bool,
    pub office_version: Option<String>,
    pub libreoffice: Option<PathBuf>,
    pub edge_or_chrome: Option<PathBuf>,
    pub python: Option<PathBuf>,
    pub has_pymupdf: bool,
    pub has_python_pptx: bool,
    pub pandoc: Option<PathBuf>,
    pub ffmpeg: Option<PathBuf>,
    pub imagemagick: Option<PathBuf>,
    pub pdftoppm: Option<PathBuf>,
    pub winrt_pdf_available: bool,
    pub has_winrt_ocr: bool,
    pub ocr_languages: Vec<String>,
    pub has_ollama: bool,
    pub ollama_installed: bool,
    pub ollama_models: Vec<String>,
}

impl DetectedEngines {
    pub fn detect() -> Self {
        let mut e = Self::default();

        #[cfg(windows)]
        {
            e.has_word_com = reg_hkcr_exists("Word.Application");
            e.has_excel_com = reg_hkcr_exists("Excel.Application");
            e.has_powerpoint_com = reg_hkcr_exists("PowerPoint.Application");
            e.office_version = detect_office_version();
            e.winrt_pdf_available = true;
            e.ocr_languages = crate::engines::ocr::detect_ocr_languages();
            e.has_winrt_ocr = !e.ocr_languages.is_empty();
        }

        e.libreoffice = find_executable(
            &["soffice.exe", "soffice", "libreoffice"],
            &[
                r"C:\Program Files\LibreOffice\program\soffice.exe",
                r"C:\Program Files (x86)\LibreOffice\program\soffice.exe",
            ],
        );

        e.edge_or_chrome = find_executable(
            &["msedge.exe", "chrome.exe", "google-chrome"],
            &[
                r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
                r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
                r"C:\Program Files\Google\Chrome\Application\chrome.exe",
                r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
            ],
        );

        e.python = find_executable(&["python.exe", "python3.exe", "python", "python3"], &[]);
        if let Some(ref py) = e.python {
            let mut cmd = Command::new(py);
            hide_console(&mut cmd);
            cmd.args([
                "-c",
                "import importlib.util as u; print(int(bool(u.find_spec('pymupdf') or u.find_spec('fitz'))), int(bool(u.find_spec('pptx'))))",
            ]);
            if let Ok(out) = cmd.output() {
                if out.status.success() {
                    let s = String::from_utf8_lossy(&out.stdout);
                    let parts: Vec<&str> = s.split_whitespace().collect();
                    if parts.len() >= 2 {
                        e.has_pymupdf = parts[0] == "1";
                        e.has_python_pptx = parts[1] == "1";
                    }
                }
            }
        }

        e.pandoc = find_executable(
            &["pandoc.exe", "pandoc"],
            &[r"C:\Program Files\Pandoc\pandoc.exe"],
        );
        e.ffmpeg = find_executable(
            &["ffmpeg.exe", "ffmpeg"],
            &[r"C:\Program Files\ffmpeg\bin\ffmpeg.exe"],
        );
        e.imagemagick = find_executable(&["magick.exe", "magick"], &[]);
        e.pdftoppm = find_executable(&["pdftoppm.exe", "pdftoppm"], &[]);

        e.ollama_installed = crate::engines::installer::find_ollama_exe().is_some();
        let vlm_st = crate::engines::vlm::check_status(&crate::core::types::VlmConfig::default());
        e.has_ollama = vlm_st.reachable;
        e.ollama_models = vlm_st.models;

        e
    }

    pub fn summary_rows(&self) -> Vec<(&'static str, bool, String)> {
        vec![
            (
                "Saf Rust Motoru (OOXML / PDF / Görsel / Veri)",
                true,
                "Yerleşik · Sıfır Bağımlılık".into(),
            ),
            (
                "Microsoft Word COM",
                self.has_word_com,
                if self.has_word_com {
                    self.office_version
                        .clone()
                        .unwrap_or_else(|| "Kurulu".into())
                } else {
                    "Bulunamadı".into()
                },
            ),
            (
                "Microsoft Excel COM",
                self.has_excel_com,
                if self.has_excel_com {
                    self.office_version
                        .clone()
                        .unwrap_or_else(|| "Kurulu".into())
                } else {
                    "Bulunamadı".into()
                },
            ),
            (
                "Microsoft PowerPoint COM",
                self.has_powerpoint_com,
                if self.has_powerpoint_com {
                    self.office_version
                        .clone()
                        .unwrap_or_else(|| "Kurulu".into())
                } else {
                    "Bulunamadı".into()
                },
            ),
            (
                "Edge / Chrome Headless (HTML/MD → PDF)",
                self.edge_or_chrome.is_some(),
                path_label(&self.edge_or_chrome),
            ),
            (
                "PyMuPDF (PDF → Yüksek DPI Görsel & Blok)",
                self.has_pymupdf,
                if self.has_pymupdf {
                    path_label(&self.python)
                } else {
                    "Bulunamadı".into()
                },
            ),
            (
                "Windows WinRT PDF (Yedek PDF Render)",
                self.winrt_pdf_available,
                if self.winrt_pdf_available {
                    "Windows Yerleşik".into()
                } else {
                    "Yok".into()
                },
            ),
            (
                "Windows Yerel OCR (Görsel & Taranmış PDF)",
                self.has_winrt_ocr,
                if self.has_winrt_ocr {
                    format!("Çevrimdışı ({})", self.ocr_languages.join(", "))
                } else {
                    "OCR dil paketi yok".into()
                },
            ),
            (
                "LibreOffice Headless",
                self.libreoffice.is_some(),
                path_label(&self.libreoffice),
            ),
            ("Pandoc", self.pandoc.is_some(), path_label(&self.pandoc)),
            ("FFmpeg", self.ffmpeg.is_some(), path_label(&self.ffmpeg)),
            (
                "ImageMagick",
                self.imagemagick.is_some(),
                path_label(&self.imagemagick),
            ),
            (
                "Poppler (pdftoppm)",
                self.pdftoppm.is_some(),
                path_label(&self.pdftoppm),
            ),
            (
                "Yerel AI / VLM (Ollama · Qwen3-VL-8B)",
                self.has_ollama,
                if self.has_ollama {
                    if self.ollama_models.is_empty() {
                        "Ollama açık (model indirilmemiş)".into()
                    } else {
                        format!("Hazır ({})", self.ollama_models.join(", "))
                    }
                } else if self.ollama_installed {
                    "Kurulu (servis kapalı)".into()
                } else {
                    "Opsiyonel · Ollama kapalı/kurulu değil".into()
                },
            ),
        ]
    }
}

fn path_label(p: &Option<PathBuf>) -> String {
    match p {
        Some(pb) => pb.display().to_string(),
        None => "Kurulu değil (opsiyonel)".into(),
    }
}

fn find_executable(names: &[&str], extra_paths: &[&str]) -> Option<PathBuf> {
    for p in extra_paths {
        let pb = PathBuf::from(p);
        if pb.is_file() {
            return Some(pb);
        }
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for name in names {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    // WinGet kurulum sonrası mevcut süreç PATH'i henüz yenilenmemiş olabilir -> WinGet klasörlerini doğrudan tara
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let links = PathBuf::from(&local).join(r"Microsoft\WinGet\Links");
        for name in names {
            let candidate = links.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        let pkgs = PathBuf::from(&local).join(r"Microsoft\WinGet\Packages");
        if pkgs.is_dir() {
            for entry in walkdir::WalkDir::new(&pkgs).max_depth(5).into_iter().filter_map(Result::ok) {
                if entry.file_type().is_file() {
                    let fname = entry.file_name().to_string_lossy();
                    if names.iter().any(|n| fname.eq_ignore_ascii_case(n)) {
                        return Some(entry.path().to_path_buf());
                    }
                }
            }
        }
    }
    // Program Files altında ImageMagick-* dinamik klasörünü kontrol et
    if names.iter().any(|n| n.eq_ignore_ascii_case("magick.exe")) {
        if let Ok(entries) = std::fs::read_dir(r"C:\Program Files") {
            for e in entries.filter_map(Result::ok) {
                if e.file_name().to_string_lossy().starts_with("ImageMagick") {
                    let candidate = e.path().join("magick.exe");
                    if candidate.is_file() {
                        return Some(candidate);
                    }
                }
            }
        }
    }
    // Kullanıcı yerel Pandoc klasörü
    if names.iter().any(|n| n.eq_ignore_ascii_case("pandoc.exe")) {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let candidate = PathBuf::from(local).join(r"Pandoc\pandoc.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

#[cfg(windows)]
fn reg_hkcr_exists(prog_id: &str) -> bool {
    let mut cmd = Command::new("reg");
    hide_console(&mut cmd);
    cmd.args(["query", &format!(r"HKCR\{prog_id}")]);
    cmd.output().map(|o| o.status.success()).unwrap_or(false)
}

#[cfg(windows)]
fn detect_office_version() -> Option<String> {
    let mut cmd = Command::new("reg");
    hide_console(&mut cmd);
    cmd.args([
        "query",
        r"HKLM\SOFTWARE\Microsoft\Office\ClickToRun\Configuration",
        "/v",
        "VersionToReport",
    ]);
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        if line.contains("VersionToReport") {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if let Some(ver) = parts.last() {
                return Some(format!("Office {ver}"));
            }
        }
    }
    None
}
