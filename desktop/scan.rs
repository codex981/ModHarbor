use crate::*;
use std::{
    io::Write,
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    net::windows::named_pipe::ServerOptions,
};
use windows_sys::Win32::{
    Foundation::*,
    Storage::FileSystem::*,
    System::{Pipes::*, Threading::*},
    UI::Shell::*,
};

pub fn ordinary(path: &Path) -> bool {
    path.symlink_metadata()
        .is_ok_and(|m| m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0)
}
pub fn known(name: &str) -> Option<(&'static str, &'static str)> {
    Some(match name {
        "rimworldwin64.exe" | "rimworldwin.exe" | "rimworldwin32.exe" => ("294100", "RimWorld"),
        "stardew valley.exe" => ("413150", "Stardew Valley"),
        "terraria.exe" => ("105600", "Terraria"),
        "projectzomboid64.exe" | "projectzomboid32.exe" => ("108600", "Project Zomboid"),
        "hollow_knight.exe" | "hollow knight.exe" => ("367520", "Hollow Knight"),
        "hollow knight silksong.exe" | "hollow_knight_silksong.exe" | "silksong.exe" => {
            ("1030300", "Hollow Knight: Silksong")
        }
        "wallpaper32.exe" | "wallpaper64.exe" => ("431960", "Wallpaper Engine"),
        _ => return None,
    })
}
fn drives() -> Vec<PathBuf> {
    (b'A'..=b'Z')
        .map(|c| format!("{}:\\", c as char))
        .filter(|p| unsafe { GetDriveTypeW(wide(p).as_ptr()) == 3 })
        .map(PathBuf::from)
        .collect()
}
fn walk(mut todo: Vec<PathBuf>, mut emit: impl FnMut(Value) -> Result<()>) -> Result<()> {
    let (mut n, mut denied) = (0, 0);
    let mut last = Instant::now();
    emit(json!({"scanned":0,"denied":0}))?;
    while let Some(path) = todo.pop() {
        if !ordinary(&path) {
            denied += 1;
            continue;
        }
        let (mut exe, mut mods, mut hint, mut found) = (false, false, false, None);
        n += 1;
        match path.read_dir() {
            Err(_) => denied += 1,
            Ok(entries) => {
                for entry in entries.flatten() {
                    let Ok(meta) = entry.metadata() else { continue };
                    if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                        continue;
                    }
                    let name = entry.file_name().to_string_lossy().to_lowercase();
                    if meta.is_dir() {
                        if matches!(
                            name.as_str(),
                            "windows"
                                | "$recycle.bin"
                                | "system volume information"
                                | ".git"
                                | "node_modules"
                                | ".modharbor-backups"
                                | "winsxs"
                                | "softwaredistribution"
                                | "workshop"
                                | "appdata"
                                | "programdata"
                        ) {
                            continue;
                        }
                        mods |= matches!(name.as_str(), "mod" | "mods" | "bepinex" | "addons");
                        todo.push(entry.path());
                    } else if name.ends_with(".exe") {
                        exe = true;
                        found = found.or(known(&name));
                    } else if name == "steam_appid.txt" && meta.len() < 40 {
                        hint = true
                    }
                }
            }
        }
        let mut event = json!({"scanned":n,"denied":denied});
        if exe {
            let (mut id, name) = found
                .map(|(id, name)| (id.to_owned(), name.to_owned()))
                .unwrap_or_else(|| (String::new(), filename(&path)));
            if id.is_empty() && hint {
                // Never follow a file symlink in an elevated worker. Only an App ID may leave the process.
                if let Ok(f) = fs::OpenOptions::new()
                    .read(true)
                    .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
                    .open(path.join("steam_appid.txt"))
                {
                    use std::io::Read;
                    let mut buf = String::new();
                    if f.take(40).read_to_string(&mut buf).is_ok()
                        && app_id(buf.trim())
                        && buf.trim() != "480"
                    {
                        id = buf.trim().to_string()
                    }
                }
            }
            if id.is_empty() && mods {
                id = "candidate".into()
            }
            if !id.is_empty() {
                event["id"] = json!(id);
                event["name"] = json!(name);
                event["path"] = json!(path);
            }
        }
        if !event["id"].is_null() || last.elapsed() >= Duration::from_millis(250) {
            emit(event)?;
            last = Instant::now();
        }
    }
    emit(json!({"scanned":n,"denied":denied,"done":true}))
}
fn pipe_name(nonce: &str) -> String {
    format!(r"\\.\pipe\ModHarbor.Rust.{nonce}")
}
pub fn worker(nonce: &str, probe: bool) -> Result<()> {
    ensure!(nonce.len() == 32 && nonce.bytes().all(|b| b.is_ascii_hexdigit()));
    let mut pipe = fs::OpenOptions::new()
        .write(true)
        .security_qos_flags(SECURITY_IDENTIFICATION)
        .open(pipe_name(nonce))?;
    if probe {
        writeln!(pipe, "{}", json!({"scanned":1,"denied":0,"done":true}))?;
        return Ok(());
    }
    walk(drives(), |v| {
        writeln!(pipe, "{v}")?;
        Ok(())
    })
}
struct Process(isize);
impl Drop for Process {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0 as HANDLE);
        }
    }
}
fn launch(nonce: &str, admin: bool, probe: bool) -> Result<Process> {
    let exe = wide(&std::env::current_exe()?.to_string_lossy());
    let mode = if probe {
        "--pipe-probe"
    } else {
        "--read-game-folders"
    };
    let arg = wide(&format!("{mode} {nonce}"));
    let verb = wide(if admin { "runas" } else { "open" });
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
        info.lpVerb = verb.as_ptr();
        info.lpFile = exe.as_ptr();
        info.lpParameters = arg.as_ptr();
        if ShellExecuteExW(&mut info) == 0 {
            let code = GetLastError();
            if code == 1223 {
                bail!("@5")
            }
            bail!("@6:{code}")
        }
        ensure!(!info.hProcess.is_null(), "@6");
        Ok(Process(info.hProcess as isize))
    }
}
// The normal process owns the read end before UAC. Only its exact child may stream results.
// The child gets a random pipe suffix, never a destination, executable, profile or search path.
async fn isolated(
    admin: bool,
    probe: bool,
    mut emit: impl FnMut(Value) -> Result<()>,
) -> Result<()> {
    let nonce = unique();
    let pipe = ServerOptions::new()
        .first_pipe_instance(true)
        .access_outbound(false)
        .reject_remote_clients(true)
        .create(pipe_name(&nonce))?;
    let process = tokio::task::spawn_blocking(move || launch(&nonce, admin, probe)).await??;
    let pid = unsafe { GetProcessId(process.0 as HANDLE) };
    let mut peer = 0;
    tokio::time::timeout(Duration::from_secs(20), pipe.connect())
        .await
        .map_err(|_| anyhow!("@6"))??;
    ensure!(
        pid != 0
            && unsafe { GetNamedPipeClientProcessId(pipe.as_raw_handle(), &mut peer) } != 0
            && peer == pid,
        "@6"
    );
    let mut lines = BufReader::new(pipe).lines();
    // Cancellation closes the read end and the next write stops the worker.
    while let Some(line) = tokio::time::timeout(Duration::from_secs(60), lines.next_line())
        .await
        .map_err(|_| anyhow!("@7"))??
    {
        let tick: Value = serde_json::from_str(&line)?;
        let done = flag(&tick, "done");
        emit(tick)?;
        if done {
            return Ok(());
        }
    }
    bail!("@7")
}
#[derive(Default)]
struct Groups {
    hits: Vec<Value>,
    seen: HashSet<String>,
}
fn normalized(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}
impl Groups {
    fn add(&mut self, tick: Value, games: &Value) {
        let (id, path) = (s(&tick, "id"), s(&tick, "path"));
        if !(app_id(id) || id == "candidate")
            || !Path::new(path).is_absolute()
            || path.starts_with('\\')
            || !self.seen.insert(path.to_lowercase())
        {
            return;
        }
        let mut name = s(&tick, "name");
        if !s(&games[id], "name").is_empty() {
            name = s(&games[id], "name");
        }
        let place = json!({"key":unique(),"path":path});
        if let Some(group) = self.hits.iter_mut().find(|g| {
            let other = s(g, "id");
            if id != "candidate" && other != "candidate" {
                id == other
            } else {
                normalized(s(g, "name")) == normalized(name)
            }
        }) {
            if id != "candidate" {
                group["id"] = json!(id);
                group["name"] = json!(name)
            }
            group["locations"].as_array_mut().unwrap().push(place);
        } else {
            self.hits
                .push(json!({"id":id,"name":name,"locations":[place]}))
        }
    }
}
pub async fn probe() -> Result<()> {
    let mut ok = false;
    isolated(false, true, |tick| {
        ok = num(&tick, "scanned") == 1;
        Ok(())
    })
    .await?;
    ensure!(ok);
    Ok(())
}
pub async fn run(app: &Arc<App>, admin: bool) -> Result<Value> {
    let cancel = Arc::new(tokio::sync::Notify::new());
    let games = {
        let mut st = app.lock();
        ensure!(st.scan.is_none(), "الفحص جارٍ بالفعل.");
        st.scan = Some(cancel.clone());
        st.db["games"].clone()
    };
    let mut groups = Groups::default();
    let result = tokio::select! {
        _=cancel.notified()=>Err(anyhow!("أُلغي الفحص")),
        r=isolated(admin,false,|tick|{
            app.send(json!({"scanTick":{"scanned":tick["scanned"],"denied":tick["denied"]}}));
            groups.add(tick,&games);Ok(())
        })=>r
    };
    let mut st = app.lock();
    st.scan = None;
    if let Err(error) = result {
        if let Some(io) = error.downcast_ref::<std::io::Error>() {
            bail!("@6:{}", io.raw_os_error().unwrap_or(0))
        }
        return Err(error);
    }
    groups.hits.sort_by_key(|g| s(g, "name").to_lowercase());
    st.detected = json!(groups.hits);
    Ok(st.detected.clone())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn group_known_and_anonymous() {
        let d = tempfile::tempdir().unwrap();
        let mut groups = Groups::default();
        for i in ["A", "B"] {
            for game in ["RimWorld", "Demo"] {
                let p = d.path().join(i).join(game);
                fs::create_dir_all(p.join("Mods")).unwrap();
                fs::write(
                    p.join(if game == "Demo" {
                        "demo.exe"
                    } else {
                        "RimWorldWin64.exe"
                    }),
                    [],
                )
                .unwrap();
            }
        }
        walk(vec![d.path().into(), d.path().into()], |v| {
            groups.add(v, &json!({}));
            Ok(())
        })
        .unwrap();
        assert_eq!(groups.hits.len(), 2);
        assert!(groups.hits.iter().all(|g| arr(&g["locations"]).len() == 2));
    }
    #[test]
    fn invalid_worker_arguments() {
        assert!(worker("../file", false).is_err());
    }
}
