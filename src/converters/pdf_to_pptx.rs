use crate::engines::{hide_console, DetectedEngines};
use crate::engines::external::render_pdf_pdftoppm;
use crate::engines::office_com::render_pdf_winrt;
use crate::converters::ooxml_writer::{
    write_pptx, SlideSpec, SlideTextBox, SlideTextLine, SlideTextRun,
};
use crate::converters::pdf_tools::extract_text_rust;
use crate::core::types::{parse_page_range, ConversionOptions, PdfToPptxMode};
use anyhow::{anyhow, Context, Result};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Deserialize)]
struct PyManifest {
    pages: Vec<PyPage>,
}

#[derive(Debug, Deserialize)]
struct PyPage {
    #[allow(dead_code)]
    page_num: usize,
    width_pt: f64,
    height_pt: f64,
    image_path: Option<String>,
    #[serde(default)]
    image_ext: Option<String>,
    image_width: u32,
    image_height: u32,
    text: String,
    blocks: Vec<PyBlock>,
}

#[derive(Debug, Deserialize)]
struct PyBlock {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    lines: Vec<PyLine>,
}

#[derive(Debug, Deserialize)]
struct PyRun {
    text: String,
    size: f64,
    bold: bool,
    italic: bool,
    color: String,
    font: String,
}

#[derive(Debug, Deserialize)]
struct PyLine {
    text: String,
    size: f64,
    bold: bool,
    italic: bool,
    color: String,
    font: String,
    #[serde(default)]
    runs: Vec<PyRun>,
}

const PYMUPDF_SCRIPT: &str = r#"
import json, os, sys
try:
    import pymupdf
except ImportError:
    import fitz as pymupdf

pdf_path, out_dir, dpi_s, mode, page_list_json, render_bg_s = sys.argv[1:7]
dpi = int(dpi_s)
render_bg = render_bg_s == "1"
wanted = json.loads(page_list_json)

os.makedirs(out_dir, exist_ok=True)
doc = pymupdf.open(pdf_path)
total = len(doc)
if not wanted:
    wanted = list(range(1, total + 1))

def group_lines_into_boxes(raw_lines):
    # Yatay/dikey konuma göre doğal paragrafları gruplar; ayrı sütun/diyagram etiketlerini asla birleştirmez
    raw_lines.sort(key=lambda r: (round(r["y0"], 1), round(r["x0"], 1)))
    groups = []
    for ln in raw_lines:
        placed = False
        for g in reversed(groups):
            prev = g["items"][-1]
            v_gap = ln["y0"] - prev["y1"]
            line_h = max(prev["y1"] - prev["y0"], prev["size"], 8.0)
            # Dikey boşluk makul olmalı (aynı paragraf satırları)
            if v_gap < -line_h * 0.35 or v_gap > line_h * 0.75:
                continue
            # Yatay olarak ayrık iki kutu olmamalı (ör. yan yana diyagram/sütun başlıkları)
            h_overlap = min(prev["x1"], ln["x1"]) - max(prev["x0"], ln["x0"])
            if h_overlap <= 0:
                continue
            # Sol hiza yakın olmalı (ilk satır girintisine izin ver)
            x_diff = abs(ln["x0"] - g["x0"])
            if x_diff > 48.0:
                continue
            # Aynı font boyutu ve ana renk olmalı
            if abs(ln["size"] - prev["size"]) > 1.8:
                continue
            if ln["color"] != prev["color"]:
                continue
            g["items"].append(ln)
            g["x0"] = min(g["x0"], ln["x0"])
            g["y0"] = min(g["y0"], ln["y0"])
            g["x1"] = max(g["x1"], ln["x1"])
            g["y1"] = max(g["y1"], ln["y1"])
            placed = True
            break
        if not placed:
            groups.append({
                "x0": ln["x0"], "y0": ln["y0"],
                "x1": ln["x1"], "y1": ln["y1"],
                "items": [ln],
            })
    out = []
    for g in groups:
        out.append({
            "x0": g["x0"], "y0": g["y0"],
            "x1": g["x1"], "y1": g["y1"],
            "lines": [{
                "text": it["text"],
                "size": it["size"],
                "bold": it["bold"],
                "italic": it["italic"],
                "color": it["color"],
                "font": it["font"],
                "runs": it["runs"],
            } for it in g["items"]],
        })
    return out

pages_out = []
for pnum in wanted:
    if pnum < 1 or pnum > total:
        continue
    page = doc[pnum - 1]
    rect = page.rect
    img_path = None
    img_ext = "png"
    img_w = 0
    img_h = 0

    full_text = page.get_text("text") or ""
    blocks_out = []

    if mode == "editable":
        d = page.get_text("dict")
        raw_lines = []
        redact_rects = []
        for b in d.get("blocks", []):
            if b.get("type") != 0:
                continue
            for ln in b.get("lines", []):
                spans = ln.get("spans", [])
                if not spans:
                    continue
                runs = []
                full_ln = []
                for sp in spans:
                    stxt = sp.get("text", "")
                    if not stxt:
                        continue
                    flags = int(sp.get("flags", 0))
                    font_name = str(sp.get("font", "Arial"))
                    color_int = int(sp.get("color", 0)) & 0xFFFFFF
                    runs.append({
                        "text": stxt,
                        "size": float(sp.get("size", 12.0)),
                        "bold": bool(flags & 16) or ("Bold" in font_name),
                        "italic": bool(flags & 2) or ("Italic" in font_name or "Oblique" in font_name),
                        "color": f"{color_int:06X}",
                        "font": font_name,
                    })
                    full_ln.append(stxt)
                    sb = sp.get("bbox")
                    if sb and stxt.strip():
                        redact_rects.append(pymupdf.Rect(sb))
                txt = "".join(full_ln).strip()
                if not txt or not runs:
                    continue
                lx0, ly0, lx1, ly1 = ln.get("bbox", (0, 0, 100, 20))
                lead = max(runs, key=lambda r: len(r["text"].strip()))
                raw_lines.append({
                    "x0": float(lx0), "y0": float(ly0),
                    "x1": float(lx1), "y1": float(ly1),
                    "text": txt,
                    "size": lead["size"],
                    "bold": lead["bold"],
                    "italic": lead["italic"],
                    "color": lead["color"],
                    "font": lead["font"],
                    "runs": runs,
                })
        blocks_out = group_lines_into_boxes(raw_lines)

        # Görsel, logo, bayrak, diyagram varsa tek page.rect redaction ile metinleri silip hızlı JPEG arka plan üret
        has_visuals = render_bg or bool(page.get_images()) or bool(page.get_drawings())
        if has_visuals:
            try:
                page.add_redact_annot(page.rect, fill=False)
                page.apply_redactions(
                    images=pymupdf.PDF_REDACT_IMAGE_NONE,
                    graphics=pymupdf.PDF_REDACT_LINE_ART_NONE,
                )
            except Exception:
                pass
            bg_dpi = min(dpi, 150)
            pix = page.get_pixmap(dpi=bg_dpi, alpha=False)
            img_path = os.path.join(out_dir, f"page_{pnum:04d}.jpg")
            pix.save(img_path, jpg_quality=90)
            img_ext = "jpg"
            img_w = pix.width
            img_h = pix.height
    elif mode in ("image", "hybrid") or render_bg:
        pix = page.get_pixmap(dpi=dpi, alpha=False)
        img_path = os.path.join(out_dir, f"page_{pnum:04d}.png")
        pix.save(img_path)
        img_ext = "png"
        img_w = pix.width
        img_h = pix.height

    pages_out.append({
        "page_num": pnum,
        "width_pt": float(rect.width),
        "height_pt": float(rect.height),
        "image_path": img_path,
        "image_ext": img_ext if img_path else "png",
        "image_width": img_w,
        "image_height": img_h,
        "text": full_text,
        "blocks": blocks_out,
    })

manifest_path = os.path.join(out_dir, "manifest.json")
with open(manifest_path, "w", encoding="utf-8") as f:
    json.dump({"pages": pages_out}, f, ensure_ascii=False)
print(manifest_path)
"#;

/// Yüksek kaliteli PDF -> PPTX dönüştürücü (3 mod + otomatik motor fallback)
pub fn convert_pdf_to_pptx(
    engines: &DetectedEngines,
    input: &Path,
    output: &Path,
    opts: &ConversionOptions,
) -> Result<(String, Vec<String>)> {
    let temp_dir = std::env::temp_dir().join(format!("omniconvert_pptx_{}", uuid::Uuid::new_v4()));
    let _ = std::fs::create_dir_all(&temp_dir);

    let res = run_pdf_to_pptx_inner(engines, input, output, opts, &temp_dir);
    let _ = std::fs::remove_dir_all(&temp_dir);
    res
}

fn run_pdf_to_pptx_inner(
    engines: &DetectedEngines,
    input: &Path,
    output: &Path,
    opts: &ConversionOptions,
    temp_dir: &Path,
) -> Result<(String, Vec<String>)> {
    let mut notes = Vec::new();
    let mode_key = match opts.pdf_to_pptx_mode {
        PdfToPptxMode::ImageExact => "image",
        PdfToPptxMode::HybridWithNotes => "hybrid",
        PdfToPptxMode::EditableText => "editable",
    };

    // 1. Öncelik: PyMuPDF + Saf Rust OOXML PPTX Üretici
    if engines.has_pymupdf {
        if let Some(ref py) = engines.python {
            let page_filter = compute_page_list_json(input, &opts.page_range);
            let script_path = temp_dir.join("extract.py");
            std::fs::write(&script_path, PYMUPDF_SCRIPT)?;

            let mut cmd = Command::new(py);
            hide_console(&mut cmd);
            cmd.env("PYTHONIOENCODING", "utf-8");
            cmd.args([
                script_path.display().to_string().as_str(),
                input.display().to_string().as_str(),
                temp_dir.display().to_string().as_str(),
                opts.dpi.clamp(72, 600).to_string().as_str(),
                mode_key,
                page_filter.as_str(),
                if opts.editable_include_background { "1" } else { "0" },
            ]);

            if let Ok(out) = crate::core::sys::run_command_output(&mut cmd) {
                if out.status.success() {
                    let manifest_path = temp_dir.join("manifest.json");
                    if let Ok(raw) = std::fs::read_to_string(&manifest_path) {
                        let manifest: PyManifest =
                            serde_json::from_str(&raw).context("PyMuPDF çıktısı okunamadı")?;
                        let mut slides = Vec::new();
                        let mut slide_image_paths: Vec<Option<PathBuf>> = Vec::new();
                        for p in manifest.pages {
                            slide_image_paths.push(p.image_path.as_ref().map(PathBuf::from));
                            let img_bytes = if let Some(ref ip) = p.image_path {
                                std::fs::read(ip).ok()
                            } else {
                                None
                            };
                            let text_boxes = p
                                .blocks
                                .into_iter()
                                .map(|b| SlideTextBox {
                                    x_pt: b.x0,
                                    y_pt: b.y0,
                                    w_pt: (b.x1 - b.x0).max(20.0),
                                    h_pt: (b.y1 - b.y0).max(12.0),
                                    lines: b
                                        .lines
                                        .into_iter()
                                        .map(|l| SlideTextLine {
                                            text: l.text,
                                            font_size_pt: l.size,
                                            bold: l.bold,
                                            italic: l.italic,
                                            color_hex: l.color,
                                            font_name: l.font,
                                            runs: l
                                                .runs
                                                .into_iter()
                                                .map(|r| SlideTextRun {
                                                    text: r.text,
                                                    font_size_pt: r.size,
                                                    bold: r.bold,
                                                    italic: r.italic,
                                                    color_hex: r.color,
                                                    font_name: r.font,
                                                })
                                                .collect(),
                                        })
                                        .collect(),
                                })
                                .collect();
                            let notes_text = if opts.pdf_to_pptx_mode == PdfToPptxMode::ImageExact {
                                String::new()
                            } else {
                                p.text
                            };
                            let img_ext: &'static str = match p.image_ext.as_deref() {
                                Some("jpg") | Some("jpeg") => "jpg",
                                _ => "png",
                            };
                            slides.push(SlideSpec {
                                image_bytes: img_bytes,
                                image_ext: img_ext,
                                image_width_px: p.image_width,
                                image_height_px: p.image_height,
                                text_boxes,
                                notes_text,
                                source_w_pt: p.width_pt,
                                source_h_pt: p.height_pt,
                            });
                        }
                        if slides.is_empty() {
                            return Err(anyhow!("PDF içinde dönüştürülecek sayfa bulunamadı"));
                        }
                        // Taranmış sayfalarda (metin boşsa) önce isteğe bağlı Yerel VLM, sonra WinRT OCR ile not ekle
                        let mut engine_label = "PyMuPDF + Saf Rust OOXML".to_string();
                        if opts.pdf_to_pptx_mode == PdfToPptxMode::HybridWithNotes && opts.vlm.enabled {
                            match fill_notes_with_vlm(&mut slides, &slide_image_paths, &opts.vlm) {
                                Ok(filled) if filled > 0 => {
                                    notes.push(format!("{filled} taranmış sayfa Yerel VLM ile notlara eklendi"));
                                    if opts.vlm.unload_after_job {
                                        notes.push("VRAM otomatik boşaltıldı".into());
                                    }
                                    engine_label = format!("PyMuPDF + Yerel VLM ({}) + Saf Rust OOXML", opts.vlm.model);
                                }
                                Ok(_) => {}
                                Err(e) => {
                                    if opts.vlm.auto_fallback_ocr {
                                        notes.push(format!("VLM atlandı ({e:#}), Yerel OCR'a geçildi"));
                                    } else {
                                        return Err(e);
                                    }
                                }
                            }
                        }
                        if opts.pdf_to_pptx_mode == PdfToPptxMode::HybridWithNotes && engines.has_winrt_ocr {
                            let mut ocr_indices = Vec::new();
                            let mut ocr_paths = Vec::new();
                            for (i, sl) in slides.iter().enumerate() {
                                if sl.notes_text.trim().len() < 20 {
                                    if let Some(Some(pb)) = slide_image_paths.get(i) {
                                        if pb.exists() {
                                            ocr_indices.push(i);
                                            ocr_paths.push(pb.clone());
                                        }
                                    }
                                }
                            }
                            if !ocr_paths.is_empty() {
                                if let Ok(ocr_texts) = crate::engines::ocr::ocr_images_batch(&ocr_paths, None, opts.timeout_secs) {
                                    let mut filled = 0usize;
                                    for (idx, txt) in ocr_indices.into_iter().zip(ocr_texts.into_iter()) {
                                        if !txt.trim().is_empty() {
                                            slides[idx].notes_text = txt;
                                            filled += 1;
                                        }
                                    }
                                    if filled > 0 {
                                        notes.push(format!("{filled} taranmış sayfa Windows Yerel OCR ile notlara eklendi"));
                                        engine_label = "PyMuPDF + Windows Yerel OCR + Saf Rust OOXML".to_string();
                                    }
                                }
                            }
                        }
                        notes.push(format!("{} slayt üretildi ({})", slides.len(), opts.pdf_to_pptx_mode.label_tr()));
                        write_pptx(output, &slides, opts.slide_aspect)?;
                        return Ok((engine_label, notes));
                    }
                }
            }
            notes.push("PyMuPDF çağrısı başarısız oldu, yedek motora geçildi".into());
        }
    }

    // 2. Yedek: Poppler pdftoppm veya Windows WinRT PDF + Saf Rust OOXML
    let pngs = if engines.pdftoppm.is_some() {
        render_pdf_pdftoppm(engines, input, temp_dir, opts.dpi)
    } else if engines.winrt_pdf_available {
        render_pdf_winrt(input, temp_dir, opts.dpi, opts.timeout_secs)
    } else {
        Err(anyhow!("PDF görselleştirme motoru bulunamadı"))
    };

    if let Ok(all_pngs) = pngs {
        let selected = parse_page_range(&opts.page_range, all_pngs.len());
        let mut extracted_texts = extract_text_rust(input, &opts.page_range).unwrap_or_default();
        // Taranmış sayfalarda metin boşsa ve konuşmacı notu gerekiyorsa çevrimdışı WinRT OCR çalıştır
        if opts.pdf_to_pptx_mode != PdfToPptxMode::ImageExact && engines.has_winrt_ocr {
            let need_ocr: Vec<(usize, PathBuf)> = selected
                .iter()
                .filter_map(|&pnum| {
                    let existing = extracted_texts
                        .iter()
                        .find(|(n, _)| *n == pnum)
                        .map(|(_, t)| t.trim().len())
                        .unwrap_or(0);
                    if existing < 20 {
                        all_pngs.get(pnum - 1).map(|p| (pnum, p.clone()))
                    } else {
                        None
                    }
                })
                .collect();
            if !need_ocr.is_empty() {
                let paths: Vec<PathBuf> = need_ocr.iter().map(|(_, p)| p.clone()).collect();
                if let Ok(ocr_texts) =
                    crate::engines::ocr::ocr_images_batch(&paths, None, opts.timeout_secs)
                {
                    for ((pnum, _), txt) in need_ocr.into_iter().zip(ocr_texts.into_iter()) {
                        if let Some(entry) = extracted_texts.iter_mut().find(|(n, _)| *n == pnum) {
                            entry.1 = txt;
                        } else {
                            extracted_texts.push((pnum, txt));
                        }
                    }
                    notes.push("Taranmış sayfalar Windows Yerel OCR ile okundu".into());
                }
            }
        }
        let mut slides = Vec::new();
        for pnum in selected {
            if let Some(png_path) = all_pngs.get(pnum - 1) {
                let bytes = std::fs::read(png_path)?;
                let (w, h) = image::image_dimensions(png_path).unwrap_or((1200, 900));
                let note = extracted_texts
                    .iter()
                    .find(|(n, _)| *n == pnum)
                    .map(|(_, t)| t.clone())
                    .unwrap_or_default();
                let w_pt = (w as f64 / opts.dpi.max(72) as f64) * 72.0;
                let h_pt = (h as f64 / opts.dpi.max(72) as f64) * 72.0;
                slides.push(SlideSpec {
                    image_bytes: Some(bytes),
                    image_ext: "png",
                    image_width_px: w,
                    image_height_px: h,
                    text_boxes: Vec::new(),
                    notes_text: if opts.pdf_to_pptx_mode == PdfToPptxMode::ImageExact {
                        String::new()
                    } else {
                        note
                    },
                    source_w_pt: w_pt,
                    source_h_pt: h_pt,
                });
            }
        }
        if !slides.is_empty() {
            notes.push(format!("{} slayt (WinRT/Poppler + Saf Rust OOXML)", slides.len()));
            write_pptx(output, &slides, opts.slide_aspect)?;
            return Ok(("WinRT PDF + Saf Rust OOXML".into(), notes));
        }
    }

    // 3. Son çare: Saf Rust metin çıkar + metin slaytları
    let texts = extract_text_rust(input, &opts.page_range)?;
    let slides: Vec<SlideSpec> = texts
        .into_iter()
        .map(|(pnum, txt)| SlideSpec {
            image_bytes: None,
            image_ext: "png",
            image_width_px: 0,
            image_height_px: 0,
            text_boxes: vec![SlideTextBox {
                x_pt: 44.0,
                y_pt: 36.0,
                w_pt: 872.0,
                h_pt: 468.0,
                lines: txt
                    .lines()
                    .take(28)
                    .map(|l| SlideTextLine {
                        text: l.to_string(),
                        font_size_pt: 14.0,
                        bold: false,
                        italic: false,
                        color_hex: "1F2937".into(),
                        font_name: "Segoe UI".into(),
                        runs: Vec::new(),
                    })
                    .collect(),
            }],
            notes_text: format!("Sayfa {pnum}"),
            source_w_pt: 960.0,
            source_h_pt: 540.0,
        })
        .collect();
    notes.push("Yalnızca metin tabanlı slayt yedeği kullanıldı".into());
    write_pptx(output, &slides, opts.slide_aspect)?;
    Ok(("Saf Rust Metin → PPTX".into(), notes))
}

/// PDF sayfalarını PNG / JPG / WEBP / BMP / TIFF görsellerine dönüştürür
pub fn render_pdf_to_images(
    engines: &DetectedEngines,
    input: &Path,
    out_dir: &Path,
    dpi: u32,
    page_range: &str,
    timeout_secs: u64,
) -> Result<(Vec<PathBuf>, String)> {
    let _ = std::fs::create_dir_all(out_dir);

    if engines.has_pymupdf {
        if let Some(ref py) = engines.python {
            let pages_json = compute_page_list_json(input, page_range);
            let script = r#"
import json, os, sys
try:
    import pymupdf
except ImportError:
    import fitz as pymupdf
pdf_path, out_dir, dpi_s, pages_json = sys.argv[1:5]
dpi = int(dpi_s)
wanted = json.loads(pages_json)
doc = pymupdf.open(pdf_path)
total = len(doc)
if not wanted:
    wanted = list(range(1, total + 1))
for pnum in wanted:
    if 1 <= pnum <= total:
        pix = doc[pnum - 1].get_pixmap(dpi=dpi, alpha=False)
        out_p = os.path.join(out_dir, f"page_{pnum:04d}.png")
        pix.save(out_p)
        print(out_p)
"#;
            let script_path = out_dir.join("_render.py");
            std::fs::write(&script_path, script)?;
            let mut cmd = Command::new(py);
            hide_console(&mut cmd);
            cmd.env("PYTHONIOENCODING", "utf-8");
            cmd.args([
                &script_path.display().to_string(),
                &input.display().to_string(),
                &out_dir.display().to_string(),
                &dpi.clamp(72, 600).to_string(),
                &pages_json,
            ]);
            let out = crate::core::sys::run_command_output(&mut cmd);
            let _ = std::fs::remove_file(&script_path);
            if let Ok(res) = out {
                if res.status.success() {
                    let files: Vec<PathBuf> = String::from_utf8_lossy(&res.stdout)
                        .lines()
                        .map(str::trim)
                        .filter(|l| !l.is_empty())
                        .map(PathBuf::from)
                        .filter(|p| p.exists())
                        .collect();
                    if !files.is_empty() {
                        return Ok((files, "PyMuPDF".into()));
                    }
                }
            }
        }
    }

    if engines.pdftoppm.is_some() {
        let files = render_pdf_pdftoppm(engines, input, out_dir, dpi)?;
        let selected = parse_page_range(page_range, files.len());
        let picked: Vec<PathBuf> = selected
            .into_iter()
            .filter_map(|i| files.get(i - 1).cloned())
            .collect();
        return Ok((picked, "Poppler pdftoppm".into()));
    }

    if engines.winrt_pdf_available {
        let files = render_pdf_winrt(input, out_dir, dpi, timeout_secs)?;
        let selected = parse_page_range(page_range, files.len());
        let picked: Vec<PathBuf> = selected
            .into_iter()
            .filter_map(|i| files.get(i - 1).cloned())
            .collect();
        return Ok((picked, "Windows WinRT PDF".into()));
    }

    Err(anyhow!("PDF render motoru bulunamadı"))
}

/// PDF'ten sayfa bazlı yüksek kaliteli metin çıkarır (PyMuPDF -> Saf Rust -> Taranmış sayfalarda Windows Yerel OCR)
pub fn extract_pdf_text_smart(
    engines: &DetectedEngines,
    input: &Path,
    page_range: &str,
) -> Result<(Vec<(usize, String)>, String)> {
    let (mut pages, mut engine) = extract_pdf_text_native(engines, input, page_range)?;

    // Metni çok az veya boş olan taranmış sayfaları otomatik WinRT OCR ile oku
    let needs_ocr: Vec<usize> = pages
        .iter()
        .enumerate()
        .filter(|(_, (_, t))| t.trim().len() < 20)
        .map(|(idx, _)| idx)
        .collect();

    if !needs_ocr.is_empty() && engines.has_winrt_ocr {
        let tmp_dir = std::env::temp_dir().join(format!("omni_pdfocr_{}", uuid::Uuid::new_v4()));
        // Yalnızca metni boş/taranmış olan sayfaları render et (tüm 400 sayfalık PDF'i değil!)
        let ocr_page_spec = needs_ocr
            .iter()
            .map(|&idx| pages[idx].0.to_string())
            .collect::<Vec<_>>()
            .join(",");
        if let Ok((pngs, _)) = render_pdf_to_images(engines, input, &tmp_dir, 180, &ocr_page_spec, 120) {
            let mut ocr_targets = Vec::new();
            let mut idx_map = Vec::new();
            for (&idx, png_path) in needs_ocr.iter().zip(pngs.iter()) {
                ocr_targets.push(png_path.clone());
                idx_map.push(idx);
            }
            if !ocr_targets.is_empty() {
                if let Ok(texts) = crate::engines::ocr::ocr_images_batch(&ocr_targets, None, 120) {
                    let mut filled = 0usize;
                    for (idx, txt) in idx_map.into_iter().zip(texts.into_iter()) {
                        if !txt.trim().is_empty() {
                            pages[idx].1 = txt;
                            filled += 1;
                        }
                    }
                    if filled > 0 {
                        engine = format!("{engine} + Windows Yerel OCR");
                    }
                }
            }
        }
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    Ok((pages, engine))
}

fn extract_pdf_text_native(
    engines: &DetectedEngines,
    input: &Path,
    page_range: &str,
) -> Result<(Vec<(usize, String)>, String)> {
    if engines.has_pymupdf {
        if let Some(ref py) = engines.python {
            let pages_json = compute_page_list_json(input, page_range);
            let script = r#"
import json, sys
try:
    import pymupdf
except ImportError:
    import fitz as pymupdf
pdf_path, pages_json = sys.argv[1:3]
wanted = json.loads(pages_json)
doc = pymupdf.open(pdf_path)
total = len(doc)
if not wanted:
    wanted = list(range(1, total + 1))
out = []
for pnum in wanted:
    if 1 <= pnum <= total:
        out.append([pnum, doc[pnum - 1].get_text("text") or ""])
print(json.dumps(out, ensure_ascii=False))
"#;
            let mut cmd = Command::new(py);
            hide_console(&mut cmd);
            cmd.env("PYTHONIOENCODING", "utf-8");
            cmd.args(["-c", script, &input.display().to_string(), &pages_json]);
            if let Ok(out) = crate::core::sys::run_command_output(&mut cmd) {
                if out.status.success() {
                    if let Ok(parsed) =
                        serde_json::from_slice::<Vec<(usize, String)>>(&out.stdout)
                    {
                        return Ok((parsed, "PyMuPDF".into()));
                    }
                }
            }
        }
    }
    let pages = extract_text_rust(input, page_range)?;
    Ok((pages, "Saf Rust (lopdf)".into()))
}

fn fill_notes_with_vlm(
    slides: &mut [SlideSpec],
    slide_image_paths: &[Option<PathBuf>],
    vlm_cfg: &crate::core::types::VlmConfig,
) -> Result<usize> {
    let mut targets: Vec<(usize, PathBuf)> = Vec::new();
    for (i, sl) in slides.iter().enumerate() {
        if sl.notes_text.trim().len() < 20 {
            if let Some(Some(pb)) = slide_image_paths.get(i) {
                if pb.exists() {
                    targets.push((i, pb.clone()));
                }
            }
        }
    }
    if targets.is_empty() {
        return Ok(0);
    }
    let mut guard = crate::engines::vlm::VlmUnloadGuard::new(vlm_cfg);
    let mut filled = 0usize;
    for (pos, (idx, path)) in targets.iter().enumerate() {
        guard.mark_used();
        let keep_for_next = pos + 1 < targets.len();
        let txt = crate::engines::vlm::infer_images(
            vlm_cfg,
            std::slice::from_ref(path),
            crate::core::types::FileFormat::Md,
            keep_for_next,
        )?;
        if !txt.trim().is_empty() {
            slides[*idx].notes_text = txt;
            filled += 1;
        }
    }
    Ok(filled)
}

fn compute_page_list_json(input: &Path, page_spec: &str) -> String {
    if page_spec.trim().is_empty() {
        return "[]".to_string();
    }
    let max_pages = crate::converters::pdf_tools::get_pdf_info(input)
        .map(|i| i.pages)
        .unwrap_or(10000);
    let list = parse_page_range(page_spec, max_pages);
    serde_json::to_string(&list).unwrap_or_else(|_| "[]".into())
}
