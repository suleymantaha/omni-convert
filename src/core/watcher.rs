use crate::engines::DetectedEngines;
use crate::core::router::convert_file;
use crate::core::types::{ConversionOptions, FileFormat};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use walkdir::WalkDir;

#[derive(Debug, Clone)]
pub struct WatchEvent {
    pub message: String,
    pub is_error: bool,
}

pub fn spawn_watch_folder(
    input_dir: PathBuf,
    output_dir: PathBuf,
    target: FileFormat,
    include_subfolders: bool,
    opts: ConversionOptions,
    engines: DetectedEngines,
    stop_flag: Arc<AtomicBool>,
    tx: Sender<WatchEvent>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut seen: HashSet<(PathBuf, u64, SystemTime)> = HashSet::new();
        let mut pending: HashMap<PathBuf, (u64, SystemTime)> = HashMap::new();

        // Başlangıçtaki mevcut dosyaları işlenmiş say (sadece yeni atılanları çevir)
        for p in scan_files(&input_dir, include_subfolders) {
            if let Some(sig) = file_sig(&p) {
                seen.insert((p, sig.0, sig.1));
            }
        }

        let _ = tx.send(WatchEvent {
            message: format!(
                "İzleme başladı: {} → {} ({})",
                input_dir.display(),
                output_dir.display(),
                target.ext().to_ascii_uppercase()
            ),
            is_error: false,
        });

        let mut job_opts = opts;
        job_opts.output_dir = Some(output_dir.clone());
        let _ = std::fs::create_dir_all(&output_dir);

        while !stop_flag.load(Ordering::Relaxed) {
            let files = scan_files(&input_dir, include_subfolders);
            for path in files {
                // Çıktı klasörü girdi klasörünün içindeyse döngüye girme
                if path.starts_with(&output_dir) && output_dir != input_dir {
                    continue;
                }
                let Some(fmt) = FileFormat::from_path(&path) else {
                    continue;
                };
                if fmt == target {
                    continue;
                }
                let Some((len, mtime)) = file_sig(&path) else {
                    continue;
                };
                if len == 0 || seen.contains(&(path.clone(), len, mtime)) {
                    continue;
                }
                // Dosya boyutunun kararlı olmasını bekle (kopyalama bitmeden başlama!)
                if let Some(&(prev_len, prev_mtime)) = pending.get(&path) {
                    if prev_len == len && prev_mtime == mtime {
                        pending.remove(&path);
                        seen.insert((path.clone(), len, mtime));
                        let fname = path
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("dosya")
                            .to_string();
                        match convert_file(&engines, &path, target, &job_opts) {
                            Ok(res) => {
                                let _ = tx.send(WatchEvent {
                                    message: format!(
                                        "✔ {fname} → {} ({} ms · {})",
                                        target.ext().to_ascii_uppercase(),
                                        res.duration_ms,
                                        res.engine_used
                                    ),
                                    is_error: false,
                                });
                            }
                            Err(err) => {
                                let _ = tx.send(WatchEvent {
                                    message: format!("✖ {fname}: {err:#}"),
                                    is_error: true,
                                });
                            }
                        }
                    } else {
                        pending.insert(path, (len, mtime));
                    }
                } else {
                    pending.insert(path, (len, mtime));
                }
            }
            for _ in 0..10 {
                if stop_flag.load(Ordering::Relaxed) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(120));
            }
        }

        let _ = tx.send(WatchEvent {
            message: "Klasör izleme durduruldu.".into(),
            is_error: false,
        });
    })
}

fn scan_files(dir: &PathBuf, recursive: bool) -> Vec<PathBuf> {
    if recursive {
        WalkDir::new(dir)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
            .map(|e| e.into_path())
            .collect()
    } else {
        std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.is_file())
            .collect()
    }
}

fn file_sig(path: &PathBuf) -> Option<(u64, SystemTime)> {
    let meta = std::fs::metadata(path).ok()?;
    let mtime = meta.modified().ok()?;
    Some((meta.len(), mtime))
}
