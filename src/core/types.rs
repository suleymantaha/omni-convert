use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FormatCategory {
    Document,
    Presentation,
    Spreadsheet,
    Pdf,
    Image,
    Data,
    Archive,
}

impl FormatCategory {
    pub fn label_tr(self) -> &'static str {
        match self {
            FormatCategory::Document => "Belgeler",
            FormatCategory::Presentation => "Sunumlar",
            FormatCategory::Spreadsheet => "Tablolar",
            FormatCategory::Pdf => "PDF",
            FormatCategory::Image => "Görseller",
            FormatCategory::Data => "Veri & Web",
            FormatCategory::Archive => "Arşiv",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FileFormat {
    // Belgeler
    Docx,
    Doc,
    Rtf,
    Odt,
    // Sunumlar
    Pptx,
    Ppt,
    Ppsx,
    Odp,
    // Tablolar
    Xlsx,
    Xlsm,
    Xlsb,
    Xls,
    Ods,
    // PDF
    Pdf,
    // Görseller
    Png,
    Jpg,
    Webp,
    Bmp,
    Tiff,
    Gif,
    Ico,
    Svg,
    // Veri & Web
    Txt,
    Md,
    Html,
    Csv,
    Tsv,
    Json,
    Yaml,
    Toml,
    Xml,
    // Arşiv
    Zip,
}

impl FileFormat {
    pub const ALL_TARGETS: &'static [FileFormat] = &[
        FileFormat::Pdf,
        FileFormat::Pptx,
        FileFormat::Ppt,
        FileFormat::Docx,
        FileFormat::Doc,
        FileFormat::Rtf,
        FileFormat::Odt,
        FileFormat::Odp,
        FileFormat::Xlsx,
        FileFormat::Xlsm,
        FileFormat::Xls,
        FileFormat::Ods,
        FileFormat::Csv,
        FileFormat::Tsv,
        FileFormat::Png,
        FileFormat::Jpg,
        FileFormat::Webp,
        FileFormat::Bmp,
        FileFormat::Tiff,
        FileFormat::Gif,
        FileFormat::Ico,
        FileFormat::Txt,
        FileFormat::Md,
        FileFormat::Html,
        FileFormat::Json,
        FileFormat::Yaml,
        FileFormat::Toml,
        FileFormat::Xml,
    ];

    pub fn ext(self) -> &'static str {
        match self {
            FileFormat::Docx => "docx",
            FileFormat::Doc => "doc",
            FileFormat::Rtf => "rtf",
            FileFormat::Odt => "odt",
            FileFormat::Pptx => "pptx",
            FileFormat::Ppt => "ppt",
            FileFormat::Ppsx => "ppsx",
            FileFormat::Odp => "odp",
            FileFormat::Xlsx => "xlsx",
            FileFormat::Xlsm => "xlsm",
            FileFormat::Xlsb => "xlsb",
            FileFormat::Xls => "xls",
            FileFormat::Ods => "ods",
            FileFormat::Pdf => "pdf",
            FileFormat::Png => "png",
            FileFormat::Jpg => "jpg",
            FileFormat::Webp => "webp",
            FileFormat::Bmp => "bmp",
            FileFormat::Tiff => "tiff",
            FileFormat::Gif => "gif",
            FileFormat::Ico => "ico",
            FileFormat::Svg => "svg",
            FileFormat::Txt => "txt",
            FileFormat::Md => "md",
            FileFormat::Html => "html",
            FileFormat::Csv => "csv",
            FileFormat::Tsv => "tsv",
            FileFormat::Json => "json",
            FileFormat::Yaml => "yaml",
            FileFormat::Toml => "toml",
            FileFormat::Xml => "xml",
            FileFormat::Zip => "zip",
        }
    }

    pub fn label_tr(self) -> &'static str {
        match self {
            FileFormat::Docx => "Word (DOCX)",
            FileFormat::Doc => "Word 97-2003 (DOC)",
            FileFormat::Rtf => "Zengin Metin (RTF)",
            FileFormat::Odt => "OpenDocument Yazı (ODT)",
            FileFormat::Pptx => "PowerPoint (PPTX)",
            FileFormat::Ppt => "PowerPoint 97-2003 (PPT)",
            FileFormat::Ppsx => "Slayt Gösterisi (PPSX)",
            FileFormat::Odp => "OpenDocument Sunum (ODP)",
            FileFormat::Xlsx => "Excel (XLSX)",
            FileFormat::Xlsm => "Excel Makrolu (XLSM)",
            FileFormat::Xlsb => "Excel İkili (XLSB)",
            FileFormat::Xls => "Excel 97-2003 (XLS)",
            FileFormat::Ods => "OpenDocument Tablo (ODS)",
            FileFormat::Pdf => "PDF Belgesi (PDF)",
            FileFormat::Png => "PNG Görsel",
            FileFormat::Jpg => "JPEG Görsel",
            FileFormat::Webp => "WebP Görsel",
            FileFormat::Bmp => "BMP Görsel",
            FileFormat::Tiff => "TIFF Görsel",
            FileFormat::Gif => "GIF Görsel",
            FileFormat::Ico => "Simge (ICO)",
            FileFormat::Svg => "Vektör (SVG)",
            FileFormat::Txt => "Düz Metin (TXT)",
            FileFormat::Md => "Markdown (MD)",
            FileFormat::Html => "Web Sayfası (HTML)",
            FileFormat::Csv => "CSV Tablo",
            FileFormat::Tsv => "TSV Tablo",
            FileFormat::Json => "JSON Veri",
            FileFormat::Yaml => "YAML Veri",
            FileFormat::Toml => "TOML Veri",
            FileFormat::Xml => "XML Veri",
            FileFormat::Zip => "ZIP Arşiv",
        }
    }

    pub fn category(self) -> FormatCategory {
        match self {
            FileFormat::Docx | FileFormat::Doc | FileFormat::Rtf | FileFormat::Odt => {
                FormatCategory::Document
            }
            FileFormat::Pptx | FileFormat::Ppt | FileFormat::Ppsx | FileFormat::Odp => {
                FormatCategory::Presentation
            }
            FileFormat::Xlsx
            | FileFormat::Xlsm
            | FileFormat::Xlsb
            | FileFormat::Xls
            | FileFormat::Ods => FormatCategory::Spreadsheet,
            FileFormat::Pdf => FormatCategory::Pdf,
            FileFormat::Png
            | FileFormat::Jpg
            | FileFormat::Webp
            | FileFormat::Bmp
            | FileFormat::Tiff
            | FileFormat::Gif
            | FileFormat::Ico
            | FileFormat::Svg => FormatCategory::Image,
            FileFormat::Txt
            | FileFormat::Md
            | FileFormat::Html
            | FileFormat::Csv
            | FileFormat::Tsv
            | FileFormat::Json
            | FileFormat::Yaml
            | FileFormat::Toml
            | FileFormat::Xml => FormatCategory::Data,
            FileFormat::Zip => FormatCategory::Archive,
        }
    }

    pub fn from_ext(ext: &str) -> Option<Self> {
        let e = ext.trim().trim_start_matches('.').to_ascii_lowercase();
        match e.as_str() {
            "docx" | "docm" | "dotx" => Some(FileFormat::Docx),
            "doc" | "dot" => Some(FileFormat::Doc),
            "rtf" => Some(FileFormat::Rtf),
            "odt" => Some(FileFormat::Odt),
            "pptx" | "pptm" | "potx" => Some(FileFormat::Pptx),
            "ppt" | "pps" | "pot" => Some(FileFormat::Ppt),
            "ppsx" => Some(FileFormat::Ppsx),
            "odp" => Some(FileFormat::Odp),
            "xlsx" | "xltx" => Some(FileFormat::Xlsx),
            "xlsm" => Some(FileFormat::Xlsm),
            "xlsb" => Some(FileFormat::Xlsb),
            "xls" => Some(FileFormat::Xls),
            "ods" => Some(FileFormat::Ods),
            "pdf" => Some(FileFormat::Pdf),
            "png" => Some(FileFormat::Png),
            "jpg" | "jpeg" | "jfif" => Some(FileFormat::Jpg),
            "webp" => Some(FileFormat::Webp),
            "bmp" => Some(FileFormat::Bmp),
            "tif" | "tiff" => Some(FileFormat::Tiff),
            "gif" => Some(FileFormat::Gif),
            "ico" => Some(FileFormat::Ico),
            "svg" => Some(FileFormat::Svg),
            "txt" | "log" => Some(FileFormat::Txt),
            "md" | "markdown" => Some(FileFormat::Md),
            "html" | "htm" | "xhtml" => Some(FileFormat::Html),
            "csv" => Some(FileFormat::Csv),
            "tsv" => Some(FileFormat::Tsv),
            "json" => Some(FileFormat::Json),
            "yaml" | "yml" => Some(FileFormat::Yaml),
            "toml" => Some(FileFormat::Toml),
            "xml" => Some(FileFormat::Xml),
            "zip" => Some(FileFormat::Zip),
            _ => None,
        }
    }

    pub fn from_path(path: &Path) -> Option<Self> {
        path.extension()
            .and_then(|s| s.to_str())
            .and_then(Self::from_ext)
    }

    pub fn is_image(self) -> bool {
        self.category() == FormatCategory::Image && self != FileFormat::Svg
    }

    pub fn is_word_like(self) -> bool {
        matches!(
            self,
            FileFormat::Docx
                | FileFormat::Doc
                | FileFormat::Rtf
                | FileFormat::Odt
                | FileFormat::Txt
                | FileFormat::Html
                | FileFormat::Xml
        )
    }

    pub fn is_excel_like(self) -> bool {
        matches!(
            self,
            FileFormat::Xlsx
                | FileFormat::Xlsm
                | FileFormat::Xlsb
                | FileFormat::Xls
                | FileFormat::Ods
                | FileFormat::Csv
                | FileFormat::Tsv
        )
    }

    pub fn is_ppt_like(self) -> bool {
        matches!(
            self,
            FileFormat::Pptx | FileFormat::Ppt | FileFormat::Ppsx | FileFormat::Odp
        )
    }

    pub fn is_data_format(self) -> bool {
        matches!(
            self,
            FileFormat::Csv
                | FileFormat::Tsv
                | FileFormat::Json
                | FileFormat::Yaml
                | FileFormat::Toml
                | FileFormat::Xml
        )
    }

    pub fn suggested_targets(self) -> Vec<FileFormat> {
        match self {
            FileFormat::Pdf => vec![
                FileFormat::Pptx,
                FileFormat::Docx,
                FileFormat::Xlsx,
                FileFormat::Png,
                FileFormat::Jpg,
                FileFormat::Webp,
                FileFormat::Tiff,
                FileFormat::Txt,
                FileFormat::Md,
                FileFormat::Html,
                FileFormat::Json,
            ],
            FileFormat::Docx | FileFormat::Doc | FileFormat::Rtf | FileFormat::Odt => vec![
                FileFormat::Pdf,
                FileFormat::Docx,
                FileFormat::Doc,
                FileFormat::Rtf,
                FileFormat::Odt,
                FileFormat::Html,
                FileFormat::Md,
                FileFormat::Txt,
                FileFormat::Pptx,
                FileFormat::Png,
                FileFormat::Json,
            ],
            FileFormat::Pptx | FileFormat::Ppt | FileFormat::Ppsx | FileFormat::Odp => vec![
                FileFormat::Pdf,
                FileFormat::Pptx,
                FileFormat::Ppt,
                FileFormat::Odp,
                FileFormat::Png,
                FileFormat::Jpg,
                FileFormat::Md,
                FileFormat::Html,
                FileFormat::Txt,
                FileFormat::Json,
            ],
            FileFormat::Xlsx
            | FileFormat::Xlsm
            | FileFormat::Xlsb
            | FileFormat::Xls
            | FileFormat::Ods => vec![
                FileFormat::Pdf,
                FileFormat::Xlsx,
                FileFormat::Xls,
                FileFormat::Ods,
                FileFormat::Csv,
                FileFormat::Tsv,
                FileFormat::Json,
                FileFormat::Yaml,
                FileFormat::Xml,
                FileFormat::Html,
                FileFormat::Md,
                FileFormat::Txt,
            ],
            FileFormat::Png
            | FileFormat::Jpg
            | FileFormat::Webp
            | FileFormat::Bmp
            | FileFormat::Tiff
            | FileFormat::Gif
            | FileFormat::Ico => vec![
                FileFormat::Pdf,
                FileFormat::Pptx,
                FileFormat::Txt,
                FileFormat::Docx,
                FileFormat::Md,
                FileFormat::Xlsx,
                FileFormat::Html,
                FileFormat::Png,
                FileFormat::Jpg,
                FileFormat::Webp,
                FileFormat::Bmp,
                FileFormat::Tiff,
                FileFormat::Gif,
                FileFormat::Ico,
            ],
            FileFormat::Svg => vec![
                FileFormat::Pdf,
                FileFormat::Png,
                FileFormat::Jpg,
                FileFormat::Html,
                FileFormat::Txt,
            ],
            FileFormat::Md => vec![
                FileFormat::Pdf,
                FileFormat::Docx,
                FileFormat::Pptx,
                FileFormat::Html,
                FileFormat::Txt,
                FileFormat::Rtf,
            ],
            FileFormat::Html => vec![
                FileFormat::Pdf,
                FileFormat::Docx,
                FileFormat::Pptx,
                FileFormat::Md,
                FileFormat::Txt,
                FileFormat::Rtf,
                FileFormat::Png,
            ],
            FileFormat::Txt => vec![
                FileFormat::Pdf,
                FileFormat::Docx,
                FileFormat::Pptx,
                FileFormat::Rtf,
                FileFormat::Html,
                FileFormat::Md,
            ],
            FileFormat::Csv | FileFormat::Tsv => vec![
                FileFormat::Xlsx,
                FileFormat::Pdf,
                FileFormat::Json,
                FileFormat::Yaml,
                FileFormat::Toml,
                FileFormat::Xml,
                FileFormat::Html,
                FileFormat::Md,
                FileFormat::Csv,
                FileFormat::Tsv,
                FileFormat::Txt,
            ],
            FileFormat::Json | FileFormat::Yaml | FileFormat::Toml | FileFormat::Xml => vec![
                FileFormat::Xlsx,
                FileFormat::Csv,
                FileFormat::Tsv,
                FileFormat::Json,
                FileFormat::Yaml,
                FileFormat::Toml,
                FileFormat::Xml,
                FileFormat::Html,
                FileFormat::Md,
                FileFormat::Txt,
                FileFormat::Docx,
                FileFormat::Pdf,
            ],
            FileFormat::Zip => vec![],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PdfToPptxMode {
    /// Her sayfa tam boyut yüksek çözünürlüklü görsel slayt
    ImageExact,
    /// Birebir görsel slayt + konuşmacı notlarında aranabilir tam metin
    HybridWithNotes,
    /// Düzenlenebilir metin kutuları (PyMuPDF blokları ile gerçek PowerPoint metni)
    EditableText,
}

impl PdfToPptxMode {
    pub fn label_tr(self) -> &'static str {
        match self {
            PdfToPptxMode::ImageExact => "Birebir Görsel Slayt",
            PdfToPptxMode::HybridWithNotes => "Hibrit (Görsel + Konuşmacı Notları)",
            PdfToPptxMode::EditableText => "Düzenlenebilir Metin Kutulu",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SlideAspect {
    Auto,
    Widescreen16x9,
    Standard4x3,
}

impl SlideAspect {
    pub fn label_tr(self) -> &'static str {
        match self {
            SlideAspect::Auto => "Otomatik (Sayfa Oranı)",
            SlideAspect::Widescreen16x9 => "16:9 Geniş Ekran",
            SlideAspect::Standard4x3 => "4:3 Standart",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConflictPolicy {
    Rename,
    Overwrite,
    Skip,
}

impl ConflictPolicy {
    pub fn label_tr(self) -> &'static str {
        match self {
            ConflictPolicy::Rename => "Yeniden Adlandır (dosya (1))",
            ConflictPolicy::Overwrite => "Üzerine Yaz",
            ConflictPolicy::Skip => "Atla",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EnginePreference {
    Auto,
    OfficeCom,
    LibreOffice,
    PureRust,
    PyMuPdf,
}

impl EnginePreference {
    pub fn label_tr(self) -> &'static str {
        match self {
            EnginePreference::Auto => "Otomatik (En İyi Kalite)",
            EnginePreference::OfficeCom => "Microsoft Office COM",
            EnginePreference::LibreOffice => "LibreOffice Headless",
            EnginePreference::PureRust => "Saf Rust (Hızlı / Offline)",
            EnginePreference::PyMuPdf => "PyMuPDF (Python)",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VlmConfig {
    pub enabled: bool,
    pub endpoint: String,
    pub model: String,
    pub unload_after_job: bool,
    pub auto_fallback_ocr: bool,
    pub custom_prompt: String,
    pub timeout_secs: u64,
}

impl Default for VlmConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            endpoint: "http://127.0.0.1:11434".into(),
            model: "qwen3-vl:8b".into(),
            unload_after_job: true,
            auto_fallback_ocr: true,
            custom_prompt: String::new(),
            timeout_secs: 180,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConversionOptions {
    pub dpi: u32,
    pub jpeg_quality: u8,
    pub pdf_to_pptx_mode: PdfToPptxMode,
    pub slide_aspect: SlideAspect,
    pub page_range: String,
    pub resize_max_width: Option<u32>,
    pub resize_max_height: Option<u32>,
    pub rotate_deg: u16,
    pub grayscale: bool,
    pub csv_delimiter: char,
    pub engine_preference: EnginePreference,
    pub output_dir: Option<PathBuf>,
    pub create_subfolder: bool,
    pub conflict_policy: ConflictPolicy,
    pub open_after: bool,
    pub zip_outputs: bool,
    pub timeout_secs: u64,
    pub max_workers: usize,
    pub keep_page_images_in_folder: bool,
    pub editable_include_background: bool,
    #[serde(default)]
    pub vlm: VlmConfig,
}

impl Default for ConversionOptions {
    fn default() -> Self {
        Self {
            dpi: 200,
            jpeg_quality: 90,
            pdf_to_pptx_mode: PdfToPptxMode::HybridWithNotes,
            slide_aspect: SlideAspect::Auto,
            page_range: String::new(),
            resize_max_width: None,
            resize_max_height: None,
            rotate_deg: 0,
            grayscale: false,
            csv_delimiter: ';',
            engine_preference: EnginePreference::Auto,
            output_dir: None,
            create_subfolder: false,
            conflict_policy: ConflictPolicy::Rename,
            open_after: false,
            zip_outputs: false,
            timeout_secs: 180,
            max_workers: 4,
            keep_page_images_in_folder: false,
            editable_include_background: true,
            vlm: VlmConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConversionResult {
    pub input: PathBuf,
    pub target: FileFormat,
    pub outputs: Vec<PathBuf>,
    pub engine_used: String,
    pub duration_ms: u128,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: String,
    pub timestamp: String,
    pub input_path: String,
    pub output_paths: Vec<String>,
    pub target_format: String,
    pub engine_used: String,
    pub duration_ms: u128,
    pub success: bool,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MobileBindMode {
    /// Yalnızca Tailscale IP'sinde dinler (en güvenli; yerel ağdaki diğer cihazlar erişemez)
    TailscaleOnly,
    /// Hem Tailscale hem yerel Wi-Fi ağında dinler (0.0.0.0)
    AllInterfaces,
}

impl Default for MobileBindMode {
    fn default() -> Self {
        Self::TailscaleOnly
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MobileServerConfig {
    pub port: u16,
    #[serde(default)]
    pub bind_mode: MobileBindMode,
    pub token: String,
    pub keep_awake: bool,
    pub auto_start_in_gui: bool,
    pub job_ttl_hours: u64,
}

impl MobileServerConfig {
    pub fn generate_token() -> String {
        let u = uuid::Uuid::new_v4().simple().to_string();
        u[..16].to_string()
    }
}

impl Default for MobileServerConfig {
    fn default() -> Self {
        Self {
            port: 8787,
            bind_mode: MobileBindMode::TailscaleOnly,
            token: Self::generate_token(),
            keep_awake: true,
            auto_start_in_gui: false,
            job_ttl_hours: 24,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub dark_mode: bool,
    pub default_options: ConversionOptions,
    pub default_target: FileFormat,
    pub watch_input_dir: Option<PathBuf>,
    pub watch_output_dir: Option<PathBuf>,
    pub watch_target: FileFormat,
    pub watch_include_subfolders: bool,
    pub recent_output_dirs: Vec<PathBuf>,
    #[serde(default)]
    pub vlm: VlmConfig,
    #[serde(default)]
    pub mobile: MobileServerConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            dark_mode: true,
            default_options: ConversionOptions::default(),
            default_target: FileFormat::Pptx,
            watch_input_dir: None,
            watch_output_dir: None,
            watch_target: FileFormat::Pdf,
            watch_include_subfolders: false,
            recent_output_dirs: Vec::new(),
            vlm: VlmConfig::default(),
            mobile: MobileServerConfig::default(),
        }
    }
}

/// Sayfa aralığı söz dizimini doğrular ("1-3, 5, 8-"); boş dize tüm sayfalar demektir.
pub fn validate_page_spec(spec: &str) -> anyhow::Result<()> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    let mut any_part = false;
    for raw in trimmed.split(',') {
        let p = raw.trim();
        if p.is_empty() {
            continue;
        }
        any_part = true;
        if p.matches('-').count() > 1 {
            anyhow::bail!("Geçersiz sayfa aralığı: '{spec}' (örnek: 1-3, 5, 8-)");
        }
        if let Some((a_str, b_str)) = p.split_once('-') {
            let a_t = a_str.trim();
            let b_t = b_str.trim();
            if a_t.is_empty() && b_t.is_empty() {
                anyhow::bail!("Geçersiz sayfa aralığı: '{spec}' (örnek: 1-3, 5, 8-)");
            }
            let a = if a_t.is_empty() {
                1usize
            } else {
                let n = a_t.parse::<usize>().map_err(|_| {
                    anyhow::anyhow!("Geçersiz sayfa aralığı: '{spec}' (örnek: 1-3, 5, 8-)")
                })?;
                if n == 0 {
                    anyhow::bail!("Geçersiz sayfa aralığı: '{spec}' (örnek: 1-3, 5, 8-)");
                }
                n
            };
            if !b_t.is_empty() {
                let b = b_t.parse::<usize>().map_err(|_| {
                    anyhow::anyhow!("Geçersiz sayfa aralığı: '{spec}' (örnek: 1-3, 5, 8-)")
                })?;
                if b == 0 || a > b {
                    anyhow::bail!("Geçersiz sayfa aralığı: '{spec}' (örnek: 1-3, 5, 8-)");
                }
            }
        } else {
            let n = p.parse::<usize>().map_err(|_| {
                anyhow::anyhow!("Geçersiz sayfa aralığı: '{spec}' (örnek: 1-3, 5, 8-)")
            })?;
            if n == 0 {
                anyhow::bail!("Geçersiz sayfa aralığı: '{spec}' (örnek: 1-3, 5, 8-)");
            }
        }
    }
    if !any_part {
        anyhow::bail!("Geçersiz sayfa aralığı: '{spec}' (örnek: 1-3, 5, 8-)");
    }
    Ok(())
}

/// Sayfa aralığı ayrıştırıcı: "1-3, 5, 8-10" -> 1 tabanlı sıralı tekil liste
pub fn parse_page_range(spec: &str, max_pages: usize) -> Vec<usize> {
    let trimmed = spec.trim();
    if trimmed.is_empty() || max_pages == 0 {
        return (1..=max_pages).collect();
    }
    let mut pages = Vec::new();
    for part in trimmed.split(',') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        if let Some((a, b)) = p.split_once('-') {
            let start = a.trim().parse::<usize>().unwrap_or(1).max(1);
            let end = if b.trim().is_empty() {
                max_pages
            } else {
                b.trim().parse::<usize>().unwrap_or(max_pages).min(max_pages)
            };
            if start <= end {
                for n in start..=end {
                    if n <= max_pages && !pages.contains(&n) {
                        pages.push(n);
                    }
                }
            }
        } else if let Ok(n) = p.parse::<usize>() {
            if n >= 1 && n <= max_pages && !pages.contains(&n) {
                pages.push(n);
            }
        }
    }
    if pages.is_empty() {
        (1..=max_pages).collect()
    } else {
        pages
    }
}

/// Dosya adı çakışmasını çözer (Overwrite / Skip / Rename)
pub fn resolve_output_path(
    input: &Path,
    target_ext: &str,
    opts: &ConversionOptions,
) -> Option<PathBuf> {
    let base_dir = if let Some(ref d) = opts.output_dir {
        d.clone()
    } else {
        input
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
    };
    let dir = if opts.create_subfolder {
        base_dir.join(format!("OmniConvert_{}", target_ext.to_ascii_uppercase()))
    } else {
        base_dir
    };
    let _ = std::fs::create_dir_all(&dir);

    let stem = input
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("dosya");
    let candidate = dir.join(format!("{stem}.{target_ext}"));

    if !candidate.exists() {
        return Some(candidate);
    }
    match opts.conflict_policy {
        ConflictPolicy::Overwrite => Some(candidate),
        ConflictPolicy::Skip => None,
        ConflictPolicy::Rename => {
            for i in 1..=9999 {
                let next = dir.join(format!("{stem} ({i}).{target_ext}"));
                if !next.exists() {
                    return Some(next);
                }
            }
            Some(dir.join(format!("{stem}_{}.{target_ext}", uuid::Uuid::new_v4())))
        }
    }
}

pub fn human_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_page_ranges_cleanly() {
        assert_eq!(parse_page_range("", 5), vec![1, 2, 3, 4, 5]);
        assert_eq!(parse_page_range("1-3, 5", 6), vec![1, 2, 3, 5]);
        assert_eq!(parse_page_range("2, 2, 4-", 5), vec![2, 4, 5]);
        assert_eq!(parse_page_range("99", 4), vec![1, 2, 3, 4]);
    }

    #[test]
    fn validates_page_specs() {
        assert!(validate_page_spec("").is_ok());
        assert!(validate_page_spec("1-").is_ok());
        assert!(validate_page_spec("1-3, 5, 8-").is_ok());
        assert!(validate_page_spec("abc").is_err());
        assert!(validate_page_spec("3-1").is_err());
        assert!(validate_page_spec("0").is_err());
        assert!(validate_page_spec("1--2").is_err());
    }

    #[test]
    fn detects_formats_from_extensions() {
        assert_eq!(FileFormat::from_ext("pdf"), Some(FileFormat::Pdf));
        assert_eq!(FileFormat::from_ext(".PPTX"), Some(FileFormat::Pptx));
        assert_eq!(FileFormat::from_ext("xlsx"), Some(FileFormat::Xlsx));
        assert_eq!(FileFormat::from_ext("unknown_xyz"), None);
    }

    #[test]
    fn formats_human_sizes() {
        assert_eq!(human_size(512), "512 B");
        assert_eq!(human_size(2048), "2.0 KB");
        assert_eq!(human_size(5 * 1024 * 1024), "5.00 MB");
    }

    #[test]
    fn resolves_non_existing_output_path() {
        let mut opts = ConversionOptions::default();
        let tmp = std::env::temp_dir().join(format!("omni_test_{}", uuid::Uuid::new_v4()));
        opts.output_dir = Some(tmp.clone());
        let out = resolve_output_path(Path::new("rapor.pdf"), "pptx", &opts).unwrap();
        assert_eq!(out, tmp.join("rapor.pptx"));
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
