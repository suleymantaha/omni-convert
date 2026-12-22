pub mod daemon_client;
pub mod http_parse;
pub mod jobs;
pub mod tailscale;
pub mod tray;

use crate::core::sys::set_keep_awake;
use crate::core::types::{
    FileFormat, MobileBindMode, MobileServerConfig, PdfToPptxMode, VlmConfig,
};
use crate::engines::DetectedEngines;
use anyhow::{anyhow, Result};
use http_parse::{extract_boundary, extract_cookie, parse_multipart, parse_query, url_path};
use jobs::{MobileJob, MobileJobStatus, MobileJobStore};
use serde_json::json;
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tailscale::{detect_tailscale, TailscaleInfo};
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

const MOBILE_UI_HTML: &str = include_str!("mobile_ui.html");
const APP_ICON_PNG: &[u8] = include_bytes!("../../assets/icon.png");
const MAX_UPLOAD_BYTES: usize = 250 * 1024 * 1024; // 250 MB

#[derive(Debug, Clone)]
pub struct MobileServerUrls {
    pub bound_addr: String,
    pub tailscale_url: Option<String>,
    pub lan_url: Option<String>,
    pub local_url: String,
    pub bind_note: String,
}

impl MobileServerUrls {
    pub fn primary_url(&self) -> &str {
        self.tailscale_url
            .as_deref()
            .or(self.lan_url.as_deref())
            .unwrap_or(&self.local_url)
    }

    pub fn with_token(url: &str, token: &str) -> String {
        format!("{url}/?t={token}")
    }
}

pub struct MobileServerHandle {
    stop: Arc<AtomicBool>,
    server: Arc<Server>,
    store: Arc<MobileJobStore>,
    token: Arc<RwLock<String>>,
    urls: MobileServerUrls,
    tailscale: TailscaleInfo,
    keep_awake: bool,
}

impl MobileServerHandle {
    pub fn start(
        cfg: &MobileServerConfig,
        vlm_cfg: VlmConfig,
        engines: DetectedEngines,
    ) -> Result<Self> {
        Self::start_with_mode(cfg, vlm_cfg, engines, "gui")
    }

    pub fn start_with_mode(
        cfg: &MobileServerConfig,
        vlm_cfg: VlmConfig,
        engines: DetectedEngines,
        mode: &'static str,
    ) -> Result<Self> {
        let ts = detect_tailscale();
        let (bind_host, bind_note) = match cfg.bind_mode {
            MobileBindMode::TailscaleOnly => {
                if let Some(ref ip) = ts.ipv4 {
                    (ip.clone(), format!("Yalnızca Tailscale ({ip})"))
                } else {
                    (
                        "0.0.0.0".to_string(),
                        "Tailscale IP bulunamadı; tüm ağ arayüzlerinde başlatıldı".to_string(),
                    )
                }
            }
            MobileBindMode::AllInterfaces => {
                ("0.0.0.0".to_string(), "Tailscale + Yerel Wi-Fi (0.0.0.0)".to_string())
            }
        };

        let bind_addr = format!("{bind_host}:{}", cfg.port);
        let server = Arc::new(
            Server::http(&bind_addr)
                .map_err(|e| anyhow!("Sunucu {bind_addr} adresinde başlatılamadı: {e}"))?,
        );

        let token_str = if cfg.token.trim().is_empty() {
            MobileServerConfig::generate_token()
        } else {
            cfg.token.clone()
        };
        let token = Arc::new(RwLock::new(token_str));
        let stop = Arc::new(AtomicBool::new(false));
        let store = MobileJobStore::new(
            engines.clone(),
            Arc::clone(&stop),
            cfg.job_ttl_hours,
            cfg.keep_awake,
        );

        let tailscale_url = ts
            .ipv4
            .as_ref()
            .map(|ip| format!("http://{ip}:{}", cfg.port));
        let lan_url = if bind_host == "0.0.0.0" {
            ts.local_ipv4
                .as_ref()
                .map(|ip| format!("http://{ip}:{}", cfg.port))
        } else {
            None
        };
        let local_url = if bind_host == "0.0.0.0" {
            format!("http://127.0.0.1:{}", cfg.port)
        } else {
            format!("http://{bind_host}:{}", cfg.port)
        };

        let urls = MobileServerUrls {
            bound_addr: bind_addr,
            tailscale_url,
            lan_url,
            local_url,
            bind_note,
        };

        if cfg.keep_awake {
            set_keep_awake(true);
        }

        let srv_clone = Arc::clone(&server);
        let stop_clone = Arc::clone(&stop);
        let store_clone = Arc::clone(&store);
        let token_clone = Arc::clone(&token);
        let ts_clone = ts.clone();

        std::thread::spawn(move || {
            while !stop_clone.load(Ordering::Relaxed) {
                match srv_clone.recv_timeout(Duration::from_millis(250)) {
                    Ok(Some(req)) => {
                        let st = Arc::clone(&store_clone);
                        let tk = Arc::clone(&token_clone);
                        let eng = engines.clone();
                        let vlm = vlm_cfg.clone();
                        let tsi = ts_clone.clone();
                        let stop_req = Arc::clone(&stop_clone);
                        let srv_req = Arc::clone(&srv_clone);
                        std::thread::spawn(move || {
                            handle_request(req, &st, &tk, &eng, &vlm, &tsi, &stop_req, &srv_req, mode);
                        });
                    }
                    Ok(None) => continue,
                    Err(_) => break,
                }
            }
        });

        Ok(Self {
            stop,
            server,
            store,
            token,
            urls,
            tailscale: ts,
            keep_awake: cfg.keep_awake,
        })
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
        self.server.unblock();
        self.store.shutdown();
        if self.keep_awake {
            set_keep_awake(false);
        }
    }

    pub fn is_running(&self) -> bool {
        !self.stop.load(Ordering::Relaxed)
    }

    pub fn urls(&self) -> &MobileServerUrls {
        &self.urls
    }

    pub fn tailscale(&self) -> &TailscaleInfo {
        &self.tailscale
    }

    pub fn token(&self) -> String {
        self.token
            .read()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn rotate_token(&self) -> String {
        let next = MobileServerConfig::generate_token();
        if let Ok(mut g) = self.token.write() {
            *g = next.clone();
        }
        next
    }

    pub fn snapshot_jobs(&self) -> Vec<MobileJob> {
        self.store.list()
    }

    pub fn clear_jobs(&self) {
        self.store.clear_all();
    }

    pub fn jobs_dir(&self) -> PathBuf {
        self.store.root_dir().to_path_buf()
    }
}

impl Drop for MobileServerHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

fn handle_request(
    mut req: Request,
    store: &Arc<MobileJobStore>,
    token_lock: &Arc<RwLock<String>>,
    engines: &DetectedEngines,
    vlm_cfg: &VlmConfig,
    ts: &TailscaleInfo,
    stop_flag: &Arc<AtomicBool>,
    server: &Arc<Server>,
    mode: &'static str,
) {
    let full_url = req.url().to_string();
    let path = url_path(&full_url).to_string();
    let query = parse_query(&full_url);
    let method = req.method().clone();
    let expected = token_lock
        .read()
        .map(|g| g.clone())
        .unwrap_or_default();

    // Herkese açık PWA asset'leri
    if method == Method::Get && path == "/manifest.json" {
        let manifest = json!({
            "name": "OmniConvert Mobil",
            "short_name": "OmniConvert",
            "start_url": "/",
            "display": "standalone",
            "background_color": "#0b0f19",
            "theme_color": "#3b82f6",
            "icons": [{
                "src": "/icon.png",
                "sizes": "512x512",
                "type": "image/png"
            }]
        })
        .to_string();
        respond_bytes(req, 200, "application/manifest+json; charset=utf-8", manifest.into_bytes(), None);
        return;
    }
    if method == Method::Get && path == "/icon.png" {
        respond_bytes(req, 200, "image/png", APP_ICON_PNG.to_vec(), None);
        return;
    }

    // Ana sayfa: ?t=<token> ile geldiyse HttpOnly cookie ayarla ve temizle
    if method == Method::Get && (path == "/" || path == "/index.html") {
        let set_cookie = query.get("t").and_then(|t| {
            if t == &expected {
                Some(format!(
                    "omni_token={expected}; Path=/; HttpOnly; SameSite=Lax; Max-Age=2592000"
                ))
            } else {
                None
            }
        });
        respond_bytes(
            req,
            200,
            "text/html; charset=utf-8",
            MOBILE_UI_HTML.as_bytes().to_vec(),
            set_cookie.as_deref(),
        );
        return;
    }

    // Token doğrulama endpoint'i
    if method == Method::Post && path == "/api/auth" {
        let mut body = String::new();
        let _ = req.as_reader().take(4096).read_to_string(&mut body);
        let supplied = serde_json::from_str::<serde_json::Value>(&body)
            .ok()
            .and_then(|v| v.get("token").and_then(|s| s.as_str()).map(str::to_string))
            .unwrap_or_default();
        if supplied.trim() == expected {
            let cookie = format!(
                "omni_token={expected}; Path=/; HttpOnly; SameSite=Lax; Max-Age=2592000"
            );
            respond_json(req, 200, json!({"ok": true}), Some(&cookie));
        } else {
            respond_json(req, 401, json!({"ok": false, "error": "Geçersiz erişim kodu"}), None);
        }
        return;
    }

    // Diğer tüm /api/* rotaları token zorunlu
    if !is_authorized(&req, &query, &expected) {
        respond_json(req, 401, json!({"error": "Yetkisiz erişim — QR kodu taratın veya kodu girin"}), None);
        return;
    }

    match (method, path.as_str()) {
        (Method::Get, "/api/status") => {
            let jobs = store.list();
            let active = jobs
                .iter()
                .filter(|j| matches!(j.status, MobileJobStatus::Queued | MobileJobStatus::Running))
                .count();
            let summary = engines.summary_rows();
            let ready_count = summary.iter().filter(|(_, ok, _)| *ok).count();
            let engine_items: Vec<serde_json::Value> = summary
                .iter()
                .map(|(name, ok, detail)| json!({"name": name, "ready": ok, "detail": detail}))
                .collect();
            respond_json(
                req,
                200,
                json!({
                    "online": true,
                    "version": env!("CARGO_PKG_VERSION"),
                    "engines_ready": ready_count,
                    "engines_total": summary.len(),
                    "engines": engine_items,
                    "vlm_ready": engines.has_ollama && !engines.ollama_models.is_empty(),
                    "vlm_model": vlm_cfg.model,
                    "ocr_ready": engines.has_winrt_ocr,
                    "hostname": ts.hostname,
                    "tailscale_ip": ts.ipv4,
                    "active_jobs": active,
                    "mode": mode
                }),
                None,
            );
        }
        (Method::Post, "/api/shutdown") => {
            respond_json(req, 200, json!({"stopping": true}), None);
            stop_flag.store(true, Ordering::Relaxed);
            server.unblock();
            store.shutdown();
        }
        (Method::Post, "/api/rotate-token") => {
            let next = MobileServerConfig::generate_token();
            if let Ok(mut g) = token_lock.write() {
                *g = next.clone();
            }
            let mut app_cfg = crate::core::config::load_config();
            app_cfg.mobile.token = next.clone();
            let _ = crate::core::config::save_config(&app_cfg);
            respond_json(req, 200, json!({"token": next}), None);
        }
        (Method::Get, "/api/targets") => {
            let exts_raw = query
                .get("exts")
                .or_else(|| query.get("ext"))
                .map(String::as_str)
                .unwrap_or("");
            respond_json(req, 200, build_targets_payload(exts_raw), None);
        }
        (Method::Get, "/api/jobs") => {
            respond_json(req, 200, json!({"jobs": store.list()}), None);
        }
        (Method::Post, "/api/jobs/clear") => {
            store.clear_all();
            respond_json(req, 200, json!({"cleared": true}), None);
        }
        (Method::Post, "/api/convert") => {
            handle_convert_upload(req, store, vlm_cfg);
        }
        (Method::Get, p) if p.starts_with("/api/jobs/") && p.ends_with("/download") => {
            let id = &p["/api/jobs/".len()..p.len() - "/download".len()];
            handle_download(req, store, id);
        }
        (Method::Get, p) if p.starts_with("/api/jobs/") => {
            let id = &p["/api/jobs/".len()..];
            match store.get(id) {
                Some(job) => respond_json(req, 200, json!(job), None),
                None => respond_json(req, 404, json!({"error": "İş bulunamadı"}), None),
            }
        }
        (Method::Delete, p) if p.starts_with("/api/jobs/") => {
            let id = &p["/api/jobs/".len()..];
            if store.delete(id) {
                respond_json(req, 200, json!({"deleted": true}), None);
            } else {
                respond_json(req, 404, json!({"error": "İş bulunamadı"}), None);
            }
        }
        _ => respond_json(req, 404, json!({"error": "Bulunamadı"}), None),
    }
}

fn handle_convert_upload(mut req: Request, store: &Arc<MobileJobStore>, vlm_cfg: &VlmConfig) {
    let ct = header_value(&req, "content-type").unwrap_or_default();
    let Some(boundary) = extract_boundary(&ct) else {
        respond_json(req, 400, json!({"error": "multipart/form-data bekleniyor"}), None);
        return;
    };

    let mut body = Vec::new();
    let read_res = req
        .as_reader()
        .take((MAX_UPLOAD_BYTES + 1) as u64)
        .read_to_end(&mut body);
    if read_res.is_err() {
        respond_json(req, 400, json!({"error": "İstek gövdesi okunamadı"}), None);
        return;
    }
    if body.len() > MAX_UPLOAD_BYTES {
        respond_json(req, 413, json!({"error": "Dosya boyutu 250 MB sınırını aşıyor"}), None);
        return;
    }

    let parsed = match parse_multipart(&body, &boundary) {
        Ok(p) => p,
        Err(err) => {
            respond_json(req, 400, json!({"error": format!("{err}")}), None);
            return;
        }
    };

    let Some(fname) = parsed.file_name else {
        respond_json(req, 400, json!({"error": "Dosya alanı eksik"}), None);
        return;
    };
    if parsed.file_bytes.is_empty() {
        respond_json(req, 400, json!({"error": "Boş dosya gönderildi"}), None);
        return;
    }

    let target_str = parsed
        .fields
        .get("target")
        .map(String::as_str)
        .unwrap_or("pdf");
    let Some(target) = FileFormat::from_ext(target_str) else {
        respond_json(
            req,
            400,
            json!({"error": format!("Desteklenmeyen hedef format: {target_str}")}),
            None,
        );
        return;
    };

    let use_vlm = parsed
        .fields
        .get("vlm")
        .map(|s| s == "true" || s == "1" || s == "on")
        .unwrap_or(false);
    let dpi = parsed
        .fields
        .get("dpi")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(200);
    let pptx_mode = match parsed
        .fields
        .get("pptx_mode")
        .map(String::as_str)
        .unwrap_or("hybrid")
    {
        "exact" => PdfToPptxMode::ImageExact,
        "editable" => PdfToPptxMode::EditableText,
        _ => PdfToPptxMode::HybridWithNotes,
    };
    let vlm_prompt = parsed
        .fields
        .get("vlm_prompt")
        .cloned()
        .unwrap_or_default();

    match store.enqueue(
        &fname,
        &parsed.file_bytes,
        target,
        use_vlm,
        dpi,
        pptx_mode,
        vlm_prompt,
        vlm_cfg,
    ) {
        Ok(job) => respond_json(req, 202, json!(job), None),
        Err(err) => respond_json(req, 500, json!({"error": format!("{err:#}")}), None),
    }
}

fn handle_download(req: Request, store: &Arc<MobileJobStore>, id: &str) {
    let Some(job) = store.get(id) else {
        respond_json(req, 404, json!({"error": "İş bulunamadı"}), None);
        return;
    };
    let Some(path) = job.download_path else {
        respond_json(req, 409, json!({"error": "Çıktı henüz hazır değil"}), None);
        return;
    };
    let Ok(bytes) = std::fs::read(&path) else {
        respond_json(req, 404, json!({"error": "Çıktı dosyası diskte bulunamadı"}), None);
        return;
    };
    let fname = job.output_name.unwrap_or_else(|| "cikti.bin".to_string());
    let ascii_name: String = fname
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' })
        .collect();
    let utf8_encoded = percent_encode_rfc5987(&fname);
    let disp = format!(
        "attachment; filename=\"{ascii_name}\"; filename*=UTF-8''{utf8_encoded}"
    );
    let mut resp = Response::from_data(bytes).with_status_code(StatusCode(200));
    if let Ok(h) = Header::from_bytes("Content-Type", "application/octet-stream") {
        resp = resp.with_header(h);
    }
    if let Ok(h) = Header::from_bytes("Content-Disposition", disp.as_bytes()) {
        resp = resp.with_header(h);
    }
    let _ = req.respond(resp);
}

fn is_authorized(
    req: &Request,
    query: &std::collections::HashMap<String, String>,
    expected: &str,
) -> bool {
    if query.get("t").map(String::as_str) == Some(expected) {
        return true;
    }
    if let Some(h) = header_value(req, "x-omni-token") {
        if h.trim() == expected {
            return true;
        }
    }
    if let Some(cookie) = header_value(req, "cookie") {
        if extract_cookie(&cookie, "omni_token").as_deref() == Some(expected) {
            return true;
        }
    }
    false
}

fn header_value(req: &Request, name: &str) -> Option<String> {
    req.headers()
        .iter()
        .find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name))
        .map(|h| h.value.as_str().to_string())
}

fn respond_json(req: Request, status: u16, val: serde_json::Value, set_cookie: Option<&str>) {
    respond_bytes(
        req,
        status,
        "application/json; charset=utf-8",
        val.to_string().into_bytes(),
        set_cookie,
    );
}

fn respond_bytes(
    req: Request,
    status: u16,
    content_type: &str,
    data: Vec<u8>,
    set_cookie: Option<&str>,
) {
    let mut resp = Response::from_data(data).with_status_code(StatusCode(status));
    if let Ok(h) = Header::from_bytes("Content-Type", content_type) {
        resp = resp.with_header(h);
    }
    if let Ok(h) = Header::from_bytes("Cache-Control", "no-store") {
        resp = resp.with_header(h);
    }
    if let Some(c) = set_cookie {
        if let Ok(h) = Header::from_bytes("Set-Cookie", c) {
            resp = resp.with_header(h);
        }
    }
    let _ = req.respond(resp);
}

fn percent_encode_rfc5987(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(*b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

/// İsteğe bağlı: Windows Firewall'da port kuralı açmak için yardımcı (yönetici değilse sessizce geçer).
pub fn firewall_hint_command(port: u16) -> String {
    format!(
        "netsh advfirewall firewall add rule name=\"OmniConvert Mobil\" dir=in action=allow protocol=TCP localport={port}"
    )
}

fn build_targets_payload(exts_raw: &str) -> serde_json::Value {
    let sources: Vec<FileFormat> = exts_raw
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .filter_map(FileFormat::from_ext)
        .collect();

    if sources.is_empty() {
        return json!({
            "recognized": false,
            "source_label": "Bilinmeyen Format",
            "source_category": "Desteklenmiyor",
            "targets": []
        });
    }

    let first = sources[0];
    let mut common: Vec<FileFormat> = mobile_prioritized_targets(first);
    for &src in &sources[1..] {
        let next = mobile_prioritized_targets(src);
        common.retain(|t| next.contains(t));
    }

    let any_image = sources.iter().any(|s| s.is_image());
    let any_pdf = sources.iter().any(|s| *s == FileFormat::Pdf);

    let targets: Vec<serde_json::Value> = common
        .into_iter()
        .map(|t| {
            let supports_vlm = (any_image || any_pdf)
                && matches!(
                    t,
                    FileFormat::Xlsx
                        | FileFormat::Csv
                        | FileFormat::Tsv
                        | FileFormat::Docx
                        | FileFormat::Txt
                        | FileFormat::Md
                        | FileFormat::Html
                        | FileFormat::Json
                        | FileFormat::Pptx
                );
            let vlm_recommended = any_image
                && matches!(t, FileFormat::Xlsx | FileFormat::Csv | FileFormat::Json);
            let supports_dpi = any_pdf
                && matches!(
                    t,
                    FileFormat::Pptx | FileFormat::Png | FileFormat::Jpg | FileFormat::Webp | FileFormat::Tiff
                );
            let is_pdf_to_pptx = any_pdf && t == FileFormat::Pptx;

            json!({
                "ext": t.ext(),
                "short": t.ext().to_ascii_uppercase(),
                "label": t.label_tr(),
                "hint": target_hint_tr(first, t),
                "supports_vlm": supports_vlm,
                "vlm_recommended": vlm_recommended,
                "supports_dpi": supports_dpi,
                "is_pdf_to_pptx": is_pdf_to_pptx
            })
        })
        .collect();

    json!({
        "recognized": true,
        "source_ext": first.ext().to_ascii_uppercase(),
        "source_label": first.label_tr(),
        "source_category": first.category().label_tr(),
        "targets": targets
    })
}

fn mobile_prioritized_targets(src: FileFormat) -> Vec<FileFormat> {
    if src.is_image() {
        // Mobilde görsel için en çok kullanılan akıllı hedefler en başta
        let mut list = vec![
            FileFormat::Xlsx,
            FileFormat::Docx,
            FileFormat::Pdf,
            FileFormat::Txt,
            FileFormat::Csv,
            FileFormat::Md,
            FileFormat::Json,
            FileFormat::Png,
            FileFormat::Jpg,
            FileFormat::Webp,
        ];
        list.retain(|&t| t != src);
        list
    } else {
        src.suggested_targets()
    }
}

fn target_hint_tr(src: FileFormat, dst: FileFormat) -> &'static str {
    if src.is_image() {
        return match dst {
            FileFormat::Xlsx => "Fiş / tablo çıkar (AI)",
            FileFormat::Csv => "Türkçe UTF-8 tablo (AI)",
            FileFormat::Docx => "Düzenlenebilir Word",
            FileFormat::Pdf => "Tek sayfa PDF belge",
            FileFormat::Txt => "Türkçe OCR metin",
            FileFormat::Md => "Başlık & madde çıkar",
            FileFormat::Json => "Yapılandırılmış veri",
            FileFormat::Png => "Kayıpsız görsel",
            FileFormat::Jpg => "Küçük boyutlu görsel",
            FileFormat::Webp => "Modern web görseli",
            _ => "Dönüştür",
        };
    }
    match (src, dst) {
        (FileFormat::Pdf, FileFormat::Pptx) => "Slayt + konuşmacı notu",
        (FileFormat::Pdf, FileFormat::Docx) => "Düzenlenebilir Word",
        (FileFormat::Pdf, FileFormat::Xlsx) => "Tabloları Excel'e al",
        (FileFormat::Pdf, FileFormat::Png | FileFormat::Jpg) => "Sayfalar (ZIP indir)",
        (FileFormat::Pdf, FileFormat::Txt | FileFormat::Md) => "Metin çıkarımı",
        (_, FileFormat::Pdf) => "Baskı kalitesinde PDF",
        (_, FileFormat::Xlsx) => "Stillendirilmiş Excel",
        (_, FileFormat::Csv) => "Excel uyumlu UTF-8 CSV",
        (_, FileFormat::Docx) => "Word belgesi",
        (_, FileFormat::Html) => "Temiz UTF-8 web sayfası",
        (_, FileFormat::Md) => "Markdown metin",
        (_, FileFormat::Json) => "JSON veri formatı",
        _ => "Hızlı dönüşüm",
    }
}
