use anyhow::{anyhow, Result};
use std::collections::HashMap;

/// URL sorgu parametrelerini ayrıştırır (`/api/foo?a=1&b=hello%20world`).
pub fn parse_query(url: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Some((_, qs)) = url.split_once('?') else {
        return map;
    };
    for pair in qs.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        map.insert(percent_decode(k), percent_decode(v));
    }
    map
}

/// URL yolunu sorgu dizesi olmadan döner.
pub fn url_path(url: &str) -> &str {
    url.split('?').next().unwrap_or(url)
}

/// Cookie başlığından belirli çerez değerini okur.
pub fn extract_cookie(cookie_header: &str, name: &str) -> Option<String> {
    for part in cookie_header.split(';') {
        let trimmed = part.trim();
        if let Some((k, v)) = trimmed.split_once('=') {
            if k.trim() == name {
                return Some(v.trim().to_string());
            }
        }
    }
    None
}

/// Yüzde kodlanmış UTF-8 URL bileşenini çözer (`+` -> boşluk dahil).
pub fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let (Some(h), Some(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                    out.push((h << 4) | l);
                    i += 3;
                } else {
                    out.push(b'%');
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Dosya adını path traversal (`../`, `\`, kontrol karakterleri) risklerinden arındırır.
pub fn sanitize_filename(raw: &str) -> String {
    let base = raw
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("dosya")
        .trim();
    let cleaned: String = base
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let trimmed = cleaned.trim_matches(['.', ' ']);
    if trimmed.is_empty() {
        "dosya.bin".to_string()
    } else {
        trimmed.chars().take(140).collect()
    }
}

/// `Content-Type: multipart/form-data; boundary=...` içinden boundary çıkarır.
pub fn extract_boundary(content_type: &str) -> Option<String> {
    for part in content_type.split(';') {
        let p = part.trim();
        if let Some(rest) = p.strip_prefix("boundary=").or_else(|| {
            if p.len() >= 9 && p[..9].eq_ignore_ascii_case("boundary=") {
                Some(&p[9..])
            } else {
                None
            }
        }) {
            let unquoted = rest.trim().trim_matches('"');
            if !unquoted.is_empty() {
                return Some(unquoted.to_string());
            }
        }
    }
    None
}

#[derive(Debug, Default)]
pub struct ParsedMultipart {
    pub fields: HashMap<String, String>,
    pub file_name: Option<String>,
    pub file_bytes: Vec<u8>,
}

/// Basit, sıfır ek bağımlılıklı `multipart/form-data` ayrıştırıcı.
pub fn parse_multipart(body: &[u8], boundary: &str) -> Result<ParsedMultipart> {
    let delim = format!("--{boundary}").into_bytes();
    let mut result = ParsedMultipart::default();

    let mut pos = find_subslice(body, &delim)
        .ok_or_else(|| anyhow!("Geçersiz multipart verisi (boundary bulunamadı)"))?;

    loop {
        pos += delim.len();
        if body.get(pos..pos + 2) == Some(b"--") {
            break;
        }
        if body.get(pos..pos + 2) == Some(b"\r\n") {
            pos += 2;
        } else if body.get(pos) == Some(&b'\n') {
            pos += 1;
        }

        let header_end_rel = find_subslice(&body[pos..], b"\r\n\r\n")
            .ok_or_else(|| anyhow!("Multipart başlığı bozuk"))?;
        let header_str = String::from_utf8_lossy(&body[pos..pos + header_end_rel]).to_string();
        let data_start = pos + header_end_rel + 4;

        let next_rel = find_subslice(&body[data_start..], &delim)
            .ok_or_else(|| anyhow!("Multipart kapanış sınırı eksik"))?;
        let mut data_end = data_start + next_rel;
        if data_end >= 2 && &body[data_end - 2..data_end] == b"\r\n" {
            data_end -= 2;
        } else if data_end >= 1 && body[data_end - 1] == b'\n' {
            data_end -= 1;
        }

        let part_data = &body[data_start..data_end];
        let (field_name, filename) = parse_content_disposition(&header_str);

        if let Some(fname) = filename {
            result.file_name = Some(sanitize_filename(&fname));
            result.file_bytes = part_data.to_vec();
        } else if let Some(name) = field_name {
            result
                .fields
                .insert(name, String::from_utf8_lossy(part_data).to_string());
        }

        pos = data_start + next_rel;
    }

    Ok(result)
}

fn parse_content_disposition(headers: &str) -> (Option<String>, Option<String>) {
    let mut name = None;
    let mut filename = None;
    for line in headers.lines() {
        let lower = line.to_ascii_lowercase();
        if !lower.starts_with("content-disposition:") {
            continue;
        }
        for part in line.split(';') {
            let p = part.trim();
            if let Some(v) = p.strip_prefix("name=") {
                name = Some(v.trim_matches('"').to_string());
            } else if let Some(v) = p.strip_prefix("filename=") {
                filename = Some(v.trim_matches('"').to_string());
            } else if let Some(v) = p.strip_prefix("filename*=") {
                let raw = v.trim_matches('"');
                let decoded = raw
                    .split("''")
                    .nth(1)
                    .map(percent_decode)
                    .unwrap_or_else(|| percent_decode(raw));
                filename = Some(decoded);
            }
        }
    }
    (name, filename)
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_traversal_and_unicode_filenames() {
        assert_eq!(sanitize_filename("../../evil/fiş_2026.jpg"), "fiş_2026.jpg");
        assert_eq!(sanitize_filename(r"C:\Users\a\rapor:1?.pdf"), "rapor_1_.pdf");
        assert_eq!(sanitize_filename("..."), "dosya.bin");
    }

    #[test]
    fn parses_multipart_fields_and_file() {
        let boundary = "----OmniBound123";
        let raw = format!(
            "--{b}\r\nContent-Disposition: form-data; name=\"target\"\r\n\r\nxlsx\r\n\
             --{b}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"fatura.png\"\r\nContent-Type: image/png\r\n\r\nPNGDATA\r\n\
             --{b}--\r\n",
            b = boundary
        );
        let parsed = parse_multipart(raw.as_bytes(), boundary).unwrap();
        assert_eq!(parsed.fields.get("target").map(String::as_str), Some("xlsx"));
        assert_eq!(parsed.file_name.as_deref(), Some("fatura.png"));
        assert_eq!(parsed.file_bytes, b"PNGDATA");
    }

    #[test]
    fn parses_query_and_cookie() {
        let q = parse_query("/?t=abc123&name=T%C3%BCrk%C3%A7e");
        assert_eq!(q.get("t").map(String::as_str), Some("abc123"));
        assert_eq!(q.get("name").map(String::as_str), Some("Türkçe"));
        assert_eq!(
            extract_cookie("foo=1; omni_token=xyz789; bar=2", "omni_token").as_deref(),
            Some("xyz789")
        );
    }
}
