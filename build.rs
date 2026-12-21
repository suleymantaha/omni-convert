use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=assets/icon.rc");

    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
        let obj_path = out_dir.join("icon_res.o");
        let status = Command::new("windres")
            .args([
                "assets/icon.rc",
                "-O",
                "coff",
                "-o",
                obj_path.to_str().unwrap(),
            ])
            .status();

        if let Ok(st) = status {
            if st.success() {
                println!("cargo:rustc-link-arg-bin=omni-convert={}", obj_path.display());
            } else {
                println!("cargo:warning=windres basarisiz oldu, exe ikonu gomulmedi");
            }
        }
    }
}
