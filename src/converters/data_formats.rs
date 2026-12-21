use crate::converters::ooxml_reader::SheetData;
use crate::converters::ooxml_writer::xml_escape;
use anyhow::{anyhow, Context, Result};
use encoding_rs::{UTF_16BE, UTF_16LE, WINDOWS_1254};
use pulldown_cmark::{html as md_html, Options as MdOptions, Parser as MdParser};
use quick_xml::events::Event;
use quick_xml::Reader as XmlReader;
use serde_json::{Map, Value};
use std::io::Write;
use std::path::Path;

/// UTF-8 (BOM'lu/BOM'suz), UTF-16 (LE/BE) veya Windows-1254 (Türkçe ANSI) dosyalarını akıllıca okur
pub fn read_text_smart(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path)
        .with_context(|| format!("Dosya okunamadı: {}", path.display()))?;
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return Ok(String::from_utf8_lossy(&bytes[3..]).into_owned());
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let (decoded, _, _) = UTF_16LE.decode(&bytes[2..]);
        return Ok(decoded.into_owned());
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let (decoded, _, _) = UTF_16BE.decode(&bytes[2..]);
        return Ok(decoded.into_owned());
    }
    if let Ok(s) = std::str::from_utf8(&bytes) {
        return Ok(s.to_string());
    }
    let (decoded, _, _) = WINDOWS_1254.decode(&bytes);
    Ok(decoded.into_owned())
}

pub fn read_csv_to_sheet(path: &Path, delim_hint: Option<char>) -> Result<SheetData> {
    let text = read_text_smart(path)?;
    let delim = delim_hint.unwrap_or_else(|| detect_csv_delimiter(&text));
    let mut rdr = csv::ReaderBuilder::new()
        .delimiter(delim as u8)
        .has_headers(false)
        .flexible(true)
        .from_reader(text.as_bytes());
    let mut rows = Vec::new();
    for rec in rdr.records() {
        let rec = rec.context("CSV satırı okunamadı")?;
        rows.push(rec.iter().map(|s| s.to_string()).collect());
    }
    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Veri")
        .to_string();
    Ok(SheetData { name, rows })
}

fn detect_csv_delimiter(sample: &str) -> char {
    let mut semis = 0usize;
    let mut commas = 0usize;
    let mut tabs = 0usize;
    for line in sample.lines().map(str::trim).filter(|l| !l.is_empty()).take(10) {
        semis += line.matches(';').count();
        commas += line.matches(',').count();
        tabs += line.matches('\t').count();
    }
    if tabs > semis && tabs > commas {
        '\t'
    } else if semis >= commas && semis > 0 {
        ';'
    } else {
        ','
    }
}

pub fn write_sheet_to_csv(output: &Path, sheet: &SheetData, delimiter: char) -> Result<()> {
    if let Some(parent) = output.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut file = std::fs::File::create(output)
        .with_context(|| format!("CSV yazılamadı: {}", output.display()))?;
    // Türkçe Excel'in UTF-8 karakterleri (ç, ğ, ı, İ, ö, ş, ü) bozmadan açması için BOM yaz
    file.write_all(&[0xEF, 0xBB, 0xBF])?;
    let mut wtr = csv::WriterBuilder::new()
        .delimiter(delimiter as u8)
        .from_writer(file);
    for row in &sheet.rows {
        wtr.write_record(row)?;
    }
    wtr.flush()?;
    Ok(())
}

pub fn sheet_to_json(sheet: &SheetData) -> Value {
    if sheet.rows.is_empty() {
        return Value::Array(Vec::new());
    }
    let headers = &sheet.rows[0];
    let mut arr = Vec::new();
    for row in sheet.rows.iter().skip(1) {
        let mut obj = Map::new();
        for (i, h) in headers.iter().enumerate() {
            let key = if h.trim().is_empty() {
                format!("col_{}", i + 1)
            } else {
                h.clone()
            };
            let val = row.get(i).cloned().unwrap_or_default();
            obj.insert(key, Value::String(val));
        }
        arr.push(Value::Object(obj));
    }
    Value::Array(arr)
}

pub fn sheets_to_json_value(sheets: &[SheetData]) -> Value {
    if sheets.len() == 1 {
        sheet_to_json(&sheets[0])
    } else {
        let mut map = Map::new();
        for s in sheets {
            map.insert(s.name.clone(), sheet_to_json(s));
        }
        Value::Object(map)
    }
}

pub fn json_to_sheets(val: &Value, default_name: &str) -> Vec<SheetData> {
    match val {
        Value::Array(items) => vec![array_to_sheet(items, default_name)],
        Value::Object(map) => {
            let all_arrays = !map.is_empty() && map.values().all(|v| v.is_array());
            if all_arrays {
                map.iter()
                    .map(|(k, v)| array_to_sheet(v.as_array().unwrap(), k))
                    .collect()
            } else {
                vec![array_to_sheet(std::slice::from_ref(val), default_name)]
            }
        }
        _ => vec![SheetData {
            name: default_name.to_string(),
            rows: vec![vec!["deger".into()], vec![value_to_string(val)]],
        }],
    }
}

fn array_to_sheet(items: &[Value], name: &str) -> SheetData {
    let mut headers: Vec<String> = Vec::new();
    for item in items {
        if let Value::Object(obj) = item {
            for k in obj.keys() {
                if !headers.contains(k) {
                    headers.push(k.clone());
                }
            }
        }
    }
    if headers.is_empty() {
        let mut rows = vec![vec!["deger".into()]];
        for it in items {
            rows.push(vec![value_to_string(it)]);
        }
        return SheetData {
            name: name.to_string(),
            rows,
        };
    }
    let mut rows = vec![headers.clone()];
    for item in items {
        if let Value::Object(obj) = item {
            let row = headers
                .iter()
                .map(|h| obj.get(h).map(value_to_string).unwrap_or_default())
                .collect();
            rows.push(row);
        } else {
            let mut row = vec![value_to_string(item)];
            row.resize(headers.len(), String::new());
            rows.push(row);
        }
    }
    SheetData {
        name: name.to_string(),
        rows,
    }
}

fn value_to_string(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

pub fn parse_structured_value(path: &Path) -> Result<Value> {
    let text = read_text_smart(path)?;
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "json" => serde_json::from_str(&text).context("Geçersiz JSON"),
        "yaml" | "yml" => serde_yaml::from_str(&text).context("Geçersiz YAML"),
        "toml" => {
            let tv: toml::Value = toml::from_str(&text).context("Geçersiz TOML")?;
            serde_json::to_value(tv).context("TOML dönüştürülemedi")
        }
        "csv" => {
            let s = read_csv_to_sheet(path, None)?;
            Ok(sheet_to_json(&s))
        }
        "tsv" => {
            let s = read_csv_to_sheet(path, Some('\t'))?;
            Ok(sheet_to_json(&s))
        }
        "xml" => xml_to_json(&text),
        _ => Err(anyhow!("Yapısal veri olarak okunamadı: {ext}")),
    }
}

pub fn value_to_xml(val: &Value, root_tag: &str) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    write_xml_node(&mut out, &safe_xml_tag(root_tag), val, 0);
    out
}

fn write_xml_node(out: &mut String, tag: &str, val: &Value, depth: usize) {
    let indent = "  ".repeat(depth);
    match val {
        Value::Object(map) => {
            out.push_str(&format!("{indent}<{tag}>\n"));
            for (k, v) in map {
                write_xml_node(out, &safe_xml_tag(k), v, depth + 1);
            }
            out.push_str(&format!("{indent}</{tag}>\n"));
        }
        Value::Array(arr) => {
            out.push_str(&format!("{indent}<{tag}>\n"));
            for item in arr {
                write_xml_node(out, "item", item, depth + 1);
            }
            out.push_str(&format!("{indent}</{tag}>\n"));
        }
        _ => {
            let text = xml_escape(&value_to_string(val));
            out.push_str(&format!("{indent}<{tag}>{text}</{tag}>\n"));
        }
    }
}

fn safe_xml_tag(s: &str) -> String {
    let mut out: String = s
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if out.is_empty() || out.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
        out.insert_str(0, "n_");
    }
    out
}

fn xml_to_json(xml: &str) -> Result<Value> {
    let mut reader = XmlReader::from_str(xml);
    let mut stack: Vec<(String, Vec<(String, Value)>, String)> = Vec::new();
    let mut root: Option<(String, Value)> = None;
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).to_string();
                stack.push((tag, Vec::new(), String::new()));
            }
            Ok(Event::Text(t)) => {
                if let Some(top) = stack.last_mut() {
                    if let Ok(s) = t.unescape() {
                        top.2.push_str(&s);
                    }
                }
            }
            Ok(Event::End(_)) => {
                if let Some((tag, children, text)) = stack.pop() {
                    let val = if children.is_empty() {
                        Value::String(text.trim().to_string())
                    } else {
                        let mut map = Map::new();
                        for (k, v) in children {
                            match map.get_mut(&k) {
                                None => {
                                    map.insert(k, v);
                                }
                                Some(existing) => {
                                    if let Value::Array(arr) = existing {
                                        arr.push(v);
                                    } else {
                                        let prev = std::mem::replace(existing, Value::Null);
                                        *existing = Value::Array(vec![prev, v]);
                                    }
                                }
                            }
                        }
                        Value::Object(map)
                    };
                    if let Some(parent) = stack.last_mut() {
                        parent.1.push((tag, val));
                    } else {
                        root = Some((tag, val));
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(anyhow!("XML ayrıştırma hatası: {e}")),
            _ => {}
        }
        buf.clear();
    }

    Ok(match root {
        Some((k, v)) => {
            if let Value::Object(ref m) = v {
                if m.len() == 1 {
                    return Ok(m.values().next().cloned().unwrap_or(v));
                }
            }
            let mut m = Map::new();
            m.insert(k, v);
            Value::Object(m)
        }
        None => Value::Null,
    })
}

pub fn markdown_to_html_page(md: &str, title: &str) -> String {
    let mut opts = MdOptions::empty();
    opts.insert(MdOptions::ENABLE_TABLES);
    opts.insert(MdOptions::ENABLE_STRIKETHROUGH);
    opts.insert(MdOptions::ENABLE_TASKLISTS);
    let parser = MdParser::new_ext(md, opts);
    let mut body = String::new();
    md_html::push_html(&mut body, parser);
    wrap_html_page(title, &body)
}

pub fn plain_text_to_html_page(text: &str, title: &str) -> String {
    let mut body = String::new();
    for para in text.split("\n\n") {
        let p = para.trim();
        if !p.is_empty() {
            body.push_str(&format!(
                "<p>{}</p>\n",
                xml_escape(p).replace('\n', "<br/>")
            ));
        }
    }
    wrap_html_page(title, &body)
}

pub fn sheet_to_html_page(sheets: &[SheetData], title: &str) -> String {
    let mut body = String::new();
    for s in sheets {
        body.push_str(&format!("<h2>{}</h2>\n<table>\n", xml_escape(&s.name)));
        for (i, row) in s.rows.iter().enumerate() {
            body.push_str("<tr>");
            let tag = if i == 0 { "th" } else { "td" };
            for cell in row {
                body.push_str(&format!("<{tag}>{}</{tag}>", xml_escape(cell)));
            }
            body.push_str("</tr>\n");
        }
        body.push_str("</table>\n");
    }
    wrap_html_page(title, &body)
}

pub fn sheet_to_markdown(sheets: &[SheetData]) -> String {
    let mut out = String::new();
    for s in sheets {
        if sheets.len() > 1 {
            out.push_str(&format!("## {}\n\n", s.name));
        }
        if s.rows.is_empty() {
            continue;
        }
        let cols = s.rows.iter().map(|r| r.len()).max().unwrap_or(0);
        if cols == 0 {
            continue;
        }
        let fmt_row = |r: &[String]| {
            let mut v: Vec<String> = r
                .iter()
                .map(|c| c.replace('|', "\\|").replace('\n', " "))
                .collect();
            while v.len() < cols {
                v.push(String::new());
            }
            format!("| {} |", v.join(" | "))
        };
        out.push_str(&fmt_row(&s.rows[0]));
        out.push('\n');
        out.push_str(&format!("| {} |\n", vec!["---"; cols].join(" | ")));
        for row in s.rows.iter().skip(1) {
            out.push_str(&fmt_row(row));
            out.push('\n');
        }
        out.push('\n');
    }
    out.trim().to_string()
}

pub fn html_to_plain_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    let mut in_script = false;
    let mut tag_buf = String::new();

    for c in html.chars() {
        match c {
            '<' => {
                in_tag = true;
                tag_buf.clear();
            }
            '>' if in_tag => {
                in_tag = false;
                let t = tag_buf.trim().to_ascii_lowercase();
                if t.starts_with("script") || t.starts_with("style") {
                    in_script = true;
                } else if t.starts_with("/script") || t.starts_with("/style") {
                    in_script = false;
                } else if matches!(
                    t.split_whitespace().next().unwrap_or(""),
                    "br" | "br/" | "/p" | "/div" | "/li" | "/h1" | "/h2" | "/h3" | "/h4" | "/tr"
                ) {
                    out.push('\n');
                }
            }
            _ if in_tag => tag_buf.push(c),
            _ if !in_script => out.push(c),
            _ => {}
        }
    }

    let decoded = out
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'");

    decoded
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn text_to_rtf(text: &str) -> String {
    let mut out = String::from("{\\rtf1\\ansi\\deff0\n{\\fonttbl{\\f0 Segoe UI;}}\n\\fs22 ");
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            '\n' => out.push_str("\\par\n"),
            '\r' => {}
            c if c.is_ascii() => out.push(c),
            c => {
                let code = c as i32;
                out.push_str(&format!("\\u{code}?"));
            }
        }
    }
    out.push('}');
    out
}

/// Basit RTF metin çıkarıcı (fonttbl/colortbl gibi başlık gruplarını atlar, Türkçe Unicode çözer)
pub fn strip_rtf_to_text(rtf: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = rtf.chars().collect();
    let mut i = 0;
    let mut depth: i32 = 0;
    let mut skip_depth: Option<i32> = None;

    while i < chars.len() {
        let c = chars[i];
        match c {
            '{' => {
                depth += 1;
                // {\*\..., {\fonttbl, {\colortbl, {\stylesheet, {\info gibi veri dışı grupları atla
                if skip_depth.is_none() {
                    let tail: String = chars[i + 1..chars.len().min(i + 20)].iter().collect();
                    if tail.starts_with(r"\*")
                        || tail.starts_with(r"\fonttbl")
                        || tail.starts_with(r"\colortbl")
                        || tail.starts_with(r"\stylesheet")
                        || tail.starts_with(r"\info")
                        || tail.starts_with(r"\pict")
                    {
                        skip_depth = Some(depth);
                    }
                }
                i += 1;
            }
            '}' => {
                if skip_depth == Some(depth) {
                    skip_depth = None;
                }
                depth = (depth - 1).max(0);
                i += 1;
            }
            '\\' => {
                i += 1;
                if i >= chars.len() {
                    break;
                }
                let next = chars[i];
                if matches!(next, '\\' | '{' | '}') {
                    if skip_depth.is_none() {
                        out.push(next);
                    }
                    i += 1;
                } else if next == '\'' && i + 2 < chars.len() {
                    let hex: String = chars[i + 1..i + 3].iter().collect();
                    if let Ok(byte) = u8::from_str_radix(&hex, 16) {
                        if skip_depth.is_none() {
                            let raw = [byte];
                            let (dec, _, _) = WINDOWS_1254.decode(&raw);
                            out.push_str(&dec);
                        }
                    }
                    i += 3;
                } else if next == '\n' || next == '\r' {
                    if skip_depth.is_none() {
                        out.push('\n');
                    }
                    i += 1;
                } else {
                    let start = i;
                    while i < chars.len() && chars[i].is_ascii_alphabetic() {
                        i += 1;
                    }
                    let word: String = chars[start..i].iter().collect();
                    let num_start = i;
                    if i < chars.len() && (chars[i] == '-' || chars[i].is_ascii_digit()) {
                        i += 1;
                        while i < chars.len() && chars[i].is_ascii_digit() {
                            i += 1;
                        }
                    }
                    let num_str: String = chars[num_start..i].iter().collect();
                    if i < chars.len() && chars[i] == ' ' {
                        i += 1;
                    }
                    if skip_depth.is_none() {
                        match word.as_str() {
                            "par" | "line" => out.push('\n'),
                            "tab" => out.push('\t'),
                            "u" => {
                                if let Ok(code) = num_str.parse::<i32>() {
                                    let u = if code < 0 { (code + 65536) as u32 } else { code as u32 };
                                    if let Some(ch) = char::from_u32(u) {
                                        out.push(ch);
                                    }
                                    // \uN sonrası yedek '?' karakterini atla
                                    if i < chars.len() && chars[i] == '?' {
                                        i += 1;
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            '\r' | '\n' => i += 1,
            _ => {
                if skip_depth.is_none() {
                    out.push(c);
                }
                i += 1;
            }
        }
    }

    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rtf_roundtrip_preserves_turkish_text() {
        let input = "Başlık satırı\nİkinci satır: çğıöşü ÇĞIÖŞÜ";
        let rtf = text_to_rtf(input);
        let back = strip_rtf_to_text(&rtf);
        assert!(back.contains("Başlık satırı"));
        assert!(back.contains("çğıöşü ÇĞIÖŞÜ"));
    }

    #[test]
    fn csv_writer_emits_utf8_bom_and_roundtrips_turkish() {
        let tmp = std::env::temp_dir().join(format!("omni_csv_{}.csv", uuid::Uuid::new_v4()));
        let sheet = SheetData {
            name: "Türkçe".into(),
            rows: vec![
                vec!["İsim".into(), "Açıklama".into(), "Ücret".into()],
                vec!["Çağrı Şeker".into(), "Öğle yemeği".into(), "125,50 TL".into()],
            ],
        };
        write_sheet_to_csv(&tmp, &sheet, ';').unwrap();
        let bytes = std::fs::read(&tmp).unwrap();
        assert!(bytes.starts_with(&[0xEF, 0xBB, 0xBF]));
        let back = read_csv_to_sheet(&tmp, None).unwrap();
        assert_eq!(back.rows, sheet.rows);
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn read_text_smart_decodes_utf16_and_win1254() {
        let tmp_u16 = std::env::temp_dir().join(format!("omni_u16_{}.csv", uuid::Uuid::new_v4()));
        let sample = "İsim;Şehir\nÖmer;Ağrı";
        let mut raw = vec![0xFF, 0xFE];
        for unit in sample.encode_utf16() {
            raw.extend_from_slice(&unit.to_le_bytes());
        }
        std::fs::write(&tmp_u16, raw).unwrap();
        assert_eq!(read_text_smart(&tmp_u16).unwrap(), sample);
        let _ = std::fs::remove_file(&tmp_u16);

        let tmp_1254 = std::env::temp_dir().join(format!("omni_1254_{}.csv", uuid::Uuid::new_v4()));
        let (encoded, _, _) = WINDOWS_1254.encode("Şirket;İstanbul;Ğüşİöç");
        std::fs::write(&tmp_1254, encoded.as_ref()).unwrap();
        assert_eq!(read_text_smart(&tmp_1254).unwrap(), "Şirket;İstanbul;Ğüşİöç");
        let _ = std::fs::remove_file(&tmp_1254);
    }

    #[test]
    fn detects_delimiter_across_multiple_lines() {
        assert_eq!(detect_csv_delimiter("\nBaşlık\nAd;Soyad;Şehir\nAli;Veli;İzmir"), ';');
        assert_eq!(detect_csv_delimiter("a\tb\tc\nd\te\tf"), '\t');
    }
}

pub fn wrap_html_page(title: &str, body_html: &str) -> String {
    format!(
        r#"<!DOCTYPE html>
<html lang="tr">
<head>
<meta charset="utf-8"/>
<title>{}</title>
<style>
  body {{ font-family: "Segoe UI", Arial, sans-serif; color: #1f2937; max-width: 900px; margin: 36px auto; padding: 0 24px; line-height: 1.6; }}
  h1, h2, h3 {{ color: #1b365d; margin-top: 1.4em; }}
  table {{ border-collapse: collapse; width: 100%; margin: 16px 0; font-size: 13px; }}
  th, td {{ border: 1px solid #cbd5e1; padding: 6px 10px; text-align: left; }}
  th {{ background: #1b365d; color: #ffffff; }}
  tr:nth-child(even) td {{ background: #f8fafc; }}
  code {{ background: #f1f5f9; padding: 2px 5px; border-radius: 4px; font-family: Consolas, monospace; }}
  pre {{ background: #0f172a; color: #e2e8f0; padding: 14px; border-radius: 6px; overflow-x: auto; }}
  pre code {{ background: none; color: inherit; padding: 0; }}
  blockquote {{ border-left: 4px solid #2563eb; margin: 12px 0; padding: 4px 16px; color: #475569; }}
  @media print {{ body {{ margin: 12mm; max-width: none; }} }}
</style>
</head>
<body>
{body_html}
</body>
</html>"#,
        xml_escape(title)
    )
}
