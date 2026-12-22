use crate::core::context_menu::{register_context_menu, unregister_context_menu};
use crate::engines::DetectedEngines;
use crate::converters::pdf_tools::{compress_pdf, get_pdf_info, images_to_pdf, merge_pdfs, rotate_pdf, split_pdf};
use crate::core::router::convert_file;
use crate::core::types::{
    human_size, ConflictPolicy, ConversionOptions, FileFormat, PdfToPptxMode, SlideAspect,
    VlmConfig,
};
use crate::engines::vlm;
use anyhow::{anyhow, Result};
use clap::{Parser, Subcommand};
use std::path::PathBuf;
use walkdir::WalkDir;

#[derive(Parser)]
#[command(
    name = "omni-convert",
    version,
    about = "OmniConvert — Ofis, PDF, Görsel ve Veri Dönüştürücü (Türkçe)"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Tek veya birden fazla dosyayı dönüştürür
    Convert {
        /// Kaynak dosya yolları
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Hedef format (pdf, pptx, docx, xlsx, png, jpg, csv, json, md, html...)
        #[arg(long, short = 't')]
        to: String,
        /// Çıktı klasörü (boşsa kaynak dosyanın yanına)
        #[arg(long, short = 'o')]
        out: Option<PathBuf>,
        /// DPI çözünürlüğü (72-600)
        #[arg(long, default_value_t = 200)]
        dpi: u32,
        /// JPG kalitesi (10-100)
        #[arg(long, default_value_t = 90)]
        quality: u8,
        /// PDF -> PPTX modu: exact | hybrid | editable
        #[arg(long, default_value = "hybrid")]
        pptx_mode: String,
        /// Slayt oranı: auto | 16:9 | 4:3
        #[arg(long, default_value = "auto")]
        aspect: String,
        /// Sayfa aralığı (ör. 1-3,5)
        #[arg(long, default_value = "")]
        pages: String,
        /// Üzerine yaz
        #[arg(long)]
        overwrite: bool,
        /// İsteğe bağlı yerel VLM (Qwen3-VL-8B / Ollama) kullan
        #[arg(long)]
        vlm: bool,
        /// Yerel VLM model adı (varsayılan: qwen3-vl:8b)
        #[arg(long, default_value = "qwen3-vl:8b")]
        vlm_model: String,
        /// Ollama uç noktası (varsayılan: http://127.0.0.1:11434)
        #[arg(long, default_value = "http://127.0.0.1:11434")]
        vlm_endpoint: String,
        /// Özel VLM istemi (ör. "Faturadan KDV ve toplamı JSON çıkar")
        #[arg(long, default_value = "")]
        vlm_prompt: String,
        /// İş bitince modeli VRAM'de tut (varsayılan: otomatik boşalt)
        #[arg(long)]
        vlm_keep_loaded: bool,
    },
    /// Bir klasördeki tüm uyumlu dosyaları toplu dönüştürür
    Batch {
        /// Kaynak klasör
        input_dir: PathBuf,
        /// Hedef format
        #[arg(long, short = 't')]
        to: String,
        /// Çıktı klasörü
        #[arg(long, short = 'o')]
        out: Option<PathBuf>,
        /// Alt klasörleri de tara
        #[arg(long, short = 'r')]
        recursive: bool,
        /// DPI
        #[arg(long, default_value_t = 200)]
        dpi: u32,
    },
    /// Birden fazla PDF dosyasını birleştirir
    MergePdf {
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        #[arg(long, short = 'o')]
        out: PathBuf,
    },
    /// PDF dosyasından seçili sayfaları ayırır
    SplitPdf {
        input: PathBuf,
        #[arg(long)]
        pages: String,
        #[arg(long, short = 'o')]
        out: PathBuf,
    },
    /// PDF sayfalarını döndürür (90, 180, 270)
    RotatePdf {
        input: PathBuf,
        #[arg(long, default_value_t = 90)]
        deg: i64,
        #[arg(long, default_value = "")]
        pages: String,
        #[arg(long, short = 'o')]
        out: PathBuf,
    },
    /// PDF dosyasını sıkıştırarak yeniden kaydeder
    CompressPdf {
        input: PathBuf,
        #[arg(long, short = 'o')]
        out: PathBuf,
    },
    /// Görselleri tek bir PDF belgesinde birleştirir
    ImagesToPdf {
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        #[arg(long, short = 'o')]
        out: PathBuf,
        #[arg(long, default_value_t = 90)]
        quality: u8,
    },
    /// Dosya veya PDF bilgisi gösterir
    Info { path: PathBuf },
    /// Sistemde algılanan dönüşüm motorlarını listeler
    Engines,
    /// İsteğe bağlı motorları tek komutla kurar (list | all | libreoffice | pandoc | ffmpeg | imagemagick | poppler | ollama | vlm_model | ocr)
    Install {
        /// Kurulacak bileşen kimliği (varsayılan: list)
        #[arg(default_value = "list")]
        target: String,
        /// VLM modeli indirilirken kullanılacak model adı
        #[arg(long, default_value = "qwen3-vl:8b")]
        model: String,
    },
    /// Windows Explorer sağ tık menüsüne ekler / kaldırır
    ContextMenu {
        #[arg(long)]
        remove: bool,
    },
    /// İsteğe bağlı yerel VLM (Ollama / Qwen3-VL-8B) durum ve VRAM yönetimi
    Vlm {
        /// Alt işlem: status | unload
        #[arg(default_value = "status")]
        action: String,
        /// Model adı
        #[arg(long, default_value = "qwen3-vl:8b")]
        model: String,
        /// Ollama uç noktası
        #[arg(long, default_value = "http://127.0.0.1:11434")]
        endpoint: String,
    },
    /// Telefon erişimi için dahili Tailscale / Wi-Fi PWA sunucusunu başlatır
    Serve {
        /// Dinlenecek TCP portu (varsayılan: 8787)
        #[arg(long)]
        port: Option<u16>,
        /// Sadece Tailscale yerine hem Tailscale hem yerel Wi-Fi'da dinle (0.0.0.0)
        #[arg(long)]
        all_interfaces: bool,
        /// Sunucu açıkken PC'nin uyku moduna geçmesine izin ver
        #[arg(long)]
        no_keep_awake: bool,
        /// Penceresiz hafif Windows Sistem Tepsisi (System Tray) arka plan modunda çalış
        #[arg(long)]
        tray: bool,
    },
}

pub fn run_cli() -> Result<()> {
    let cli = Cli::parse();
    let engines = DetectedEngines::detect();

    match cli.command {
        Commands::Convert {
            inputs,
            to,
            out,
            dpi,
            quality,
            pptx_mode,
            aspect,
            pages,
            overwrite,
            vlm: use_vlm,
            vlm_model,
            vlm_endpoint,
            vlm_prompt,
            vlm_keep_loaded,
        } => {
            let target = FileFormat::from_ext(&to)
                .ok_or_else(|| anyhow!("Bilinmeyen hedef format: {to}"))?;
            let mut opts = ConversionOptions::default();
            opts.dpi = dpi.clamp(72, 600);
            opts.jpeg_quality = quality.clamp(10, 100);
            opts.output_dir = out;
            opts.page_range = pages;
            opts.vlm = VlmConfig {
                enabled: use_vlm,
                endpoint: vlm_endpoint,
                model: vlm_model,
                unload_after_job: !vlm_keep_loaded,
                auto_fallback_ocr: true,
                custom_prompt: vlm_prompt,
                timeout_secs: 180,
            };
            opts.conflict_policy = if overwrite {
                ConflictPolicy::Overwrite
            } else {
                ConflictPolicy::Rename
            };
            opts.pdf_to_pptx_mode = match pptx_mode.to_ascii_lowercase().as_str() {
                "exact" | "image" => PdfToPptxMode::ImageExact,
                "editable" | "text" => PdfToPptxMode::EditableText,
                _ => PdfToPptxMode::HybridWithNotes,
            };
            opts.slide_aspect = match aspect.as_str() {
                "16:9" | "wide" => SlideAspect::Widescreen16x9,
                "4:3" | "std" => SlideAspect::Standard4x3,
                _ => SlideAspect::Auto,
            };

            let mut failed = 0usize;
            for input in inputs {
                match convert_file(&engines, &input, target, &opts) {
                    Ok(res) => {
                        println!(
                            "✔ {} → {} [{} · {} ms]",
                            input.display(),
                            res.outputs
                                .iter()
                                .map(|p| p.display().to_string())
                                .collect::<Vec<_>>()
                                .join(", "),
                            res.engine_used,
                            res.duration_ms
                        );
                        for note in res.notes {
                            println!("  ℹ {note}");
                        }
                    }
                    Err(err) => {
                        failed += 1;
                        eprintln!("✖ {} → HATA: {err:#}", input.display());
                    }
                }
            }
            if failed > 0 {
                return Err(anyhow!("{failed} dosya dönüştürülemedi"));
            }
            Ok(())
        }
        Commands::Batch {
            input_dir,
            to,
            out,
            recursive,
            dpi,
        } => {
            let target = FileFormat::from_ext(&to)
                .ok_or_else(|| anyhow!("Bilinmeyen hedef format: {to}"))?;
            let mut opts = ConversionOptions::default();
            opts.dpi = dpi.clamp(72, 600);
            opts.output_dir = out;

            let files: Vec<PathBuf> = if recursive {
                WalkDir::new(&input_dir)
                    .into_iter()
                    .filter_map(|e| e.ok())
                    .filter(|e| e.file_type().is_file())
                    .map(|e| e.into_path())
                    .collect()
            } else {
                std::fs::read_dir(&input_dir)?
                    .filter_map(|e| e.ok())
                    .map(|e| e.path())
                    .filter(|p| p.is_file())
                    .collect()
            };

            let mut ok_count = 0usize;
            let mut err_count = 0usize;
            for f in files {
                if let Some(src) = FileFormat::from_path(&f) {
                    if src == target {
                        continue;
                    }
                    match convert_file(&engines, &f, target, &opts) {
                        Ok(res) => {
                            ok_count += 1;
                            println!("✔ {} [{}]", f.display(), res.engine_used);
                        }
                        Err(e) => {
                            err_count += 1;
                            eprintln!("✖ {}: {e:#}", f.display());
                        }
                    }
                }
            }
            println!("Özet: {ok_count} başarılı, {err_count} hata");
            Ok(())
        }
        Commands::MergePdf { inputs, out } => {
            let refs: Vec<&std::path::Path> = inputs.iter().map(|p| p.as_path()).collect();
            merge_pdfs(&refs, &out)?;
            println!("✔ {} PDF birleştirildi → {}", refs.len(), out.display());
            Ok(())
        }
        Commands::SplitPdf { input, pages, out } => {
            let count = split_pdf(&input, &pages, &out)?;
            println!("✔ {count} sayfa çıkarıldı → {}", out.display());
            Ok(())
        }
        Commands::RotatePdf {
            input,
            deg,
            pages,
            out,
        } => {
            let count = rotate_pdf(&input, deg, &pages, &out)?;
            println!("✔ {count} sayfa {deg}° döndürüldü → {}", out.display());
            Ok(())
        }
        Commands::CompressPdf { input, out } => {
            let before = std::fs::metadata(&input).map(|m| m.len()).unwrap_or(0);
            compress_pdf(&input, &out)?;
            let after = std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0);
            println!(
                "✔ Sıkıştırıldı: {} → {} ({})",
                human_size(before),
                human_size(after),
                out.display()
            );
            Ok(())
        }
        Commands::ImagesToPdf {
            inputs,
            out,
            quality,
        } => {
            let mut opts = ConversionOptions::default();
            opts.jpeg_quality = quality.clamp(10, 100);
            let refs: Vec<&std::path::Path> = inputs.iter().map(|p| p.as_path()).collect();
            images_to_pdf(&refs, &out, &opts)?;
            println!("✔ {} görsel tek PDF yapıldı → {}", refs.len(), out.display());
            Ok(())
        }
        Commands::Info { path } => {
            let meta = std::fs::metadata(&path)?;
            println!("Dosya : {}", path.display());
            println!("Boyut : {}", human_size(meta.len()));
            if let Some(fmt) = FileFormat::from_path(&path) {
                println!("Format: {}", fmt.label_tr());
            }
            if FileFormat::from_path(&path) == Some(FileFormat::Pdf) {
                let info = get_pdf_info(&path)?;
                println!("PDF v : {}", info.version);
                println!("Sayfa : {}", info.pages);
                println!(
                    "Boyut : {:.1} x {:.1} pt",
                    info.first_page_pt.0, info.first_page_pt.1
                );
                if !info.title.is_empty() {
                    println!("Başlık: {}", info.title);
                }
                if !info.author.is_empty() {
                    println!("Yazar : {}", info.author);
                }
                println!("Şifreli: {}", if info.encrypted { "Evet" } else { "Hayır" });
            }
            Ok(())
        }
        Commands::Engines => {
            println!("=== Algılanan Dönüşüm Motorları ===");
            for (name, ok, detail) in engines.summary_rows() {
                let mark = if ok { "✔" } else { "—" };
                println!("{mark} {name:<46} {detail}");
            }
            Ok(())
        }
        Commands::Install { target, model } => {
            use crate::engines::installer::{install_engine, OPTIONAL_ENGINES};
            let t = target.to_ascii_lowercase();
            if t == "list" {
                println!("=== Kurulabilir Opsiyonel Bileşenler ===");
                for spec in OPTIONAL_ENGINES {
                    let pkg = spec.winget_id.unwrap_or("özel/manuel");
                    println!(
                        "  {:<12} {:<30} {:<9} {}",
                        spec.id, spec.display_name, spec.approx_size, pkg
                    );
                }
                println!("\nKullanım: omni-convert install all  |  omni-convert install <kimlik>");
                return Ok(());
            }
            let targets: Vec<&str> = if t == "all" {
                OPTIONAL_ENGINES
                    .iter()
                    .filter(|s| s.include_in_bulk)
                    .map(|s| s.id)
                    .collect()
            } else {
                vec![t.as_str()]
            };
            for id in targets {
                println!("==> Kuruluyor: {id}");
                match install_engine(id, Some(model.as_str()), &|line| println!("    {line}")) {
                    Ok(msg) => println!("✔ {msg}"),
                    Err(err) => eprintln!("✖ {id}: {err:#}"),
                }
            }
            Ok(())
        }
        Commands::ContextMenu { remove } => {
            if remove {
                unregister_context_menu()?;
                println!("✔ Sağ tık menüsü kaldırıldı.");
            } else {
                register_context_menu()?;
                println!("✔ Sağ tık menüsü eklendi (Explorer'da sağ tık → OmniConvert ile Dönüştür).");
            }
            Ok(())
        }
        Commands::Vlm {
            action,
            model,
            endpoint,
        } => {
            let cfg = VlmConfig {
                enabled: true,
                endpoint,
                model,
                unload_after_job: true,
                auto_fallback_ocr: true,
                custom_prompt: String::new(),
                timeout_secs: 60,
            };
            match action.to_ascii_lowercase().as_str() {
                "unload" => {
                    vlm::unload_model(&cfg)?;
                    println!("✔ {} modeli VRAM'den boşaltıldı.", cfg.model);
                }
                _ => {
                    let st = vlm::check_status(&cfg);
                    println!("Endpoint : {}", cfg.endpoint);
                    println!("Durum    : {}", if st.reachable { "Bağlı" } else { "Kapalı / Erişilemedi" });
                    if let Some(e) = st.error {
                        println!("Hata     : {e}");
                    } else {
                        println!("Modeller : {}", if st.models.is_empty() { "yok".into() } else { st.models.join(", ") });
                        println!("Hedef    : {} ({})", cfg.model, if st.model_installed { "kurulu" } else { "kurulu değil" });
                        let vram_str = if st.loaded_models.is_empty() {
                            "boş (0 model)".into()
                        } else {
                            st.loaded_models.join(", ")
                        };
                        println!("VRAM'de  : {vram_str}");
                    }
                }
            }
            Ok(())
        }
        Commands::Serve {
            port,
            all_interfaces,
            no_keep_awake,
            tray,
        } => {
            let mut app_cfg = crate::core::config::load_config();
            if let Some(p) = port {
                app_cfg.mobile.port = p;
            }
            if all_interfaces {
                app_cfg.mobile.bind_mode = crate::core::types::MobileBindMode::AllInterfaces;
            }
            if no_keep_awake {
                app_cfg.mobile.keep_awake = false;
            }
            let _ = crate::core::config::save_config(&app_cfg);

            if tray {
                return crate::server::tray::run_tray_server(app_cfg.mobile, app_cfg.vlm);
            }

            let engines = DetectedEngines::detect();
            let handle = crate::server::MobileServerHandle::start_with_mode(
                &app_cfg.mobile,
                app_cfg.vlm.clone(),
                engines,
                "cli",
            )?;
            let urls = handle.urls();
            let tok = handle.token();
            let primary = crate::server::MobileServerUrls::with_token(urls.primary_url(), &tok);

            println!("OmniConvert Mobil Sunucu (v{})", env!("CARGO_PKG_VERSION"));
            println!("Bağlandı  : {} ({})", urls.bound_addr, urls.bind_note);
            if let Some(ref ts_url) = urls.tailscale_url {
                println!("Tailscale : {ts_url}/?t={tok}");
            }
            if let Some(ref lan_url) = urls.lan_url {
                println!("Wi-Fi LAN : {lan_url}/?t={tok}");
            }
            println!("Kod       : {tok}");
            if let Some(qr) = crate::server::tailscale::render_qr_terminal(&primary) {
                println!("\n{qr}");
            }
            println!("Durdurmak için Ctrl+C tuşlarına basın...");

            loop {
                std::thread::sleep(std::time::Duration::from_secs(1));
                if !handle.is_running() {
                    break;
                }
            }
            Ok(())
        }
    }
}
