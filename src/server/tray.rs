use crate::core::types::{MobileServerConfig, VlmConfig};
use anyhow::Result;

#[cfg(windows)]
pub fn run_tray_server(cfg: MobileServerConfig, vlm_cfg: VlmConfig) -> Result<()> {
    use crate::core::sys::{
        copy_to_clipboard, is_autostart_enabled, set_autostart_enabled, spawn_detached_gui,
    };
    use crate::engines::DetectedEngines;
    use crate::server::{MobileServerHandle, MobileServerUrls};
    use std::sync::Arc;
    use std::time::Duration;
    use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{MouseButton, TrayIconBuilder, TrayIconEvent};

    // Tekil örnek kilidi: zaten bir arka plan tepsi servisi çalışıyorsa ikinciyi açma
    let _mutex_guard = match SingleInstanceGuard::acquire("Local\\OmniConvertMobileTray") {
        Some(g) => g,
        None => return Ok(()),
    };

    let engines = DetectedEngines::detect();
    let handle = Arc::new(MobileServerHandle::start_with_mode(
        &cfg,
        vlm_cfg,
        engines,
        "tray",
    )?);

    let urls = handle.urls().clone();
    let primary_base = urls.primary_url().to_string();

    let icon = load_tray_icon()?;
    let menu = Menu::new();
    let status_item = MenuItem::new(
        format!("OmniConvert Arka Plan · {}", urls.bound_addr),
        false,
        None,
    );
    let open_gui_item = MenuItem::new("OmniConvert'i Aç", true, None);
    let copy_link_item = MenuItem::new("Mobil Giriş Linkini Kopyala", true, None);
    let open_web_item = MenuItem::new("Tarayıcıda Test Et", true, None);
    let autostart_item = CheckMenuItem::new(
        "Windows Başlangıcında Başlat",
        true,
        is_autostart_enabled(),
        None,
    );
    let quit_item = MenuItem::new("Arka Planı Durdur ve Çık", true, None);

    let _ = menu.append(&status_item);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&open_gui_item);
    let _ = menu.append(&copy_link_item);
    let _ = menu.append(&open_web_item);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&autostart_item);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&quit_item);

    let tooltip = format!("OmniConvert Arka Plan ({primary_base}) — Çift tıkla: Aç");
    let _tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip(&tooltip)
        .with_icon(icon)
        .build()?;

    let open_gui_id = open_gui_item.id().clone();
    let copy_link_id = copy_link_item.id().clone();
    let open_web_id = open_web_item.id().clone();
    let autostart_id = autostart_item.id().clone();
    let quit_id = quit_item.id().clone();

    let main_tid = unsafe { GetCurrentThreadId() };

    // Menü tıklamaları ve tepsi çift tık olayları + uzaktan /api/shutdown izleyici
    let h_events = Arc::clone(&handle);
    let base_events = primary_base.clone();
    std::thread::spawn(move || {
        let menu_rx = MenuEvent::receiver();
        let tray_rx = TrayIconEvent::receiver();
        loop {
            if !h_events.is_running() {
                unsafe {
                    let _ = PostThreadMessageW(main_tid, WM_QUIT, 0, 0);
                }
                break;
            }
            while let Ok(ev) = menu_rx.try_recv() {
                if ev.id == open_gui_id {
                    let _ = spawn_detached_gui();
                } else if ev.id == copy_link_id {
                    let full = MobileServerUrls::with_token(&base_events, &h_events.token());
                    copy_to_clipboard(&full);
                } else if ev.id == open_web_id {
                    let full = MobileServerUrls::with_token(&base_events, &h_events.token());
                    let _ = open::that_detached(&full);
                } else if ev.id == autostart_id {
                    let next = !is_autostart_enabled();
                    let _ = set_autostart_enabled(next);
                } else if ev.id == quit_id {
                    h_events.stop();
                    unsafe {
                        let _ = PostThreadMessageW(main_tid, WM_QUIT, 0, 0);
                    }
                    return;
                }
            }
            while let Ok(ev) = tray_rx.try_recv() {
                if let TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                } = ev
                {
                    let _ = spawn_detached_gui();
                }
            }
            std::thread::sleep(Duration::from_millis(120));
        }
    });

    // Olay güdümlü Win32 mesaj döngüsü (%0 CPU)
    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    handle.stop();
    crate::core::sys::kill_all_children();
    Ok(())
}

#[cfg(not(windows))]
pub fn run_tray_server(_cfg: MobileServerConfig, _vlm_cfg: VlmConfig) -> Result<()> {
    anyhow::bail!("Sistem tepsisi modu yalnızca Windows'ta desteklenir")
}

#[cfg(windows)]
fn load_tray_icon() -> Result<tray_icon::Icon> {
    const APP_ICON_PNG: &[u8] = include_bytes!("../../assets/icon.png");
    let img = image::load_from_memory(APP_ICON_PNG)?;
    let resized = img.resize_exact(32, 32, image::imageops::FilterType::Lanczos3);
    let rgba = resized.to_rgba8();
    let (w, h) = rgba.dimensions();
    Ok(tray_icon::Icon::from_rgba(rgba.into_raw(), w, h)?)
}

#[cfg(windows)]
struct SingleInstanceGuard(isize);

#[cfg(windows)]
impl SingleInstanceGuard {
    fn acquire(name: &str) -> Option<Self> {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        const ERROR_ALREADY_EXISTS: u32 = 183;
        let wide: Vec<u16> = OsStr::new(name).encode_wide().chain(Some(0)).collect();
        unsafe {
            let h = CreateMutexW(std::ptr::null(), 0, wide.as_ptr());
            if h == 0 {
                return None;
            }
            if GetLastError() == ERROR_ALREADY_EXISTS {
                CloseHandle(h);
                return None;
            }
            Some(Self(h))
        }
    }
}

#[cfg(windows)]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

#[cfg(windows)]
const WM_QUIT: u32 = 0x0012;

#[cfg(windows)]
#[repr(C)]
#[derive(Default)]
struct POINT {
    x: i32,
    y: i32,
}

#[cfg(windows)]
#[repr(C)]
#[derive(Default)]
struct MSG {
    hwnd: isize,
    message: u32,
    w_param: usize,
    l_param: isize,
    time: u32,
    pt: POINT,
}

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn GetMessageW(msg: *mut MSG, hwnd: isize, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const MSG) -> i32;
    fn DispatchMessageW(msg: *const MSG) -> isize;
    fn PostThreadMessageW(id_thread: u32, msg: u32, w_param: usize, l_param: isize) -> i32;
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentThreadId() -> u32;
    fn CreateMutexW(attrs: *const core::ffi::c_void, initial_owner: i32, name: *const u16) -> isize;
    fn GetLastError() -> u32;
    fn CloseHandle(handle: isize) -> i32;
}
