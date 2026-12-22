use crate::converters::image_ops::{image_to_jpeg_bytes, load_and_transform};
use crate::core::types::{parse_page_range, validate_page_spec, ConversionOptions};
use anyhow::{anyhow, Context, Result};
use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Document, Object, ObjectId, Stream};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct PdfInfo {
    pub pages: usize,
    pub version: String,
    pub title: String,
    pub author: String,
    pub first_page_pt: (f64, f64),
    pub encrypted: bool,
}

pub fn get_pdf_info(path: &Path) -> Result<PdfInfo> {
    let doc = Document::load(path)
        .with_context(|| format!("PDF açılamadı: {}", path.display()))?;
    let pages = doc.get_pages();
    let page_count = pages.len();
    let mut first_size = (595.0, 842.0);
    if let Some((&_, &pid)) = pages.iter().next() {
        if let Some(rect) = get_page_mediabox(&doc, pid) {
            first_size = rect;
        }
    }

    let (title, author) = read_info_dict(&doc);
    Ok(PdfInfo {
        pages: page_count,
        version: doc.version.clone(),
        title,
        author,
        first_page_pt: first_size,
        encrypted: doc.is_encrypted(),
    })
}

fn read_info_dict(doc: &Document) -> (String, String) {
    let mut title = String::new();
    let mut author = String::new();
    if let Ok(info_ref) = doc.trailer.get(b"Info") {
        if let Ok(id) = info_ref.as_reference() {
            if let Ok(Object::Dictionary(d)) = doc.get_object(id) {
                if let Ok(obj) = d.get(b"Title") {
                    title = pdf_string_to_rust(obj);
                }
                if let Ok(obj) = d.get(b"Author") {
                    author = pdf_string_to_rust(obj);
                }
            }
        }
    }
    (title, author)
}

fn pdf_string_to_rust(obj: &Object) -> String {
    match obj {
        Object::String(bytes, _) => {
            if bytes.starts_with(&[0xFE, 0xFF]) {
                let u16s: Vec<u16> = bytes[2..]
                    .chunks_exact(2)
                    .map(|c| u16::from_be_bytes([c[0], c[1]]))
                    .collect();
                String::from_utf16_lossy(&u16s)
            } else {
                String::from_utf8_lossy(bytes).into_owned()
            }
        }
        _ => String::new(),
    }
}

fn get_page_mediabox(doc: &Document, page_id: ObjectId) -> Option<(f64, f64)> {
    let dict = doc.get_object(page_id).ok()?.as_dict().ok()?;
    let mb = dict.get(b"MediaBox").ok()?;
    let arr = match mb {
        Object::Array(a) => a,
        Object::Reference(r) => doc.get_object(*r).ok()?.as_array().ok()?,
        _ => return None,
    };
    if arr.len() < 4 {
        return None;
    }
    let to_f64 = |o: &Object| match o {
        Object::Integer(i) => *i as f64,
        Object::Real(f) => *f as f64,
        _ => 0.0,
    };
    let w = (to_f64(&arr[2]) - to_f64(&arr[0])).abs();
    let h = (to_f64(&arr[3]) - to_f64(&arr[1])).abs();
    if w > 1.0 && h > 1.0 {
        Some((w, h))
    } else {
        None
    }
}

/// Saf Rust ile birden fazla PDF dosyasını birleştirir
pub fn merge_pdfs(inputs: &[&Path], output: &Path) -> Result<()> {
    if inputs.is_empty() {
        return Err(anyhow!("Birleştirilecek PDF dosyası seçilmedi"));
    }
    if let Some(parent) = output.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let mut max_id = 1u32;
    let mut documents_pages: BTreeMap<ObjectId, Object> = BTreeMap::new();
    let mut documents_objects: BTreeMap<ObjectId, Object> = BTreeMap::new();

    for path in inputs {
        let mut doc = Document::load(path)
            .with_context(|| format!("PDF yüklenemedi: {}", path.display()))?;
        doc.renumber_objects_with(max_id);
        max_id = doc.max_id + 1;

        for (_, object_id) in doc.get_pages() {
            if let Ok(obj) = doc.get_object(object_id) {
                documents_pages.insert(object_id, obj.to_owned());
            }
        }
        documents_objects.extend(doc.objects);
    }

    let mut merged = Document::with_version("1.5");
    let mut catalog_object: Option<(ObjectId, Object)> = None;
    let mut pages_object: Option<(ObjectId, Object)> = None;

    for (object_id, object) in documents_objects {
        match object.type_name().unwrap_or(b"") {
            b"Catalog" => {
                if catalog_object.is_none() {
                    catalog_object = Some((object_id, object));
                }
            }
            b"Pages" => {
                if let Ok(dictionary) = object.as_dict() {
                    let mut dictionary = dictionary.clone();
                    if let Some((_, ref existing)) = pages_object {
                        if let Ok(old_dict) = existing.as_dict() {
                            dictionary.extend(old_dict);
                        }
                    }
                    pages_object = Some((
                        if let Some((id, _)) = pages_object {
                            id
                        } else {
                            object_id
                        },
                        Object::Dictionary(dictionary),
                    ));
                }
            }
            b"Page" | b"Outlines" | b"Outline" => {}
            _ => {
                merged.objects.insert(object_id, object);
            }
        }
    }

    let (pages_id, pages_obj) = pages_object
        .ok_or_else(|| anyhow!("PDF Pages kök nesnesi bulunamadı"))?;
    let mut pages_dict = pages_obj.as_dict()?.clone();

    let mut kids = Vec::new();
    for (object_id, object) in documents_pages {
        if let Ok(mut page_dict) = object.as_dict().cloned() {
            page_dict.set("Parent", pages_id);
            merged.objects.insert(object_id, Object::Dictionary(page_dict));
            kids.push(Object::Reference(object_id));
        }
    }
    pages_dict.set("Count", kids.len() as u32);
    pages_dict.set("Kids", kids);
    merged.objects.insert(pages_id, Object::Dictionary(pages_dict));

    let (catalog_id, catalog_obj) = catalog_object
        .ok_or_else(|| anyhow!("PDF Catalog kök nesnesi bulunamadı"))?;
    let mut catalog_dict = catalog_obj.as_dict()?.clone();
    catalog_dict.set("Pages", pages_id);
    catalog_dict.remove(b"Outlines");
    merged
        .objects
        .insert(catalog_id, Object::Dictionary(catalog_dict));

    merged.trailer.set("Root", catalog_id);
    merged.max_id = max_id;
    merged.renumber_objects();
    merged.compress();
    merged
        .save(output)
        .with_context(|| format!("Birleştirilmiş PDF kaydedilemedi: {}", output.display()))?;
    Ok(())
}

/// PDF'ten seçili sayfa aralığını ayıklar ("1-3,5")
pub fn split_pdf(input: &Path, page_spec: &str, output: &Path) -> Result<usize> {
    validate_page_spec(page_spec)?;
    let mut doc = Document::load(input)
        .with_context(|| format!("PDF açılamadı: {}", input.display()))?;
    let pages = doc.get_pages();
    let total = pages.len();
    let keep = parse_page_range(page_spec, total);
    let to_delete: Vec<u32> = (1..=total as u32)
        .filter(|n| !keep.contains(&(*n as usize)))
        .collect();
    if !to_delete.is_empty() {
        doc.delete_pages(&to_delete);
    }
    if let Some(parent) = output.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    doc.compress();
    doc.save(output)
        .with_context(|| format!("Bölünmüş PDF kaydedilemedi: {}", output.display()))?;
    Ok(keep.len())
}

/// PDF sayfalarını 90/180/270 derece döndürür
pub fn rotate_pdf(input: &Path, deg: i64, page_spec: &str, output: &Path) -> Result<usize> {
    if deg.rem_euclid(90) != 0 {
        return Err(anyhow!(
            "Döndürme açısı 90'ın katı olmalıdır (90, 180, 270)"
        ));
    }
    validate_page_spec(page_spec)?;
    let mut doc = Document::load(input)
        .with_context(|| format!("PDF açılamadı: {}", input.display()))?;
    let pages = doc.get_pages();
    let target_pages = parse_page_range(page_spec, pages.len());
    let mut count = 0usize;
    for pnum in target_pages {
        if let Some(&pid) = pages.get(&(pnum as u32)) {
            if let Ok(dict) = doc.get_object_mut(pid).and_then(|o| o.as_dict_mut()) {
                let current = dict
                    .get(b"Rotate")
                    .ok()
                    .and_then(|o| o.as_i64().ok())
                    .unwrap_or(0);
                let next = (current + deg).rem_euclid(360);
                dict.set("Rotate", next);
                count += 1;
            }
        }
    }
    if let Some(parent) = output.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    doc.save(output)
        .with_context(|| format!("Döndürülmüş PDF kaydedilemedi: {}", output.display()))?;
    Ok(count)
}

/// Saf Rust ile PDF sıkıştırma / yeniden yazma
pub fn compress_pdf(input: &Path, output: &Path) -> Result<()> {
    let mut doc = Document::load(input)
        .with_context(|| format!("PDF açılamadı: {}", input.display()))?;
    if let Some(parent) = output.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    doc.prune_objects();
    doc.compress();
    doc.save(output)
        .with_context(|| format!("Sıkıştırılmış PDF kaydedilemedi: {}", output.display()))?;
    Ok(())
}

/// Saf Rust ile PDF metin çıkarımı (PyMuPDF yoksa fallback olarak kullanılır)
pub fn extract_text_rust(input: &Path, page_spec: &str) -> Result<Vec<(usize, String)>> {
    let doc = Document::load(input)
        .with_context(|| format!("PDF açılamadı: {}", input.display()))?;
    let pages = doc.get_pages();
    let targets = parse_page_range(page_spec, pages.len());
    let mut out = Vec::new();
    for pnum in targets {
        let text = doc.extract_text(&[pnum as u32]).unwrap_or_default();
        out.push((pnum, text));
    }
    Ok(out)
}

/// Tek veya birden fazla görseli tek bir PDF belgesinde birleştirir (saf Rust, sıfır dış araç!)
pub fn images_to_pdf(images: &[&Path], output: &Path, opts: &ConversionOptions) -> Result<()> {
    if images.is_empty() {
        return Err(anyhow!("PDF'ye eklenecek görsel yok"));
    }
    if let Some(parent) = output.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let mut kids = Vec::new();

    for path in images {
        let img = load_and_transform(path, opts)?;
        let (w_px, h_px) = (img.width().max(1), img.height().max(1));
        let jpg = image_to_jpeg_bytes(&img, opts.jpeg_quality)?;

        // 150 DPI referanslı punto boyutu (maksimum A4/uyumlu ölçek)
        let page_w = (w_px as f64 / 150.0) * 72.0;
        let page_h = (h_px as f64 / 150.0) * 72.0;

        let img_id = doc.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Image",
                "Width" => w_px as i64,
                "Height" => h_px as i64,
                "ColorSpace" => "DeviceRGB",
                "BitsPerComponent" => 8,
                "Filter" => "DCTDecode",
            },
            jpg,
        ));

        let content = Content {
            operations: vec![
                Operation::new("q", vec![]),
                Operation::new(
                    "cm",
                    vec![
                        (page_w as f32).into(),
                        0.into(),
                        0.into(),
                        (page_h as f32).into(),
                        0.into(),
                        0.into(),
                    ],
                ),
                Operation::new("Do", vec!["Im0".into()]),
                Operation::new("Q", vec![]),
            ],
        };
        let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode()?));
        let resources_id = doc.add_object(dictionary! {
            "XObject" => dictionary! {
                "Im0" => img_id,
            }
        });

        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), (page_w as f32).into(), (page_h as f32).into()],
            "Resources" => resources_id,
            "Contents" => content_id,
        });
        kids.push(page_id.into());
    }

    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => kids,
            "Count" => images.len() as i64,
        }),
    );

    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);
    doc.compress();
    doc.save(output)
        .with_context(|| format!("Görsel PDF kaydedilemedi: {}", output.display()))?;
    Ok(())
}
