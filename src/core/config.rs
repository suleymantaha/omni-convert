use crate::core::types::{
    AppConfig, ConversionOptions, FileFormat, HistoryEntry, PdfToPptxMode, SlideAspect,
};
use anyhow::{Context, Result};
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct ConversionPreset {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub target: FileFormat,
    pub apply: fn(&mut ConversionOptions),
}

pub const PRESETS: &[ConversionPreset] = &[
    ConversionPreset {
        id: "pdf_pptx_hybrid",
        name: "PDF → PPTX (Hibrit + Notlar)",
        description: "Birebir görsel slayt + konuşmacı notlarında aranabilir tam metin",
        target: FileFormat::Pptx,
        apply: |o| {
            o.dpi = 200;
            o.pdf_to_pptx_mode = PdfToPptxMode::HybridWithNotes;
            o.slide_aspect = SlideAspect::Auto;
        },
    },
    ConversionPreset {
        id: "pdf_pptx_editable",
        name: "PDF → PPTX (Düzenlenebilir)",
        description: "Metin bloklarını gerçek PowerPoint metin kutularına dönüştürür",
        target: FileFormat::Pptx,
        apply: |o| {
            o.dpi = 180;
            o.pdf_to_pptx_mode = PdfToPptxMode::EditableText;
            o.slide_aspect = SlideAspect::Auto;
            o.editable_include_background = true;
        },
    },
    ConversionPreset {
        id: "pdf_pptx_exact",
        name: "PDF → PPTX (Ultra Net 300 DPI)",
        description: "Baskı kalitesinde birebir görsel slaytlar",
        target: FileFormat::Pptx,
        apply: |o| {
            o.dpi = 300;
            o.pdf_to_pptx_mode = PdfToPptxMode::ImageExact;
            o.slide_aspect = SlideAspect::Auto;
        },
    },
    ConversionPreset {
        id: "office_pdf",
        name: "Ofis → PDF (Baskı Kalitesi)",
        description: "Word, Excel ve PowerPoint dosyalarını Microsoft Office ile PDF yapar",
        target: FileFormat::Pdf,
        apply: |o| {
            o.dpi = 300;
        },
    },
    ConversionPreset {
        id: "pdf_docx",
        name: "PDF → Word (Düzenlenebilir)",
        description: "Microsoft Word yerel reflow motoruyla düzenlenebilir DOCX üretir",
        target: FileFormat::Docx,
        apply: |o| {
            o.dpi = 200;
        },
    },
    ConversionPreset {
        id: "slides_png",
        name: "Belge / PDF → PNG (2x Net)",
        description: "Tüm sayfaları veya slaytları 200 DPI PNG görsel olarak kaydeder",
        target: FileFormat::Png,
        apply: |o| {
            o.dpi = 200;
            o.keep_page_images_in_folder = true;
        },
    },
    ConversionPreset {
        id: "data_xlsx",
        name: "Veri → Excel (Tablo)",
        description: "CSV, TSV, JSON, YAML, XML dosyalarını stillendirilmiş XLSX tablosu yapar",
        target: FileFormat::Xlsx,
        apply: |_| {},
    },
    ConversionPreset {
        id: "img_pdf",
        name: "Görseller → PDF",
        description: "PNG, JPG, WebP, BMP, TIFF görsellerini PDF belgesine dönüştürür",
        target: FileFormat::Pdf,
        apply: |o| {
            o.jpeg_quality = 92;
        },
    },
    ConversionPreset {
        id: "img_ocr_txt",
        name: "Görsel → Metin (Türkçe OCR)",
        description: "Ekran görüntüsü ve taranmış görsellerdeki yazıları çevrimdışı okur",
        target: FileFormat::Txt,
        apply: |_| {},
    },
    ConversionPreset {
        id: "web_jpg",
        name: "Görseller → JPG (Sıkıştırılmış)",
        description: "Web için optimize edilmiş %82 kalite JPG çıktısı",
        target: FileFormat::Jpg,
        apply: |o| {
            o.jpeg_quality = 82;
        },
    },
];

pub fn app_data_dir() -> PathBuf {
    let base = dirs::config_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("OmniConvert");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn config_path() -> PathBuf {
    app_data_dir().join("config.json")
}

pub fn history_path() -> PathBuf {
    app_data_dir().join("history.json")
}

pub fn load_config() -> AppConfig {
    let p = config_path();
    match std::fs::read_to_string(&p) {
        Ok(s) => serde_json::from_str(s.trim_start_matches('\u{feff}')).unwrap_or_default(),
        Err(_) => AppConfig::default(),
    }
}

pub fn save_config(cfg: &AppConfig) -> Result<()> {
    let p = config_path();
    let json = serde_json::to_string_pretty(cfg).context("Ayarlar serileştirilemedi")?;
    std::fs::write(&p, json).with_context(|| format!("Ayarlar yazılamadı: {}", p.display()))
}

pub fn load_history() -> Vec<HistoryEntry> {
    let p = history_path();
    match std::fs::read_to_string(&p) {
        Ok(s) => serde_json::from_str(&s).unwrap_or_default(),
        Err(_) => Vec::new(),
    }
}

pub fn append_history(entry: HistoryEntry) {
    let mut items = load_history();
    items.insert(0, entry);
    items.truncate(300);
    if let Ok(json) = serde_json::to_string_pretty(&items) {
        let _ = std::fs::write(history_path(), json);
    }
}

pub fn clear_history() -> Result<()> {
    let p = history_path();
    if p.exists() {
        std::fs::write(&p, "[]").context("Geçmiş temizlenemedi")?;
    }
    Ok(())
}
