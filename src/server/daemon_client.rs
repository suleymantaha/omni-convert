use crate::core::types::{MobileBindMode, MobileServerConfig};
use crate::server::jobs::MobileJob;
use crate::server::tailscale::TailscaleInfo;
use anyhow::{anyhow, Context, Result};
use serde::Deserialize;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

#[derive(Debug, Clone, Deserialize)]
pub struct DaemonStatus {
    pub online: bool,
    pub version: String,
    pub engines_ready: usize,
    pub engines_total: usize,
    pub active_jobs: usize,
    pub hostname: Option<String>,
    pub tailscale_ip: Option<String>,
    #[serde(default)]
    pub mode: String,
}

/// Arka plan servisinin erişilebileceği yerel/Tailscale hedef host'u çözer.
pub fn resolve_daemon_host(cfg: &MobileServerConfig, ts: &TailscaleInfo) -> String {
    match cfg.bind_mode {
        MobileBindMode::TailscaleOnly => ts
            .ipv4
            .clone()
            .unwrap_or_else(|| "127.0.0.1".to_string()),
        MobileBindMode::AllInterfaces => "127.0.0.1".to_string(),
    }
}

/// Belirtilen adreste çalışan OmniConvert arka plan servisi varsa durumunu döner.
pub fn probe_daemon(host: &str, port: u16, token: &str) -> Option<DaemonStatus> {
    let (status, body) = http_request("GET", host, port, "/api/status", token, Duration::from_millis(350)).ok()?;
    if status != 200 {
        return None;
    }
    serde_json::from_str::<DaemonStatus>(&body).ok().filter(|s| s.online)
}

/// Çalışan arka plan servisindeki mobil iş listesini çeker.
pub fn fetch_daemon_jobs(host: &str, port: u16, token: &str) -> Result<Vec<MobileJob>> {
    let (status, body) = http_request("GET", host, port, "/api/jobs", token, Duration::from_millis(600))?;
    if status != 200 {
        return Err(anyhow!("Arka plan iş listesi alınamadı (HTTP {status})"));
    }
    let val: serde_json::Value = serde_json::from_str(&body).context("Geçersiz JSON")?;
    let jobs_val = val.get("jobs").cloned().unwrap_or_else(|| serde_json::json!([]));
    let jobs: Vec<MobileJob> = serde_json::from_value(jobs_val).unwrap_or_default();
    Ok(jobs)
}

/// Arka plan servisindeki geçici işleri temizler.
pub fn request_daemon_clear_jobs(host: &str, port: u16, token: &str) -> Result<()> {
    let (status, _) = http_request("POST", host, port, "/api/jobs/clear", token, Duration::from_millis(600))?;
    if status == 200 {
        Ok(())
    } else {
        Err(anyhow!("İşler temizlenemedi (HTTP {status})"))
    }
}

/// Arka plan servisinin erişim kodunu yeniler ve yeni kodu döner.
pub fn request_daemon_rotate_token(host: &str, port: u16, token: &str) -> Result<String> {
    let (status, body) = http_request("POST", host, port, "/api/rotate-token", token, Duration::from_millis(600))?;
    if status != 200 {
        return Err(anyhow!("Erişim kodu yenilenemedi (HTTP {status})"));
    }
    let val: serde_json::Value = serde_json::from_str(&body).context("Geçersiz JSON")?;
    val.get("token")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| anyhow!("Yanıtta yeni token yok"))
}

/// Arka plan servisine temiz kapanma komutu gönderir.
pub fn request_daemon_shutdown(host: &str, port: u16, token: &str) -> Result<()> {
    let (status, _) = http_request("POST", host, port, "/api/shutdown", token, Duration::from_millis(600))?;
    if status == 200 {
        Ok(())
    } else {
        Err(anyhow!("Arka plan servisi durdurulamadı (HTTP {status})"))
    }
}

fn http_request(
    method: &str,
    host: &str,
    port: u16,
    path: &str,
    token: &str,
    timeout: Duration,
) -> Result<(u16, String)> {
    let addr: SocketAddr = format!("{host}:{port}")
        .parse()
        .with_context(|| format!("Geçersiz adres: {host}:{port}"))?;
    let mut stream = TcpStream::connect_timeout(&addr, timeout)?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {host}:{port}\r\nX-Omni-Token: {token}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n"
    );
    stream.write_all(req.as_bytes())?;
    stream.flush()?;

    let mut raw = Vec::new();
    let _ = stream.read_to_end(&mut raw);
    let text = String::from_utf8_lossy(&raw);
    let (head, body) = text
        .split_once("\r\n\r\n")
        .unwrap_or((text.as_ref(), ""));
    let status = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    Ok((status, body.to_string()))
}
