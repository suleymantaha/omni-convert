use crate::core::config::app_data_dir;
use crate::core::router::convert_file;
use crate::core::types::{
    human_size, ConflictPolicy, ConversionOptions, FileFormat, PdfToPptxMode, SlideAspect,
    VlmConfig,
};
use crate::engines::DetectedEngines;
use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MobileJobStatus {
    Queued,
    Running,
    Done,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MobileJob {
    pub id: String,
    pub input_name: String,
    pub input_size: String,
    pub target_format: String,
    pub use_vlm: bool,
    pub status: MobileJobStatus,
    pub engine_used: Option<String>,
    pub duration_ms: Option<u128>,
    pub output_name: Option<String>,
    pub output_size: Option<String>,
    pub output_count: usize,
    pub error: Option<String>,
    pub created_at: String,
    #[serde(skip)]
    pub job_dir: PathBuf,
    #[serde(skip)]
    pub download_path: Option<PathBuf>,
}

pub struct JobRequest {
    pub id: String,
    pub input_path: PathBuf,
    pub target: FileFormat,
    pub options: ConversionOptions,
}

pub struct MobileJobStore {
    jobs: Arc<Mutex<VecDeque<MobileJob>>>,
    tx: Mutex<Option<Sender<JobRequest>>>,
    root_dir: PathBuf,
}

impl MobileJobStore {
    pub fn new(
        engines: DetectedEngines,
        stop_flag: Arc<AtomicBool>,
        ttl_hours: u64,
        always_keep_awake: bool,
    ) -> Arc<Self> {
        let root_dir = app_data_dir().join("mobile_jobs");
        let _ = std::fs::create_dir_all(&root_dir);
        cleanup_old_dirs(&root_dir, ttl_hours);

        let jobs = Arc::new(Mutex::new(VecDeque::<MobileJob>::new()));
        let (tx, rx) = mpsc::channel::<JobRequest>();

        let worker_jobs = Arc::clone(&jobs);
        let worker_stop = Arc::clone(&stop_flag);
        std::thread::spawn(move || {
            while let Ok(req) = rx.recv() {
                if worker_stop.load(Ordering::Relaxed) {
                    break;
                }
                // İş çalışırken PC'nin uyku moduna geçmesini her durumda engelle
                crate::core::sys::set_keep_awake(true);
                set_status(&worker_jobs, &req.id, |j| {
                    j.status = MobileJobStatus::Running;
                });

                let res = convert_file(&engines, &req.input_path, req.target, &req.options);
                match res {
                    Ok(cr) => {
                        let out_dir = req.input_path.parent().unwrap_or_else(|| Path::new("."));
                        let prepared = prepare_download_artifact(&cr.outputs, out_dir, &req.id);
                        match prepared {
                            Ok((dl_path, dl_name, dl_size)) => {
                                set_status(&worker_jobs, &req.id, |j| {
                                    j.status = MobileJobStatus::Done;
                                    j.engine_used = Some(cr.engine_used.clone());
                                    j.duration_ms = Some(cr.duration_ms);
                                    j.output_name = Some(dl_name);
                                    j.output_size = Some(human_size(dl_size));
                                    j.output_count = cr.outputs.len();
                                    j.download_path = Some(dl_path);
                                });
                            }
                            Err(err) => {
                                set_status(&worker_jobs, &req.id, |j| {
                                    j.status = MobileJobStatus::Failed;
                                    j.error = Some(format!("Çıktı paketlenemedi: {err}"));
                                });
                            }
                        }
                    }
                    Err(err) => {
                        set_status(&worker_jobs, &req.id, |j| {
                            j.status = MobileJobStatus::Failed;
                            j.error = Some(format!("{err:#}"));
                        });
                    }
                }

                // Kuyrukta başka bekleyen iş yoksa ve sürekli uyanık tutma kapalıysa uykuyu serbest bırak
                if !always_keep_awake {
                    let has_more = worker_jobs
                        .lock()
                        .map(|list| {
                            list.iter().any(|j| {
                                matches!(j.status, MobileJobStatus::Queued | MobileJobStatus::Running)
                            })
                        })
                        .unwrap_or(false);
                    if !has_more {
                        crate::core::sys::set_keep_awake(false);
                    }
                }
            }
        });

        Arc::new(Self {
            jobs,
            tx: Mutex::new(Some(tx)),
            root_dir,
        })
    }

    pub fn enqueue(
        &self,
        file_name: &str,
        bytes: &[u8],
        target: FileFormat,
        use_vlm: bool,
        dpi: u32,
        pptx_mode: PdfToPptxMode,
        vlm_prompt: String,
        base_vlm: &VlmConfig,
    ) -> Result<MobileJob> {
        let id = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        let job_dir = self.root_dir.join(&id);
        let out_dir = job_dir.join("out");
        std::fs::create_dir_all(&out_dir).context("Mobil iş klasörü oluşturulamadı")?;

        let input_path = job_dir.join(file_name);
        std::fs::write(&input_path, bytes).context("Yüklenen dosya kaydedilemedi")?;

        let mut vlm_cfg = base_vlm.clone();
        vlm_cfg.enabled = use_vlm;
        if !vlm_prompt.trim().is_empty() {
            vlm_cfg.custom_prompt = vlm_prompt;
        }

        let opts = ConversionOptions {
            output_dir: Some(out_dir),
            conflict_policy: ConflictPolicy::Overwrite,
            dpi: dpi.clamp(72, 400),
            pdf_to_pptx_mode: pptx_mode,
            slide_aspect: SlideAspect::Auto,
            open_after: false,
            vlm: vlm_cfg,
            ..ConversionOptions::default()
        };

        let job = MobileJob {
            id: id.clone(),
            input_name: file_name.to_string(),
            input_size: human_size(bytes.len() as u64),
            target_format: target.ext().to_ascii_uppercase(),
            use_vlm,
            status: MobileJobStatus::Queued,
            engine_used: None,
            duration_ms: None,
            output_name: None,
            output_size: None,
            output_count: 0,
            error: None,
            created_at: chrono::Local::now().format("%H:%M:%S").to_string(),
            job_dir,
            download_path: None,
        };

        if let Ok(mut list) = self.jobs.lock() {
            list.push_front(job.clone());
            while list.len() > 80 {
                if let Some(old) = list.pop_back() {
                    let _ = std::fs::remove_dir_all(&old.job_dir);
                }
            }
        }

        let sender = self
            .tx
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .ok_or_else(|| anyhow!("İş kuyruğu kapalı"))?;
        sender
            .send(JobRequest {
                id,
                input_path,
                target,
                options: opts,
            })
            .map_err(|_| anyhow!("İş kuyruğuna eklenemedi"))?;

        Ok(job)
    }

    pub fn list(&self) -> Vec<MobileJob> {
        self.jobs
            .lock()
            .map(|g| g.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn get(&self, id: &str) -> Option<MobileJob> {
        self.jobs
            .lock()
            .ok()?
            .iter()
            .find(|j| j.id == id)
            .cloned()
    }

    pub fn delete(&self, id: &str) -> bool {
        if let Ok(mut list) = self.jobs.lock() {
            if let Some(pos) = list.iter().position(|j| j.id == id) {
                if let Some(job) = list.remove(pos) {
                    let _ = std::fs::remove_dir_all(&job.job_dir);
                    return true;
                }
            }
        }
        false
    }

    pub fn clear_all(&self) {
        if let Ok(mut list) = self.jobs.lock() {
            for job in list.drain(..) {
                let _ = std::fs::remove_dir_all(&job.job_dir);
            }
        }
        cleanup_old_dirs(&self.root_dir, 0);
    }

    pub fn shutdown(&self) {
        if let Ok(mut tx) = self.tx.lock() {
            *tx = None;
        }
    }

    pub fn root_dir(&self) -> &Path {
        &self.root_dir
    }
}

fn set_status<F>(jobs: &Arc<Mutex<VecDeque<MobileJob>>>, id: &str, f: F)
where
    F: FnOnce(&mut MobileJob),
{
    if let Ok(mut list) = jobs.lock() {
        if let Some(job) = list.iter_mut().find(|j| j.id == id) {
            f(job);
        }
    }
}

fn prepare_download_artifact(
    outputs: &[PathBuf],
    job_dir: &Path,
    job_id: &str,
) -> Result<(PathBuf, String, u64)> {
    let first = outputs
        .first()
        .ok_or_else(|| anyhow!("Çıktı dosyası üretilmedi"))?;
    if outputs.len() == 1 {
        let name = first
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("cikti")
            .to_string();
        let size = std::fs::metadata(first).map(|m| m.len()).unwrap_or(0);
        return Ok((first.clone(), name, size));
    }

    // Çoklu çıktı (ör. PDF -> PNG sayfaları) tek ZIP paketine konur
    let zip_name = format!("omniconvert_{job_id}.zip");
    let zip_path = job_dir.join(&zip_name);
    let file = File::create(&zip_path)?;
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for p in outputs {
        if let Ok(data) = std::fs::read(p) {
            let entry = p
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("dosya");
            zip.start_file(entry, opts)?;
            zip.write_all(&data)?;
        }
    }
    zip.finish()?;
    let size = std::fs::metadata(&zip_path).map(|m| m.len()).unwrap_or(0);
    Ok((zip_path, zip_name, size))
}

fn cleanup_old_dirs(root: &Path, ttl_hours: u64) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let max_age = Duration::from_secs(ttl_hours.saturating_mul(3600));
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let expired = ttl_hours == 0
            || entry
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| now.duration_since(t).ok())
                .map(|age| age >= max_age)
                .unwrap_or(false);
        if expired {
            let _ = std::fs::remove_dir_all(&path);
        }
    }
}
