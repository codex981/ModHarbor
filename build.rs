use std::{env, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=src/Harbor.ico");
    println!("cargo:rerun-if-changed=desktop/icon.rc");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("icon.o");
    if env::var("CARGO_CFG_TARGET_ENV").unwrap() == "gnu" {
        let status = Command::new(env::var_os("WINDRES").unwrap_or_else(|| "windres".into()))
            .args(["-i", "desktop/icon.rc", "-O", "coff", "-o"])
            .arg(&out)
            .status()
            .expect("windres");
        assert!(status.success());
        println!("cargo:rustc-link-arg={}", out.display());
    }
}
