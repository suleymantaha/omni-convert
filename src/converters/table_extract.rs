use crate::converters::ooxml_reader::SheetData;

/// PDF veya OCR sayfalarındaki metni akıllıca tablolara (XLSX/CSV) ayırır.
/// Döner: `(sheets, table_detected)`.
pub fn pdf_pages_to_sheets(pages: &[(usize, String)]) -> (Vec<SheetData>, bool) {
    let mut table_rows: Vec<Vec<String>> = Vec::new();
    let mut max_cols = 1usize;

    for (pnum, text) in pages {
        if let Some(page_rows) = detect_table_in_text(text) {
            for r in page_rows {
                max_cols = max_cols.max(r.len());
                table_rows.push(r);
            }
        } else if pages.len() == 1 {
            // Tek sayfa ama tablo yok -> aşağıda fallback
            let _ = pnum;
        }
    }

    if max_cols >= 2 && table_rows.len() >= 2 {
        // Tüm satırları aynı sütun sayısına hizala
        for r in &mut table_rows {
            while r.len() < max_cols {
                r.push(String::new());
            }
        }
        return (
            vec![SheetData {
                name: "Tablo".into(),
                rows: table_rows,
            }],
            true,
        );
    }

    // Düz metin yedeği: [Sayfa, Satır, İçerik]
    let mut rows = vec![vec!["Sayfa".into(), "Satır".into(), "İçerik".into()]];
    for (pnum, text) in pages {
        for (lidx, line) in text.lines().enumerate() {
            let t = line.trim();
            if !t.is_empty() {
                rows.push(vec![pnum.to_string(), (lidx + 1).to_string(), t.to_string()]);
            }
        }
    }
    (
        vec![SheetData {
            name: "PDF_Icerik".into(),
            rows,
        }],
        false,
    )
}

fn detect_table_in_text(text: &str) -> Option<Vec<Vec<String>>> {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.trim().is_empty())
        .collect();
    if lines.len() < 2 {
        return None;
    }

    // 1. Pipe (`|`) tablosu
    let pipe_rows: Vec<Vec<String>> = lines
        .iter()
        .filter(|l| l.contains('|'))
        .filter(|l| !is_markdown_divider(l))
        .map(|l| split_pipe_row(l))
        .filter(|cols| cols.len() >= 2)
        .collect();
    if pipe_rows.len() >= 2 {
        return Some(pipe_rows);
    }

    // 2. Sekme (`\t`) tablosu
    let tab_rows: Vec<Vec<String>> = lines
        .iter()
        .filter(|l| l.contains('\t'))
        .map(|l| l.split('\t').map(|c| c.trim().to_string()).collect())
        .filter(|cols: &Vec<String>| cols.len() >= 2)
        .collect();
    if tab_rows.len() >= 2 {
        return Some(tab_rows);
    }

    // 3. Noktalı virgül (`;`) tablosu
    let semi_rows: Vec<Vec<String>> = lines
        .iter()
        .filter(|l| l.matches(';').count() >= 1)
        .map(|l| l.split(';').map(|c| c.trim().to_string()).collect())
        .filter(|cols: &Vec<String>| cols.len() >= 2)
        .collect();
    if semi_rows.len() >= 2 && semi_rows.len() * 3 >= lines.len() {
        return Some(semi_rows);
    }

    // 4. Çoklu boşluk (2+ space) ile hizalanmış sütunlar (fatura, ekstre, rapor tabloları!)
    let space_rows: Vec<Vec<String>> = lines
        .iter()
        .map(|l| split_multi_space_row(l))
        .filter(|cols| cols.len() >= 2)
        .collect();
    if space_rows.len() >= 3 && space_rows.len() * 2 >= lines.len() {
        return Some(space_rows);
    }

    None
}

fn is_markdown_divider(line: &str) -> bool {
    let trimmed = line.trim();
    !trimmed.is_empty()
        && trimmed
            .chars()
            .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

fn split_pipe_row(line: &str) -> Vec<String> {
    line.trim()
        .trim_matches('|')
        .split('|')
        .map(|c| c.trim().to_string())
        .collect()
}

fn split_multi_space_row(line: &str) -> Vec<String> {
    let mut cols = Vec::new();
    let mut cur = String::new();
    let mut spaces = 0usize;

    for c in line.trim().chars() {
        if c == ' ' {
            spaces += 1;
        } else {
            if spaces >= 2 {
                if !cur.trim().is_empty() {
                    cols.push(cur.trim().to_string());
                }
                cur.clear();
            } else if spaces == 1 {
                cur.push(' ');
            }
            spaces = 0;
            cur.push(c);
        }
    }
    if !cur.trim().is_empty() {
        cols.push(cur.trim().to_string());
    }
    cols
}

/// Düz PDF veya OCR metnini başlık/madde yapısıyla temiz Markdown'a çevirir.
pub fn structure_pages_as_markdown(pages: &[(usize, String)]) -> String {
    pages
        .iter()
        .map(|(n, text)| {
            let formatted = format_smart_markdown(text);
            if pages.len() > 1 {
                format!("## Sayfa {n}\n\n{formatted}")
            } else {
                formatted
            }
        })
        .collect::<Vec<_>>()
        .join("\n\n---\n\n")
}

fn format_smart_markdown(text: &str) -> String {
    let mut out = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            if out.last().is_some_and(|l: &String| !l.is_empty()) {
                out.push(String::new());
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("• ").or_else(|| line.strip_prefix("▪ ")) {
            out.push(format!("- {rest}"));
        } else if looks_like_heading(line) {
            out.push(format!("### {line}"));
        } else {
            out.push(line.to_string());
        }
    }
    out.join("\n").trim().to_string()
}

fn looks_like_heading(line: &str) -> bool {
    let len = line.chars().count();
    if !(3..=70).contains(&len) || line.ends_with('.') || line.ends_with(',') {
        return false;
    }
    // "1. Giriş", "2.1 Yöntem" gibi numaralı başlıklar
    if let Some((num, rest)) = line.split_once(' ') {
        let is_num = num.chars().all(|c| c.is_ascii_digit() || c == '.') && num.contains(|c: char| c.is_ascii_digit());
        if is_num && rest.chars().count() >= 2 && rest.chars().next().is_some_and(|c| c.is_uppercase()) {
            return true;
        }
    }
    // Kısa tamamı büyük harfli başlıklar (en az 3 harf)
    let letters: Vec<char> = line.chars().filter(|c| c.is_alphabetic()).collect();
    letters.len() >= 3 && letters.iter().all(|c| c.is_uppercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_multi_space_table_columns() {
        let pages = vec![(
            1,
            "Ürün          Adet    Fiyat\nKalem         10      25.50\nDefter        5       80.00"
                .to_string(),
        )];
        let (sheets, detected) = pdf_pages_to_sheets(&pages);
        assert!(detected);
        assert_eq!(sheets[0].rows.len(), 3);
        assert_eq!(sheets[0].rows[1], vec!["Kalem", "10", "25.50"]);
    }

    #[test]
    fn extracts_pipe_table_skipping_divider() {
        let pages = vec![(
            1,
            "| Ad | Puan |\n| --- | --- |\n| Ali | 90 |\n| Ayşe | 95 |".to_string(),
        )];
        let (sheets, detected) = pdf_pages_to_sheets(&pages);
        assert!(detected);
        assert_eq!(sheets[0].rows.len(), 3);
        assert_eq!(sheets[0].rows[2], vec!["Ayşe", "95"]);
    }

    #[test]
    fn formats_headings_and_bullets() {
        let pages = vec![(1, "GENEL BAKIŞ\n• Madde bir\n1. Giriş Bölümü".to_string())];
        let md = structure_pages_as_markdown(&pages);
        assert!(md.contains("### GENEL BAKIŞ"));
        assert!(md.contains("- Madde bir"));
        assert!(md.contains("### 1. Giriş Bölümü"));
    }
}
