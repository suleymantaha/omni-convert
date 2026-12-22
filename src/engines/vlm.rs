use crate::core::types::{FileFormat, VlmConfig};
use anyhow::{anyhow, Context, Result};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use image::imageops::FilterType;
use serde_json::{json, Value};
use std::io::{Cursor, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::time::Duration;

const MAX_IMAGE_DIM: u32 = 2048;

#[derive(Debug, Clone, Default)]
pub struct VlmStatus {
    pub reachable: bool,
    pub models: Vec<String>,
    pub model_installed: bool,
    pub loaded_models: Vec<String>,
    pub error: Option<String>,
}

/// İş bitiminde (hata durumunda bile) GPU VRAM'ini otomatik boşaltan koruyucu.
pub struct VlmUnloadGuard<'a> {
    cfg: &'a VlmConfig,
    used: bool,
}

impl<'a> VlmUnloadGuard<'a> {
    pub fn new(cfg: &'a VlmConfig) -> Self {
        Self { cfg, used: false }
    }

    pub fn mark_used(&mut self) {
        self.used = true;
    }
}

impl Drop for VlmUnloadGuard<'_> {
    fn drop(&mut self) {
        if self.used && self.cfg.unload_after_job {
            let _ = unload_model(self.cfg);
        }
    }
}

/// Ollama sunucusunun erişilebilirliğini, kurulu modelleri ve VRAM'de yüklü modelleri sorgular.
pub fn check_status(cfg: &VlmConfig) -> VlmStatus {
    let mut status = VlmStatus::default();
    let tags = match http_request(&cfg.endpoint, "GET", "/api/tags", None, 4) {
        Ok(body) => body,
        Err(err) => {
            status.error = Some(format!("Sunucuya erişilemedi: {err}"));
            return status;
        }
    };
    status.reachable = true;
    if let Ok(val) = serde_json::from_str::<Value>(&tags) {
        if let Some(arr) = val.get("models").and_then(|v| v.as_array()) {
            for m in arr {
                if let Some(name) = m.get("name").and_then(|v| v.as_str()) {
                    status.models.push(name.to_string());
                }
            }
        }
    }
    let want = cfg.model.trim().to_ascii_lowercase();
    status.model_installed = status.models.iter().any(|m| {
        let lower = m.to_ascii_lowercase();
        lower == want || lower.starts_with(&format!("{want}:")) || (!want.contains(':') && lower == format!("{want}:latest"))
    });

    if let Ok(ps_body) = http_request(&cfg.endpoint, "GET", "/api/ps", None, 4) {
        if let Ok(val) = serde_json::from_str::<Value>(&ps_body) {
            if let Some(arr) = val.get("models").and_then(|v| v.as_array()) {
                for m in arr {
                    if let Some(name) = m.get("name").and_then(|v| v.as_str()) {
                        status.loaded_models.push(name.to_string());
                    }
                }
            }
        }
    }
    status
}

/// Modeli GPU VRAM'inden hemen boşaltır (`keep_alive: 0`).
pub fn unload_model(cfg: &VlmConfig) -> Result<()> {
    let payload = json!({
        "model": cfg.model.trim(),
        "prompt": "",
        "stream": false,
        "keep_alive": 0
    });
    let body = serde_json::to_string(&payload)?;
    let _ = http_request(&cfg.endpoint, "POST", "/api/generate", Some(&body), 15)?;
    Ok(())
}

/// Uygulama kapanırken beklemeden VRAM boşaltmayı dener (kısa zaman aşımı).
pub fn unload_model_fast(cfg: &VlmConfig) -> Result<()> {
    let payload = json!({
        "model": cfg.model.trim(),
        "prompt": "",
        "stream": false,
        "keep_alive": 0
    });
    let body = serde_json::to_string(&payload)?;
    let _ = http_request(&cfg.endpoint, "POST", "/api/generate", Some(&body), 2)?;
    Ok(())
}

/// Tek bir görsel grubunu yerel Qwen3-VL / Ollama modeliyle işler.
pub fn infer_images(
    cfg: &VlmConfig,
    image_paths: &[PathBuf],
    target: FileFormat,
    keep_loaded_during_batch: bool,
) -> Result<String> {
    if image_paths.is_empty() {
        return Err(anyhow!("VLM için görsel bulunamadı"));
    }
    let mut b64_images = Vec::with_capacity(image_paths.len());
    for p in image_paths {
        b64_images.push(encode_image_for_vlm(p)?);
    }

    let prompt = build_prompt(cfg, target);
    let keep_alive: Value = if cfg.unload_after_job && !keep_loaded_during_batch {
        json!(0)
    } else {
        json!("5m")
    };

    let mut messages = vec![json!({
        "role": "user",
        "content": prompt,
        "images": b64_images
    })];
    // Bazı Ollama qwen3-vl etiketleri (varsayılan `qwen3-vl:8b`) "thinking" modelidir
    // ve üst seviye `think: false` alanını yok sayıp token limitini düşünmeye harcar.
    // Boş </think> prefill mesajı, yanıt süresini ~80s→2s düzeyine indirir ve boş yanıtı önler.
    let uses_thinking = model_has_thinking(&cfg.endpoint, &cfg.model);
    if uses_thinking {
        messages.push(json!({
            "role": "assistant",
            "content": "<think>\n</think>\n"
        }));
    }

    let mut payload = json!({
        "model": cfg.model.trim(),
        "stream": false,
        "think": false,
        "keep_alive": keep_alive,
        "options": {
            "temperature": 0.0,
            "num_predict": 4096
        },
        "messages": messages
    });
    if matches!(
        target,
        FileFormat::Json | FileFormat::Xlsx | FileFormat::Csv | FileFormat::Tsv
    ) && cfg.custom_prompt.trim().is_empty()
    {
        if let Some(obj) = payload.as_object_mut() {
            obj.insert("format".into(), json!("json"));
        }
    }

    let body = serde_json::to_string(&payload)?;
    let resp = http_request(
        &cfg.endpoint,
        "POST",
        "/api/chat",
        Some(&body),
        cfg.timeout_secs.max(30),
    )
    .with_context(|| format!("Yerel VLM isteği başarısız ({})", cfg.model))?;

    let val: Value = serde_json::from_str(&resp)
        .context("Yerel VLM JSON yanıtı çözülemedi")?;
    if let Some(err_msg) = val.get("error").and_then(|v| v.as_str()) {
        return Err(anyhow!("VLM hatası: {err_msg}"));
    }
    let content = val
        .get("message")
        .and_then(|m| m.get("content"))
        .and_then(|c| c.as_str())
        .unwrap_or("");
    let cleaned = strip_thinking_tags(content);

    if cleaned.is_empty() {
        return Err(anyhow!("VLM boş yanıt döndürdü"));
    }

    Ok(strip_code_fences(&cleaned))
}

fn model_has_thinking(endpoint: &str, model: &str) -> bool {
    let body = json!({ "model": model.trim() }).to_string();
    if let Ok(resp) = http_request(endpoint, "POST", "/api/show", Some(&body), 4) {
        if let Ok(val) = serde_json::from_str::<Value>(&resp) {
            if let Some(caps) = val.get("capabilities").and_then(|c| c.as_array()) {
                return caps
                    .iter()
                    .any(|c| c.as_str().is_some_and(|s| s.eq_ignore_ascii_case("thinking")));
            }
        }
    }
    let lower = model.trim().to_ascii_lowercase();
    lower.contains("qwen3") && !lower.contains("instruct")
}

pub fn strip_thinking_tags(raw: &str) -> String {
    let mut s = raw.trim();
    while let Some(start) = s.find("<think>") {
        if let Some(end_rel) = s[start..].find("</think>") {
            let after = start + end_rel + "</think>".len();
            if start == 0 {
                s = s[after..].trim();
                continue;
            }
            let combined = format!("{}{}", &s[..start], &s[after..]);
            return combined.trim().to_string();
        }
        break;
    }
    s.to_string()
}

fn build_prompt(cfg: &VlmConfig, target: FileFormat) -> String {
    let custom = cfg.custom_prompt.trim();
    if !custom.is_empty() {
        return custom.to_string();
    }
    match target {
        FileFormat::Json => {
            "Bu belgedeki görünen bilgileri kısa ve geçerli UTF-8 JSON olarak çıkar. Olmayan alanları ekleme, açıklama yazma."
        }
        FileFormat::Xlsx | FileFormat::Csv | FileFormat::Tsv => {
            "Bu görseldeki tablonun TÜM satırlarını oku (hiçbir satırı atlama) ve SADECE şu biçimde geçerli UTF-8 JSON nesnesi döndür: {\"rows\": [{\"<sütun1>\": \"<değer1>\", ...}, ...]}. Başlık satırını anahtar olarak kullan; açıklama veya markdown kod bloğu yazma."
        }
        FileFormat::Md | FileFormat::Docx | FileFormat::Html | FileFormat::Pptx => {
            "Bu belgeyi okuma sırasını koruyarak temiz Markdown olarak aktar. Başlıkları (#, ##), madde işaretlerini (-) ve tabloları Markdown tablo sözdizimiyle (| sütun |) birebir koru. Türkçe karakterleri doğru yaz. Ek açıklama ekleme."
        }
        _ => {
            "Bu görseldeki tüm metni okuma sırasına ve satır yapısına dikkat ederek Türkçe karakterleri koruyup birebir yazıya dök. Sadece metni yaz, ek açıklama yapma."
        }
    }
    .to_string()
}

fn encode_image_for_vlm(path: &Path) -> Result<String> {
    let img = image::open(path)
        .with_context(|| format!("VLM için görsel açılamadı: {}", path.display()))?;
    let (w, h) = (img.width(), img.height());
    let resized = if w > MAX_IMAGE_DIM || h > MAX_IMAGE_DIM {
        img.resize(MAX_IMAGE_DIM, MAX_IMAGE_DIM, FilterType::Triangle)
    } else {
        img
    };
    let mut buf = Vec::new();
    resized
        .write_to(&mut Cursor::new(&mut buf), image::ImageFormat::Png)
        .context("Görsel PNG olarak kodlanamadı")?;
    Ok(B64.encode(&buf))
}

pub fn strip_code_fences(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("```") {
        let after_lang = rest
            .split_once('\n')
            .map(|(_, body)| body)
            .unwrap_or(rest);
        if let Some(inner) = after_lang.trim_end().strip_suffix("```") {
            return inner.trim().to_string();
        }
    }
    trimmed.to_string()
}

fn parse_endpoint(endpoint: &str) -> Result<(String, u16, String)> {
    let clean = endpoint.trim().trim_end_matches('/');
    let without_scheme = if let Some(rest) = clean.strip_prefix("http://") {
        rest
    } else if clean.starts_with("https://") {
        return Err(anyhow!("Yerel VLM istemcisi şu an http:// uç noktalarını destekler"));
    } else {
        clean
    };
    let (host_port, base_path) = match without_scheme.split_once('/') {
        Some((hp, bp)) => (hp, format!("/{}", bp.trim_end_matches('/'))),
        None => (without_scheme, String::new()),
    };
    let (host, port) = if let Some((h, p)) = host_port.rsplit_once(':') {
        let parsed = p.parse::<u16>().context("Geçersiz port numarası")?;
        (h.to_string(), parsed)
    } else {
        (host_port.to_string(), 11434)
    };
    Ok((host, port, base_path))
}

fn http_request(
    endpoint: &str,
    method: &str,
    path: &str,
    body: Option<&str>,
    timeout_secs: u64,
) -> Result<String> {
    let (host, port, base_path) = parse_endpoint(endpoint)?;
    let full_path = format!("{base_path}{path}");
    let addr = format!("{host}:{port}")
        .to_socket_addrs()
        .with_context(|| format!("Adres çözülemedi: {host}:{port}"))?
        .next()
        .ok_or_else(|| anyhow!("Bağlantı adresi bulunamadı: {host}:{port}"))?;

    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(5))
        .with_context(|| format!("Bağlanılamadı: {host}:{port}"))?;
    let rw_timeout = Some(Duration::from_secs(timeout_secs.max(4)));
    stream.set_read_timeout(rw_timeout)?;
    stream.set_write_timeout(rw_timeout)?;

    let req = if let Some(b) = body {
        format!(
            "{method} {full_path} HTTP/1.1\r\nHost: {host}:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{b}",
            b.len()
        )
    } else {
        format!(
            "{method} {full_path} HTTP/1.1\r\nHost: {host}:{port}\r\nConnection: close\r\n\r\n"
        )
    };
    stream.write_all(req.as_bytes())?;
    stream.flush()?;

    let mut raw = Vec::new();
    stream.read_to_end(&mut raw)?;
    parse_http_response(&raw)
}

fn parse_http_response(raw: &[u8]) -> Result<String> {
    let sep = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| anyhow!("Geçersiz HTTP yanıtı"))?;
    let header_str = String::from_utf8_lossy(&raw[..sep]);
    let body_bytes = &raw[sep + 4..];

    let mut lines = header_str.lines();
    let status_line = lines.next().unwrap_or("");
    let status_code: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let is_chunked = lines.any(|l| {
        let lower = l.to_ascii_lowercase();
        lower.starts_with("transfer-encoding:") && lower.contains("chunked")
    });

    let decoded = if is_chunked {
        decode_chunked(body_bytes)?
    } else {
        body_bytes.to_vec()
    };
    let text = String::from_utf8_lossy(&decoded).into_owned();
    if !(200..300).contains(&status_code) {
        return Err(anyhow!("HTTP {status_code}: {}", text.trim()));
    }
    Ok(text)
}

fn decode_chunked(mut data: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let line_end = data
            .windows(2)
            .position(|w| w == b"\r\n")
            .ok_or_else(|| anyhow!("Bozuk chunked yanıt"))?;
        let size_str = String::from_utf8_lossy(&data[..line_end]);
        let hex = size_str.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(hex, 16)
            .context("Chunk uzunluğu çözülemedi")?;
        data = &data[line_end + 2..];
        if size == 0 {
            break;
        }
        if data.len() < size {
            return Err(anyhow!("Eksik chunk verisi"));
        }
        out.extend_from_slice(&data[..size]);
        data = &data[size..];
        if data.starts_with(b"\r\n") {
            data = &data[2..];
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_http_endpoints() {
        assert_eq!(
            parse_endpoint("http://127.0.0.1:11434/").unwrap(),
            ("127.0.0.1".into(), 11434, String::new())
        );
        assert_eq!(
            parse_endpoint("localhost:11500/proxy").unwrap(),
            ("localhost".into(), 11500, "/proxy".into())
        );
    }

    #[test]
    fn strips_markdown_code_fences() {
        let raw = "```json\n{\"toplam\": 100}\n```";
        assert_eq!(strip_code_fences(raw), "{\"toplam\": 100}");
        assert_eq!(strip_code_fences("düz metin"), "düz metin");
    }

    #[test]
    fn decodes_chunked_http_response() {
        let raw = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n";
        assert_eq!(parse_http_response(raw).unwrap(), "hello world");
    }

    #[test]
    fn strips_thinking_tags_cleanly() {
        assert_eq!(strip_thinking_tags("<think>\nplan\n</think>\nMerhaba"), "Merhaba");
        assert_eq!(strip_thinking_tags("önce <think>iç</think> sonra"), "önce  sonra");
        assert_eq!(strip_thinking_tags("düz çıktı"), "düz çıktı");
    }
}
