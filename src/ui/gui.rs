use crate::core::config::{clear_history, load_config, load_history, save_config, PRESETS};
use crate::core::context_menu::{is_registered, register_context_menu, unregister_context_menu};
use crate::engines::DetectedEngines;
use crate::converters::pdf_tools::{compress_pdf, get_pdf_info, images_to_pdf, merge_pdfs, rotate_pdf, split_pdf};
use crate::core::router::convert_file;
use crate::core::types::{
    human_size, AppConfig, ConflictPolicy, EnginePreference, FileFormat, FormatCategory,
    HistoryEntry, PdfToPptxMode, SlideAspect,
};
use crate::core::watcher::{spawn_watch_folder, WatchEvent};
use eframe::egui::{
    self, Align, Color32, FontData, FontDefinitions, FontFamily, FontId, Frame,
    Layout, Margin, Pos2, Rect, RichText, Rounding, Sense, Stroke, Vec2,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use walkdir::WalkDir;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Convert,
    PdfTools,
    Watch,
    Mobile,
    History,
    Settings,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum JobStatus {
    Pending,
    Running,
    Done {
        engine: String,
        duration_ms: u128,
        outputs: Vec<PathBuf>,
    },
    Failed(String),
    Cancelled,
}

#[derive(Debug, Clone)]
struct QueueItem {
    id: u64,
    path: PathBuf,
    size_bytes: u64,
    format: Option<FileFormat>,
    status: JobStatus,
}

enum WorkerMsg {
    Started(u64),
    Finished {
        id: u64,
        result: Result<(String, u128, Vec<PathBuf>), String>,
    },
    AllDone,
}

/// Modern koyu/açık tema renk paleti (Fluent / Linear esinli)
#[derive(Clone, Copy)]
struct Palette {
    bg: Color32,
    sidebar: Color32,
    surface: Color32,
    surface_alt: Color32,
    hover: Color32,
    border: Color32,
    border_strong: Color32,
    text: Color32,
    text_muted: Color32,
    text_dim: Color32,
    accent: Color32,
    accent_soft: Color32,
    success: Color32,
    success_soft: Color32,
    warning: Color32,
    warning_soft: Color32,
    danger: Color32,
    danger_soft: Color32,
}

impl Palette {
    fn dark() -> Self {
        Self {
            bg: Color32::from_rgb(11, 15, 25),
            sidebar: Color32::from_rgb(15, 20, 33),
            surface: Color32::from_rgb(20, 27, 45),
            surface_alt: Color32::from_rgb(26, 35, 56),
            hover: Color32::from_rgb(33, 44, 70),
            border: Color32::from_rgb(38, 49, 73),
            border_strong: Color32::from_rgb(56, 72, 106),
            text: Color32::from_rgb(241, 245, 249),
            text_muted: Color32::from_rgb(148, 163, 184),
            text_dim: Color32::from_rgb(100, 116, 139),
            accent: Color32::from_rgb(59, 130, 246),
            accent_soft: Color32::from_rgba_unmultiplied(59, 130, 246, 38),
            success: Color32::from_rgb(16, 185, 129),
            success_soft: Color32::from_rgba_unmultiplied(16, 185, 129, 34),
            warning: Color32::from_rgb(245, 158, 11),
            warning_soft: Color32::from_rgba_unmultiplied(245, 158, 11, 34),
            danger: Color32::from_rgb(239, 68, 68),
            danger_soft: Color32::from_rgba_unmultiplied(239, 68, 68, 36),
        }
    }

    fn light() -> Self {
        Self {
            bg: Color32::from_rgb(244, 246, 251),
            sidebar: Color32::from_rgb(255, 255, 255),
            surface: Color32::from_rgb(255, 255, 255),
            surface_alt: Color32::from_rgb(248, 250, 252),
            hover: Color32::from_rgb(239, 244, 255),
            border: Color32::from_rgb(226, 232, 240),
            border_strong: Color32::from_rgb(203, 213, 225),
            text: Color32::from_rgb(15, 23, 42),
            text_muted: Color32::from_rgb(71, 85, 105),
            text_dim: Color32::from_rgb(148, 163, 184),
            accent: Color32::from_rgb(37, 99, 235),
            accent_soft: Color32::from_rgba_unmultiplied(37, 99, 235, 24),
            success: Color32::from_rgb(5, 150, 105),
            success_soft: Color32::from_rgba_unmultiplied(16, 185, 129, 28),
            warning: Color32::from_rgb(217, 119, 6),
            warning_soft: Color32::from_rgba_unmultiplied(245, 158, 11, 28),
            danger: Color32::from_rgb(220, 38, 38),
            danger_soft: Color32::from_rgba_unmultiplied(239, 68, 68, 26),
        }
    }
}

pub fn run_gui() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("OmniConvert")
            .with_icon(make_app_icon())
            .with_inner_size([1240.0, 820.0])
            .with_min_inner_size([980.0, 680.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };

    let res = eframe::run_native(
        "OmniConvert",
        options,
        Box::new(|cc| Ok(Box::new(OmniApp::new(cc)))),
    );
    crate::core::sys::kill_all_children();
    if res.is_ok() {
        std::process::exit(0);
    }
    res
}

struct OmniApp {
    tab: Tab,
    config: AppConfig,
    engines: DetectedEngines,
    queue: Vec<QueueItem>,
    next_id: u64,
    target_format: FileFormat,
    show_advanced: bool,
    status_banner: String,
    status_is_error: bool,
    is_running: bool,
    progress_done: usize,
    progress_total: usize,
    cancel_flag: Arc<AtomicBool>,
    worker_rx: Option<Receiver<WorkerMsg>>,
    history: Vec<HistoryEntry>,

    pdf_merge_list: Vec<PathBuf>,
    pdf_single_path: Option<PathBuf>,
    pdf_single_info: String,
    pdf_page_spec: String,
    pdf_rotate_deg: i64,
    img_to_pdf_list: Vec<PathBuf>,
    pdf_tool_msg: String,
    pdf_tool_err: bool,

    watch_running: bool,
    watch_stop: Arc<AtomicBool>,
    watch_rx: Option<Receiver<WatchEvent>>,
    watch_logs: Vec<(String, bool)>,

    ctx_menu_registered: bool,
    settings_msg: String,
    settings_err: bool,
    install_running: bool,
    install_target: String,
    install_log: String,
    install_rx: Option<Receiver<InstallMsg>>,
    logo_tex: Option<egui::TextureHandle>,
    mobile: crate::ui::mobile_tab::MobileTabState,
}

enum InstallMsg {
    Log(String),
    Done(Result<String, String>),
}

impl OmniApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_turkish_fonts(&cc.egui_ctx);
        let config = load_config();
        let pal = if config.dark_mode {
            Palette::dark()
        } else {
            Palette::light()
        };
        apply_visuals(&cc.egui_ctx, pal, config.dark_mode);
        let target_format = config.default_target;
        let engines = DetectedEngines::detect();
        let history = load_history();
        let ctx_menu_registered = is_registered();
        let logo_tex = load_logo_texture(&cc.egui_ctx);
        let mobile = crate::ui::mobile_tab::MobileTabState::new(&config, &engines);

        Self {
            tab: Tab::Convert,
            config,
            engines,
            queue: Vec::new(),
            next_id: 1,
            target_format,
            show_advanced: false,
            status_banner: String::new(),
            status_is_error: false,
            is_running: false,
            progress_done: 0,
            progress_total: 0,
            cancel_flag: Arc::new(AtomicBool::new(false)),
            worker_rx: None,
            history,
            pdf_merge_list: Vec::new(),
            pdf_single_path: None,
            pdf_single_info: String::new(),
            pdf_page_spec: "1-3".into(),
            pdf_rotate_deg: 90,
            img_to_pdf_list: Vec::new(),
            pdf_tool_msg: String::new(),
            pdf_tool_err: false,
            watch_running: false,
            watch_stop: Arc::new(AtomicBool::new(false)),
            watch_rx: None,
            watch_logs: Vec::new(),
            ctx_menu_registered,
            settings_msg: String::new(),
            settings_err: false,
            install_running: false,
            install_target: String::new(),
            install_log: String::new(),
            install_rx: None,
            logo_tex,
            mobile,
        }
    }

    fn pal(&self) -> Palette {
        if self.config.dark_mode {
            Palette::dark()
        } else {
            Palette::light()
        }
    }

    fn add_paths(&mut self, paths: Vec<PathBuf>) {
        let mut added = 0usize;
        for p in paths {
            if p.is_dir() {
                for entry in WalkDir::new(&p).into_iter().filter_map(|e| e.ok()) {
                    if entry.file_type().is_file() {
                        let fp = entry.into_path();
                        if FileFormat::from_path(&fp).is_some() {
                            self.push_queue_file(fp);
                            added += 1;
                        }
                    }
                }
            } else if p.is_file() {
                self.push_queue_file(p);
                added += 1;
            }
        }
        if added > 0 {
            self.status_banner = format!("{added} dosya eklendi");
            self.status_is_error = false;
            if self.queue.len() == added {
                if let Some(src) = self.queue.first().and_then(|q| q.format) {
                    let sugg = src.suggested_targets();
                    if !sugg.is_empty() && !sugg.contains(&self.target_format) {
                        self.target_format = sugg[0];
                    }
                }
            }
        }
    }

    fn push_queue_file(&mut self, path: PathBuf) {
        if self.queue.iter().any(|q| q.path == path) {
            return;
        }
        let size_bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let format = FileFormat::from_path(&path);
        let id = self.next_id;
        self.next_id += 1;
        self.queue.push(QueueItem {
            id,
            path,
            size_bytes,
            format,
            status: JobStatus::Pending,
        });
    }

    fn start_conversion(&mut self) {
        if self.is_running {
            return;
        }
        let jobs: Vec<(u64, PathBuf)> = self
            .queue
            .iter()
            .filter(|q| !matches!(q.status, JobStatus::Running))
            .map(|q| (q.id, q.path.clone()))
            .collect();
        if jobs.is_empty() {
            return;
        }

        for item in &mut self.queue {
            item.status = JobStatus::Pending;
        }
        self.is_running = true;
        self.progress_done = 0;
        self.progress_total = jobs.len();
        self.cancel_flag = Arc::new(AtomicBool::new(false));
        let cancel = self.cancel_flag.clone();
        let (tx, rx) = channel();
        self.worker_rx = Some(rx);

        let mut opts = self.config.default_options.clone();
        // Çoklu/klasör dönüşümünde her dosya için ayrı PowerPoint/Word açıp kilitlenmeyi önle;
        // "Bitince aç" işlemi yalnızca tüm kuyruk tamamlandığında bir kez çalıştırılır.
        opts.open_after = false;
        opts.vlm = self.config.vlm.clone();
        let target = self.target_format;
        let engines = self.engines.clone();
        self.config.default_target = target;
        let _ = save_config(&self.config);

        self.status_banner = format!(
            "{} dosya {} formatına dönüştürülüyor...",
            jobs.len(),
            target.ext().to_ascii_uppercase()
        );
        self.status_is_error = false;

        std::thread::spawn(move || {
            for (id, path) in jobs {
                if cancel.load(Ordering::Relaxed) {
                    let _ = tx.send(WorkerMsg::Finished {
                        id,
                        result: Err("İptal edildi".into()),
                    });
                    continue;
                }
                let _ = tx.send(WorkerMsg::Started(id));
                let res = convert_file(&engines, &path, target, &opts)
                    .map(|r| (r.engine_used, r.duration_ms, r.outputs))
                    .map_err(|e| format!("{e:#}"));
                let _ = tx.send(WorkerMsg::Finished { id, result: res });
            }
            let _ = tx.send(WorkerMsg::AllDone);
        });
    }

    fn poll_background(&mut self, ctx: &egui::Context) {
        let mut finished_all = false;
        if let Some(ref rx) = self.worker_rx {
            while let Ok(msg) = rx.try_recv() {
                match msg {
                    WorkerMsg::Started(id) => {
                        if let Some(item) = self.queue.iter_mut().find(|q| q.id == id) {
                            item.status = JobStatus::Running;
                        }
                    }
                    WorkerMsg::Finished { id, result } => {
                        self.progress_done += 1;
                        if let Some(item) = self.queue.iter_mut().find(|q| q.id == id) {
                            match result {
                                Ok((engine, duration_ms, outputs)) => {
                                    item.status = JobStatus::Done {
                                        engine,
                                        duration_ms,
                                        outputs,
                                    };
                                }
                                Err(err) if err == "İptal edildi" => {
                                    item.status = JobStatus::Cancelled;
                                }
                                Err(err) => item.status = JobStatus::Failed(err),
                            }
                        }
                    }
                    WorkerMsg::AllDone => finished_all = true,
                }
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
        }

        if finished_all {
            self.is_running = false;
            self.worker_rx = None;
            let ok_c = self
                .queue
                .iter()
                .filter(|q| matches!(q.status, JobStatus::Done { .. }))
                .count();
            let err_c = self
                .queue
                .iter()
                .filter(|q| matches!(q.status, JobStatus::Failed(_)))
                .count();
            self.status_banner = if err_c == 0 {
                format!("{ok_c} dosya başarıyla dönüştürüldü")
            } else {
                format!("{ok_c} başarılı, {err_c} hatalı")
            };
            self.status_is_error = err_c > 0 && ok_c == 0;
            self.history = load_history();
            if self.config.default_options.open_after && ok_c > 0 {
                let all_outputs: Vec<PathBuf> = self
                    .queue
                    .iter()
                    .filter_map(|q| match &q.status {
                        JobStatus::Done { outputs, .. } => outputs.first().cloned(),
                        _ => None,
                    })
                    .collect();
                crate::core::sys::open_after_batch(&all_outputs);
            }
        }

        if let Some(ref rx) = self.watch_rx {
            while let Ok(ev) = rx.try_recv() {
                self.watch_logs.insert(0, (ev.message, ev.is_error));
                self.watch_logs.truncate(200);
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }

        // İsteğe bağlı motor kurulum ilerlemesini izle
        let mut install_finished: Option<Result<String, String>> = None;
        if let Some(ref rx) = self.install_rx {
            while let Ok(msg) = rx.try_recv() {
                match msg {
                    InstallMsg::Log(line) => self.install_log = line,
                    InstallMsg::Done(res) => install_finished = Some(res),
                }
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        if let Some(res) = install_finished {
            self.install_rx = None;
            self.install_running = false;
            self.install_target.clear();
            self.install_log.clear();
            self.engines = DetectedEngines::detect();
            match res {
                Ok(msg) => {
                    self.settings_msg = msg;
                    self.settings_err = false;
                }
                Err(err) => {
                    self.settings_msg = err;
                    self.settings_err = true;
                }
            }
        }
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !dropped.is_empty() {
            match self.tab {
                Tab::Convert => self.add_paths(dropped),
                Tab::PdfTools => {
                    for p in dropped {
                        if let Some(fmt) = FileFormat::from_path(&p) {
                            if fmt == FileFormat::Pdf {
                                if !self.pdf_merge_list.contains(&p) {
                                    self.pdf_merge_list.push(p.clone());
                                }
                                self.select_single_pdf(p);
                            } else if fmt.is_image() && !self.img_to_pdf_list.contains(&p) {
                                self.img_to_pdf_list.push(p);
                            }
                        }
                    }
                }
                _ => {
                    self.tab = Tab::Convert;
                    self.add_paths(dropped);
                }
            }
        }
    }

    fn select_single_pdf(&mut self, path: PathBuf) {
        self.pdf_single_info = match get_pdf_info(&path) {
            Ok(info) => format!(
                "{} sayfa  ·  PDF {}  ·  {:.0} × {:.0} pt{}",
                info.pages,
                info.version,
                info.first_page_pt.0,
                info.first_page_pt.1,
                if info.encrypted { "  ·  Şifreli" } else { "" }
            ),
            Err(e) => format!("Bilgi okunamadı: {e}"),
        };
        self.pdf_single_path = Some(path);
    }

    fn draw_sidebar(&mut self, ctx: &egui::Context, pal: Palette) {
        egui::SidePanel::left("sidebar")
            .resizable(false)
            .exact_width(240.0)
            .frame(
                Frame::none()
                    .fill(pal.sidebar)
                    .inner_margin(Margin::symmetric(16.0, 20.0))
                    .stroke(Stroke::new(1.0_f32, pal.border)),
            )
            .show(ctx, |ui| {
                // Marka başlığı + özel ikon logosu
                ui.horizontal(|ui| {
                    let (logo_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(42.0), Sense::hover());
                    if let Some(ref tex) = self.logo_tex {
                        ui.painter().image(
                            tex.id(),
                            logo_rect,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    } else {
                        ui.painter()
                            .rect_filled(logo_rect, Rounding::same(10.0), pal.accent);
                        draw_swap_icon(ui.painter(), logo_rect.center(), 18.0, Color32::WHITE);
                    }
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("OmniConvert")
                                .size(18.5)
                                .strong()
                                .color(pal.text),
                        );
                        ui.label(
                            RichText::new("Dosya Dönüşüm Stüdyosu")
                                .size(11.0)
                                .color(pal.text_dim),
                        );
                    });
                });

                ui.add_space(28.0);
                ui.label(
                    RichText::new("MENÜ")
                        .size(10.5)
                        .strong()
                        .color(pal.text_dim),
                );
                ui.add_space(8.0);

                let items = [
                    (Tab::Convert, "Dönüştür", NavIcon::Convert),
                    (Tab::PdfTools, "PDF Araçları", NavIcon::Pdf),
                    (Tab::Watch, "Klasör İzleyici", NavIcon::Watch),
                    (Tab::Mobile, "Mobil Erişim", NavIcon::Mobile),
                    (Tab::History, "Geçmiş", NavIcon::History),
                    (Tab::Settings, "Ayarlar & Motorlar", NavIcon::Settings),
                ];

                for (t, label, icon) in items {
                    let active = self.tab == t;
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(ui.available_width(), 42.0), Sense::click());
                    let hovered = resp.hovered();

                    let bg = if active {
                        pal.accent_soft
                    } else if hovered {
                        pal.hover
                    } else {
                        Color32::TRANSPARENT
                    };
                    let fg = if active {
                        pal.accent
                    } else if hovered {
                        pal.text
                    } else {
                        pal.text_muted
                    };

                    ui.painter().rect_filled(rect, Rounding::same(10.0), bg);
                    if active {
                        let bar = Rect::from_min_size(
                            Pos2::new(rect.left() + 2.0, rect.top() + 9.0),
                            Vec2::new(3.5, rect.height() - 18.0),
                        );
                        ui.painter()
                            .rect_filled(bar, Rounding::same(2.0), pal.accent);
                    }

                    let icon_center = Pos2::new(rect.left() + 24.0, rect.center().y);
                    draw_nav_icon(ui.painter(), icon_center, icon, fg);

                    ui.painter().text(
                        Pos2::new(rect.left() + 44.0, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        label,
                        FontId::new(14.0, FontFamily::Proportional),
                        if active { pal.text } else { fg },
                    );

                    if resp.clicked() {
                        self.tab = t;
                        if t == Tab::History {
                            self.history = load_history();
                        }
                    }
                    ui.add_space(4.0);
                }

                // Alt bölüm: sistem durumu kartı + tema anahtarı (sıkı yükseklik)
                let footer_h = 186.0;
                let spacer = (ui.available_height() - footer_h).max(12.0);
                ui.add_space(spacer);

                Frame::none()
                    .fill(pal.surface_alt)
                    .stroke(Stroke::new(1.0_f32, pal.border))
                    .rounding(Rounding::same(12.0))
                    .inner_margin(Margin::same(12.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            RichText::new("AKTİF MOTORLAR")
                                .size(10.0)
                                .strong()
                                .color(pal.text_dim),
                        );
                        ui.add_space(6.0);
                        status_dot_row(ui, "Saf Rust Çekirdek", true, pal);
                        let office_ok = self.engines.has_word_com
                            && self.engines.has_excel_com
                            && self.engines.has_powerpoint_com;
                        status_dot_row(ui, "Office 16 COM", office_ok, pal);
                        status_dot_row(
                            ui,
                            if self.engines.has_pymupdf {
                                "PyMuPDF Render"
                            } else {
                                "WinRT PDF Render"
                            },
                            true,
                            pal,
                        );
                        status_dot_row(
                            ui,
                            "Edge Headless",
                            self.engines.edge_or_chrome.is_some(),
                            pal,
                        );
                        status_dot_row(
                            ui,
                            if self.engines.has_winrt_ocr {
                                "Yerel Türkçe OCR"
                            } else {
                                "OCR (Dil paketi yok)"
                            },
                            self.engines.has_winrt_ocr,
                            pal,
                        );
                        let vlm_on = self.config.vlm.enabled && self.engines.has_ollama;
                        status_dot_row(
                            ui,
                            if vlm_on {
                                "Qwen3-VL (Aktif)"
                            } else if self.engines.has_ollama {
                                "Qwen3-VL (Kapalı)"
                            } else {
                                "Qwen3-VL (Opsiyonel)"
                            },
                            vlm_on,
                            pal,
                        );
                    });

                ui.add_space(10.0);

                let (trect, tresp) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 38.0), Sense::click());
                ui.painter().rect_filled(
                    trect,
                    Rounding::same(10.0),
                    if tresp.hovered() {
                        pal.hover
                    } else {
                        pal.surface_alt
                    },
                );
                ui.painter().rect_stroke(
                    trect,
                    Rounding::same(10.0),
                    Stroke::new(1.0_f32, pal.border),
                );
                let lbl = if self.config.dark_mode {
                    "Açık Tema"
                } else {
                    "Koyu Tema"
                };
                draw_theme_icon(
                    ui.painter(),
                    Pos2::new(trect.left() + 22.0, trect.center().y),
                    self.config.dark_mode,
                    pal.text_muted,
                );
                ui.painter().text(
                    Pos2::new(trect.left() + 40.0, trect.center().y),
                    egui::Align2::LEFT_CENTER,
                    lbl,
                    FontId::new(13.0, FontFamily::Proportional),
                    pal.text,
                );
                if tresp.clicked() {
                    self.config.dark_mode = !self.config.dark_mode;
                    let new_pal = self.pal();
                    apply_visuals(ctx, new_pal, self.config.dark_mode);
                    let _ = save_config(&self.config);
                }
            });
    }

    fn draw_convert_tab(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, pal: Palette) {
        let is_hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());

        // Üst başlık + birincil dosya ekleme butonları
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Dosya Dönüştürücü")
                        .size(25.0)
                        .strong()
                        .color(pal.text),
                );
                ui.label(
                    RichText::new("Office, PDF, görsel ve veri dosyalarını tek tıkla dönüştür.")
                        .size(13.0)
                        .color(pal.text_muted),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !self.queue.is_empty()
                    && secondary_btn(ui, "Temizle", pal, Vec2::new(86.0, 38.0)).clicked()
                    && !self.is_running
                {
                    self.queue.clear();
                    self.status_banner.clear();
                }
                ui.add_space(6.0);
                if secondary_btn(ui, "Klasör Ekle", pal, Vec2::new(112.0, 38.0)).clicked() {
                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        self.add_paths(vec![dir]);
                    }
                }
                ui.add_space(6.0);
                if primary_btn(ui, "+ Dosya Ekle", pal, Vec2::new(124.0, 38.0), true).clicked() {
                    if let Some(files) = rfd::FileDialog::new().pick_files() {
                        self.add_paths(files);
                    }
                }
            });
        });

        ui.add_space(16.0);

        // Hızlı önayar şeritleri (tek satır temiz çipler)
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 0.0);
            for preset in PRESETS.iter().take(5) {
                let active = self.target_format == preset.target
                    && ((preset.id == "pdf_pptx_hybrid"
                        && self.config.default_options.pdf_to_pptx_mode
                            == PdfToPptxMode::HybridWithNotes)
                        || (preset.id == "pdf_pptx_editable"
                            && self.config.default_options.pdf_to_pptx_mode
                                == PdfToPptxMode::EditableText)
                        || (preset.id == "pdf_pptx_exact"
                            && self.config.default_options.pdf_to_pptx_mode
                                == PdfToPptxMode::ImageExact));
                let fill = if active { pal.accent_soft } else { pal.surface };
                let stroke = if active {
                    Stroke::new(1.2_f32, pal.accent)
                } else {
                    Stroke::new(1.0_f32, pal.border)
                };
                let text_col = if active { pal.accent } else { pal.text_muted };
                let btn = egui::Button::new(
                    RichText::new(preset.name).size(12.2).color(text_col),
                )
                .fill(fill)
                .stroke(stroke)
                .rounding(Rounding::same(18.0))
                .min_size(Vec2::new(0.0, 30.0));
                if ui.add(btn).on_hover_text(preset.description).clicked() {
                    self.target_format = preset.target;
                    (preset.apply)(&mut self.config.default_options);
                    self.status_banner = format!("Önayar: {}", preset.name);
                    self.status_is_error = false;
                }
            }
        });

        ui.add_space(16.0);

        // Ana Sürükle-Bırak veya Kuyruk Kartı
        let bottom_reserve = match (self.target_format == FileFormat::Pptx, self.show_advanced) {
            (true, true) => 300.0,
            (false, true) => 260.0,
            (true, false) => 218.0,
            (false, false) => 176.0,
        };
        let zone_h = (ui.available_height() - bottom_reserve).max(180.0);

        if self.queue.is_empty() {
            let (rect, resp) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), zone_h), Sense::click());
            let bg = if is_hovering {
                pal.accent_soft
            } else if resp.hovered() {
                pal.hover
            } else {
                pal.surface
            };
            let border_col = if is_hovering || resp.hovered() {
                pal.accent
            } else {
                pal.border_strong
            };
            ui.painter().rect_filled(rect, Rounding::same(18.0), bg);
            draw_dashed_rounded_rect(
                ui.painter(),
                rect.shrink(1.5),
                17.0,
                Stroke::new(if is_hovering { 2.2_f32 } else { 1.4_f32 }, border_col),
                9.0,
                6.0,
            );

            let cx = rect.center().x;
            let cy = rect.center().y - 16.0;

            // Ortadaki yuvarlak ikon rozeti
            let icon_bg = Rect::from_center_size(Pos2::new(cx, cy - 34.0), Vec2::splat(64.0));
            ui.painter()
                .rect_filled(icon_bg, Rounding::same(18.0), pal.accent_soft);
            draw_upload_icon(ui.painter(), icon_bg.center(), 28.0, pal.accent);

            ui.painter().text(
                Pos2::new(cx, cy + 24.0),
                egui::Align2::CENTER_CENTER,
                if is_hovering {
                    "Dosyaları şimdi bırak"
                } else {
                    "Dosyaları buraya sürükleyip bırak"
                },
                FontId::new(19.0, FontFamily::Proportional),
                pal.text,
            );
            ui.painter().text(
                Pos2::new(cx, cy + 50.0),
                egui::Align2::CENTER_CENTER,
                "veya bilgisayarından seçmek için bu alana tıkla",
                FontId::new(13.0, FontFamily::Proportional),
                pal.text_muted,
            );

            // Alt format rozetleri
            let badges = ["PDF", "PPTX", "DOCX", "XLSX", "PNG", "JPG", "CSV", "JSON", "MD"];
            let total_w = badges.len() as f32 * 52.0 - 6.0;
            let mut bx = cx - total_w / 2.0;
            let by = cy + 84.0;
            for b in badges {
                let brect = Rect::from_center_size(Pos2::new(bx + 23.0, by), Vec2::new(46.0, 22.0));
                let bc = ext_color(b);
                ui.painter().rect_filled(
                    brect,
                    Rounding::same(6.0),
                    Color32::from_rgba_unmultiplied(bc.r(), bc.g(), bc.b(), 30),
                );
                ui.painter().text(
                    brect.center(),
                    egui::Align2::CENTER_CENTER,
                    b,
                    FontId::new(10.5, FontFamily::Proportional),
                    bc,
                );
                bx += 52.0;
            }

            if resp.clicked() {
                if let Some(files) = rfd::FileDialog::new().pick_files() {
                    self.add_paths(files);
                }
            }
        } else {
            card(ui, pal, Margin::same(12.0), |ui| {
                ui.set_min_height(zone_h - 24.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("Dönüşüm Kuyruğu ({} dosya)", self.queue.len()))
                            .size(13.5)
                            .strong()
                            .color(pal.text),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new("Yeni dosya eklemek için pencereye sürükleyebilirsin")
                                .size(11.5)
                                .color(pal.text_dim),
                        );
                    });
                });
                ui.add_space(8.0);
                egui::ScrollArea::vertical()
                    .max_height((zone_h - 60.0).max(120.0))
                    .show(ui, |ui| {
                        let mut remove_idx = None;
                        let mut open_path: Option<PathBuf> = None;
                        for (idx, item) in self.queue.iter().enumerate() {
                            let ext_upper = item
                                .format
                                .map(|f| f.ext().to_ascii_uppercase())
                                .unwrap_or_else(|| "?".into());
                            let ec = ext_color(&ext_upper);

                            Frame::none()
                                .fill(pal.surface_alt)
                                .stroke(Stroke::new(1.0_f32, pal.border))
                                .rounding(Rounding::same(11.0))
                                .inner_margin(Margin::symmetric(12.0, 10.0))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        // Renkli dosya tipi rozeti
                                        let (br, _) = ui.allocate_exact_size(
                                            Vec2::new(48.0, 38.0),
                                            Sense::hover(),
                                        );
                                        ui.painter().rect_filled(
                                            br,
                                            Rounding::same(9.0),
                                            Color32::from_rgba_unmultiplied(
                                                ec.r(),
                                                ec.g(),
                                                ec.b(),
                                                36,
                                            ),
                                        );
                                        ui.painter().text(
                                            br.center(),
                                            egui::Align2::CENTER_CENTER,
                                            &ext_upper,
                                            FontId::new(11.0, FontFamily::Proportional),
                                            ec,
                                        );

                                        ui.add_space(6.0);
                                        ui.vertical(|ui| {
                                            let fname = item
                                                .path
                                                .file_name()
                                                .and_then(|s| s.to_str())
                                                .unwrap_or("?");
                                            ui.label(
                                                RichText::new(fname)
                                                    .size(13.8)
                                                    .strong()
                                                    .color(pal.text),
                                            );
                                            let parent_s = item
                                                .path
                                                .parent()
                                                .map(|p| p.display().to_string())
                                                .unwrap_or_default();
                                            ui.label(
                                                RichText::new(format!(
                                                    "{}  ·  {}",
                                                    human_size(item.size_bytes),
                                                    truncate_middle(&parent_s, 48)
                                                ))
                                                .size(11.5)
                                                .color(pal.text_dim),
                                            );
                                        });

                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                if !self.is_running
                                                    && ui
                                                        .add(
                                                            egui::Button::new(
                                                                RichText::new("×")
                                                                    .size(15.0)
                                                                    .color(pal.text_muted),
                                                            )
                                                            .fill(Color32::TRANSPARENT)
                                                            .min_size(Vec2::splat(28.0)),
                                                        )
                                                        .clicked()
                                                {
                                                    remove_idx = Some(idx);
                                                }
                                                match &item.status {
                                                    JobStatus::Pending => {
                                                        pill(
                                                            ui,
                                                            "Hazır",
                                                            pal.text_muted,
                                                            pal.hover,
                                                        );
                                                    }
                                                    JobStatus::Running => {
                                                        pill(
                                                            ui,
                                                            "Çevriliyor",
                                                            pal.accent,
                                                            pal.accent_soft,
                                                        );
                                                        ui.spinner();
                                                    }
                                                    JobStatus::Done {
                                                        engine,
                                                        duration_ms,
                                                        outputs,
                                                    } => {
                                                        if let Some(first) = outputs.first() {
                                                            if let Some(dir) = first.parent() {
                                                                if secondary_btn(
                                                                    ui,
                                                                    "Klasör",
                                                                    pal,
                                                                    Vec2::new(62.0, 28.0),
                                                                )
                                                                .clicked()
                                                                {
                                                                    open_path =
                                                                        Some(dir.to_path_buf());
                                                                }
                                                            }
                                                            if secondary_btn(
                                                                ui,
                                                                "Aç",
                                                                pal,
                                                                Vec2::new(48.0, 28.0),
                                                            )
                                                            .clicked()
                                                            {
                                                                open_path = Some(first.clone());
                                                            }
                                                        }
                                                        pill(
                                                            ui,
                                                            &format!("{duration_ms} ms"),
                                                            pal.success,
                                                            pal.success_soft,
                                                        )
                                                        .on_hover_text(engine);
                                                    }
                                                    JobStatus::Failed(err) => {
                                                        pill(
                                                            ui,
                                                            "Hata",
                                                            pal.danger,
                                                            pal.danger_soft,
                                                        )
                                                        .on_hover_text(err);
                                                    }
                                                    JobStatus::Cancelled => {
                                                        pill(
                                                            ui,
                                                            "İptal",
                                                            pal.warning,
                                                            pal.warning_soft,
                                                        );
                                                    }
                                                }
                                            },
                                        );
                                    });
                                });
                            ui.add_space(6.0);
                        }
                        if let Some(i) = remove_idx {
                            self.queue.remove(i);
                        }
                        if let Some(p) = open_path {
                            open_non_blocking(p);
                        }
                    });
            });
        }

        ui.add_space(14.0);

        // Alt Kontrol Paneli (hedef seçici + gelişmiş + aksiyon)
        card(ui, pal, Margin::same(16.0), |ui| {
            // Hedef format hızlı pill'ler
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("HEDEF")
                        .size(11.0)
                        .strong()
                        .color(pal.text_dim),
                );
                ui.add_space(4.0);
                for fmt in [
                    FileFormat::Pptx,
                    FileFormat::Pdf,
                    FileFormat::Docx,
                    FileFormat::Xlsx,
                    FileFormat::Png,
                    FileFormat::Jpg,
                    FileFormat::Csv,
                    FileFormat::Json,
                    FileFormat::Md,
                ] {
                    let sel = self.target_format == fmt;
                    let fill = if sel { pal.accent } else { pal.surface_alt };
                    let fg = if sel { Color32::WHITE } else { pal.text };
                    let stroke = if sel {
                        Stroke::NONE
                    } else {
                        Stroke::new(1.0_f32, pal.border)
                    };
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(fmt.ext().to_ascii_uppercase())
                                    .size(12.0)
                                    .strong()
                                    .color(fg),
                            )
                            .fill(fill)
                            .stroke(stroke)
                            .rounding(Rounding::same(8.0))
                            .min_size(Vec2::new(50.0, 30.0)),
                        )
                        .clicked()
                    {
                        self.target_format = fmt;
                    }
                }

                egui::ComboBox::from_id_salt("all_target_combo")
                    .selected_text(format!("Tümü: .{}", self.target_format.ext()))
                    .width(140.0)
                    .show_ui(ui, |ui| {
                        for cat in [
                            FormatCategory::Presentation,
                            FormatCategory::Pdf,
                            FormatCategory::Document,
                            FormatCategory::Spreadsheet,
                            FormatCategory::Image,
                            FormatCategory::Data,
                        ] {
                            ui.label(RichText::new(cat.label_tr()).strong().color(pal.accent));
                            for &fmt in FileFormat::ALL_TARGETS {
                                if fmt.category() == cat {
                                    ui.selectable_value(
                                        &mut self.target_format,
                                        fmt,
                                        format!("{} (.{})", fmt.label_tr(), fmt.ext()),
                                    );
                                }
                            }
                            ui.separator();
                        }
                    });

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let adv_lbl = if self.show_advanced {
                        "Ayarları Gizle"
                    } else {
                        "Gelişmiş Ayarlar"
                    };
                    if secondary_btn(ui, adv_lbl, pal, Vec2::new(124.0, 30.0)).clicked() {
                        self.show_advanced = !self.show_advanced;
                    }
                });
            });

            // PPTX mod seçici (Segmented control)
            if self.target_format == FileFormat::Pptx {
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("SLAYT MODU")
                            .size(11.0)
                            .strong()
                            .color(pal.text_dim),
                    );
                    ui.add_space(4.0);
                    Frame::none()
                        .fill(pal.surface_alt)
                        .stroke(Stroke::new(1.0_f32, pal.border))
                        .rounding(Rounding::same(9.0))
                        .inner_margin(Margin::same(3.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(2.0, 0.0);
                                for (mode, label) in [
                                    (PdfToPptxMode::HybridWithNotes, "Hibrit + Notlar"),
                                    (PdfToPptxMode::ImageExact, "Birebir Görsel"),
                                    (PdfToPptxMode::EditableText, "Düzenlenebilir Metin"),
                                ] {
                                    let active =
                                        self.config.default_options.pdf_to_pptx_mode == mode;
                                    let btn = egui::Button::new(
                                        RichText::new(label)
                                            .size(12.2)
                                            .color(if active {
                                                Color32::WHITE
                                            } else {
                                                pal.text_muted
                                            }),
                                    )
                                    .fill(if active {
                                        pal.accent
                                    } else {
                                        Color32::TRANSPARENT
                                    })
                                    .rounding(Rounding::same(7.0))
                                    .min_size(Vec2::new(0.0, 26.0));
                                    if ui.add(btn).clicked() {
                                        self.config.default_options.pdf_to_pptx_mode = mode;
                                    }
                                }
                            });
                        });

                    ui.add_space(14.0);
                    ui.label(
                        RichText::new(format!("{} DPI", self.config.default_options.dpi))
                            .size(12.0)
                            .color(pal.text_muted),
                    );
                    ui.add(
                        egui::Slider::new(&mut self.config.default_options.dpi, 72..=600)
                            .show_value(false),
                    );
                });
            }

            // Açılabilir Gelişmiş Ayarlar
            if self.show_advanced {
                ui.add_space(10.0);
                ui.separator();
                ui.add_space(10.0);
                ui.columns(2, |cols| {
                    cols[0].horizontal(|ui| {
                        ui.label("Çıktı Klasörü:");
                        let dir_lbl = self
                            .config
                            .default_options
                            .output_dir
                            .as_ref()
                            .map(|p| truncate_middle(&p.display().to_string(), 28))
                            .unwrap_or_else(|| "Kaynakla aynı klasör".into());
                        ui.label(RichText::new(dir_lbl).color(pal.text_muted).size(12.0));
                        if secondary_btn(ui, "Seç", pal, Vec2::new(50.0, 26.0)).clicked() {
                            if let Some(d) = rfd::FileDialog::new().pick_folder() {
                                self.config.default_options.output_dir = Some(d);
                                let _ = save_config(&self.config);
                            }
                        }
                    });
                    cols[0].add_space(6.0);
                    cols[0].horizontal(|ui| {
                        ui.label("JPG Kalite:");
                        ui.add(
                            egui::Slider::new(
                                &mut self.config.default_options.jpeg_quality,
                                10..=100,
                            )
                            .suffix("%"),
                        );
                        ui.add_space(8.0);
                        ui.label("Sayfa:");
                        ui.add(
                            egui::TextEdit::singleline(
                                &mut self.config.default_options.page_range,
                            )
                            .desired_width(74.0)
                            .hint_text("1-3,5"),
                        );
                    });

                    cols[1].horizontal(|ui| {
                        ui.label("Slayt Oranı:");
                        egui::ComboBox::from_id_salt("aspect_combo2")
                            .selected_text(self.config.default_options.slide_aspect.label_tr())
                            .width(150.0)
                            .show_ui(ui, |ui| {
                                for a in [
                                    SlideAspect::Auto,
                                    SlideAspect::Widescreen16x9,
                                    SlideAspect::Standard4x3,
                                ] {
                                    ui.selectable_value(
                                        &mut self.config.default_options.slide_aspect,
                                        a,
                                        a.label_tr(),
                                    );
                                }
                            });
                        ui.label("Çakışma:");
                        egui::ComboBox::from_id_salt("conflict_combo2")
                            .selected_text(self.config.default_options.conflict_policy.label_tr())
                            .width(150.0)
                            .show_ui(ui, |ui| {
                                for c in [
                                    ConflictPolicy::Rename,
                                    ConflictPolicy::Overwrite,
                                    ConflictPolicy::Skip,
                                ] {
                                    ui.selectable_value(
                                        &mut self.config.default_options.conflict_policy,
                                        c,
                                        c.label_tr(),
                                    );
                                }
                            });
                    });
                    cols[1].add_space(6.0);
                    cols[1].horizontal_wrapped(|ui| {
                        ui.checkbox(&mut self.config.default_options.open_after, "Bitince aç")
                            .on_hover_text(
                                "Tek dosyada çıktıyı, çoklu/klasör dönüşümünde çıktı klasörünü bir kez açar",
                            );
                        ui.checkbox(&mut self.config.default_options.grayscale, "Gri ton");
                        ui.checkbox(
                            &mut self.config.default_options.create_subfolder,
                            "Alt klasör",
                        );
                        ui.checkbox(
                            &mut self.config.default_options.editable_include_background,
                            "Arka plan ekle",
                        );
                    });
                });
            }

            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if self.is_running {
                    let cancel_btn = egui::Button::new(
                        RichText::new("İptal Et")
                            .size(14.0)
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(pal.danger)
                    .rounding(Rounding::same(10.0))
                    .min_size(Vec2::new(136.0, 44.0));
                    if ui.add(cancel_btn).clicked() {
                        self.cancel_flag.store(true, Ordering::Relaxed);
                    }
                    ui.add_space(10.0);
                    let frac = if self.progress_total > 0 {
                        self.progress_done as f32 / self.progress_total as f32
                    } else {
                        0.0
                    };
                    ui.add(
                        egui::ProgressBar::new(frac)
                            .desired_width(280.0)
                            .desired_height(22.0)
                            .rounding(Rounding::same(8.0))
                            .text(format!("{} / {}", self.progress_done, self.progress_total)),
                    );
                } else {
                    let label = format!(
                        "Dönüştür  ·  {}",
                        self.target_format.ext().to_ascii_uppercase()
                    );
                    if primary_btn(
                        ui,
                        &label,
                        pal,
                        Vec2::new(220.0, 44.0),
                        !self.queue.is_empty(),
                    )
                    .clicked()
                    {
                        self.start_conversion();
                    }
                }

                ui.add_space(12.0);
                if !self.status_banner.is_empty() {
                    let col = if self.status_is_error {
                        pal.danger
                    } else {
                        pal.text_muted
                    };
                    ui.label(RichText::new(&self.status_banner).size(13.0).color(col));
                }
            });
        });
    }

    fn draw_pdf_tools_tab(&mut self, ui: &mut egui::Ui, pal: Palette) {
        ui.label(
            RichText::new("PDF Araç Kutusu")
                .size(25.0)
                .strong()
                .color(pal.text),
        );
        ui.label(
            RichText::new("Saf Rust motoruyla internetsiz, anında PDF birleştirme, bölme, döndürme ve sıkıştırma.")
                .size(13.0)
                .color(pal.text_muted),
        );
        ui.add_space(16.0);

        egui::ScrollArea::vertical().show(ui, |ui| {
            // Kart 1: Birleştir
            card(ui, pal, Margin::same(18.0), |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("PDF Birleştir").size(16.5).strong().color(pal.text));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if primary_btn(
                            ui,
                            "Birleştir ve Kaydet",
                            pal,
                            Vec2::new(150.0, 34.0),
                            self.pdf_merge_list.len() >= 2,
                        )
                        .clicked()
                        {
                            if let Some(out) = rfd::FileDialog::new()
                                .add_filter("PDF", &["pdf"])
                                .set_file_name("birlestirilmis.pdf")
                                .save_file()
                            {
                                let refs: Vec<&std::path::Path> =
                                    self.pdf_merge_list.iter().map(|p| p.as_path()).collect();
                                match merge_pdfs(&refs, &out) {
                                    Ok(()) => {
                                        self.pdf_tool_msg = format!(
                                            "{} PDF birleştirildi → {}",
                                            refs.len(),
                                            out.display()
                                        );
                                        self.pdf_tool_err = false;
                                        open_non_blocking(out);
                                    }
                                    Err(e) => {
                                        self.pdf_tool_msg = format!("Hata: {e:#}");
                                        self.pdf_tool_err = true;
                                    }
                                }
                            }
                        }
                        if !self.pdf_merge_list.is_empty()
                            && secondary_btn(ui, "Temizle", pal, Vec2::new(76.0, 34.0)).clicked()
                        {
                            self.pdf_merge_list.clear();
                        }
                        if secondary_btn(ui, "+ PDF Ekle", pal, Vec2::new(98.0, 34.0)).clicked() {
                            if let Some(files) = rfd::FileDialog::new()
                                .add_filter("PDF", &["pdf"])
                                .pick_files()
                            {
                                for f in files {
                                    if !self.pdf_merge_list.contains(&f) {
                                        self.pdf_merge_list.push(f);
                                    }
                                }
                            }
                        }
                    });
                });
                ui.add_space(6.0);
                if self.pdf_merge_list.is_empty() {
                    ui.label(
                        RichText::new("Birleştirmek için en az 2 PDF ekle.")
                            .size(12.5)
                            .color(pal.text_dim),
                    );
                } else {
                    let mut remove_i = None;
                    for (i, p) in self.pdf_merge_list.iter().enumerate() {
                        ui.horizontal(|ui| {
                            pill(ui, &format!("{}", i + 1), pal.accent, pal.accent_soft);
                            ui.label(RichText::new(p.display().to_string()).color(pal.text));
                            if ui.small_button("×").clicked() {
                                remove_i = Some(i);
                            }
                        });
                    }
                    if let Some(i) = remove_i {
                        self.pdf_merge_list.remove(i);
                    }
                }
            });

            ui.add_space(12.0);

            // Kart 2: Böl / Döndür / Sıkıştır
            card(ui, pal, Margin::same(18.0), |ui| {
                ui.label(
                    RichText::new("Böl · Döndür · Sıkıştır")
                        .size(16.5)
                        .strong()
                        .color(pal.text),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if secondary_btn(ui, "PDF Seç...", pal, Vec2::new(98.0, 34.0)).clicked() {
                        if let Some(f) = rfd::FileDialog::new()
                            .add_filter("PDF", &["pdf"])
                            .pick_file()
                        {
                            self.select_single_pdf(f);
                        }
                    }
                    if let Some(ref p) = self.pdf_single_path {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(
                                    p.file_name().and_then(|s| s.to_str()).unwrap_or("?"),
                                )
                                .strong()
                                .color(pal.text),
                            );
                            ui.label(
                                RichText::new(&self.pdf_single_info)
                                    .size(11.5)
                                    .color(pal.text_muted),
                            );
                        });
                    } else {
                        ui.label(RichText::new("Henüz dosya seçilmedi").color(pal.text_dim));
                    }
                });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.label("Sayfa Aralığı:");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.pdf_page_spec)
                            .desired_width(110.0)
                            .hint_text("1-3,5"),
                    );
                    ui.add_space(14.0);
                    ui.label("Döndürme:");
                    for deg in [90i64, 180, 270] {
                        let active = self.pdf_rotate_deg == deg;
                        if ui
                            .add(
                                egui::Button::new(RichText::new(format!("{deg}°")).color(
                                    if active {
                                        Color32::WHITE
                                    } else {
                                        pal.text_muted
                                    },
                                ))
                                .fill(if active { pal.accent } else { pal.surface_alt })
                                .rounding(Rounding::same(7.0))
                                .min_size(Vec2::new(48.0, 28.0)),
                            )
                            .clicked()
                        {
                            self.pdf_rotate_deg = deg;
                        }
                    }
                });
                ui.add_space(12.0);
                let ready = self.pdf_single_path.is_some();
                ui.horizontal(|ui| {
                    if primary_btn(ui, "Sayfaları Ayır", pal, Vec2::new(130.0, 36.0), ready)
                        .clicked()
                    {
                        if let Some(ref src) = self.pdf_single_path {
                            if let Some(out) = rfd::FileDialog::new()
                                .add_filter("PDF", &["pdf"])
                                .set_file_name("bolunmus.pdf")
                                .save_file()
                            {
                                match split_pdf(src, &self.pdf_page_spec, &out) {
                                    Ok(n) => {
                                        self.pdf_tool_msg =
                                            format!("{n} sayfa ayrıldı → {}", out.display());
                                        self.pdf_tool_err = false;
                                    }
                                    Err(e) => {
                                        self.pdf_tool_msg = format!("Hata: {e:#}");
                                        self.pdf_tool_err = true;
                                    }
                                }
                            }
                        }
                    }
                    if secondary_btn(ui, "Döndür", pal, Vec2::new(98.0, 36.0)).clicked() && ready {
                        if let Some(ref src) = self.pdf_single_path {
                            if let Some(out) = rfd::FileDialog::new()
                                .add_filter("PDF", &["pdf"])
                                .set_file_name("dondurulmus.pdf")
                                .save_file()
                            {
                                match rotate_pdf(
                                    src,
                                    self.pdf_rotate_deg,
                                    &self.pdf_page_spec,
                                    &out,
                                ) {
                                    Ok(n) => {
                                        self.pdf_tool_msg = format!(
                                            "{n} sayfa {}° döndürüldü → {}",
                                            self.pdf_rotate_deg,
                                            out.display()
                                        );
                                        self.pdf_tool_err = false;
                                    }
                                    Err(e) => {
                                        self.pdf_tool_msg = format!("Hata: {e:#}");
                                        self.pdf_tool_err = true;
                                    }
                                }
                            }
                        }
                    }
                    if secondary_btn(ui, "Sıkıştır", pal, Vec2::new(98.0, 36.0)).clicked() && ready
                    {
                        if let Some(ref src) = self.pdf_single_path {
                            if let Some(out) = rfd::FileDialog::new()
                                .add_filter("PDF", &["pdf"])
                                .set_file_name("sikistirilmis.pdf")
                                .save_file()
                            {
                                let before = std::fs::metadata(src).map(|m| m.len()).unwrap_or(0);
                                match compress_pdf(src, &out) {
                                    Ok(()) => {
                                        let after =
                                            std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0);
                                        self.pdf_tool_msg = format!(
                                            "Sıkıştırıldı: {} → {}",
                                            human_size(before),
                                            human_size(after)
                                        );
                                        self.pdf_tool_err = false;
                                    }
                                    Err(e) => {
                                        self.pdf_tool_msg = format!("Hata: {e:#}");
                                        self.pdf_tool_err = true;
                                    }
                                }
                            }
                        }
                    }
                });
            });

            ui.add_space(12.0);

            // Kart 3: Görseller -> Tek PDF
            card(ui, pal, Margin::same(18.0), |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Görsellerden Tek PDF")
                            .size(16.5)
                            .strong()
                            .color(pal.text),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if primary_btn(
                            ui,
                            "PDF Oluştur",
                            pal,
                            Vec2::new(126.0, 34.0),
                            !self.img_to_pdf_list.is_empty(),
                        )
                        .clicked()
                        {
                            if let Some(out) = rfd::FileDialog::new()
                                .add_filter("PDF", &["pdf"])
                                .set_file_name("gorseller.pdf")
                                .save_file()
                            {
                                let refs: Vec<&std::path::Path> =
                                    self.img_to_pdf_list.iter().map(|p| p.as_path()).collect();
                                match images_to_pdf(&refs, &out, &self.config.default_options) {
                                    Ok(()) => {
                                        self.pdf_tool_msg = format!(
                                            "{} görsel tek PDF yapıldı → {}",
                                            refs.len(),
                                            out.display()
                                        );
                                        self.pdf_tool_err = false;
                                        open_non_blocking(out);
                                    }
                                    Err(e) => {
                                        self.pdf_tool_msg = format!("Hata: {e:#}");
                                        self.pdf_tool_err = true;
                                    }
                                }
                            }
                        }
                        if secondary_btn(ui, "+ Görsel Ekle", pal, Vec2::new(112.0, 34.0)).clicked()
                        {
                            if let Some(files) = rfd::FileDialog::new()
                                .add_filter("Görsel", &["png", "jpg", "jpeg", "webp", "bmp", "tiff"])
                                .pick_files()
                            {
                                for f in files {
                                    if !self.img_to_pdf_list.contains(&f) {
                                        self.img_to_pdf_list.push(f);
                                    }
                                }
                            }
                        }
                    });
                });
                ui.add_space(6.0);
                if self.img_to_pdf_list.is_empty() {
                    ui.label(
                        RichText::new("PNG, JPG, WebP, BMP veya TIFF görsellerini seç.")
                            .size(12.5)
                            .color(pal.text_dim),
                    );
                } else {
                    for (i, p) in self.img_to_pdf_list.iter().enumerate() {
                        ui.label(format!("{}. {}", i + 1, p.display()));
                    }
                }
            });

            if !self.pdf_tool_msg.is_empty() {
                ui.add_space(12.0);
                let (fg, bg) = if self.pdf_tool_err {
                    (pal.danger, pal.danger_soft)
                } else {
                    (pal.success, pal.success_soft)
                };
                Frame::none()
                    .fill(bg)
                    .rounding(Rounding::same(10.0))
                    .inner_margin(Margin::same(12.0))
                    .show(ui, |ui| {
                        ui.label(RichText::new(&self.pdf_tool_msg).color(fg).strong());
                    });
            }
        });
    }

    fn draw_watch_tab(&mut self, ui: &mut egui::Ui, pal: Palette) {
        ui.label(
            RichText::new("Klasör İzleyici")
                .size(25.0)
                .strong()
                .color(pal.text),
        );
        ui.label(
            RichText::new("Giriş klasörüne yeni dosya düştüğü anda otomatik olarak dönüştürür.")
                .size(13.0)
                .color(pal.text_muted),
        );
        ui.add_space(16.0);

        card(ui, pal, Margin::same(18.0), |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("İzlenecek:").strong().color(pal.text));
                let s = self
                    .config
                    .watch_input_dir
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| "Klasör seçilmedi".into());
                ui.label(RichText::new(s).color(pal.text_muted));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if secondary_btn(ui, "Seç...", pal, Vec2::new(72.0, 30.0)).clicked()
                        && !self.watch_running
                    {
                        if let Some(d) = rfd::FileDialog::new().pick_folder() {
                            self.config.watch_input_dir = Some(d);
                            let _ = save_config(&self.config);
                        }
                    }
                });
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Çıktı:        ").strong().color(pal.text));
                let s = self
                    .config
                    .watch_output_dir
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| "Klasör seçilmedi".into());
                ui.label(RichText::new(s).color(pal.text_muted));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if secondary_btn(ui, "Seç...", pal, Vec2::new(72.0, 30.0)).clicked()
                        && !self.watch_running
                    {
                        if let Some(d) = rfd::FileDialog::new().pick_folder() {
                            self.config.watch_output_dir = Some(d);
                            let _ = save_config(&self.config);
                        }
                    }
                });
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Hedef Format:").strong());
                egui::ComboBox::from_id_salt("watch_target_combo2")
                    .selected_text(self.config.watch_target.label_tr())
                    .show_ui(ui, |ui| {
                        for &fmt in FileFormat::ALL_TARGETS {
                            ui.selectable_value(
                                &mut self.config.watch_target,
                                fmt,
                                fmt.label_tr(),
                            );
                        }
                    });
                ui.checkbox(
                    &mut self.config.watch_include_subfolders,
                    "Alt klasörleri de izle",
                );
            });
            ui.add_space(14.0);
            if self.watch_running {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("İzlemeyi Durdur")
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(pal.danger)
                        .rounding(Rounding::same(9.0))
                        .min_size(Vec2::new(160.0, 38.0)),
                    )
                    .clicked()
                {
                    self.watch_stop.store(true, Ordering::Relaxed);
                    self.watch_running = false;
                    self.watch_rx = None;
                }
            } else {
                let ready =
                    self.config.watch_input_dir.is_some() && self.config.watch_output_dir.is_some();
                if primary_btn(ui, "İzlemeyi Başlat", pal, Vec2::new(160.0, 38.0), ready).clicked()
                {
                    self.watch_stop = Arc::new(AtomicBool::new(false));
                    let (tx, rx) = channel();
                    self.watch_rx = Some(rx);
                    self.watch_running = true;
                    let mut watch_opts = self.config.default_options.clone();
                    watch_opts.vlm = self.config.vlm.clone();
                    let _ = spawn_watch_folder(
                        self.config.watch_input_dir.clone().unwrap(),
                        self.config.watch_output_dir.clone().unwrap(),
                        self.config.watch_target,
                        self.config.watch_include_subfolders,
                        watch_opts,
                        self.engines.clone(),
                        self.watch_stop.clone(),
                        tx,
                    );
                }
            }
        });

        ui.add_space(14.0);
        card(ui, pal, Margin::same(16.0), |ui| {
            ui.label(RichText::new("Canlı Olay Günlüğü").strong().color(pal.text));
            ui.add_space(6.0);
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                if self.watch_logs.is_empty() {
                    ui.label(RichText::new("Henüz olay kaydı yok.").color(pal.text_dim));
                }
                for (msg, is_err) in &self.watch_logs {
                    ui.label(RichText::new(msg).color(if *is_err {
                        pal.danger
                    } else {
                        pal.text_muted
                    }));
                }
            });
        });
    }

    fn draw_history_tab(&mut self, ui: &mut egui::Ui, pal: Palette) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Dönüşüm Geçmişi")
                        .size(25.0)
                        .strong()
                        .color(pal.text),
                );
                ui.label(
                    RichText::new(format!("Son {} işlem kaydedildi.", self.history.len()))
                        .size(13.0)
                        .color(pal.text_muted),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if secondary_btn(ui, "Temizle", pal, Vec2::new(82.0, 36.0)).clicked() {
                    let _ = clear_history();
                    self.history.clear();
                }
                if secondary_btn(ui, "Yenile", pal, Vec2::new(82.0, 36.0)).clicked() {
                    self.history = load_history();
                }
            });
        });
        ui.add_space(14.0);

        egui::ScrollArea::vertical().show(ui, |ui| {
            if self.history.is_empty() {
                card(ui, pal, Margin::same(32.0), |ui| {
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("Henüz dönüşüm kaydı yok.").color(pal.text_dim));
                    });
                });
            }
            for h in &self.history {
                card(ui, pal, Margin::symmetric(14.0, 11.0), |ui| {
                    ui.horizontal(|ui| {
                        let (lbl, fg, bg) = if h.success {
                            ("OK", pal.success, pal.success_soft)
                        } else {
                            ("HATA", pal.danger, pal.danger_soft)
                        };
                        pill(ui, lbl, fg, bg);
                        ui.add_space(4.0);
                        ui.vertical(|ui| {
                            let name = std::path::Path::new(&h.input_path)
                                .file_name()
                                .and_then(|s| s.to_str())
                                .unwrap_or(&h.input_path);
                            ui.label(
                                RichText::new(format!("{name}  →  {}", h.target_format))
                                    .strong()
                                    .color(pal.text),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "{}  ·  {} ms  ·  {}",
                                    h.engine_used, h.duration_ms, h.timestamp
                                ))
                                .size(11.5)
                                .color(pal.text_dim),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if let Some(first) = h.output_paths.first() {
                                if secondary_btn(ui, "Aç", pal, Vec2::new(50.0, 28.0)).clicked() {
                                    open_non_blocking(PathBuf::from(first));
                                }
                            }
                        });
                    });
                });
                ui.add_space(6.0);
            }
        });
    }

    fn start_engine_install(&mut self, ids: Vec<String>, label: String) {
        if self.install_running || ids.is_empty() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel::<InstallMsg>();
        self.install_running = true;
        self.install_target = label;
        self.install_log = "Kurulum hazırlanıyor...".into();
        self.install_rx = Some(rx);
        self.settings_err = false;
        let model = self.config.vlm.model.clone();

        std::thread::spawn(move || {
            let mut ok_count = 0usize;
            let mut errors = Vec::new();
            let mut last_msg = String::new();
            for id in ids {
                let tx_log = tx.clone();
                let res = crate::engines::installer::install_engine(
                    &id,
                    Some(model.as_str()),
                    &move |line| {
                        let _ = tx_log.send(InstallMsg::Log(line));
                    },
                );
                match res {
                    Ok(m) => {
                        ok_count += 1;
                        last_msg = m;
                    }
                    Err(e) => errors.push(format!("{id}: {e:#}")),
                }
            }
            if errors.is_empty() {
                let msg = if ok_count == 1 {
                    last_msg
                } else {
                    format!("{ok_count} bileşen başarıyla kuruldu ve yeniden tarandı.")
                };
                let _ = tx.send(InstallMsg::Done(Ok(msg)));
            } else {
                let _ = tx.send(InstallMsg::Done(Err(errors.join(" · "))));
            }
        });
    }

    fn draw_settings_tab(&mut self, ui: &mut egui::Ui, pal: Palette) {
        ui.label(
            RichText::new("Ayarlar & Motorlar")
                .size(25.0)
                .strong()
                .color(pal.text),
        );
        ui.label(
            RichText::new("Sistemde algılanan dönüşüm motorları ve uygulama tercihleri.")
                .size(13.0)
                .color(pal.text_muted),
        );
        ui.add_space(16.0);

        egui::ScrollArea::vertical().show(ui, |ui| {
            card(ui, pal, Margin::same(18.0), |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Dönüşüm Motorları")
                            .size(16.5)
                            .strong()
                            .color(pal.text),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if secondary_btn(ui, "Yeniden Tara", pal, Vec2::new(112.0, 32.0)).clicked()
                        {
                            self.engines = DetectedEngines::detect();
                            self.settings_msg = "Motorlar yeniden tarandı.".into();
                            self.settings_err = false;
                        }
                        ui.add_space(6.0);
                        let missing_bulk: Vec<String> = [
                            ("libreoffice", self.engines.libreoffice.is_some()),
                            ("pandoc", self.engines.pandoc.is_some()),
                            ("ffmpeg", self.engines.ffmpeg.is_some()),
                            ("imagemagick", self.engines.imagemagick.is_some()),
                            ("poppler", self.engines.pdftoppm.is_some()),
                        ]
                        .into_iter()
                        .filter(|(_, installed)| !*installed)
                        .map(|(id, _)| id.to_string())
                        .collect();
                        if !missing_bulk.is_empty() {
                            if primary_btn(
                                ui,
                                "Eksikleri Kur",
                                pal,
                                Vec2::new(118.0, 32.0),
                                !self.install_running,
                            )
                            .clicked()
                            {
                                self.start_engine_install(
                                    missing_bulk,
                                    "Tüm opsiyonel araçlar".into(),
                                );
                            }
                        }
                    });
                });
                if self.install_running {
                    ui.add_space(8.0);
                    Frame::none()
                        .fill(pal.accent_soft)
                        .rounding(Rounding::same(8.0))
                        .inner_margin(Margin::symmetric(12.0, 8.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(
                                    RichText::new(format!(
                                        "Kuruluyor: {}  —  {}",
                                        self.install_target,
                                        truncate_middle(&self.install_log, 64)
                                    ))
                                    .size(12.0)
                                    .color(pal.accent),
                                );
                            });
                        });
                }
                ui.add_space(10.0);
                let mut install_click: Option<(&'static str, String)> = None;
                for (name, ok, detail) in self.engines.summary_rows() {
                    let row_spec_id = crate::engines::installer::spec_id_for_row_name(name);
                    ui.horizontal(|ui| {
                        pill(
                            ui,
                            if ok { "Aktif" } else { "Yok" },
                            if ok { pal.success } else { pal.text_dim },
                            if ok { pal.success_soft } else { pal.surface_alt },
                        );
                        ui.add_space(6.0);
                        ui.label(RichText::new(name).strong().color(pal.text));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if !ok {
                                if let Some(spec_id) = row_spec_id {
                                    let btn_label = if spec_id == "ocr" {
                                        "Ayarları Aç"
                                    } else if spec_id == "ollama" && self.engines.ollama_installed {
                                        "Başlat"
                                    } else {
                                        "Kur"
                                    };
                                    if ui
                                        .add_enabled(
                                            !self.install_running,
                                            egui::Button::new(
                                                RichText::new(btn_label).size(11.0).strong(),
                                            )
                                            .min_size(Vec2::new(66.0, 22.0))
                                            .rounding(Rounding::same(6.0)),
                                        )
                                        .clicked()
                                    {
                                        install_click = Some((spec_id, name.to_string()));
                                    }
                                    ui.add_space(8.0);
                                }
                            }
                            ui.label(
                                RichText::new(truncate_middle(&detail, 42))
                                    .size(11.5)
                                    .color(pal.text_dim),
                            );
                        });
                    });
                    ui.add_space(5.0);
                }
                if let Some((spec_id, label)) = install_click {
                    if spec_id == "ollama" && self.engines.ollama_installed {
                        let _ = crate::engines::installer::try_start_ollama_service(&|_| {});
                        self.engines = DetectedEngines::detect();
                        self.settings_msg = "Ollama servisi başlatıldı ve motorlar tarandı.".into();
                        self.settings_err = false;
                    } else {
                        self.start_engine_install(vec![spec_id.to_string()], label);
                    }
                }
            });

            ui.add_space(12.0);

            card(ui, pal, Margin::same(18.0), |ui| {
                ui.label(
                    RichText::new("Tercihler")
                        .size(16.5)
                        .strong()
                        .color(pal.text),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label("Motor Önceliği:");
                    egui::ComboBox::from_id_salt("engine_pref_combo2")
                        .selected_text(self.config.default_options.engine_preference.label_tr())
                        .width(220.0)
                        .show_ui(ui, |ui| {
                            for ep in [
                                EnginePreference::Auto,
                                EnginePreference::OfficeCom,
                                EnginePreference::LibreOffice,
                                EnginePreference::PyMuPdf,
                                EnginePreference::PureRust,
                            ] {
                                ui.selectable_value(
                                    &mut self.config.default_options.engine_preference,
                                    ep,
                                    ep.label_tr(),
                                );
                            }
                        });
                    ui.add_space(16.0);
                    ui.label("Zaman Aşımı (sn):");
                    ui.add(egui::Slider::new(
                        &mut self.config.default_options.timeout_secs,
                        30..=600,
                    ));
                });
                ui.add_space(10.0);
                if primary_btn(ui, "Ayarları Kaydet", pal, Vec2::new(140.0, 34.0), true).clicked() {
                    self.config.default_options.vlm = self.config.vlm.clone();
                    match save_config(&self.config) {
                        Ok(()) => {
                            self.settings_msg = "Ayarlar kaydedildi.".into();
                            self.settings_err = false;
                        }
                        Err(e) => {
                            self.settings_msg = format!("{e:#}");
                            self.settings_err = true;
                        }
                    }
                }
            });

            ui.add_space(12.0);

            card(ui, pal, Margin::same(18.0), |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("Yerel AI / VLM (Qwen3-VL-8B — İsteğe Bağlı)")
                                .size(16.5)
                                .strong()
                                .color(pal.text),
                        );
                        ui.label(
                            RichText::new(
                                "Sadece OCR değil; yorumlama, özetleme ve faturadan yapılandırılmış JSON çıkarma (12 GB VRAM uyumlu Ollama).",
                            )
                            .size(12.0)
                            .color(pal.text_muted),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        pill(
                            ui,
                            if self.config.vlm.enabled {
                                "Etkin"
                            } else {
                                "Kapalı"
                            },
                            if self.config.vlm.enabled {
                                pal.success
                            } else {
                                pal.text_dim
                            },
                            if self.config.vlm.enabled {
                                pal.success_soft
                            } else {
                                pal.surface_alt
                            },
                        );
                    });
                });
                ui.add_space(10.0);
                ui.checkbox(
                    &mut self.config.vlm.enabled,
                    "Görsel & PDF dönüşümlerinde Qwen3-VL-8B (Ollama) kullan",
                );
                ui.checkbox(
                    &mut self.config.vlm.unload_after_job,
                    "İş bitince ekran kartını (VRAM) hemen boşalt (keep_alive: 0)",
                );
                ui.checkbox(
                    &mut self.config.vlm.auto_fallback_ocr,
                    "VLM kapalıysa veya hata verirse Yerel WinRT OCR'a otomatik düş",
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label("Sunucu:");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.config.vlm.endpoint)
                            .desired_width(220.0),
                    );
                    ui.add_space(12.0);
                    ui.label("Model:");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.config.vlm.model)
                            .desired_width(160.0),
                    );
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Özel İstem:");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.config.vlm.custom_prompt)
                            .hint_text("Boşsa hedefe göre otomatik (faturadan JSON / tablolu Markdown / metin)")
                            .desired_width(ui.available_width() - 12.0),
                    );
                });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if primary_btn(ui, "VLM Ayarlarını Kaydet", pal, Vec2::new(165.0, 34.0), true)
                        .clicked()
                    {
                        self.config.default_options.vlm = self.config.vlm.clone();
                        match save_config(&self.config) {
                            Ok(()) => {
                                self.settings_msg = "Yerel VLM ayarları kaydedildi.".into();
                                self.settings_err = false;
                            }
                            Err(e) => {
                                self.settings_msg = format!("{e:#}");
                                self.settings_err = true;
                            }
                        }
                    }
                    if secondary_btn(ui, "Bağlantıyı Test Et", pal, Vec2::new(136.0, 34.0))
                        .clicked()
                    {
                        let st = crate::engines::vlm::check_status(&self.config.vlm);
                        self.engines.has_ollama = st.reachable;
                        self.engines.ollama_models = st.models.clone();
                        if !st.reachable {
                            self.settings_msg =
                                st.error.unwrap_or_else(|| "Ollama sunucusuna erişilemedi.".into());
                            self.settings_err = true;
                        } else if st.model_installed {
                            let vram_info = if st.loaded_models.is_empty() {
                                "VRAM boş".into()
                            } else {
                                format!("VRAM'de: {}", st.loaded_models.join(", "))
                            };
                            self.settings_msg = format!(
                                "Bağlı · {} kurulu · {}",
                                self.config.vlm.model, vram_info
                            );
                            self.settings_err = false;
                        } else {
                            self.settings_msg = format!(
                                "Ollama bağlı ancak '{}' kurulu değil. Terminalde: ollama pull {}",
                                self.config.vlm.model, self.config.vlm.model
                            );
                            self.settings_err = true;
                        }
                    }
                    if secondary_btn(ui, "VRAM'i Boşalt", pal, Vec2::new(118.0, 34.0)).clicked() {
                        match crate::engines::vlm::unload_model(&self.config.vlm) {
                            Ok(()) => {
                                self.settings_msg = format!(
                                    "{} modeli VRAM'den boşaltıldı.",
                                    self.config.vlm.model
                                );
                                self.settings_err = false;
                            }
                            Err(e) => {
                                self.settings_msg = format!("VRAM boşaltılamadı: {e:#}");
                                self.settings_err = true;
                            }
                        }
                    }
                    let model_label = if self.engines.ollama_installed || self.engines.has_ollama {
                        "Modeli İndir"
                    } else {
                        "Ollama Kur"
                    };
                    if ui
                        .add_enabled(
                            !self.install_running,
                            egui::Button::new(RichText::new(model_label).size(12.5).strong())
                                .min_size(Vec2::new(110.0, 34.0))
                                .rounding(Rounding::same(8.0)),
                        )
                        .clicked()
                    {
                        if self.engines.ollama_installed || self.engines.has_ollama {
                            self.start_engine_install(
                                vec!["vlm_model".into()],
                                self.config.vlm.model.clone(),
                            );
                        } else {
                            self.start_engine_install(
                                vec!["ollama".into()],
                                "Ollama (Yerel AI Sunucusu)".into(),
                            );
                        }
                    }
                });
            });

            ui.add_space(12.0);

            card(ui, pal, Margin::same(18.0), |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("Windows Sağ Tık Menüsü")
                                .size(16.5)
                                .strong()
                                .color(pal.text),
                        );
                        ui.label(
                            RichText::new(
                                "Dosya Gezgini'nde sağ tık → OmniConvert ile Dönüştür (admin gerekmez).",
                            )
                            .size(12.0)
                            .color(pal.text_muted),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.ctx_menu_registered {
                            if secondary_btn(ui, "Kaldır", pal, Vec2::new(82.0, 34.0)).clicked() {
                                match unregister_context_menu() {
                                    Ok(()) => {
                                        self.ctx_menu_registered = false;
                                        self.settings_msg = "Sağ tık menüsü kaldırıldı.".into();
                                        self.settings_err = false;
                                    }
                                    Err(e) => {
                                        self.settings_msg = format!("{e:#}");
                                        self.settings_err = true;
                                    }
                                }
                            }
                            pill(ui, "Kurulu", pal.success, pal.success_soft);
                        } else {
                            if primary_btn(ui, "Menüye Ekle", pal, Vec2::new(116.0, 34.0), true)
                                .clicked()
                            {
                                match register_context_menu() {
                                    Ok(()) => {
                                        self.ctx_menu_registered = true;
                                        self.settings_msg =
                                            "Windows sağ tık menüsüne eklendi.".into();
                                        self.settings_err = false;
                                    }
                                    Err(e) => {
                                        self.settings_msg = format!("{e:#}");
                                        self.settings_err = true;
                                    }
                                }
                            }
                        }
                    });
                });
            });

            if !self.settings_msg.is_empty() {
                ui.add_space(10.0);
                let col = if self.settings_err {
                    pal.danger
                } else {
                    pal.success
                };
                ui.label(RichText::new(&self.settings_msg).color(col).strong());
            }
        });
    }
}

impl eframe::App for OmniApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let pal = self.pal();
        self.poll_background(ctx);
        self.handle_dropped_files(ctx);
        self.draw_sidebar(ctx, pal);

        egui::CentralPanel::default()
            .frame(Frame::none().fill(pal.bg).inner_margin(Margin::same(26.0)))
            .show(ctx, |ui| match self.tab {
                Tab::Convert => self.draw_convert_tab(ui, ctx, pal),
                Tab::PdfTools => self.draw_pdf_tools_tab(ui, pal),
                Tab::Watch => self.draw_watch_tab(ui, pal),
                Tab::Mobile => {
                    let dark = self.config.dark_mode;
                    self.mobile.draw(ui, ctx, &mut self.config, &self.engines, dark);
                }
                Tab::History => self.draw_history_tab(ui, pal),
                Tab::Settings => self.draw_settings_tab(ui, pal),
            });
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        let _ = save_config(&self.config);
        self.mobile.stop_server();
        self.cancel_flag.store(true, Ordering::Relaxed);
        self.watch_stop.store(true, Ordering::Relaxed);
        crate::core::sys::kill_all_children();
        if self.config.vlm.enabled {
            let _ = crate::engines::vlm::unload_model_fast(&self.config.vlm);
        }
    }
}

// ---------- UI Bileşen Yardımcıları ----------

fn card<R>(ui: &mut egui::Ui, pal: Palette, margin: Margin, add_contents: impl FnOnce(&mut egui::Ui) -> R) -> R {
    Frame::none()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0_f32, pal.border))
        .rounding(Rounding::same(14.0))
        .inner_margin(margin)
        .show(ui, add_contents)
        .inner
}

fn primary_btn(ui: &mut egui::Ui, label: &str, pal: Palette, size: Vec2, enabled: bool) -> egui::Response {
    let fill = if enabled { pal.accent } else { pal.surface_alt };
    let fg = if enabled { Color32::WHITE } else { pal.text_muted };
    let btn = egui::Button::new(RichText::new(label).size(13.5).strong().color(fg))
        .fill(fill)
        .stroke(if enabled {
            Stroke::NONE
        } else {
            Stroke::new(1.0_f32, pal.border)
        })
        .rounding(Rounding::same(10.0))
        .min_size(size);
    let resp = ui.add_enabled(enabled, btn);
    if enabled && resp.hovered() {
        ui.painter().rect_filled(
            resp.rect,
            Rounding::same(10.0),
            Color32::from_rgba_unmultiplied(255, 255, 255, 18),
        );
    }
    resp
}

fn secondary_btn(ui: &mut egui::Ui, label: &str, pal: Palette, size: Vec2) -> egui::Response {
    let btn = egui::Button::new(RichText::new(label).size(12.8).color(pal.text))
        .fill(pal.surface_alt)
        .stroke(Stroke::new(1.0_f32, pal.border))
        .rounding(Rounding::same(9.0))
        .min_size(size);
    ui.add(btn)
}

fn pill(ui: &mut egui::Ui, text: &str, fg: Color32, bg: Color32) -> egui::Response {
    Frame::none()
        .fill(bg)
        .rounding(Rounding::same(10.0))
        .inner_margin(Margin::symmetric(8.0, 3.0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.0).strong().color(fg))
        })
        .response
}

fn status_dot_row(ui: &mut egui::Ui, label: &str, ok: bool, pal: Palette) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
        ui.painter().circle_filled(
            r.center(),
            3.5,
            if ok { pal.success } else { pal.text_dim },
        );
        ui.label(
            RichText::new(label)
                .size(11.5)
                .color(if ok { pal.text_muted } else { pal.text_dim }),
        );
    });
}

fn ext_color(ext: &str) -> Color32 {
    match ext {
        "PDF" => Color32::from_rgb(239, 68, 68),
        "PPTX" | "PPT" | "PPSX" | "ODP" => Color32::from_rgb(249, 115, 22),
        "DOCX" | "DOC" | "RTF" | "ODT" => Color32::from_rgb(59, 130, 246),
        "XLSX" | "XLSM" | "XLSB" | "XLS" | "ODS" => Color32::from_rgb(16, 185, 129),
        "PNG" | "JPG" | "WEBP" | "BMP" | "TIFF" | "GIF" | "ICO" | "SVG" => {
            Color32::from_rgb(168, 85, 247)
        }
        "CSV" | "TSV" | "JSON" | "YAML" | "TOML" | "XML" => Color32::from_rgb(6, 182, 212),
        _ => Color32::from_rgb(148, 163, 184),
    }
}

fn truncate_middle(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars {
        return s.to_string();
    }
    let keep = (max_chars.saturating_sub(3)) / 2;
    let start: String = chars[..keep].iter().collect();
    let end: String = chars[chars.len() - keep..].iter().collect();
    format!("{start}...{end}")
}

// ---------- Vektör İkon Çiziciler (sıfır kare/emoji sorunu!) ----------

#[derive(Clone, Copy)]
enum NavIcon {
    Convert,
    Pdf,
    Watch,
    Mobile,
    History,
    Settings,
}

fn draw_nav_icon(p: &egui::Painter, c: Pos2, icon: NavIcon, color: Color32) {
    let st = Stroke::new(1.6_f32, color);
    match icon {
        NavIcon::Convert => draw_swap_icon(p, c, 15.0, color),
        NavIcon::Pdf => {
            let r = Rect::from_center_size(c, Vec2::new(12.0, 15.0));
            p.rect_stroke(r, Rounding::same(2.0), st);
            p.line_segment([Pos2::new(r.left() + 3.0, r.top() + 5.0), Pos2::new(r.right() - 3.0, r.top() + 5.0)], st);
            p.line_segment([Pos2::new(r.left() + 3.0, r.top() + 9.0), Pos2::new(r.right() - 3.0, r.top() + 9.0)], st);
        }
        NavIcon::Watch => {
            let r = Rect::from_center_size(c, Vec2::new(15.0, 11.0));
            p.rect_stroke(r, Rounding::same(2.5), st);
            p.line_segment([Pos2::new(r.left(), r.top() + 1.0), Pos2::new(r.left() + 6.0, r.top() - 2.0)], st);
            p.circle_stroke(Pos2::new(c.x, c.y + 0.5), 2.3, st);
        }
        NavIcon::Mobile => {
            let r = Rect::from_center_size(c, Vec2::new(10.0, 16.0));
            p.rect_stroke(r, Rounding::same(2.2), st);
            p.circle_filled(Pos2::new(c.x, r.bottom() - 2.6), 1.1, color);
        }
        NavIcon::History => {
            p.circle_stroke(c, 7.0, st);
            p.line_segment([c, Pos2::new(c.x, c.y - 3.8)], st);
            p.line_segment([c, Pos2::new(c.x + 3.2, c.y + 1.5)], st);
        }
        NavIcon::Settings => {
            p.circle_stroke(c, 4.5, st);
            for i in 0..6 {
                let ang = (i as f32) * std::f32::consts::TAU / 6.0;
                let a = Pos2::new(c.x + ang.cos() * 5.2, c.y + ang.sin() * 5.2);
                let b = Pos2::new(c.x + ang.cos() * 7.6, c.y + ang.sin() * 7.6);
                p.line_segment([a, b], st);
            }
        }
    }
}

fn draw_swap_icon(p: &egui::Painter, c: Pos2, size: f32, color: Color32) {
    let s = size * 0.42;
    let st = Stroke::new(1.8_f32, color);
    // üst ok ->
    let y1 = c.y - s * 0.48;
    p.line_segment([Pos2::new(c.x - s, y1), Pos2::new(c.x + s, y1)], st);
    p.line_segment([Pos2::new(c.x + s, y1), Pos2::new(c.x + s * 0.45, y1 - s * 0.45)], st);
    p.line_segment([Pos2::new(c.x + s, y1), Pos2::new(c.x + s * 0.45, y1 + s * 0.45)], st);
    // alt ok <-
    let y2 = c.y + s * 0.48;
    p.line_segment([Pos2::new(c.x + s, y2), Pos2::new(c.x - s, y2)], st);
    p.line_segment([Pos2::new(c.x - s, y2), Pos2::new(c.x - s * 0.45, y2 - s * 0.45)], st);
    p.line_segment([Pos2::new(c.x - s, y2), Pos2::new(c.x - s * 0.45, y2 + s * 0.45)], st);
}

fn draw_upload_icon(p: &egui::Painter, c: Pos2, size: f32, color: Color32) {
    let s = size * 0.45;
    let st = Stroke::new(2.2_f32, color);
    // ok yukarı
    p.line_segment([Pos2::new(c.x, c.y + s * 0.45), Pos2::new(c.x, c.y - s * 0.75)], st);
    p.line_segment([Pos2::new(c.x, c.y - s * 0.75), Pos2::new(c.x - s * 0.55, c.y - s * 0.15)], st);
    p.line_segment([Pos2::new(c.x, c.y - s * 0.75), Pos2::new(c.x + s * 0.55, c.y - s * 0.15)], st);
    // alt tepsi
    p.line_segment([Pos2::new(c.x - s * 0.9, c.y + s * 0.35), Pos2::new(c.x - s * 0.9, c.y + s * 0.85)], st);
    p.line_segment([Pos2::new(c.x - s * 0.9, c.y + s * 0.85), Pos2::new(c.x + s * 0.9, c.y + s * 0.85)], st);
    p.line_segment([Pos2::new(c.x + s * 0.9, c.y + s * 0.85), Pos2::new(c.x + s * 0.9, c.y + s * 0.35)], st);
}

fn draw_theme_icon(p: &egui::Painter, c: Pos2, is_dark: bool, color: Color32) {
    let st = Stroke::new(1.5_f32, color);
    if is_dark {
        // güneş (açık temaya geç)
        p.circle_stroke(c, 3.6, st);
        for i in 0..8 {
            let ang = (i as f32) * std::f32::consts::TAU / 8.0;
            let a = Pos2::new(c.x + ang.cos() * 5.2, c.y + ang.sin() * 5.2);
            let b = Pos2::new(c.x + ang.cos() * 7.0, c.y + ang.sin() * 7.0);
            p.line_segment([a, b], st);
        }
    } else {
        // ay (koyu temaya geç)
        p.circle_filled(c, 5.5, color);
        p.circle_filled(Pos2::new(c.x + 2.5, c.y - 2.0), 4.6, Color32::WHITE);
    }
}

fn draw_dashed_rounded_rect(
    p: &egui::Painter,
    rect: Rect,
    _radius: f32,
    stroke: Stroke,
    dash: f32,
    gap: f32,
) {
    let edges = [
        (rect.left_top(), rect.right_top()),
        (rect.right_top(), rect.right_bottom()),
        (rect.right_bottom(), rect.left_bottom()),
        (rect.left_bottom(), rect.left_top()),
    ];
    for (a, b) in edges {
        let dir = b - a;
        let len = dir.length();
        if len <= 0.1 {
            continue;
        }
        let u = dir / len;
        let mut t = 0.0;
        while t < len {
            let end = (t + dash).min(len);
            p.line_segment([a + u * t, a + u * end], stroke);
            t += dash + gap;
        }
    }
}

fn make_app_icon() -> egui::IconData {
    let bytes = include_bytes!("../../assets/icon_64.png");
    let img = image::load_from_memory(bytes)
        .expect("icon_64.png yuklenemedi")
        .to_rgba8();
    let (width, height) = img.dimensions();
    egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    }
}

fn load_logo_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let bytes = include_bytes!("../../assets/icon_64.png");
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let color_image = egui::ColorImage::from_rgba_unmultiplied(size, &img.into_raw());
    Some(ctx.load_texture("omniconvert_logo", color_image, egui::TextureOptions::LINEAR))
}

fn install_turkish_fonts(ctx: &egui::Context) {
    let candidates = [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\arial.ttf",
        r"C:\Windows\Fonts\tahoma.ttf",
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            let mut fonts = FontDefinitions::default();
            fonts
                .font_data
                .insert("turkish_ui".to_owned(), FontData::from_owned(bytes));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "turkish_ui".to_owned());
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .push("turkish_ui".to_owned());
            ctx.set_fonts(fonts);
            break;
        }
    }
}

fn apply_visuals(ctx: &egui::Context, pal: Palette, dark: bool) {
    let mut visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.panel_fill = pal.bg;
    visuals.window_fill = pal.surface;
    visuals.faint_bg_color = pal.surface_alt;
    visuals.extreme_bg_color = pal.bg;
    visuals.override_text_color = Some(pal.text);
    visuals.selection.bg_fill = pal.accent_soft;
    visuals.selection.stroke = Stroke::new(1.0_f32, pal.accent);
    visuals.window_rounding = Rounding::same(12.0);
    visuals.widgets.noninteractive.bg_fill = pal.surface;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, pal.border);
    visuals.widgets.noninteractive.rounding = Rounding::same(8.0);
    visuals.widgets.inactive.bg_fill = pal.surface_alt;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, pal.border);
    visuals.widgets.inactive.rounding = Rounding::same(8.0);
    visuals.widgets.hovered.bg_fill = pal.hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, pal.border_strong);
    visuals.widgets.hovered.rounding = Rounding::same(8.0);
    visuals.widgets.active.bg_fill = pal.accent_soft;
    visuals.widgets.active.bg_stroke = Stroke::new(1.2_f32, pal.accent);
    visuals.widgets.active.rounding = Rounding::same(8.0);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, pal.text);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, pal.text);
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    style.spacing.button_padding = Vec2::new(12.0, 6.0);
    ctx.set_style(style);
}

fn open_non_blocking(path: PathBuf) {
    crate::core::sys::open_path_safe(&path);
}
