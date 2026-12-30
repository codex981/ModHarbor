//! The Windows GNU WebView2 bindings use a separate Microsoft loader DLL.
//! Run a matching pair from a fresh directory when distributing a single EXE.
#![windows_subsystem = "windows"]
use std::{
    env, fs,
    hash::{BuildHasher, RandomState},
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
};
const APP: &[u8] = include_bytes!(env!("HARBOR_BIN"));
const DLL: &[u8] = include_bytes!(env!("HARBOR_LOADER"));
struct Runtime(PathBuf);
impl Drop for Runtime {
    fn drop(&mut self) {
        for name in ["ModHarbor.exe", "WebView2Loader.dll"] {
            let _ = fs::remove_file(self.0.join(name));
        }
        let _ = fs::remove_dir(&self.0);
    }
}
fn write_new(p: &Path, data: &[u8]) -> io::Result<()> {
    fs::File::create_new(p)?.write_all(data)
}
fn run() -> io::Result<i32> {
    let nonce = RandomState::new().hash_one(std::process::id());
    let path = env::temp_dir().join(format!("ModHarbor-{nonce:016x}"));
    fs::create_dir(&path)?;
    let runtime = Runtime(path);
    let app = runtime.0.join("ModHarbor.exe");
    write_new(&runtime.0.join("WebView2Loader.dll"), DLL)?;
    write_new(&app, APP)?;
    let mut command = Command::new(app);
    command.current_dir(&runtime.0);
    if let Some(arg) = env::args()
        .nth(1)
        .filter(|s| s == "--smoke-test" || s.starts_with("--smoke-test="))
    {
        command.arg(arg);
    }
    Ok(command.status()?.code().unwrap_or(1))
}
fn main() {
    let code = run().unwrap_or_else(|e| {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn MessageBoxW(hwnd: usize, text: *const u16, caption: *const u16, flags: u32) -> i32;
        }
        let msg: Vec<_> = format!("{e}\0").encode_utf16().collect();
        let title: Vec<_> = "ModHarbor\0".encode_utf16().collect();
        unsafe {
            MessageBoxW(0, msg.as_ptr(), title.as_ptr(), 16);
        }
        1
    });
    std::process::exit(code);
}
