use anyhow::{Context, Result};
use calamine::{open_workbook_auto, Data, Reader};
use quick_xml::events::Event;
use quick_xml::Reader as XmlReader;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use zip::ZipArchive;

/// Bir tablo sayfasının saf temsili
#[derive(Debug, Clone)]
pub struct SheetData {
    pub name: String,
    pub rows: Vec<Vec<String>>,
}

/// Bir belgenin çıkarılmış metin yapısı
#[derive(Debug, Clone)]
pub struct ExtractedDocument {
    pub title: String,
    pub sections: Vec<ExtractedSection>,
}

#[derive(Debug, Clone)]
pub struct ExtractedSection {
    pub heading: Option<String>,
    pub paragraphs: Vec<String>,
    pub tables: Vec<Vec<Vec<String>>>,
}

impl ExtractedDocument {
    pub fn to_plain_text(&self) -> String {
        let mut out = String::new();
        for (i, sec) in self.sections.iter().enumerate() {
            if i > 0 {
                out.push_str("\n---\n\n");
            }
            if let Some(ref h) = sec.heading {
                out.push_str(h);
                out.push_str("\n\n");
            }
            for p in &sec.paragraphs {
                if !p.trim().is_empty() {
                    out.push_str(p.trim());
                    out.push('\n');
                }
            }
            for tbl in &sec.tables {
                out.push('\n');
                for row in tbl {
                    out.push_str(&row.join("\t"));
                    out.push('\n');
                }
                out.push('\n');
            }
        }
        out.trim().to_string()
    }

    pub fn to_markdown(&self) -> String {
        let mut out = String::new();
        if !self.title.trim().is_empty() {
            out.push_str(&format!("# {}\n\n", self.title.trim()));
        }
        for sec in &self.sections {
            if let Some(ref h) = sec.heading {
                out.push_str(&format!("## {}\n\n", h.trim()));
            }
            for p in &sec.paragraphs {
                if !p.trim().is_empty() {
                    out.push_str(p.trim());
                    out.push_str("\n\n");
                }
            }
            for tbl in &sec.tables {
                if !tbl.is_empty() {
                    let cols = tbl.iter().map(|r| r.len()).max().unwrap_or(0);
                    if cols > 0 {
                        let header = pad_row(&tbl[0], cols);
                        out.push_str(&format!("| {} |\n", header.join(" | ")));
                        out.push_str(&format!("| {} |\n", vec!["---"; cols].join(" | ")));
                        for row in tbl.iter().skip(1) {
                            let r = pad_row(row, cols);
                            out.push_str(&format!("| {} |\n", r.join(" | ")));
                        }
                        out.push('\n');
                    }
                }
            }
        }
        out.trim().to_string()
    }
}

fn pad_row(row: &[String], cols: usize) -> Vec<String> {
    let mut v: Vec<String> = row.iter().map(|s| s.replace('|', "\\|").replace('\n', " ")).collect();
    while v.len() < cols {
        v.push(String::new());
    }
    v
}

/// XLSX / XLSM / XLSB / XLS / ODS dosyalarını saf Rust calamine ile okur
pub fn read_spreadsheet(path: &Path) -> Result<Vec<SheetData>> {
    let mut wb = open_workbook_auto(path)
        .with_context(|| format!("Tablo dosyası açılamadı: {}", path.display()))?;
    let names = wb.sheet_names().to_vec();
    let mut sheets = Vec::new();
    for name in names {
        if let Ok(range) = wb.worksheet_range(&name) {
            let mut rows = Vec::new();
            for row in range.rows() {
                let cells: Vec<String> = row.iter().map(data_cell_to_string).collect();
                rows.push(cells);
            }
            sheets.push(SheetData { name, rows });
        }
    }
    Ok(sheets)
}

fn data_cell_to_string(c: &Data) -> String {
    match c {
        Data::Empty => String::new(),
        Data::String(s) => s.clone(),
        Data::Float(f) => {
            if f.fract() == 0.0 && f.abs() < 1e15 {
                format!("{}", *f as i64)
            } else {
                format!("{f}")
            }
        }
        Data::Int(i) => i.to_string(),
        Data::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_string(),
        Data::Error(e) => format!("{e:?}"),
        Data::DateTime(dt) => format!("{dt}"),
        Data::DateTimeIso(s) | Data::DurationIso(s) => s.clone(),
    }
}

/// DOCX dosyasından paragrafları ve tabloları saf Rust XML ayrıştırıcıyla okur
pub fn read_docx(path: &Path) -> Result<ExtractedDocument> {
    let xml = read_zip_entry(path, "word/document.xml")
        .with_context(|| format!("DOCX okunamadı: {}", path.display()))?;
    let mut reader = XmlReader::from_str(&xml);
    reader.config_mut().trim_text(false);

    let mut paragraphs = Vec::new();
    let mut tables = Vec::new();
    let mut in_p = false;
    let mut in_t = false;
    let mut in_tbl = false;
    let mut in_tr = false;
    let mut in_tc = false;
    let mut cur_p = String::new();
    let mut cur_tbl: Vec<Vec<String>> = Vec::new();
    let mut cur_tr: Vec<String> = Vec::new();
    let mut cur_tc = String::new();
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => match e.name().as_ref() {
                b"w:tbl" => {
                    in_tbl = true;
                    cur_tbl.clear();
                }
                b"w:tr" if in_tbl => {
                    in_tr = true;
                    cur_tr.clear();
                }
                b"w:tc" if in_tr => {
                    in_tc = true;
                    cur_tc.clear();
                }
                b"w:p" => {
                    in_p = true;
                    cur_p.clear();
                }
                b"w:t" if in_p => in_t = true,
                _ => {}
            },
            Ok(Event::Empty(e)) => {
                if in_p && e.name().as_ref() == b"w:tab" {
                    cur_p.push('\t');
                } else if in_p && e.name().as_ref() == b"w:br" {
                    cur_p.push('\n');
                }
            }
            Ok(Event::Text(t)) if in_t => {
                if let Ok(s) = t.unescape() {
                    cur_p.push_str(&s);
                }
            }
            Ok(Event::End(e)) => match e.name().as_ref() {
                b"w:t" => in_t = false,
                b"w:p" => {
                    in_p = false;
                    let text = cur_p.trim().to_string();
                    if in_tc {
                        if !text.is_empty() {
                            if !cur_tc.is_empty() {
                                cur_tc.push(' ');
                            }
                            cur_tc.push_str(&text);
                        }
                    } else if !text.is_empty() {
                        paragraphs.push(text);
                    }
                    cur_p.clear();
                }
                b"w:tc" if in_tc => {
                    in_tc = false;
                    cur_tr.push(cur_tc.trim().to_string());
                    cur_tc.clear();
                }
                b"w:tr" if in_tr => {
                    in_tr = false;
                    if !cur_tr.is_empty() {
                        cur_tbl.push(cur_tr.clone());
                    }
                    cur_tr.clear();
                }
                b"w:tbl" if in_tbl => {
                    in_tbl = false;
                    if !cur_tbl.is_empty() {
                        tables.push(cur_tbl.clone());
                    }
                    cur_tbl.clear();
                }
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    let title = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Belge")
        .to_string();
    Ok(ExtractedDocument {
        title,
        sections: vec![ExtractedSection {
            heading: None,
            paragraphs,
            tables,
        }],
    })
}

/// PPTX dosyasından slayt metinlerini sırayla okur
pub fn read_pptx(path: &Path) -> Result<ExtractedDocument> {
    let file = File::open(path).with_context(|| format!("PPTX açılamadı: {}", path.display()))?;
    let mut zip = ZipArchive::new(file).context("PPTX geçerli bir ZIP/OOXML arşivi değil")?;

    let mut slide_names: Vec<(usize, String)> = Vec::new();
    for i in 0..zip.len() {
        if let Ok(entry) = zip.by_index(i) {
            let Ok(name_cow) = entry.name() else {
                continue;
            };
            let name = name_cow.into_owned();
            if name.starts_with("ppt/slides/slide") && name.ends_with(".xml") {
                let num_str = name
                    .trim_start_matches("ppt/slides/slide")
                    .trim_end_matches(".xml");
                if let Ok(num) = num_str.parse::<usize>() {
                    slide_names.push((num, name));
                }
            }
        }
    }
    slide_names.sort_by_key(|(n, _)| *n);

    let mut sections = Vec::new();
    for (num, name) in slide_names {
        let mut xml = String::new();
        if let Ok(mut entry) = zip.by_name(&name) {
            let _ = entry.read_to_string(&mut xml);
        }
        let paras = extract_drawingml_paragraphs(&xml);
        sections.push(ExtractedSection {
            heading: Some(format!("Slayt {num}")),
            paragraphs: paras,
            tables: Vec::new(),
        });
    }

    let title = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Sunum")
        .to_string();
    Ok(ExtractedDocument { title, sections })
}

/// ODT / ODP dosyalarından metin çıkarır
pub fn read_odf_text(path: &Path) -> Result<ExtractedDocument> {
    let xml = read_zip_entry(path, "content.xml")
        .with_context(|| format!("OpenDocument okunamadı: {}", path.display()))?;
    let mut reader = XmlReader::from_str(&xml);
    let mut paragraphs = Vec::new();
    let mut cur = String::new();
    let mut in_text_node = false;
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let name = e.name();
                if matches!(name.as_ref(), b"text:p" | b"text:h") {
                    in_text_node = true;
                    cur.clear();
                }
            }
            Ok(Event::Text(t)) if in_text_node => {
                if let Ok(s) = t.unescape() {
                    cur.push_str(&s);
                }
            }
            Ok(Event::End(e)) => {
                let name = e.name();
                if matches!(name.as_ref(), b"text:p" | b"text:h") {
                    in_text_node = false;
                    let s = cur.trim().to_string();
                    if !s.is_empty() {
                        paragraphs.push(s);
                    }
                    cur.clear();
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    let title = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Belge")
        .to_string();
    Ok(ExtractedDocument {
        title,
        sections: vec![ExtractedSection {
            heading: None,
            paragraphs,
            tables: Vec::new(),
        }],
    })
}

fn extract_drawingml_paragraphs(xml: &str) -> Vec<String> {
    let mut reader = XmlReader::from_str(xml);
    let mut paragraphs = Vec::new();
    let mut in_p = false;
    let mut in_t = false;
    let mut cur = String::new();
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => match e.name().as_ref() {
                b"a:p" => {
                    in_p = true;
                    cur.clear();
                }
                b"a:t" if in_p => in_t = true,
                _ => {}
            },
            Ok(Event::Text(t)) if in_t => {
                if let Ok(s) = t.unescape() {
                    cur.push_str(&s);
                }
            }
            Ok(Event::End(e)) => match e.name().as_ref() {
                b"a:t" => in_t = false,
                b"a:p" => {
                    in_p = false;
                    let s = cur.trim().to_string();
                    if !s.is_empty() {
                        paragraphs.push(s);
                    }
                    cur.clear();
                }
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    paragraphs
}

fn read_zip_entry(path: &Path, entry_name: &str) -> Result<String> {
    let file = File::open(path)?;
    let mut zip = ZipArchive::new(file)?;
    let mut entry = zip
        .by_name(entry_name)
        .with_context(|| format!("Arşivde '{entry_name}' bulunamadı"))?;
    let mut s = String::new();
    entry.read_to_string(&mut s)?;
    Ok(s)
}
