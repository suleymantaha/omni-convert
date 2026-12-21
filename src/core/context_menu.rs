use anyhow::{anyhow, Result};
use std::process::Command;

use crate::engines::hide_console;

const MENU_TARGETS: &[(&str, &str, &str)] = &[
    ("pdf", "PDF'ye Dönüştür", "pdf"),
    ("pptx", "PowerPoint (PPTX) Yap", "pptx"),
    ("docx", "Word (DOCX) Yap", "docx"),
    ("xlsx", "Excel (XLSX) Yap", "xlsx"),
    ("png", "PNG Görsele Çevir", "png"),
];

const ROOT_KEY: &str = r"HKCU\Software\Classes\*\shell\OmniConvert";

pub fn is_registered() -> bool {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("reg");
        hide_console(&mut cmd);
        cmd.args(["query", ROOT_KEY]);
        cmd.output().map(|o| o.status.success()).unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        false
    }
}

pub fn register_context_menu() -> Result<()> {
    #[cfg(windows)]
    {
        let exe = std::env::current_exe().map_err(|e| anyhow!("EXE yolu alınamadı: {e}"))?;
        let exe_s = exe.display().to_string();

        run_reg(&["add", ROOT_KEY, "/v", "MUIVerb", "/d", "OmniConvert ile Dönüştür", "/f"])?;
        run_reg(&["add", ROOT_KEY, "/v", "SubCommands", "/d", "", "/f"])?;
        run_reg(&["add", ROOT_KEY, "/v", "Icon", "/d", &exe_s, "/f"])?;

        let shell_root = format!(r"{ROOT_KEY}\shell");
        for (id, label, fmt) in MENU_TARGETS {
            let item_key = format!(r"{shell_root}\{id}");
            let cmd_key = format!(r"{item_key}\command");
            run_reg(&["add", &item_key, "/ve", "/d", label, "/f"])?;
            let command_str = format!(r#""{exe_s}" convert "%1" --to {fmt}"#);
            run_reg(&["add", &cmd_key, "/ve", "/d", &command_str, "/f"])?;
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        Err(anyhow!("Sağ tık menüsü yalnızca Windows'ta desteklenir"))
    }
}

pub fn unregister_context_menu() -> Result<()> {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("reg");
        hide_console(&mut cmd);
        cmd.args(["delete", ROOT_KEY, "/f"]);
        let _ = cmd.output();
        Ok(())
    }
    #[cfg(not(windows))]
    {
        Ok(())
    }
}

#[cfg(windows)]
fn run_reg(args: &[&str]) -> Result<()> {
    let mut cmd = Command::new("reg");
    hide_console(&mut cmd);
    cmd.args(args);
    let out = cmd.output().map_err(|e| anyhow!("reg çalıştırılamadı: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(anyhow!("Kayıt defteri hatası: {}", stderr.trim()));
    }
    Ok(())
}
