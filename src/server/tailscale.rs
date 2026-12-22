use crate::core::sys::run_command_output;
use qrcode::{Color, QrCode};
use serde::{Deserialize, Serialize};
use std::net::UdpSocket;
use std::process::Command;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TailscaleInfo {
    pub installed: bool,
    pub running: bool,
    pub ipv4: Option<String>,
    pub magic_dns: Option<String>,
    pub hostname: Option<String>,
    pub peers_online: usize,
    pub local_ipv4: Option<String>,
}

/// Sistemdeki Tailscale durumunu ve yerel LAN IPv4 adresini algılar.
pub fn detect_tailscale() -> TailscaleInfo {
    let mut info = TailscaleInfo {
        local_ipv4: detect_local_ipv4(),
        ..Default::default()
    };

    let Some(bin) = find_tailscale_exe() else {
        return info;
    };
    info.installed = true;

    let mut cmd = Command::new(&bin);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.args(["status", "--json"]);

    if let Ok(out) = run_command_output(&mut cmd) {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) {
                let state = val
                    .get("BackendState")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                info.running = state.eq_ignore_ascii_case("Running");

                if let Some(self_node) = val.get("Self") {
                    info.hostname = self_node
                        .get("HostName")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string());
                    info.magic_dns = self_node
                        .get("DNSName")
                        .and_then(|v| v.as_str())
                        .map(|s| s.trim_end_matches('.').to_string())
                        .filter(|s| !s.is_empty());
                    if let Some(ips) = self_node.get("TailscaleIPs").and_then(|v| v.as_array()) {
                        for ip in ips {
                            if let Some(s) = ip.as_str() {
                                if !s.contains(':') {
                                    info.ipv4 = Some(s.to_string());
                                    break;
                                }
                            }
                        }
                    }
                }

                if let Some(peers) = val.get("Peer").and_then(|v| v.as_object()) {
                    info.peers_online = peers
                        .values()
                        .filter(|p| p.get("Online").and_then(|v| v.as_bool()).unwrap_or(false))
                        .count();
                }
            }
        }
    }

    // Yedek: status --json IP vermediyse `tailscale ip -4` dene
    if info.ipv4.is_none() {
        let mut ip_cmd = Command::new(&bin);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            ip_cmd.creation_flags(0x0800_0000);
        }
        ip_cmd.args(["ip", "-4"]);
        if let Ok(out) = run_command_output(&mut ip_cmd) {
            if out.status.success() {
                if let Some(line) = String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .map(str::trim)
                    .find(|l| !l.is_empty() && !l.contains(':'))
                {
                    info.ipv4 = Some(line.to_string());
                    info.running = true;
                }
            }
        }
    }

    info
}

fn find_tailscale_exe() -> Option<String> {
    let candidates = [
        r"C:\Program Files\Tailscale\tailscale.exe",
        r"C:\Program Files (x86)\Tailscale\tailscale.exe",
        "tailscale",
    ];
    for c in candidates {
        if c.contains('\\') {
            if std::path::Path::new(c).exists() {
                return Some(c.to_string());
            }
        } else {
            let mut cmd = Command::new(c);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000);
            }
            cmd.arg("version");
            if let Ok(o) = run_command_output(&mut cmd) {
                if o.status.success() {
                    return Some(c.to_string());
                }
            }
        }
    }
    None
}

/// Dış ağa bağlanmadan yerel LAN IPv4 adresini bulur (Tailscale 100.x aralığını atlar).
pub fn detect_local_ipv4() -> Option<String> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    let addr = sock.local_addr().ok()?;
    let ip = addr.ip().to_string();
    if ip == "127.0.0.1" || ip.contains(':') {
        None
    } else {
        Some(ip)
    }
}

/// GUI `egui::ColorImage` için QR kod RGBA piksel verisi üretir.
pub fn render_qr_rgba(data: &str, scale: usize) -> Option<(usize, usize, Vec<u8>)> {
    let code = QrCode::new(data.as_bytes()).ok()?;
    let w = code.width();
    let quiet = 3usize;
    let total_mod = w + quiet * 2;
    let scale = scale.max(2);
    let px = total_mod * scale;
    let mut rgba = vec![255u8; px * px * 4];

    for my in 0..w {
        for mx in 0..w {
            if code[(mx, my)] == Color::Dark {
                let x0 = (mx + quiet) * scale;
                let y0 = (my + quiet) * scale;
                for dy in 0..scale {
                    for dx in 0..scale {
                        let idx = ((y0 + dy) * px + (x0 + dx)) * 4;
                        rgba[idx] = 15;
                        rgba[idx + 1] = 23;
                        rgba[idx + 2] = 42;
                        rgba[idx + 3] = 255;
                    }
                }
            }
        }
    }
    Some((px, px, rgba))
}

/// Terminal (CLI) için kompakt Unicode yarım-blok QR kod metni üretir.
pub fn render_qr_terminal(data: &str) -> Option<String> {
    let code = QrCode::new(data.as_bytes()).ok()?;
    let w = code.width();
    let quiet = 2usize;
    let total = w + quiet * 2;
    let is_dark = |x: usize, y: usize| -> bool {
        if x < quiet || y < quiet || x >= w + quiet || y >= w + quiet {
            false
        } else {
            code[(x - quiet, y - quiet)] == Color::Dark
        }
    };

    let mut out = String::new();
    let mut y = 0;
    while y < total {
        for x in 0..total {
            let top = is_dark(x, y);
            let bot = if y + 1 < total {
                is_dark(x, y + 1)
            } else {
                false
            };
            let ch = match (top, bot) {
                (true, true) => '█',
                (true, false) => '▀',
                (false, true) => '▄',
                (false, false) => ' ',
            };
            out.push(ch);
        }
        out.push('\n');
        y += 2;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_qr_rgba_and_terminal() {
        let url = "http://100.86.246.98:8787/?t=abcdef1234567890";
        let (w, h, rgba) = render_qr_rgba(url, 4).unwrap();
        assert_eq!(w, h);
        assert_eq!(rgba.len(), w * h * 4);
        assert!(rgba.chunks_exact(4).any(|p| p[0] == 15));
        let ascii = render_qr_terminal(url).unwrap();
        assert!(ascii.contains('█') || ascii.contains('▀'));
    }
}
