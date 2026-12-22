use anyhow::{Context, Result};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Mutex, OnceLock};

fn active_pids() -> &'static Mutex<HashSet<u32>> {
    static PIDS: OnceLock<Mutex<HashSet<u32>>> = OnceLock::new();
    PIDS.get_or_init(|| Mutex::new(HashSet::new()))
}

/// Alt süreç PID'ini yaşam döngüsü boyunca izler; drop olduğunda listeden çıkarır.
pub struct ChildGuard {
    pid: u32,
}

impl ChildGuard {
    pub fn track(pid: u32) -> Self {
        if let Ok(mut set) = active_pids().lock() {
            set.insert(pid);
        }
        Self { pid }
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if let Ok(mut set) = active_pids().lock() {
            set.remove(&self.pid);
        }
    }
}

/// Alt süreci konsol gizli ve PID izlemeli çalıştırır; uygulama kapanınca öldürülebilir.
pub fn run_command_output(cmd: &mut Command) -> Result<Output> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let child = cmd.spawn().context("Alt süreç başlatılamadı")?;
    let _guard = ChildGuard::track(child.id());
    child.wait_with_output().context("Alt süreç çıktısı alınamadı")
}

/// İzlenen tüm aktif alt süreç ağaçlarını zorla sonlandırır.
pub fn kill_all_children() {
    let pids: Vec<u32> = match active_pids().lock() {
        Ok(mut set) => set.drain().collect(),
        Err(_) => return,
    };
    for pid in pids {
        kill_pid_tree(pid);
    }
}

#[cfg(windows)]
fn kill_pid_tree(pid: u32) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let _ = Command::new("taskkill")
        .creation_flags(CREATE_NO_WINDOW)
        .args(["/T", "/F", "/PID", &pid.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(not(windows))]
fn kill_pid_tree(pid: u32) {
    let _ = Command::new("kill")
        .args(["-9", &pid.to_string()])
        .status();
}

/// Çıktıları güvenli biçimde açar:
/// - Tek öğe varsa varsayılan uygulamada (yoksa 1 kez "Birlikte aç") açar.
/// - Birden fazla öğe varsa program spam'i yapmak yerine çıktı klasörünü bir kez açar.
pub fn open_after_batch(outputs: &[PathBuf]) {
    let Some(first) = outputs.first() else {
        return;
    };
    if outputs.len() == 1 {
        open_path_safe(first);
    } else if let Some(parent) = first.parent().filter(|p| !p.as_os_str().is_empty()) {
        open_path_safe(parent);
    } else {
        open_path_safe(first);
    }
}

/// Dosya veya klasörü bloklamadan güvenli biçimde açar.
/// Windows'ta PowerShell yerine doğrudan `explorer.exe` / Win32 `ShellExecuteW` kullanır.
pub fn open_path_safe(path: &Path) {
    let target = path.to_path_buf();
    std::thread::spawn(move || {
        open_path_impl(&target);
    });
}

#[cfg(windows)]
fn open_path_impl(path: &Path) {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::process::CommandExt;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const SW_SHOWNORMAL: i32 = 1;
    const SE_ERR_NOASSOC: isize = 31;

    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: isize,
            operation: *const u16,
            file: *const u16,
            parameters: *const u16,
            directory: *const u16,
            show_cmd: i32,
        ) -> isize;
    }

    let clean = strip_verbatim(path);
    let clean_path = Path::new(&clean);

    // Klasörlerde doğrudan Windows Gezgini aç (hiçbir zaman "Program seç" çıkmaz)
    if clean_path.is_dir() {
        let _ = Command::new("explorer.exe")
            .creation_flags(CREATE_NO_WINDOW)
            .arg(&clean)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        return;
    }

    let op: Vec<u16> = OsStr::new("open").encode_wide().chain(Some(0)).collect();
    let file: Vec<u16> = OsStr::new(&clean).encode_wide().chain(Some(0)).collect();

    let rc = unsafe {
        ShellExecuteW(
            0,
            op.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };

    // Varsayılan uygulama yoksa Windows "Bir uygulama seçin" iletişim kutusunu 1 kez göster
    if rc == SE_ERR_NOASSOC {
        let _ = Command::new("rundll32.exe")
            .creation_flags(CREATE_NO_WINDOW)
            .args(["shell32.dll,OpenAs_RunDLL", &clean])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

#[cfg(not(windows))]
fn open_path_impl(path: &Path) {
    let _ = open::that_detached(path);
}

fn strip_verbatim(path: &Path) -> String {
    let s = path.display().to_string();
    s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()
}

/// Mobil sunucu çalışırken PC'nin uyku moduna geçmesini engeller / serbest bırakır.
#[cfg(windows)]
pub fn set_keep_awake(enabled: bool) {
    const ES_CONTINUOUS: u32 = 0x8000_0000;
    const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;
    #[link(name = "kernel32")]
    extern "system" {
        fn SetThreadExecutionState(es_flags: u32) -> u32;
    }
    let flags = if enabled {
        ES_CONTINUOUS | ES_SYSTEM_REQUIRED
    } else {
        ES_CONTINUOUS
    };
    unsafe {
        let _ = SetThreadExecutionState(flags);
    }
}

#[cfg(not(windows))]
pub fn set_keep_awake(_enabled: bool) {}

const AUTOSTART_RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
const AUTOSTART_VALUE_NAME: &str = "OmniConvertTray";

/// Windows açılışında hafif sistem tepsisi arka plan servisinin otomatik başlayıp başlamadığını kontrol eder.
pub fn is_autostart_enabled() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        Command::new("reg")
            .creation_flags(CREATE_NO_WINDOW)
            .args(["query", AUTOSTART_RUN_KEY, "/v", AUTOSTART_VALUE_NAME])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Windows açılışında `omni-convert.exe serve --tray` kaydını HKCU Run altına ekler veya kaldırır (admin gerektirmez).
pub fn set_autostart_enabled(enabled: bool) -> Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        if enabled {
            let exe = std::env::current_exe().context("EXE yolu alınamadı")?;
            let val = format!(r#""{}" serve --tray"#, strip_verbatim(&exe));
            let out = Command::new("reg")
                .creation_flags(CREATE_NO_WINDOW)
                .args([
                    "add",
                    AUTOSTART_RUN_KEY,
                    "/v",
                    AUTOSTART_VALUE_NAME,
                    "/t",
                    "REG_SZ",
                    "/d",
                    &val,
                    "/f",
                ])
                .stdin(Stdio::null())
                .output()
                .context("Başlangıç kaydı yazılamadı")?;
            if !out.status.success() {
                let err = String::from_utf8_lossy(&out.stderr);
                anyhow::bail!("Kayıt defteri hatası: {}", err.trim());
            }
        } else {
            let _ = Command::new("reg")
                .creation_flags(CREATE_NO_WINDOW)
                .args(["delete", AUTOSTART_RUN_KEY, "/v", AUTOSTART_VALUE_NAME, "/f"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = enabled;
        Ok(())
    }
}

/// Masaüstü GUI penceresini mevcut süreçten bağımsız olarak başlatır (tepsi menüsü / çift tık için).
pub fn spawn_detached_gui() -> Result<()> {
    let exe = std::env::current_exe().context("EXE yolu alınamadı")?;
    let mut cmd = Command::new(exe);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    cmd.spawn().context("Masaüstü arayüzü başlatılamadı")?;
    Ok(())
}

/// Hafif arka plan tepsi servisini (`omni-convert serve --tray`) GUI'den bağımsız süreç olarak başlatır.
pub fn spawn_background_tray() -> Result<()> {
    let exe = std::env::current_exe().context("EXE yolu alınamadı")?;
    let mut cmd = Command::new(exe);
    cmd.args(["serve", "--tray"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
    }
    cmd.spawn().context("Arka plan tepsi servisi başlatılamadı")?;
    Ok(())
}

/// Metni Windows panosuna kopyalar (tepsi menüsü için).
pub fn copy_to_clipboard(text: &str) {
    #[cfg(windows)]
    {
        use std::io::Write;
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        if let Ok(mut child) = Command::new("clip.exe")
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(text.as_bytes());
            }
            let _ = child.wait();
        }
    }
    #[cfg(not(windows))]
    {
        let _ = text;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn child_guard_tracks_and_untracks_pid() {
        let fake_pid = 999_991;
        {
            let _g = ChildGuard::track(fake_pid);
            assert!(active_pids().lock().unwrap().contains(&fake_pid));
        }
        assert!(!active_pids().lock().unwrap().contains(&fake_pid));
    }

    #[test]
    fn strip_verbatim_removes_windows_prefix() {
        assert_eq!(
            strip_verbatim(Path::new(r"\\?\C:\Users\test\rapor.pptx")),
            r"C:\Users\test\rapor.pptx"
        );
    }
}
