use crate::core::config::append_history;
use crate::converters::data_formats::{
    html_to_plain_text, json_to_sheets, markdown_to_html_page, parse_structured_value,
    plain_text_to_html_page, read_csv_to_sheet, read_text_smart, sheet_to_html_page,
    sheet_to_markdown, sheets_to_json_value, strip_rtf_to_text, text_to_rtf, value_to_xml,
    write_sheet_to_csv,
};
use crate::engines::DetectedEngines;
use crate::engines::external::{convert_with_libreoffice, convert_with_pandoc, html_to_pdf_browser};
use crate::converters::image_ops::{convert_image, load_and_transform, save_image};
use crate::engines::office_com::{convert_with_excel, convert_with_powerpoint, convert_with_word};
use crate::converters::ooxml_reader::{read_docx, read_odf_text, read_pptx, read_spreadsheet, SheetData};
use crate::converters::ooxml_writer::{
    text_to_slides, write_docx_from_text, write_pptx, write_xlsx, xml_escape, SlideSpec,
};
use crate::converters::pdf_to_pptx::{convert_pdf_to_pptx, extract_pdf_text_smart, render_pdf_to_images};
use crate::converters::pdf_tools::images_to_pdf;
use crate::converters::table_extract::{pdf_pages_to_sheets, structure_pages_as_markdown};
use crate::engines::ocr::ocr_image_single;
use crate::engines::vlm::{self, VlmUnloadGuard};
use crate::core::types::{
    resolve_output_path, validate_page_spec, ConversionOptions, ConversionResult, EnginePreference,
    FileFormat, HistoryEntry,
};
use anyhow::{anyhow, Context, Result};
use std::path::{Path, PathBuf};
use std::time::Instant;

pub fn convert_file(
    engines: &DetectedEngines,
    input: &Path,
    target: FileFormat,
    opts: &ConversionOptions,
) -> Result<ConversionResult> {
    let start = Instant::now();
    if !input.exists() {
        return Err(anyhow!("Kaynak dosya bulunamadı: {}", input.display()));
    }
    let src = FileFormat::from_path(input)
        .ok_or_else(|| anyhow!("Desteklenmeyen kaynak dosya uzantısı: {}", input.display()))?;

    let mut notes = Vec::new();
    let res = if let Err(err) = validate_page_spec(&opts.page_range) {
        Err(err)
    } else {
        route_conversion(engines, input, src, target, opts, &mut notes)
    };

    let duration_ms = start.elapsed().as_millis();
    match res {
        Ok((outputs, engine_used)) => {
            append_history(HistoryEntry {
                id: uuid::Uuid::new_v4().to_string(),
                timestamp: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
                input_path: input.display().to_string(),
                output_paths: outputs.iter().map(|p| p.display().to_string()).collect(),
                target_format: target.ext().to_ascii_uppercase(),
                engine_used: engine_used.clone(),
                duration_ms,
                success: true,
                message: notes.join(" · "),
            });
            if opts.open_after {
                if let Some(first) = outputs.first() {
                    crate::core::sys::open_path_safe(first);
                }
            }
            Ok(ConversionResult {
                input: input.to_path_buf(),
                target,
                outputs,
                engine_used,
                duration_ms,
                notes,
            })
        }
        Err(err) => {
            append_history(HistoryEntry {
                id: uuid::Uuid::new_v4().to_string(),
                timestamp: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
                input_path: input.display().to_string(),
                output_paths: Vec::new(),
                target_format: target.ext().to_ascii_uppercase(),
                engine_used: "Hata".into(),
                duration_ms,
                success: false,
                message: format!("{err:#}"),
            });
            Err(err)
        }
    }
}

fn route_conversion(
    engines: &DetectedEngines,
    input: &Path,
    src: FileFormat,
    target: FileFormat,
    opts: &ConversionOptions,
    notes: &mut Vec<String>,
) -> Result<(Vec<PathBuf>, String)> {
    // 1. Aynı görsel formatında bile boyut/döndürme/kalite dönüşümü yapılabilir
    if src.is_image() && target.is_image() {
        let out = resolve_output_path(input, target.ext(), opts)
            .ok_or_else(|| anyhow!("Hedef dosya zaten mevcut (atlandı)"))?;
        convert_image(input, &out, target, opts)?;
        return Ok((vec![out], "Saf Rust (image)".into()));
    }

    // 2. Görsel -> PDF
    if src.is_image() && target == FileFormat::Pdf {
        let out = resolve_output_path(input, "pdf", opts)
            .ok_or_else(|| anyhow!("Hedef dosya zaten mevcut (atlandı)"))?;
        images_to_pdf(&[input], &out, opts)?;
        return Ok((vec![out], "Saf Rust (lopdf + image)".into()));
    }

    // 3. Görsel -> PPTX (tek slayt)
    if src.is_image() && target == FileFormat::Pptx {
        let out = resolve_output_path(input, "pptx", opts)
            .ok_or_else(|| anyhow!("Hedef dosya zaten mevcut (atlandı)"))?;
        let img = load_and_transform(input, opts)?;
        let (w, h) = (img.width(), img.height());
        let mut buf = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png)?;
        let slide = SlideSpec {
            image_bytes: Some(buf),
            image_ext: "png",
            image_width_px: w,
            image_height_px: h,
            text_boxes: Vec::new(),
            notes_text: String::new(),
            source_w_pt: (w as f64 / opts.dpi.max(72) as f64) * 72.0,
            source_h_pt: (h as f64 / opts.dpi.max(72) as f64) * 72.0,
        };
        write_pptx(&out, &[slide], opts.slide_aspect)?;
        return Ok((vec![out], "Saf Rust OOXML".into()));
    }

    // 3b. Görsel -> Metin / Belge / Tablo (Çevrimdışı Windows Yerel OCR!)
    if src.is_image()
        && matches!(
            target,
            FileFormat::Txt
                | FileFormat::Md
                | FileFormat::Html
                | FileFormat::Docx
                | FileFormat::Rtf
                | FileFormat::Json
                | FileFormat::Xlsx
                | FileFormat::Csv
                | FileFormat::Tsv
        )
    {
        return route_from_image_ocr(engines, input, target, opts, notes);
    }

    // 4. PDF kaynaklı dönüşümler
    if src == FileFormat::Pdf {
        return route_from_pdf(engines, input, target, opts, notes);
    }

    // 5. PowerPoint / Sunum kaynaklı dönüşümler
    if src.is_ppt_like() {
        return route_from_presentation(engines, input, src, target, opts, notes);
    }

    // 6. Word / Belge kaynaklı dönüşümler
    if matches!(src, FileFormat::Docx | FileFormat::Doc | FileFormat::Rtf | FileFormat::Odt) {
        return route_from_document(engines, input, src, target, opts, notes);
    }

    // 7. Excel / Tablo kaynaklı dönüşümler
    if matches!(
        src,
        FileFormat::Xlsx | FileFormat::Xlsm | FileFormat::Xlsb | FileFormat::Xls | FileFormat::Ods
    ) {
        return route_from_spreadsheet(engines, input, src, target, opts, notes);
    }

    // 8. Markdown / HTML / TXT / SVG kaynaklı dönüşümler
    if matches!(src, FileFormat::Md | FileFormat::Html | FileFormat::Txt | FileFormat::Svg) {
        return route_from_markup_or_text(engines, input, src, target, opts, notes);
    }

    // 9. Veri formatları (CSV, TSV, JSON, YAML, TOML, XML)
    if src.is_data_format() {
        return route_from_data(engines, input, src, target, opts, notes);
    }

    Err(anyhow!(
        "{} → {} dönüşümü şu an desteklenmiyor",
        src.label_tr(),
        target.label_tr()
    ))
}

fn route_from_pdf(
    engines: &DetectedEngines,
    input: &Path,
    target: FileFormat,
    opts: &ConversionOptions,
    notes: &mut Vec<String>,
) -> Result<(Vec<PathBuf>, String)> {
    match target {
        FileFormat::Pptx | FileFormat::Ppt => {
            let out = resolve_output_path(input, target.ext(), opts)
                .ok_or_else(|| anyhow!("Hedef dosya zaten mevcut (atlandı)"))?;
            if target == FileFormat::Pptx {
                let (engine, mut n) = convert_pdf_to_pptx(engines, input, &out, opts)?;
                notes.append(&mut n);
                Ok((vec![out], engine))
            } else {
                let tmp_pptx = std::env::temp_dir().join(format!("omni_{}.pptx", uuid::Uuid::new_v4()));
                let (engine, mut n) = convert_pdf_to_pptx(engines, input, &tmp_pptx, opts)?;
                notes.append(&mut n);
                if engines.has_powerpoint_com {
                    let res = convert_with_powerpoint(&tmp_pptx, &out, FileFormat::Ppt, opts.timeout_secs);
                    let _ = std::fs::remove_file(&tmp_pptx);
                    res?;
                    Ok((vec![out], format!("{engine} + PowerPoint COM")))
                } else {
                    let _ = std::fs::remove_file(&tmp_pptx);
                    Err(anyhow!("PPT (97-2003) için Microsoft PowerPoint gerekli"))
                }
            }
        }
        FileFormat::Docx | FileFormat::Doc | FileFormat::Rtf | FileFormat::Odt => {
            let out = resolve_output_path(input, target.ext(), opts)
                .ok_or_else(|| anyhow!("Hedef dosya zaten mevcut (atlandı)"))?;
            // İsteğe bağlı Yerel VLM (Qwen3-VL-8B) — DOCX/RTF
            if opts.vlm.enabled && matches!(target, FileFormat::Docx | FileFormat::Rtf) {
                match run_vlm_on_pdf(engines, input, target, opts, notes) {
                    Ok((pages_text, eng_label)) => {
                        let combined = pages_text.join("\n\n---\n\n");
                        let title = input.file_stem().and_then(|s| s.to_str()).unwrap_or("Belge");
                        if target == FileFormat::Docx {
                            write_docx_from_text(&out, title, &combined)?;
                        } else {
                            std::fs::write(&out, text_to_rtf(&combined))?;
                        }
                        return Ok((vec![out], eng_label));
                    }
                    Err(e) => {
                        if opts.vlm.auto_fallback_ocr {
                            notes.push(format!("VLM atlandı ({e:#}), yerel motora geçildi"));
                        } else {
                            return Err(e);
                        }
                    }
                }
            }
            // Word 365 COM headless PDF açılışında gizli onay penceresinde donabildiği için
            // yalnızca kullanıcı açıkça OfficeCom seçtiğinde kısa timeout ile denenir.
            if opts.engine_preference == EnginePreference::OfficeCom && engines.has_word_com {
                match convert_with_word(input, &out, target, opts.timeout_secs.min(20)) {
                    Ok(()) => return Ok((vec![out], "Microsoft Word COM (Reflow)".into())),
                    Err(e) => notes.push(format!("Word COM başarısız ({e}), yedeğe geçildi")),
                }
            }
            if engines.libreoffice.is_some() {
                if let Some(parent) = out.parent() {
                    if let Ok(lo_out) = convert_with_libreoffice(engines, input, parent, target.ext()) {
                        if lo_out != out {
                            let _ = std::fs::rename(&lo_out, &out);
                        }
                        return Ok((vec![out], "LibreOffice Headless".into()));
                    }
                }
            }
            // Saf Rust / PyMuPDF / OCR akıllı yapılandırılmış DOCX/RTF yedeği
            let (pages, ext_eng) = extract_pdf_text_smart(engines, input, &opts.page_range)?;
            let combined = structure_pages_as_markdown(&pages);
            let title = input.file_stem().and_then(|s| s.to_str()).unwrap_or("Belge");
            match target {
                FileFormat::Docx => {
                    write_docx_from_text(&out, title, &combined)?;
                    notes.push("Metin tabanlı akıllı DOCX üretildi".into());
                    Ok((vec![out], format!("{ext_eng} + Saf Rust DOCX")))
                }
                FileFormat::Rtf => {
                    std::fs::write(&out, text_to_rtf(&combined))?;
                    Ok((vec![out], format!("{ext_eng} + Saf Rust RTF")))
                }
                FileFormat::Doc | FileFormat::Odt => {
                    pdf_text_to_legacy_doc(engines, &out, title, &combined, &ext_eng, target, opts)
                }
                _ => Err(anyhow!("PDF → {} için Microsoft Word veya LibreOffice gerekli", target.label_tr())),
            }
        }
        FileFormat::Xlsx | FileFormat::Csv | FileFormat::Tsv => {
            let out = resolve_output_path(input, target.ext(), opts)
                .ok_or_else(|| anyhow!("Hedef dosya zaten mevcut (atlandı)"))?;
            // İsteğe bağlı Yerel VLM (Qwen3-VL-8B) — Akıllı Tablo Çıkarma
            if opts.vlm.enabled {
                match run_vlm_on_pdf(engines, input, target, opts, notes) {
                    Ok((pages_text, eng_label)) => {
                        write_vlm_table_output(&pages_text, input, &out, target, opts)?;
                        return Ok((vec![out], eng_label));
                    }
                    Err(e) => {
                        if opts.vlm.auto_fallback_ocr {
                            notes.push(format!("VLM atlandı ({e:#}), yerel motora geçildi"));
                        } else {
                            return Err(e);
                        }
                    }
                }
            }
            let (pages, eng) = extract_pdf_text_smart(engines, input, &opts.page_range)?;
            let (sheets, table_detected) = pdf_pages_to_sheets(&pages);
            if target == FileFormat::Xlsx {
                write_xlsx(&out, &sheets)?;
            } else {
                let delim = if target == FileFormat::Tsv { '\t' } else { opts.csv_delimiter };
                write_sheet_to_csv(&out, &sheets[0], delim)?;
            }
            if table_detected {
                notes.push("Tablo sütunları otomatik algılandı".into());
            } else {
                notes.push("PDF satırları tablo yapısına aktarıldı".into());
            }
            Ok((vec![out], format!("{eng} + Akıllı Tablo")))
        }
        t if t.is_image() => {
            let stem = input.file_stem().and_then(|s| s.to_str()).unwrap_or("pdf");
            render_pdf_pages_with_stem(engines, input, t, opts, notes, stem, false)
        }
        FileFormat::Txt | FileFormat::Md | FileFormat::Html | FileFormat::Json => {
            let out = resolve_output_path(input, target.ext(), opts)
                .ok_or_else(|| anyhow!("Hedef dosya zaten mevcut (atlandı)"))?;
            let title = input.file_stem().and_then(|s| s.to_str()).unwrap_or("PDF");
            // İsteğe bağlı Yerel VLM (Qwen3-VL-8B) — Akıllı Analiz / JSON / Özetleme
            if opts.vlm.enabled {
                match run_vlm_on_pdf(engines, input, target, opts, notes) {
                    Ok((pages_text, eng_label)) => {
                        let content = format_vlm_doc_output(&pages_text, input, title, target)?;
                        std::fs::write(&out, content)?;
                        return Ok((vec![out], eng_label));
                    }
                    Err(e) => {
                        if opts.vlm.auto_fallback_ocr {
                            notes.push(format!("VLM atlandı ({e:#}), yerel motora geçildi"));
                        } else {
                            return Err(e);
                        }
                    }
                }
            }
            let (pages, eng) = extract_pdf_text_smart(engines, input, &opts.page_range)?;
            let content = match target {
                FileFormat::Txt => pages
                    .iter()
                    .map(|(n, t)| format!("=== Sayfa {n} ===\n{t}"))
                    .collect::<Vec<_>>()
                    .join("\n\n"),
                FileFormat::Md => structure_pages_as_markdown(&pages),
                FileFormat::Html => {
                    let md = structure_pages_as_markdown(&pages);
                    markdown_to_html_page(&md, title)
                }
                FileFormat::Json => {
                    let val = serde_json::json!({
                        "file": input.file_name().and_then(|s| s.to_str()).unwrap_or(""),
                        "page_count": pages.len(),
                        "pages": pages.iter().map(|(n, t)| serde_json::json!({"page": n, "text": t})).collect::<Vec<_>>()
                    });
                    serde_json::to_string_pretty(&val)?
                }
                _ => unreachable!(),
            };
            std::fs::write(&out, content)?;
            Ok((vec![out], eng))
        }
        _ => Err(anyhow!("PDF → {} dönüşümü desteklenmiyor", target.label_tr())),
    }
}

fn route_from_presentation(
    engines: &DetectedEngines,
    input: &Path,
    src: FileFormat,
    target: FileFormat,
    opts: &ConversionOptions,
    notes: &mut Vec<String>,
) -> Result<(Vec<PathBuf>, String)> {
    // Office COM veya LibreOffice ile yüksek sadakatli dönüşüm
    if matches!(
        target,
        FileFormat::Pdf
            | FileFormat::Pptx
            | FileFormat::Ppt
            | FileFormat::Ppsx
            | FileFormat::Odp
            | FileFormat::Rtf
            | FileFormat::Png
            | FileFormat::Jpg
    ) {
        let out = resolve_output_path(input, target.ext(), opts)
            .ok_or_else(|| anyhow!("Hedef dosya zaten mevcut (atlandı)"))?;
        if opts.engine_preference != EnginePreference::PureRust && engines.has_powerpoint_com {
            match convert_with_powerpoint(input, &out, target, opts.timeout_secs) {
                Ok(()) => {
                    if matches!(target, FileFormat::Png | FileFormat::Jpg) {
                        // PowerPoint SaveAs PNG/JPG aynı ada sahip bir klasöre kaydeder
                        let dir = out.with_extension("");
                        if dir.is_dir() {
                            let files: Vec<PathBuf> = std::fs::read_dir(&dir)?
                                .filter_map(|e| e.ok())
                                .map(|e| e.path())
                                .collect();
                            notes.push(format!("{} slayt dışa aktarıldı", files.len()));
                            return Ok((files, "Microsoft PowerPoint COM".into()));
                        }
                    }
                    return Ok((vec![out], "Microsoft PowerPoint COM".into()));
                }
                Err(e) => notes.push(format!("PowerPoint COM başarısız ({e}), yedeğe geçildi")),
            }
        }
        if engines.libreoffice.is_some() {
            if let Some(parent) = out.parent() {
                if let Ok(lo_out) = convert_with_libreoffice(engines, input, parent, target.ext()) {
                    if lo_out != out {
                        let _ = std::fs::rename(&lo_out, &out);
                    }
                    return Ok((vec![out], "LibreOffice Headless".into()));
                }
            }
        }
    }

    // Saf Rust OOXML/ODF metin çıkarımı
    let doc = match src {
        FileFormat::Pptx | FileFormat::Ppsx => read_pptx(input)?,
        FileFormat::Odp => read_odf_text(input)?,
        _ => return Err(anyhow!("Eski PPT formatı için PowerPoint COM veya LibreOffice gerekli")),
    };
    write_extracted_doc(engines, &doc, input, target, opts, notes)
}

fn route_from_document(
    engines: &DetectedEngines,
    input: &Path,
    src: FileFormat,
    target: FileFormat,
    opts: &ConversionOptions,
    notes: &mut Vec<String>,
) -> Result<(Vec<PathBuf>, String)> {
    // 1. Doğrudan Word COM (DOCX/ODT -> TXT için Saf Rust çok daha hızlı ve temiz UTF-8)
    let skip_word_for_txt = target == FileFormat::Txt
        && matches!(src, FileFormat::Docx | FileFormat::Odt)
        && opts.engine_preference != EnginePreference::OfficeCom;
    if !skip_word_for_txt
        && matches!(
            target,
            FileFormat::Pdf
                | FileFormat::Docx
                | FileFormat::Doc
                | FileFormat::Rtf
                | FileFormat::Odt
                | FileFormat::Html
                | FileFormat::Txt
                | FileFormat::Xml
        )
    {
        let out = resolve_output_path(input, target.ext(), opts)
            .ok_or_else(|| anyhow!("Hedef dosya zaten mevcut (atlandı)"))?;
        if opts.engine_preference != EnginePreference::PureRust && engines.has_word_com {
            match convert_with_word(input, &out, target, opts.timeout_secs) {
                Ok(()) => return Ok((vec![out], "Microsoft Word COM".into())),
                Err(e) => notes.push(format!("Word COM başarısız ({e}), yedeğe geçildi")),
            }
        }
        if engines.libreoffice.is_some() {
            if let Some(parent) = out.parent() {
                if let Ok(lo_out) = convert_with_libreoffice(engines, input, parent, target.ext()) {
                    if lo_out != out {
                        let _ = std::fs::rename(&lo_out, &out);
                    }
                    return Ok((vec![out], "LibreOffice Headless".into()));
                }
            }
        }
    }

    // 2. Belge -> PNG/JPG (önce PDF, sonra görsel — orijinal dosya adını korur!)
    if target.is_image() && engines.has_word_com {
        let stem = input.file_stem().and_then(|s| s.to_str()).unwrap_or("belge");
        let tmp_pdf = std::env::temp_dir().join(format!("omni_doc_{}.pdf", uuid::Uuid::new_v4()));
        convert_with_word(input, &tmp_pdf, FileFormat::Pdf, opts.timeout_secs)?;
        let res = render_pdf_pages_with_stem(engines, &tmp_pdf, target, opts, notes, stem, false);
        let _ = std::fs::remove_file(&tmp_pdf);
        return res;
    }

    // 3. Saf Rust DOCX/ODT/RTF okuyucu
    let doc = match src {
        FileFormat::Docx => read_docx(input)?,
        FileFormat::Odt => read_odf_text(input)?,
        FileFormat::Rtf => {
            let txt = strip_rtf_to_text(&read_text_smart(input)?);
            crate::converters::ooxml_reader::ExtractedDocument {
                title: input.file_stem().and_then(|s| s.to_str()).unwrap_or("Belge").into(),
                sections: vec![crate::converters::ooxml_reader::ExtractedSection {
                    heading: None,
                    paragraphs: txt.lines().map(String::from).collect(),
                    tables: Vec::new(),
                }],
            }
        }
        _ => return Err(anyhow!("Eski DOC formatı için Word COM veya LibreOffice gerekli")),
    };
    write_extracted_doc(engines, &doc, input, target, opts, notes)
}

fn route_from_spreadsheet(
    engines: &DetectedEngines,
    input: &Path,
    _src: FileFormat,
    target: FileFormat,
    opts: &ConversionOptions,
    notes: &mut Vec<String>,
) -> Result<(Vec<PathBuf>, String)> {
    // 1. Ofis formatlarına veya PDF'ye dönüşümde Excel COM tercih et (formüller & stiller korunur!)
    if matches!(
        target,
        FileFormat::Pdf | FileFormat::Xls | FileFormat::Xlsm | FileFormat::Xlsb | FileFormat::Ods
    ) || (target == FileFormat::Xlsx && opts.engine_preference == EnginePreference::OfficeCom)
    {
        let out = resolve_output_path(input, target.ext(), opts)
            .ok_or_else(|| anyhow!("Hedef dosya zaten mevcut (atlandı)"))?;
        if opts.engine_preference != EnginePreference::PureRust && engines.has_excel_com {
            match convert_with_excel(input, &out, target, opts.timeout_secs) {
                Ok(()) => return Ok((vec![out], "Microsoft Excel COM".into())),
                Err(e) => notes.push(format!("Excel COM başarısız ({e}), yedeğe geçildi")),
            }
        }
        if engines.libreoffice.is_some() {
            if let Some(parent) = out.parent() {
                if let Ok(lo_out) = convert_with_libreoffice(engines, input, parent, target.ext()) {
                    if lo_out != out {
                        let _ = std::fs::rename(&lo_out, &out);
                    }
                    return Ok((vec![out], "LibreOffice Headless".into()));
                }
            }
        }
    }

    // 2. Saf Rust calamine ile çok hızlı okuma + dönüştürme
    let sheets = read_spreadsheet(input)?;
    let out = resolve_output_path(input, target.ext(), opts)
        .ok_or_else(|| anyhow!("Hedef dosya zaten mevcut (atlandı)"))?;
    write_sheets_to_target(engines, &sheets, input, &out, target, opts, notes)
}

fn route_from_markup_or_text(
    engines: &DetectedEngines,
    input: &Path,
    src: FileFormat,
    target: FileFormat,
    opts: &ConversionOptions,
    notes: &mut Vec<String>,
) -> Result<(Vec<PathBuf>, String)> {
    let text = read_text_smart(input)?;
    let title = input.file_stem().and_then(|s| s.to_str()).unwrap_or("Belge");
    let out = resolve_output_path(input, target.ext(), opts)
        .ok_or_else(|| anyhow!("Hedef dosya zaten mevcut (atlandı)"))?;

    match target {
        FileFormat::Html => {
            let html = match src {
                FileFormat::Md => markdown_to_html_page(&text, title),
                FileFormat::Txt => plain_text_to_html_page(&text, title),
                _ => text,
            };
            std::fs::write(&out, html)?;
            Ok((vec![out], "Saf Rust".into()))
        }
        FileFormat::Pdf => {
            if engines.edge_or_chrome.is_some() {
                let (tmp_dir, tmp_html) = temp_named_html(title)?;
                let html = match src {
                    FileFormat::Md => markdown_to_html_page(&text, title),
                    FileFormat::Txt => plain_text_to_html_page(&text, title),
                    FileFormat::Svg => format!(
                        r#"<!DOCTYPE html><html><head><meta charset="utf-8"/><title>{}</title></head><body style="margin:0;display:flex;justify-content:center;align-items:center">{text}</body></html>"#,
                        xml_escape(title)
                    ),
                    FileFormat::Html => ensure_html_title(&text, title),
                    _ => text,
                };
                std::fs::write(&tmp_html, html)?;
                let res = html_to_pdf_browser(engines, &tmp_html, &out);
                let _ = std::fs::remove_dir_all(&tmp_dir);
                if res.is_ok() {
                    return Ok((vec![out], "Edge/Chrome Headless".into()));
                }
            }
            if engines.has_word_com && src != FileFormat::Svg {
                convert_with_word(input, &out, FileFormat::Pdf, opts.timeout_secs)?;
                return Ok((vec![out], "Microsoft Word COM".into()));
            }
            Err(anyhow!("PDF baskı motoru bulunamadı (Edge/Chrome veya Word gerekli)"))
        }
        FileFormat::Docx => {
            if engines.pandoc.is_some() && src == FileFormat::Md {
                if convert_with_pandoc(engines, input, &out).is_ok() {
                    return Ok((vec![out], "Pandoc".into()));
                }
            }
            let plain = if src == FileFormat::Html {
                html_to_plain_text(&text)
            } else {
                text
            };
            write_docx_from_text(&out, title, &plain)?;
            Ok((vec![out], "Saf Rust DOCX".into()))
        }
        FileFormat::Pptx => {
            let plain = if src == FileFormat::Html {
                html_to_plain_text(&text)
            } else {
                text
            };
            let slides = text_to_slides(&plain, 750);
            write_pptx(&out, &slides, opts.slide_aspect)?;
            Ok((vec![out], "Saf Rust OOXML".into()))
        }
        FileFormat::Rtf => {
            let plain = if src == FileFormat::Html {
                html_to_plain_text(&text)
            } else {
                text
            };
            std::fs::write(&out, text_to_rtf(&plain))?;
            Ok((vec![out], "Saf Rust RTF".into()))
        }
        FileFormat::Txt | FileFormat::Md => {
            let plain = if src == FileFormat::Html {
                html_to_plain_text(&text)
            } else {
                text
            };
            std::fs::write(&out, plain)?;
            Ok((vec![out], "Saf Rust".into()))
        }
        t if t.is_image() && src == FileFormat::Svg => {
            // SVG -> PDF -> tek görsel (orijinal dosya adını korur!)
            let tmp_pdf = std::env::temp_dir().join(format!("omni_svg_{}.pdf", uuid::Uuid::new_v4()));
            let (tmp_dir, tmp_html) = temp_named_html(title)?;
            let html = format!(
                r#"<!DOCTYPE html><html><head><meta charset="utf-8"/><title>{}</title></head><body style="margin:0;background:white;display:flex;justify-content:center;align-items:center">{text}</body></html>"#,
                xml_escape(title)
            );
            std::fs::write(&tmp_html, html)?;
            let pdf_res = html_to_pdf_browser(engines, &tmp_html, &tmp_pdf);
            let _ = std::fs::remove_dir_all(&tmp_dir);
            pdf_res?;
            let res = render_pdf_pages_with_stem(engines, &tmp_pdf, t, opts, notes, title, true);
            let _ = std::fs::remove_file(&tmp_pdf);
            res
        }
        _ => Err(anyhow!("{} → {} desteklenmiyor", src.label_tr(), target.label_tr())),
    }
}

fn route_from_data(
    engines: &DetectedEngines,
    input: &Path,
    src: FileFormat,
    target: FileFormat,
    opts: &ConversionOptions,
    notes: &mut Vec<String>,
) -> Result<(Vec<PathBuf>, String)> {
    let out = resolve_output_path(input, target.ext(), opts)
        .ok_or_else(|| anyhow!("Hedef dosya zaten mevcut (atlandı)"))?;
    let stem = input.file_stem().and_then(|s| s.to_str()).unwrap_or("veri");

    // CSV / TSV -> sheet doğrudan
    if matches!(src, FileFormat::Csv | FileFormat::Tsv) {
        let hint = if src == FileFormat::Tsv { Some('\t') } else { None };
        let sheet = read_csv_to_sheet(input, hint)?;
        return write_sheets_to_target(engines, &[sheet], input, &out, target, opts, notes);
    }

    let val = parse_structured_value(input)?;
    match target {
        FileFormat::Json => {
            std::fs::write(&out, serde_json::to_string_pretty(&val)?)?;
            Ok((vec![out], "Saf Rust (serde_json)".into()))
        }
        FileFormat::Yaml => {
            std::fs::write(&out, serde_yaml::to_string(&val)?)?;
            Ok((vec![out], "Saf Rust (serde_yaml)".into()))
        }
        FileFormat::Toml => {
            // TOML kök düzeyi tablo (object) gerektirir; dizi veya skaler değerleri güvenle sar
            let normalized = match val {
                serde_json::Value::Object(_) => val,
                serde_json::Value::Array(_) => serde_json::json!({ "rows": val }),
                other => serde_json::json!({ "value": other }),
            };
            let tv: toml::Value = serde_json::from_value(normalized).context("TOML yapısına uygun değil")?;
            std::fs::write(&out, toml::to_string_pretty(&tv)?)?;
            Ok((vec![out], "Saf Rust (toml)".into()))
        }
        FileFormat::Xml => {
            std::fs::write(&out, value_to_xml(&val, stem))?;
            Ok((vec![out], "Saf Rust XML".into()))
        }
        FileFormat::Txt => {
            std::fs::write(&out, serde_json::to_string_pretty(&val)?)?;
            Ok((vec![out], "Saf Rust".into()))
        }
        _ => {
            let sheets = json_to_sheets(&val, stem);
            write_sheets_to_target(engines, &sheets, input, &out, target, opts, notes)
        }
    }
}

fn write_sheets_to_target(
    engines: &DetectedEngines,
    sheets: &[SheetData],
    input: &Path,
    out: &Path,
    target: FileFormat,
    opts: &ConversionOptions,
    notes: &mut Vec<String>,
) -> Result<(Vec<PathBuf>, String)> {
    let title = input.file_stem().and_then(|s| s.to_str()).unwrap_or("Tablo");
    match target {
        FileFormat::Xlsx => {
            write_xlsx(out, sheets)?;
            Ok((vec![out.to_path_buf()], "Saf Rust (rust_xlsxwriter)".into()))
        }
        FileFormat::Csv | FileFormat::Tsv => {
            let delim = if target == FileFormat::Tsv {
                '\t'
            } else {
                opts.csv_delimiter
            };
            if sheets.len() <= 1 {
                if let Some(s) = sheets.first() {
                    write_sheet_to_csv(out, s, delim)?;
                } else {
                    std::fs::write(out, "")?;
                }
                Ok((vec![out.to_path_buf()], "Saf Rust (csv)".into()))
            } else {
                let mut outs = Vec::new();
                let dir = out.parent().unwrap_or_else(|| Path::new("."));
                for s in sheets {
                    let safe: String = s
                        .name
                        .chars()
                        .map(|c| if c.is_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
                        .collect();
                    let p = dir.join(format!("{title}_{safe}.{}", target.ext()));
                    write_sheet_to_csv(&p, s, delim)?;
                    outs.push(p);
                }
                notes.push(format!("{} sayfa ayrı dosyalara aktarıldı", outs.len()));
                Ok((outs, "Saf Rust (csv)".into()))
            }
        }
        FileFormat::Json => {
            let v = sheets_to_json_value(sheets);
            std::fs::write(out, serde_json::to_string_pretty(&v)?)?;
            Ok((vec![out.to_path_buf()], "Saf Rust (serde_json)".into()))
        }
        FileFormat::Yaml => {
            let v = sheets_to_json_value(sheets);
            std::fs::write(out, serde_yaml::to_string(&v)?)?;
            Ok((vec![out.to_path_buf()], "Saf Rust (serde_yaml)".into()))
        }
        FileFormat::Toml => {
            let v = sheets_to_json_value(sheets);
            let wrapped = serde_json::json!({ "rows": v });
            let tv: toml::Value = serde_json::from_value(wrapped)?;
            std::fs::write(out, toml::to_string_pretty(&tv)?)?;
            Ok((vec![out.to_path_buf()], "Saf Rust (toml)".into()))
        }
        FileFormat::Xml => {
            let v = sheets_to_json_value(sheets);
            std::fs::write(out, value_to_xml(&v, title))?;
            Ok((vec![out.to_path_buf()], "Saf Rust XML".into()))
        }
        FileFormat::Html => {
            std::fs::write(out, sheet_to_html_page(sheets, title))?;
            Ok((vec![out.to_path_buf()], "Saf Rust HTML".into()))
        }
        FileFormat::Md => {
            std::fs::write(out, sheet_to_markdown(sheets))?;
            Ok((vec![out.to_path_buf()], "Saf Rust Markdown".into()))
        }
        FileFormat::Txt => {
            let mut txt = String::new();
            for s in sheets {
                txt.push_str(&format!("=== {} ===\n", s.name));
                for r in &s.rows {
                    txt.push_str(&r.join("\t"));
                    txt.push('\n');
                }
                txt.push('\n');
            }
            std::fs::write(out, txt)?;
            Ok((vec![out.to_path_buf()], "Saf Rust".into()))
        }
        FileFormat::Docx => {
            write_docx_from_text(out, title, &sheet_to_markdown(sheets))?;
            Ok((vec![out.to_path_buf()], "Saf Rust DOCX".into()))
        }
        FileFormat::Pdf => {
            let html = sheet_to_html_page(sheets, title);
            let (tmp_dir, tmp) = temp_named_html(title)?;
            std::fs::write(&tmp, html)?;
            let res = html_to_pdf_browser(engines, &tmp, out);
            let _ = std::fs::remove_dir_all(&tmp_dir);
            res?;
            Ok((vec![out.to_path_buf()], "Edge/Chrome Headless".into()))
        }
        _ => Err(anyhow!("Tablo → {} dönüşümü desteklenmiyor", target.label_tr())),
    }
}

fn write_extracted_doc(
    engines: &DetectedEngines,
    doc: &crate::converters::ooxml_reader::ExtractedDocument,
    input: &Path,
    target: FileFormat,
    opts: &ConversionOptions,
    notes: &mut Vec<String>,
) -> Result<(Vec<PathBuf>, String)> {
    let out = resolve_output_path(input, target.ext(), opts)
        .ok_or_else(|| anyhow!("Hedef dosya zaten mevcut (atlandı)"))?;
    match target {
        FileFormat::Txt => {
            std::fs::write(&out, doc.to_plain_text())?;
            Ok((vec![out], "Saf Rust OOXML".into()))
        }
        FileFormat::Md => {
            std::fs::write(&out, doc.to_markdown())?;
            Ok((vec![out], "Saf Rust OOXML".into()))
        }
        FileFormat::Html => {
            std::fs::write(&out, markdown_to_html_page(&doc.to_markdown(), &doc.title))?;
            Ok((vec![out], "Saf Rust OOXML".into()))
        }
        FileFormat::Json => {
            let val = serde_json::json!({
                "title": doc.title,
                "sections": doc.sections.iter().map(|s| serde_json::json!({
                    "heading": s.heading,
                    "paragraphs": s.paragraphs,
                    "tables": s.tables,
                })).collect::<Vec<_>>()
            });
            std::fs::write(&out, serde_json::to_string_pretty(&val)?)?;
            Ok((vec![out], "Saf Rust OOXML".into()))
        }
        FileFormat::Pptx => {
            let slides = text_to_slides(&doc.to_markdown(), 750);
            write_pptx(&out, &slides, opts.slide_aspect)?;
            notes.push("Belge içeriği başlıklara göre slaytlara bölündü".into());
            Ok((vec![out], "Saf Rust OOXML".into()))
        }
        FileFormat::Pdf => {
            let (tmp_dir, tmp) = temp_named_html(&doc.title)?;
            std::fs::write(&tmp, markdown_to_html_page(&doc.to_markdown(), &doc.title))?;
            let res = html_to_pdf_browser(engines, &tmp, &out);
            let _ = std::fs::remove_dir_all(&tmp_dir);
            res?;
            Ok((vec![out], "Edge/Chrome Headless".into()))
        }
        FileFormat::Docx => {
            write_docx_from_text(&out, &doc.title, &doc.to_markdown())?;
            Ok((vec![out], "Saf Rust DOCX".into()))
        }
        FileFormat::Rtf => {
            std::fs::write(&out, text_to_rtf(&doc.to_plain_text()))?;
            Ok((vec![out], "Saf Rust RTF".into()))
        }
        _ => Err(anyhow!("{} formatına dönüşüm desteklenmiyor", target.label_tr())),
    }
}

/// PDF sayfalarını görsel dosyalarına dönüştürür; orijinal dosya adını (`stem`) korur.
fn render_pdf_pages_with_stem(
    engines: &DetectedEngines,
    pdf_path: &Path,
    target: FileFormat,
    opts: &ConversionOptions,
    notes: &mut Vec<String>,
    stem: &str,
    prefer_single_direct: bool,
) -> Result<(Vec<PathBuf>, String)> {
    let base_dir = opts
        .output_dir
        .clone()
        .or_else(|| pdf_path.parent().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."));
    let tmp_dir = std::env::temp_dir().join(format!("omni_pdfimg_{}", uuid::Uuid::new_v4()));
    let (pngs, eng) = render_pdf_to_images(
        engines,
        pdf_path,
        &tmp_dir,
        opts.dpi,
        &opts.page_range,
        opts.timeout_secs,
    )?;

    let mut outputs = Vec::new();
    let single_direct = prefer_single_direct && pngs.len() == 1;
    let out_dir = if single_direct {
        let _ = std::fs::create_dir_all(&base_dir);
        base_dir
    } else {
        let d = base_dir.join(format!("{stem}_sayfalar"));
        let _ = std::fs::create_dir_all(&d);
        d
    };

    for (i, png_path) in pngs.iter().enumerate() {
        let target_path = if single_direct {
            out_dir.join(format!("{stem}.{}", target.ext()))
        } else {
            out_dir.join(format!("{stem}_s{:03}.{}", i + 1, target.ext()))
        };
        if target == FileFormat::Png
            && opts.rotate_deg == 0
            && !opts.grayscale
            && opts.resize_max_width.is_none()
            && opts.resize_max_height.is_none()
        {
            std::fs::copy(png_path, &target_path)?;
        } else {
            let img = load_and_transform(png_path, opts)?;
            save_image(&img, &target_path, target, opts.jpeg_quality)?;
        }
        outputs.push(target_path);
    }
    let _ = std::fs::remove_dir_all(&tmp_dir);
    if !single_direct {
        notes.push(format!("{} sayfa → {}", outputs.len(), out_dir.display()));
    }
    Ok((outputs, eng))
}

fn route_from_image_ocr(
    engines: &DetectedEngines,
    input: &Path,
    target: FileFormat,
    opts: &ConversionOptions,
    notes: &mut Vec<String>,
) -> Result<(Vec<PathBuf>, String)> {
    let out = resolve_output_path(input, target.ext(), opts)
        .ok_or_else(|| anyhow!("Hedef dosya zaten mevcut (atlandı)"))?;
    let title = input.file_stem().and_then(|s| s.to_str()).unwrap_or("OCR");

    // 1. İsteğe bağlı Yerel VLM (Qwen3-VL-8B / Ollama) — iş bitince VRAM otomatik boşaltılır!
    if opts.vlm.enabled {
        let mut guard = VlmUnloadGuard::new(&opts.vlm);
        guard.mark_used();
        match vlm::infer_images(&opts.vlm, &[input.to_path_buf()], target, false) {
            Ok(vlm_text) => {
                let eng_label = format!("Yerel VLM ({})", opts.vlm.model);
                match target {
                    FileFormat::Txt => {
                        std::fs::write(&out, &vlm_text)?;
                    }
                    FileFormat::Md => {
                        std::fs::write(&out, &vlm_text)?;
                    }
                    FileFormat::Html => {
                        std::fs::write(&out, markdown_to_html_page(&vlm_text, title))?;
                    }
                    FileFormat::Docx => {
                        write_docx_from_text(&out, title, &vlm_text)?;
                    }
                    FileFormat::Rtf => {
                        std::fs::write(&out, text_to_rtf(&vlm_text))?;
                    }
                    FileFormat::Json => {
                        let json_out = normalize_vlm_json(&vlm_text, input, &eng_label);
                        std::fs::write(&out, json_out)?;
                    }
                    FileFormat::Xlsx | FileFormat::Csv | FileFormat::Tsv => {
                        write_vlm_table_output(&[vlm_text.clone()], input, &out, target, opts)?;
                    }
                    _ => return Err(anyhow!("Görsel VLM → {} desteklenmiyor", target.label_tr())),
                }
                notes.push(format!("{} karakter üretildi", vlm_text.chars().count()));
                if opts.vlm.unload_after_job {
                    notes.push("VRAM otomatik boşaltıldı".into());
                }
                return Ok((vec![out], eng_label));
            }
            Err(e) => {
                if opts.vlm.auto_fallback_ocr {
                    notes.push(format!("VLM atlandı ({e:#}), Yerel WinRT OCR'a geçildi"));
                } else {
                    return Err(e);
                }
            }
        }
    }

    if !engines.has_winrt_ocr {
        return Err(anyhow!(
            "Görselden metin okumak (OCR) için Windows 10/11 OCR dil paketi veya etkin Qwen3-VL gerekli"
        ));
    }
    let text = ocr_image_single(input, None, opts.timeout_secs)?;
    let pages = vec![(1usize, text.clone())];
    let md = structure_pages_as_markdown(&pages);
    let eng_label = format!("Windows Yerel OCR ({})", engines.ocr_languages.join(", "));

    match target {
        FileFormat::Txt => {
            std::fs::write(&out, &text)?;
        }
        FileFormat::Md => {
            std::fs::write(&out, &md)?;
        }
        FileFormat::Html => {
            std::fs::write(&out, markdown_to_html_page(&md, title))?;
        }
        FileFormat::Docx => {
            write_docx_from_text(&out, title, &md)?;
        }
        FileFormat::Rtf => {
            std::fs::write(&out, text_to_rtf(&text))?;
        }
        FileFormat::Json => {
            let val = serde_json::json!({
                "file": input.file_name().and_then(|s| s.to_str()).unwrap_or(""),
                "engine": eng_label,
                "text": text,
                "lines": text.lines().collect::<Vec<_>>()
            });
            std::fs::write(&out, serde_json::to_string_pretty(&val)?)?;
        }
        FileFormat::Xlsx | FileFormat::Csv | FileFormat::Tsv => {
            let (sheets, table_detected) = pdf_pages_to_sheets(&pages);
            if target == FileFormat::Xlsx {
                write_xlsx(&out, &sheets)?;
            } else {
                let delim = if target == FileFormat::Tsv { '\t' } else { opts.csv_delimiter };
                write_sheet_to_csv(&out, &sheets[0], delim)?;
            }
            if table_detected {
                notes.push("Görseldeki tablo sütunları algılandı".into());
            }
        }
        _ => return Err(anyhow!("Görsel OCR → {} desteklenmiyor", target.label_tr())),
    }

    if text.trim().is_empty() {
        notes.push("Görselde okunabilir metin bulunamadı".into());
    } else {
        notes.push(format!("{} karakter okundu", text.chars().count()));
    }
    Ok((vec![out], eng_label))
}

fn run_vlm_on_pdf(
    engines: &DetectedEngines,
    input: &Path,
    target: FileFormat,
    opts: &ConversionOptions,
    notes: &mut Vec<String>,
) -> Result<(Vec<String>, String)> {
    let tmp_dir = std::env::temp_dir().join(format!("omni_pdfvlm_{}", uuid::Uuid::new_v4()));
    let (pngs, _) = render_pdf_to_images(
        engines,
        input,
        &tmp_dir,
        opts.dpi.clamp(120, 220),
        &opts.page_range,
        opts.timeout_secs,
    )?;
    if pngs.is_empty() {
        let _ = std::fs::remove_dir_all(&tmp_dir);
        return Err(anyhow!("PDF sayfası görselleştirilemedi"));
    }

    let mut guard = VlmUnloadGuard::new(&opts.vlm);
    let mut outputs = Vec::with_capacity(pngs.len());
    for (idx, png_path) in pngs.iter().enumerate() {
        guard.mark_used();
        let keep_for_next = idx + 1 < pngs.len();
        match vlm::infer_images(&opts.vlm, &[png_path.clone()], target, keep_for_next) {
            Ok(txt) => outputs.push(txt),
            Err(e) => {
                let _ = std::fs::remove_dir_all(&tmp_dir);
                return Err(e);
            }
        }
    }
    let _ = std::fs::remove_dir_all(&tmp_dir);
    notes.push(format!("{} sayfa Qwen3-VL ile işlendi", outputs.len()));
    if opts.vlm.unload_after_job {
        notes.push("VRAM otomatik boşaltıldı".into());
    }
    Ok((outputs, format!("Yerel VLM ({})", opts.vlm.model)))
}

fn normalize_vlm_json(raw: &str, input: &Path, engine: &str) -> String {
    if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(raw) {
        return serde_json::to_string_pretty(&parsed).unwrap_or_else(|_| raw.to_string());
    }
    let wrapped = serde_json::json!({
        "file": input.file_name().and_then(|s| s.to_str()).unwrap_or(""),
        "engine": engine,
        "content": raw
    });
    serde_json::to_string_pretty(&wrapped).unwrap_or_else(|_| raw.to_string())
}

fn format_vlm_doc_output(
    pages_text: &[String],
    input: &Path,
    title: &str,
    target: FileFormat,
) -> Result<String> {
    let combined = if pages_text.len() == 1 {
        pages_text[0].clone()
    } else {
        pages_text
            .iter()
            .enumerate()
            .map(|(i, t)| format!("## Sayfa {}\n\n{t}", i + 1))
            .collect::<Vec<_>>()
            .join("\n\n---\n\n")
    };
    match target {
        FileFormat::Txt | FileFormat::Md => Ok(combined),
        FileFormat::Html => Ok(markdown_to_html_page(&combined, title)),
        FileFormat::Json => {
            if pages_text.len() == 1 {
                Ok(normalize_vlm_json(&pages_text[0], input, "Yerel VLM"))
            } else {
                let items: Vec<serde_json::Value> = pages_text
                    .iter()
                    .enumerate()
                    .map(|(i, t)| {
                        let data = serde_json::from_str::<serde_json::Value>(t)
                            .unwrap_or_else(|_| serde_json::Value::String(t.clone()));
                        serde_json::json!({ "page": i + 1, "data": data })
                    })
                    .collect();
                let val = serde_json::json!({
                    "file": input.file_name().and_then(|s| s.to_str()).unwrap_or(""),
                    "page_count": pages_text.len(),
                    "pages": items
                });
                Ok(serde_json::to_string_pretty(&val)?)
            }
        }
        _ => Ok(combined),
    }
}

fn write_vlm_table_output(
    pages_text: &[String],
    input: &Path,
    out: &Path,
    target: FileFormat,
    opts: &ConversionOptions,
) -> Result<()> {
    let stem = input.file_stem().and_then(|s| s.to_str()).unwrap_or("Tablo");
    let mut all_sheets = Vec::new();
    for (idx, txt) in pages_text.iter().enumerate() {
        let name = if pages_text.len() == 1 {
            stem.to_string()
        } else {
            format!("Sayfa_{}", idx + 1)
        };
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(txt) {
            let normalized = unwrap_single_array(val);
            let mut sh = json_to_sheets(&normalized, &name);
            all_sheets.append(&mut sh);
        } else {
            let (mut sh, _) = pdf_pages_to_sheets(&[(idx + 1, txt.clone())]);
            all_sheets.append(&mut sh);
        }
    }
    if all_sheets.is_empty() {
        all_sheets.push(SheetData {
            name: "Tablo".into(),
            rows: vec![vec!["İçerik".into()]],
        });
    }
    if target == FileFormat::Xlsx {
        write_xlsx(out, &all_sheets)?;
    } else {
        let delim = if target == FileFormat::Tsv { '\t' } else { opts.csv_delimiter };
        write_sheet_to_csv(out, &all_sheets[0], delim)?;
    }
    Ok(())
}

fn pdf_text_to_legacy_doc(
    engines: &DetectedEngines,
    out: &Path,
    title: &str,
    combined_md: &str,
    ext_eng: &str,
    target: FileFormat,
    opts: &ConversionOptions,
) -> Result<(Vec<PathBuf>, String)> {
    let tmp_dir = std::env::temp_dir().join(format!("omni_pdfdoc_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&tmp_dir)?;
    let safe_stem = sanitize_temp_stem(title);
    let tmp_docx = tmp_dir.join(format!("{safe_stem}.docx"));
    let res = (|| -> Result<(Vec<PathBuf>, String)> {
        write_docx_from_text(&tmp_docx, title, combined_md)?;
        if engines.has_word_com
            && convert_with_word(&tmp_docx, out, target, opts.timeout_secs).is_ok()
        {
            return Ok((
                vec![out.to_path_buf()],
                format!("{ext_eng} + Saf Rust DOCX + Microsoft Word COM"),
            ));
        }
        if engines.libreoffice.is_some() {
            if let Some(parent) = out.parent() {
                if let Ok(lo_out) =
                    convert_with_libreoffice(engines, &tmp_docx, parent, target.ext())
                {
                    if lo_out != out {
                        let _ = std::fs::rename(&lo_out, out);
                    }
                    return Ok((
                        vec![out.to_path_buf()],
                        format!("{ext_eng} + Saf Rust DOCX + LibreOffice Headless"),
                    ));
                }
            }
        }
        Err(anyhow!(
            "PDF → {} için Microsoft Word veya LibreOffice gerekli",
            target.label_tr()
        ))
    })();
    let _ = std::fs::remove_dir_all(&tmp_dir);
    res
}

fn sanitize_temp_stem(stem: &str) -> String {
    let cleaned: String = stem
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            _ => c,
        })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "belge".to_string()
    } else {
        trimmed.to_string()
    }
}

fn temp_named_html(stem: &str) -> Result<(PathBuf, PathBuf)> {
    let tmp_dir = std::env::temp_dir().join(format!("omni_html_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&tmp_dir)?;
    let tmp_html = tmp_dir.join(format!("{}.html", sanitize_temp_stem(stem)));
    Ok((tmp_dir, tmp_html))
}

fn ensure_html_title(html: &str, stem: &str) -> String {
    let lower = html.to_ascii_lowercase();
    if lower.contains("<title") {
        return html.to_string();
    }
    let title_tag = format!("<title>{}</title>", xml_escape(stem));
    if let Some(pos) = lower.find("<head>") {
        let insert_at = pos + "<head>".len();
        return format!("{}{title_tag}{}", &html[..insert_at], &html[insert_at..]);
    }
    format!("{title_tag}\n{html}")
}

fn unwrap_single_array(v: serde_json::Value) -> serde_json::Value {
    if let serde_json::Value::Object(map) = v {
        if map.len() == 1 && map.values().next().is_some_and(serde_json::Value::is_array) {
            if let Some((_, arr)) = map.into_iter().next() {
                return arr;
            }
            return serde_json::Value::Array(Vec::new());
        }
        return serde_json::Value::Object(map);
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unwraps_single_key_array_object() {
        let obj = serde_json::json!({"rows": [{"a": 1}, {"a": 2}]});
        let unwrapped = unwrap_single_array(obj);
        assert_eq!(unwrapped.as_array().map(|a| a.len()), Some(2));

        let arr = serde_json::json!([{"a": 1}]);
        assert_eq!(unwrap_single_array(arr.clone()), arr);
    }

    #[test]
    fn injects_title_into_untitled_html() {
        let html = "<!DOCTYPE html><html><head><meta charset=\"utf-8\"/></head><body>x</body></html>";
        let with_title = ensure_html_title(html, "Rapor & Özet");
        assert!(with_title.contains("<title>Rapor &amp; Özet</title>"));

        let already = "<html><head><title>Var</title></head><body></body></html>";
        assert_eq!(ensure_html_title(already, "Yeni"), already);
    }
}
