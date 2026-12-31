//! Only list recent, local ZIPs when the user explicitly opens this picker.
use crate::*;
use std::os::windows::ffi::OsStringExt;
use windows_sys::Win32::{
    System::Com::CoTaskMemFree,
    UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath},
};

pub fn downloads() -> Option<PathBuf> {
    let mut ptr = std::ptr::null_mut();
    // SHGetKnownFolderPath returns a null-terminated string owned by the caller.
    let code =
        unsafe { SHGetKnownFolderPath(&FOLDERID_Downloads, 0, std::ptr::null_mut(), &mut ptr) };
    if ptr.is_null() {
        return None;
    }
    let path = unsafe {
        let p = if code == 0 {
            let mut n = 0;
            while *ptr.add(n) != 0 {
                n += 1;
            }
            Some(PathBuf::from(std::ffi::OsString::from_wide(
                std::slice::from_raw_parts(ptr, n),
            )))
        } else {
            None
        };
        CoTaskMemFree(ptr.cast());
        p
    };
    path.filter(|p| {
        p.is_absolute()
            && !p.to_string_lossy().starts_with('\\')
            && p.ancestors().all(scan::ordinary)
    })
}

pub struct Zip {
    pub path: PathBuf,
    size: u64,
    time: SystemTime,
}
impl Zip {
    pub fn unchanged(&self) -> bool {
        scan::ordinary(&self.path)
            && self.path.metadata().is_ok_and(|m| {
                m.is_file() && m.len() == self.size && m.modified().ok() == Some(self.time)
            })
    }
    pub fn summary(&self) -> Value {
        json!({"name":filename(&self.path),"size":self.size,"time":self.time.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()})
    }
}
pub fn list(root: &Path) -> Vec<Zip> {
    let mut files: Vec<_> = dirs(root)
        .filter(|p| p.extension().is_some_and(|s| s.eq_ignore_ascii_case("zip")))
        .filter_map(|path| {
            let m = path.metadata().ok()?;
            let time = m.modified().ok()?;
            let size = m.len();
            (m.is_file()
                && size > 0
                && size <= super::remote::MAX
                && time.elapsed().ok()?.as_secs() <= 7 * 86400)
                .then_some(Zip { path, time, size })
        })
        .collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.time));
    files.truncate(25);
    files
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_local_zips_and_verify_before_opening() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        fs::write(root.join("file.ZIP"), b"sample").unwrap();
        fs::write(root.join("file.rar"), b"sample").unwrap();
        fs::write(root.join("incomplete.zip.part"), b"sample").unwrap();
        fs::create_dir(root.join("not-a-file.zip")).unwrap();
        let rows = list(root);
        assert_eq!(rows.len(), 1);
        assert!(rows[0].unchanged());
        fs::write(root.join("file.ZIP"), b"changed file").unwrap();
        assert!(!rows[0].unchanged());
    }
}
