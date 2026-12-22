use omni_convert::ui::{cli, gui};

#[cfg(windows)]
fn maybe_detach_console() {
    extern "system" {
        fn GetConsoleProcessList(list: *mut u32, count: u32) -> u32;
        fn FreeConsole() -> i32;
    }
    unsafe {
        let mut pids = [0u32; 4];
        // Çift tıklayarak açıldıysa yalnızca bu süreç konsola bağlıdır -> siyah pencereyi hemen gizle
        if GetConsoleProcessList(pids.as_mut_ptr(), 4) == 1 {
            FreeConsole();
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 {
        #[cfg(windows)]
        if args.iter().any(|a| a == "--tray") {
            maybe_detach_console();
        }
        if let Err(err) = cli::run_cli() {
            eprintln!("HATA: {err:#}");
            std::process::exit(1);
        }
    } else {
        #[cfg(windows)]
        maybe_detach_console();

        if let Err(err) = gui::run_gui() {
            eprintln!("Arayüz başlatılamadı: {err}");
            std::process::exit(1);
        }
    }
}
