use crate::core::config::{app_data_dir, save_config};
use crate::core::sys::{
    is_autostart_enabled, open_path_safe, set_autostart_enabled, spawn_background_tray,
};
use crate::core::types::{AppConfig, MobileBindMode, MobileServerConfig};
use crate::engines::DetectedEngines;
use crate::server::daemon_client::{
    fetch_daemon_jobs, probe_daemon, request_daemon_clear_jobs, request_daemon_rotate_token,
    request_daemon_shutdown, resolve_daemon_host, DaemonStatus,
};
use crate::server::jobs::{MobileJob, MobileJobStatus};
use crate::server::tailscale::{detect_tailscale, render_qr_rgba, TailscaleInfo};
use crate::server::{firewall_hint_command, MobileServerHandle, MobileServerUrls};
use eframe::egui::{self, Color32, Frame, Margin, RichText, Rounding, Stroke, Vec2};
use std::time::{Duration, Instant};

pub struct MobileTabState {
    pub server: Option<MobileServerHandle>,
    pub daemon: Option<DaemonStatus>,
    pub daemon_jobs: Vec<MobileJob>,
    pub last_daemon_poll: Instant,
    pub waiting_daemon_start: Option<Instant>,
    pub autostart_enabled: bool,
    pub ts: TailscaleInfo,
    pub qr_tex: Option<egui::TextureHandle>,
    pub qr_cached_url: String,
    pub use_lan_qr: bool,
    pub status_msg: String,
    pub status_err: bool,
    pub port_input: String,
}

impl MobileTabState {
    pub fn new(cfg: &AppConfig, _engines: &DetectedEngines) -> Self {
        let ts = detect_tailscale();
        let port_input = cfg.mobile.port.to_string();
        let autostart_enabled = is_autostart_enabled();
        let host = resolve_daemon_host(&cfg.mobile, &ts);
        let daemon = probe_daemon(&host, cfg.mobile.port, &cfg.mobile.token);

        let mut st = Self {
            server: None,
            daemon,
            daemon_jobs: Vec::new(),
            last_daemon_poll: Instant::now() - Duration::from_secs(5),
            waiting_daemon_start: None,
            autostart_enabled,
            ts,
            qr_tex: None,
            qr_cached_url: String::new(),
            use_lan_qr: false,
            status_msg: String::new(),
            status_err: false,
            port_input,
        };

        if st.daemon.is_some() {
            st.status_msg = "Hafif arka plan servisine bağlandı (GUI kapanınca çalışmaya devam eder).".into();
        } else if cfg.mobile.auto_start_in_gui {
            st.start_background_daemon();
        }
        st
    }

    pub fn is_running(&self) -> bool {
        self.daemon.is_some() || self.server.as_ref().is_some_and(|s| s.is_running())
    }

    pub fn start_background_daemon(&mut self) {
        self.stop_in_process_server();
        match spawn_background_tray() {
            Ok(()) => {
                self.waiting_daemon_start = Some(Instant::now());
                self.status_msg = "Hafif arka plan servisi başlatılıyor (Sistem Tepsisi)...".into();
                self.status_err = false;
            }
            Err(err) => {
                self.status_msg = format!("Arka plan servisi başlatılamadı: {err:#}");
                self.status_err = true;
            }
        }
    }

    pub fn stop_in_process_server(&mut self) {
        if let Some(srv) = self.server.take() {
            srv.stop();
        }
        self.qr_tex = None;
        self.qr_cached_url.clear();
    }

    pub fn stop_server(&mut self) {
        // GUI kapanırken yalnızca GUI içi sunucuyu kapatır; arka plan tepsi servisi yaşamaya devam eder.
        self.stop_in_process_server();
    }

    fn poll_daemon(&mut self, cfg: &AppConfig) {
        if self.server.is_some() {
            return;
        }
        let interval = if self.waiting_daemon_start.is_some() {
            Duration::from_millis(450)
        } else {
            Duration::from_secs(2)
        };
        if self.last_daemon_poll.elapsed() < interval {
            return;
        }
        self.last_daemon_poll = Instant::now();

        let host = resolve_daemon_host(&cfg.mobile, &self.ts);
        if let Some(st) = probe_daemon(&host, cfg.mobile.port, &cfg.mobile.token) {
            if self.waiting_daemon_start.take().is_some() {
                self.status_msg = "Hafif arka plan servisi aktif (~10 MB RAM · Sistem Tepsisi).".into();
                self.status_err = false;
            }
            if let Ok(jobs) = fetch_daemon_jobs(&host, cfg.mobile.port, &cfg.mobile.token) {
                self.daemon_jobs = jobs;
            }
            self.daemon = Some(st);
        } else {
            self.daemon = None;
            self.daemon_jobs.clear();
            if let Some(started) = self.waiting_daemon_start {
                if started.elapsed() > Duration::from_secs(8) {
                    self.waiting_daemon_start = None;
                    self.status_msg = "Arka plan servisine bağlanılamadı; portu veya firewall ayarını kontrol edin.".into();
                    self.status_err = true;
                }
            }
        }
    }

    fn effective_urls(&self, cfg: &AppConfig) -> MobileServerUrls {
        if let Some(ref srv) = self.server {
            return srv.urls().clone();
        }
        let port = cfg.mobile.port;
        let tailscale_url = self.ts.ipv4.as_ref().map(|ip| format!("http://{ip}:{port}"));
        let lan_url = if cfg.mobile.bind_mode == MobileBindMode::AllInterfaces {
            self.ts.local_ipv4.as_ref().map(|ip| format!("http://{ip}:{port}"))
        } else {
            None
        };
        let local_url = format!("http://127.0.0.1:{port}");
        let bound_addr = match cfg.mobile.bind_mode {
            MobileBindMode::TailscaleOnly => format!("{}:{port}", self.ts.ipv4.as_deref().unwrap_or("0.0.0.0")),
            MobileBindMode::AllInterfaces => format!("0.0.0.0:{port}"),
        };
        MobileServerUrls {
            bound_addr,
            tailscale_url,
            lan_url,
            local_url,
            bind_note: "Hafif Arka Plan Servisi (Tepsi)".into(),
        }
    }

    pub fn draw(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        cfg: &mut AppConfig,
        _engines: &DetectedEngines,
        dark: bool,
    ) {
        self.poll_daemon(cfg);

        let surface = if dark { Color32::from_rgb(20, 27, 45) } else { Color32::WHITE };
        let surface_alt = if dark { Color32::from_rgb(26, 35, 56) } else { Color32::from_rgb(248, 250, 252) };
        let border = if dark { Color32::from_rgb(38, 49, 73) } else { Color32::from_rgb(226, 232, 240) };
        let muted = if dark { Color32::from_rgb(148, 163, 184) } else { Color32::from_rgb(71, 85, 105) };
        let accent = Color32::from_rgb(59, 130, 246);
        let success = Color32::from_rgb(16, 185, 129);
        let warning = Color32::from_rgb(245, 158, 11);
        let danger = Color32::from_rgb(239, 68, 68);

        if self.is_running() || self.waiting_daemon_start.is_some() {
            ctx.request_repaint_after(Duration::from_millis(900));
        }

        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("Mobil Erişim (Tailscale PWA · Arka Plan)").size(22.0).strong());
                    ui.label(
                        RichText::new("Hafif sistem tepsisi servisi (~10 MB RAM) ile PC'niz her an telefondan erişilebilir kalır; bu pencereyi kapatsanız bile çalışır.")
                            .size(12.5)
                            .color(muted),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let running = self.is_running();
                    let btn_txt = if running { "Arka Planı Durdur" } else { "Arka Planı Başlat (Tepsi)" };
                    let btn_col = if running { danger } else { success };
                    let btn = egui::Button::new(RichText::new(btn_txt).color(Color32::WHITE).strong())
                        .fill(btn_col)
                        .rounding(Rounding::same(10.0))
                        .min_size(Vec2::new(195.0, 38.0));
                    if ui.add(btn).clicked() {
                        if running {
                            if self.daemon.is_some() {
                                let host = resolve_daemon_host(&cfg.mobile, &self.ts);
                                match request_daemon_shutdown(&host, cfg.mobile.port, &cfg.mobile.token) {
                                    Ok(()) => {
                                        self.daemon = None;
                                        self.daemon_jobs.clear();
                                        self.status_msg = "Arka plan servisi durduruldu.".into();
                                        self.status_err = false;
                                    }
                                    Err(e) => {
                                        self.status_msg = format!("Durdurulamadı: {e:#}");
                                        self.status_err = true;
                                    }
                                }
                            } else {
                                self.stop_in_process_server();
                                self.status_msg = "Mobil sunucu durduruldu.".into();
                                self.status_err = false;
                            }
                        } else {
                            if let Ok(p) = self.port_input.trim().parse::<u16>() {
                                if p >= 1024 {
                                    cfg.mobile.port = p;
                                }
                            }
                            let _ = save_config(cfg);
                            self.start_background_daemon();
                        }
                    }
                });
            });

            if !self.status_msg.is_empty() {
                ui.add_space(8.0);
                let col = if self.status_err { danger } else { success };
                ui.label(RichText::new(&self.status_msg).color(col).strong());
            }

            ui.add_space(14.0);

            ui.columns(2, |cols| {
                // SOL SÜTUN: Ağ + Arka Plan Ayarları
                card_box(&mut cols[0], surface, border, |ui| {
                    ui.label(RichText::new("Ağ & Arka Plan Durumu").size(15.0).strong());
                    ui.add_space(6.0);
                    let ts_dot = if self.ts.running && self.ts.ipv4.is_some() {
                        (success, format!("Tailscale Aktif · {} ({})", self.ts.ipv4.as_deref().unwrap_or("-"), self.ts.hostname.as_deref().unwrap_or("PC")))
                    } else if self.ts.installed {
                        (warning, "Tailscale kurulu ama bağlı değil".into())
                    } else {
                        (muted, "Tailscale kurulu değil (yalnızca aynı Wi-Fi'da çalışır)".into())
                    };
                    ui.label(RichText::new(ts_dot.1).color(ts_dot.0).strong());
                    if let Some(ref d) = self.daemon {
                        ui.label(
                            RichText::new(format!(
                                "Arka Plan Servisi: ÇALIŞIYOR ({} · {}/{} motor · aktif iş: {})",
                                if d.mode.is_empty() { "tray" } else { &d.mode },
                                d.engines_ready,
                                d.engines_total,
                                d.active_jobs
                            ))
                            .size(12.0)
                            .color(success),
                        );
                    }
                    if self.ts.peers_online > 0 {
                        ui.label(RichText::new(format!("Çevrimiçi Tailscale cihazı: {}", self.ts.peers_online)).size(12.0).color(muted));
                    }
                    if let Some(ref lan) = self.ts.local_ipv4 {
                        ui.label(RichText::new(format!("Yerel Wi-Fi IP: {lan}")).size(12.0).color(muted));
                    }

                    ui.add_space(6.0);
                    if ui.button("Ağ & Servis Durumunu Yenile").clicked() {
                        self.ts = detect_tailscale();
                        self.last_daemon_poll = Instant::now() - Duration::from_secs(5);
                        self.poll_daemon(cfg);
                    }

                    ui.separator();
                    ui.label(RichText::new("Arka Plan & Sunucu Ayarları").size(14.0).strong());
                    ui.add_space(4.0);

                    if ui.checkbox(
                        &mut self.autostart_enabled,
                        "Windows açılışında arka planda başlat (Sistem Tepsisi · ~10 MB RAM)",
                    ).changed() {
                        match set_autostart_enabled(self.autostart_enabled) {
                            Ok(()) => {
                                self.status_msg = if self.autostart_enabled {
                                    "Windows başlangıç kaydı eklendi (PC açılınca sessizce başlar).".into()
                                } else {
                                    "Windows başlangıç kaydı kaldırıldı.".into()
                                };
                                self.status_err = false;
                            }
                            Err(e) => {
                                self.autostart_enabled = is_autostart_enabled();
                                self.status_msg = format!("Başlangıç ayarı güncellenemedi: {e:#}");
                                self.status_err = true;
                            }
                        }
                    }

                    let mut changed = false;
                    ui.horizontal(|ui| {
                        ui.label("Port:");
                        ui.add(egui::TextEdit::singleline(&mut self.port_input).desired_width(72.0));
                        ui.label(RichText::new("(varsayılan 8787)").size(11.5).color(muted));
                    });

                    ui.horizontal(|ui| {
                        ui.label("Erişim Kapsamı:");
                        if ui.radio_value(&mut cfg.mobile.bind_mode, MobileBindMode::TailscaleOnly, "Sadece Tailscale (Önerilen)").changed() {
                            changed = true;
                        }
                        if ui.radio_value(&mut cfg.mobile.bind_mode, MobileBindMode::AllInterfaces, "Tailscale + Wi-Fi").changed() {
                            changed = true;
                        }
                    });

                    if ui.checkbox(&mut cfg.mobile.keep_awake, "PC'yi her zaman uyanık tut (kapalıysa yalnızca iş varken engeller)").changed() {
                        changed = true;
                    }
                    if ui.checkbox(&mut cfg.mobile.auto_start_in_gui, "Uygulama açılınca arka plan servisini otomatik başlat").changed() {
                        changed = true;
                    }
                    if changed {
                        let _ = save_config(cfg);
                    }

                    ui.add_space(6.0);
                    if ui.button("Erişim Kodunu Yenile (Cihazları Çıkar)").clicked() {
                        let new_tok_res = if self.daemon.is_some() {
                            let host = resolve_daemon_host(&cfg.mobile, &self.ts);
                            request_daemon_rotate_token(&host, cfg.mobile.port, &cfg.mobile.token)
                        } else if let Some(ref srv) = self.server {
                            Ok(srv.rotate_token())
                        } else {
                            Ok(MobileServerConfig::generate_token())
                        };
                        match new_tok_res {
                            Ok(new_tok) => {
                                cfg.mobile.token = new_tok;
                                let _ = save_config(cfg);
                                self.qr_cached_url.clear();
                                self.status_msg = "Yeni erişim kodu üretildi; eski telefon oturumları kapatıldı.".into();
                                self.status_err = false;
                            }
                            Err(e) => {
                                self.status_msg = format!("Kod yenilenemedi: {e:#}");
                                self.status_err = true;
                            }
                        }
                    }
                    ui.add_space(4.0);
                    ui.label(RichText::new(format!("Erişim Kodu: {}", cfg.mobile.token)).size(12.0).color(muted));
                    if ui.small_button("Firewall Komutunu Kopyala").clicked() {
                        ctx.copy_text(firewall_hint_command(cfg.mobile.port));
                        self.status_msg = "Firewall komutu panoya kopyalandı.".into();
                        self.status_err = false;
                    }
                });

                // SAĞ SÜTUN: QR Kod & Hızlı Link
                card_box(&mut cols[1], surface, border, |ui| {
                    ui.label(RichText::new("Telefondan Bağlan (QR Kod)").size(15.0).strong());
                    ui.add_space(6.0);

                    if self.is_running() {
                        let urls = self.effective_urls(cfg);
                        let token = self.server.as_ref().map(|s| s.token()).unwrap_or_else(|| cfg.mobile.token.clone());
                        if urls.lan_url.is_some() && urls.tailscale_url.is_some() {
                            ui.horizontal(|ui| {
                                ui.radio_value(&mut self.use_lan_qr, false, "Tailscale (Her Yerden)");
                                ui.radio_value(&mut self.use_lan_qr, true, "Yerel Wi-Fi");
                            });
                        }
                        let base = if self.use_lan_qr {
                            urls.lan_url.as_deref().unwrap_or(urls.primary_url())
                        } else {
                            urls.primary_url()
                        };
                        let full_url = MobileServerUrls::with_token(base, &token);

                        if self.qr_cached_url != full_url {
                            if let Some((w, h, rgba)) = render_qr_rgba(&full_url, 6) {
                                let img = egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba);
                                self.qr_tex = Some(ctx.load_texture("mobile_qr_tex", img, egui::TextureOptions::NEAREST));
                                self.qr_cached_url = full_url.clone();
                            }
                        }
                        if let Some(ref tex) = self.qr_tex {
                            ui.vertical_centered(|ui| {
                                ui.image((tex.id(), Vec2::splat(200.0)));
                            });
                        }

                        ui.add_space(6.0);
                        ui.label(RichText::new(base).strong().color(accent));
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            if ui.button("Giriş Linkini Kopyala").clicked() {
                                ctx.copy_text(full_url.clone());
                                self.status_msg = "Token'lı mobil giriş linki panoya kopyalandı.".into();
                                self.status_err = false;
                            }
                            if ui.button("Tarayıcıda Test Et").clicked() {
                                let _ = open::that_detached(&full_url);
                            }
                        });
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("Bu pencereyi kapattığınızda arka plan servisi sağ altta (sistem tepsisinde) çalışmaya devam eder.")
                                .size(11.5)
                                .color(muted),
                        );
                    } else {
                        ui.add_space(36.0);
                        ui.vertical_centered(|ui| {
                            ui.label(RichText::new("Arka plan servisi şu an kapalı.").size(14.0).color(muted));
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("Sağ üstteki 'Arka Planı Başlat (Tepsi)' butonuna tıklayın;\nQR kod burada açılır ve pencereyi kapatsanız da aktif kalır.")
                                    .size(12.0)
                                    .color(muted),
                            );
                        });
                        ui.add_space(36.0);
                    }
                });
            });

            ui.add_space(14.0);

            // ALT BÖLÜM: Canlı Mobil İşler
            card_box(ui, surface, border, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Telefondan Gelen İşler").size(15.0).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.is_running() {
                            if ui.small_button("Geçici İşleri Temizle").clicked() {
                                if let Some(ref srv) = self.server {
                                    srv.clear_jobs();
                                } else {
                                    let host = resolve_daemon_host(&cfg.mobile, &self.ts);
                                    let _ = request_daemon_clear_jobs(&host, cfg.mobile.port, &cfg.mobile.token);
                                    self.daemon_jobs.clear();
                                }
                            }
                            if ui.small_button("İş Klasörünü Aç").clicked() {
                                let dir = self.server.as_ref().map(|s| s.jobs_dir()).unwrap_or_else(|| app_data_dir().join("mobile_jobs"));
                                open_path_safe(&dir);
                            }
                        }
                    });
                });
                ui.add_space(6.0);

                let jobs = if let Some(ref srv) = self.server {
                    srv.snapshot_jobs()
                } else {
                    self.daemon_jobs.clone()
                };
                if jobs.is_empty() {
                    ui.label(RichText::new("Henüz telefondan gönderilen bir dönüşüm yok.").color(muted));
                } else {
                    for job in jobs.iter().take(25) {
                        Frame::none()
                            .fill(surface_alt)
                            .stroke(Stroke::new(1.0_f32, border))
                            .rounding(Rounding::same(10.0))
                            .inner_margin(Margin::symmetric(12.0, 8.0))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let (st_txt, st_col) = match job.status {
                                        MobileJobStatus::Queued => ("Sırada", warning),
                                        MobileJobStatus::Running => ("Dönüştürülüyor...", accent),
                                        MobileJobStatus::Done => ("Hazır", success),
                                        MobileJobStatus::Failed => ("Hata", danger),
                                    };
                                    ui.label(RichText::new(st_txt).color(st_col).strong());
                                    ui.label(RichText::new(&job.input_name).strong());
                                    ui.label(RichText::new(format!("→ {}", job.target_format)).color(accent));
                                    if job.use_vlm {
                                        ui.label(RichText::new("· VLM").color(warning));
                                    }
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if let Some(ref p) = job.download_path {
                                            if ui.small_button("Aç").clicked() {
                                                open_path_safe(p);
                                            }
                                        }
                                        if let Some(ms) = job.duration_ms {
                                            ui.label(RichText::new(format!("{:.1}s", ms as f64 / 1000.0)).size(12.0).color(muted));
                                        }
                                        ui.label(RichText::new(&job.created_at).size(12.0).color(muted));
                                    });
                                });
                                if let Some(ref err) = job.error {
                                    ui.label(RichText::new(err).size(12.0).color(danger));
                                }
                            });
                        ui.add_space(4.0);
                    }
                }
            });
        });
    }
}

fn card_box(
    ui: &mut egui::Ui,
    fill: Color32,
    border: Color32,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    Frame::none()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, border))
        .rounding(Rounding::same(14.0))
        .inner_margin(Margin::same(16.0))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            add_contents(ui);
        });
}
