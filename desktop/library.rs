use crate::*;
use regex::Regex;
use std::sync::LazyLock;
use winreg::{RegKey, enums::*};

pub fn bounded(path: &Path, max: u64) -> Option<String> {
    use std::io::Read;
    if !scan::ordinary(path) || path.metadata().ok()?.len() > max {
        return None;
    }
    let mut out = String::new();
    fs::File::open(path)
        .ok()?
        .take(max + 1)
        .read_to_string(&mut out)
        .ok()?;
    (out.len() <= max as usize).then_some(out)
}
pub fn dirs(path: &Path) -> impl Iterator<Item = PathBuf> {
    path.read_dir()
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| scan::ordinary(p))
}
fn local_dir(path: &Path) -> bool {
    path.is_absolute()
        && !path.to_string_lossy().starts_with('\\')
        && path.is_dir()
        && scan::ordinary(path)
}
pub fn valid_root(path: &Path, home: &Path) -> Result<()> {
    let normalized = path.to_string_lossy().replace('/', "\\").to_lowercase();
    ensure!(
        path.is_absolute()
            && path.parent().is_some()
            && !normalized.starts_with('\\')
            && !normalized.contains(r"\steamapps\workshop\")
            && !normalized.ends_with(r"\steamapps\workshop")
            && !normalized.contains(r"\..\")
            && !normalized.contains(r"\..")
            && !normalized[2..].contains(':'),
        "اختر مجلدًا محليًا مخصصًا للمودات."
    );
    let base = home.to_string_lossy().to_lowercase();
    ensure!(
        normalized != base
            && (!normalized.starts_with(&(base.clone() + r"\"))
                || normalized.starts_with(&(base + r"\mods\"))),
        "اختر مجلدًا محليًا مخصصًا للمودات."
    );
    for p in path.ancestors() {
        if p.symlink_metadata().is_ok() {
            ensure!(
                scan::ordinary(p) && p.is_dir(),
                "اختر مجلدًا عاديًا دون روابط رمزية."
            )
        }
    }
    Ok(())
}
pub fn steam_root() -> Option<PathBuf> {
    for (hive, key, value) in [
        (HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath"),
        (
            HKEY_LOCAL_MACHINE,
            r"Software\WOW6432Node\Valve\Steam",
            "InstallPath",
        ),
    ] {
        if let Ok(p) = RegKey::predef(hive)
            .open_subkey(key)
            .and_then(|k| k.get_value::<String, _>(value))
        {
            let dir = PathBuf::from(p.replace('/', "\\"));
            if local_dir(&dir) {
                return Some(dir);
            }
        }
    }
    None
}
static KV: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""([^"]+)"\s*"([^"]*)""#).unwrap());
fn fields(raw: &str) -> HashMap<String, String> {
    KV.captures_iter(raw)
        .map(|c| (c[1].to_ascii_lowercase(), c[2].replace(r"\\", r"\")))
        .collect()
}
fn acf(raw: &str) -> HashMap<String, Value> {
    static ROW: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#""(\d+)"\s*\{([^{}]+)\}"#).unwrap());
    let mut out = HashMap::new();
    let Some((_, part)) = raw.split_once("\"WorkshopItemsInstalled\"") else {
        return out;
    };
    for c in ROW.captures_iter(
        part.split("\"WorkshopItemDetails\"")
            .next()
            .unwrap_or_default(),
    ) {
        let props = fields(&c[2]);
        let val = |k: &str| props.get(k).cloned().unwrap_or_default();
        out.insert(c[1].to_owned(),json!({"time":val("timeupdated").parse::<u64>().unwrap_or(0),"size":val("size").parse::<u64>().unwrap_or(0),"manifest":val("manifest")}));
    }
    out
}
pub fn resolve(app: &str, path: &Path) -> PathBuf {
    if matches!(
        filename(path).to_lowercase().as_str(),
        "mods" | "mod" | "plugins" | "addons" | "~mods"
    ) {
        return path.into();
    }
    if app == "367520" {
        for folder in ["hollow_knight_Data", "Hollow Knight_Data"] {
            if local_dir(&path.join(folder).join("Managed")) {
                return path.join(folder).join("Managed/Mods");
            }
        }
    }
    if app == "1030300"
        && (local_dir(&path.join("BepInEx/core"))
            || [
                "Hollow Knight Silksong_Data",
                "Silksong_Data",
                "hollow_knight_silksong_Data",
            ]
            .iter()
            .any(|p| local_dir(&path.join(p))))
    {
        return path.join("BepInEx/plugins");
    }
    let rim = |p: &Path| {
        [
            "RimWorldWin64.exe",
            "RimWorldWin.exe",
            "RimWorldWin32.exe",
            "RimWorldWin64_Data",
            "Data/Core/About",
        ]
        .iter()
        .any(|n| p.join(n).exists())
    };
    if app == "294100" {
        if rim(path) {
            return path.join("Mods");
        }
        if rim(&path.join("RimWorld")) {
            return path.join("RimWorld/Mods");
        }
    }
    if app == "413150" && path.join("Stardew Valley.exe").is_file() {
        return path.join("Mods");
    }
    if dirs(path).any(|p| filename(&p).to_lowercase().ends_with(".exe")) {
        for dir in [
            "Mods",
            "Mod",
            "BepInEx/plugins",
            "Content/Paks/~mods",
            "addons",
            "Custom/Mods",
        ] {
            let p = path.join(dir.replace('/', "\\"));
            if local_dir(&p) {
                return p;
            }
        }
    }
    path.into()
}
pub fn new_game(id: &str, name: &str) -> Value {
    json!({"id":id,"name":name,"folder":"","gameVersion":"","detected":false})
}
pub fn game(db: &mut Value, id: &str, name: &str) {
    if !app_id(id) {
        return;
    }
    if db["games"][id].is_null() {
        db["games"][id] = new_game(id, name);
    } else if !name.is_empty() && s(&db["games"][id], "name").starts_with("Steam #") {
        db["games"][id]["name"] = json!(name)
    }
}
fn steam_title(dir: &Path, old: &Value, id: &str) -> String {
    let title = s(&old["local"], "title");
    if !title.is_empty() && !title.starts_with("Workshop #") {
        return title.to_string();
    }
    bounded(&dir.join("project.json"), 524288)
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| {
            v["title"]
                .as_str()
                .filter(|t| t.len() < 600)
                .map(str::to_owned)
        })
        .unwrap_or_else(|| format!("Workshop #{id}"))
}
impl State {
    pub fn destination(&self, id: &str) -> PathBuf {
        let folder = s(&self.db["games"][id], "folder");
        if folder.is_empty() {
            self.home.join("Mods").join(id)
        } else {
            PathBuf::from(folder)
        }
    }
    pub fn destinations(&self) -> Value {
        let mut out = json!({});
        for id in obj(&self.db["games"]).keys().filter(|i| app_id(i)) {
            let p = self.destination(id);
            let exists = local_dir(&p) && valid_root(&p, &self.home).is_ok();
            let configured = !s(&self.db["games"][id], "folder").is_empty();
            out[id] = json!({"workshopManaged":self.workshop_apps.contains(id),"exists":exists,"chosen":configured||arr(&self.db["defaultPaths"]).contains(&json!(id)),"path":if exists||configured{json!(p)}else{Value::Null},"planned":p});
        }
        out
    }
    pub fn verified(&self) -> Value {
        let mut out = json!({});
        for (id, locations) in &self.workshops {
            out[id] = json!(
                locations
                    .iter()
                    .filter(|p| local_dir(p))
                    .collect::<Vec<_>>()
            );
        }
        out
    }
    pub fn suggest(&mut self, id: &str, name: &str, folder: PathBuf) {
        if valid_root(&folder, &self.home).is_err() {
            return;
        }
        game(&mut self.db, id, name);
        self.suggested[id] = json!(folder);
        // Discovery proposes a path. Only an explicit selection changes the install root.
    }
    pub fn inspect(&mut self, p: &Path) {
        if !local_dir(p) {
            return;
        }
        for file in dirs(p) {
            if let Some((id, name)) = scan::known(&filename(&file).to_lowercase()) {
                game(&mut self.db, id, name);
                self.game_roots
                    .entry(id.into())
                    .or_insert_with(|| p.to_path_buf());
                let dest = resolve(id, p);
                if dest != p {
                    self.suggest(id, name, dest)
                }
                if id == "294100" && s(&self.db["games"][id], "gameVersion").is_empty() {
                    if let Some(ver) = bounded(&p.join("Version.txt"), 4096)
                        .and_then(|v| v.split_whitespace().next().map(str::to_owned))
                    {
                        if ver.chars().all(|c| c.is_ascii_digit() || c == '.') {
                            self.db["games"][id]["gameVersion"] = json!(ver)
                        }
                    }
                }
            }
        }
    }
    pub fn discover(&mut self) {
        let user = PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default());
        let docs = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Shell Folders")
            .and_then(|k| k.get_value::<String, _>("Personal"))
            .map(PathBuf::from)
            .unwrap_or(user.join("Documents"));
        for (id, name, path, mods) in [
            (
                "227300",
                "Euro Truck Simulator 2",
                docs.join("Euro Truck Simulator 2"),
                "mod",
            ),
            (
                "270880",
                "American Truck Simulator",
                docs.join("American Truck Simulator"),
                "mod",
            ),
            (
                "1222670",
                "The Sims 4",
                docs.join(r"Electronic Arts\The Sims 4"),
                "Mods",
            ),
            (
                "394360",
                "Hearts of Iron IV",
                docs.join(r"Paradox Interactive\Hearts of Iron IV"),
                "mod",
            ),
            (
                "105600",
                "Terraria",
                docs.join(r"My Games\Terraria\tModLoader"),
                "Mods",
            ),
            ("108600", "Project Zomboid", user.join("Zomboid"), "mods"),
            (
                "427520",
                "Factorio",
                PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("Factorio"),
                "mods",
            ),
        ] {
            if local_dir(&path) {
                self.suggest(id, name, path.join(mods))
            }
        }
        for key in ["ProgramFiles", "ProgramFiles(x86)", "SystemDrive"] {
            if let Ok(root) = std::env::var(key) {
                for name in ["RimWorld", "Stardew Valley", "Terraria", "Project Zomboid"] {
                    if key == "SystemDrive" {
                        for base in ["Games", "GOG Games"] {
                            self.inspect(&PathBuf::from(format!(r"{root}\{base}\{name}")))
                        }
                    } else {
                        self.inspect(&Path::new(&root).join(name))
                    }
                }
            }
        }
    }
    pub fn detect(&mut self, steam: &Path) {
        self.subscriptions.clear();
        self.workshops.clear();
        self.workshop_apps.clear();
        self.game_roots.clear();
        self.covers.clear();
        let mut libs = vec![steam.to_owned()];
        let vdf = bounded(&steam.join("steamapps/libraryfolders.vdf"), 4194304).unwrap_or_default();
        for c in KV.captures_iter(&vdf) {
            if !c[1].eq_ignore_ascii_case("path") && !c[1].bytes().all(|b| b.is_ascii_digit()) {
                continue;
            }
            let dir = PathBuf::from(c[2].replace(r"\\", r"\").replace('/', "\\"));
            if local_dir(&dir)
                && !libs.iter().any(|p| {
                    p.to_string_lossy().to_lowercase() == dir.to_string_lossy().to_lowercase()
                })
            {
                libs.push(dir)
            }
        }
        let apps: Vec<_> = libs
            .iter()
            .map(|l| l.join("steamapps"))
            .filter(|p| local_dir(p))
            .collect();
        for base in &apps {
            for file in dirs(base) {
                let name = filename(&file);
                if !name.starts_with("appmanifest_") || !name.ends_with(".acf") {
                    continue;
                }
                let data = fields(&bounded(&file, 4194304).unwrap_or_default());
                let (Some(id), Some(title)) = (data.get("appid"), data.get("name")) else {
                    continue;
                };
                if !app_id(id) || id == "228980" || title.is_empty() {
                    continue;
                }
                game(&mut self.db, id, title);
                self.db["games"][id]["detected"] = json!(true);
                if let Some(install) = data.get("installdir").filter(|s| safe_name(s)) {
                    let path = base.join("common").join(install);
                    if local_dir(&path) {
                        self.game_roots.insert(id.clone(), path.clone());
                        // Wallpaper Engine uses Workshop before the first subscription creates content/.
                        if id == "431960" {
                            self.workshop_apps.insert(id.clone());
                        }
                        self.inspect(&path);
                        let suggested = resolve(id, &path);
                        if suggested != path {
                            self.suggest(id, title, suggested)
                        }
                    }
                }
                let cache = steam.join("appcache/librarycache").join(id);
                if let Some(art) = std::iter::once(cache.clone())
                    .chain(dirs(&cache))
                    .map(|p| p.join("library_hero.jpg"))
                    .find(|p| scan::ordinary(p) && p.is_file())
                {
                    self.covers.insert(id.clone(), art);
                }
            }
        }
        // Workshop can live on a different drive from appmanifest_<id>.acf.
        for base in &apps {
            let workshop = base.join("workshop");
            for manifest in dirs(&workshop).filter(|file| file.is_file()) {
                let name = filename(&manifest);
                if let Some(id) = name
                    .strip_prefix("appworkshop_")
                    .and_then(|x| x.strip_suffix(".acf"))
                    .filter(|id| app_id(id))
                {
                    self.workshop_apps.insert(id.to_owned());
                }
            }
            for root in dirs(&workshop.join("content")) {
                let app = filename(&root);
                if !app_id(&app) || !local_dir(&root) {
                    continue;
                }
                let installed = acf(&bounded(
                    &workshop.join(format!("appworkshop_{app}.acf")),
                    32 * 1024 * 1024,
                )
                .unwrap_or_default());
                let paths = self.workshops.entry(app.clone()).or_default();
                if paths.iter().any(|p| {
                    p.to_string_lossy()
                        .eq_ignore_ascii_case(&root.to_string_lossy())
                }) {
                    continue;
                }
                paths.push(root.clone());
                for dir in dirs(&root) {
                    let id = filename(&dir);
                    if !valid(&id) || !local_dir(&dir) {
                        continue;
                    }
                    let Some(info) = installed.get(&id) else {
                        continue;
                    };
                    game(&mut self.db, &app, &format!("Steam #{app}"));
                    let old = &self.db["mods"][&id];
                    let mut item = info.clone();
                    item["id"] = json!(id);
                    item["app"] = json!(app);
                    item["title"] = json!(steam_title(&dir, old, &id));
                    item["image"] = json!(s(&old["local"], "image"));
                    crate::files::decorate(&dir, &mut item);
                    let row = json!({"local":item,"path":dir,"source":"steam","dismissed":flag(old,"dismissed")&&old["path"]==json!(dir),"added":old["added"].as_u64().unwrap_or_else(now),"online":old["online"],"checked":old["checked"]});
                    if !files::present(&row) {
                        continue;
                    }
                    if self
                        .subscriptions
                        .get(&id)
                        .is_some_and(|prev| num(&prev["local"], "time") >= num(info, "time"))
                    {
                        continue;
                    }
                    self.subscriptions.insert(id.clone(), row.clone());
                    if old.is_null() || old["source"] == "steam" {
                        self.db["mods"][&id] = row
                    }
                }
            }
        }
    }
    pub fn refresh(&mut self, find: bool) -> Result<usize> {
        if find {
            if let Some(root) = steam_root() {
                self.detect(&root)
            }
            self.discover();
        }
        let mut count = 0;
        let ids: Vec<_> = obj(&self.db["games"]).keys().cloned().collect();
        for id in ids {
            if app_id(&id) && !arr(&self.db["hidden"]).contains(&json!(id)) {
                count += self.scan_local(&id)?
            }
        }
        self.status();
        Ok(count)
    }
    pub fn status(&mut self) {
        self.subscriptions.retain(|_, m| crate::files::present(m));
        for m in self.db["mods"].as_object_mut().unwrap().values_mut() {
            m["missing"] = json!(!crate::files::present(m));
            let (a, b) = (&m["local"], &m["online"]);
            m["update"] = json!(
                !flag(m, "missing")
                    && !flag(m, "dismissed")
                    && !flag(m, "unavailable")
                    && num(a, "time") > 0
                    && (num(b, "time") > num(a, "time")
                        || num(b, "time") == num(a, "time")
                            && !s(b, "manifest").is_empty()
                            && !s(a, "manifest").is_empty()
                            && b["manifest"] != a["manifest"])
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn workshop_on_another_disk_does_not_become_destination() {
        let tmp = tempfile::tempdir().unwrap();
        let top = tmp.path();
        let root = top.join("steamapps");
        let other = top.join("Other");
        let content = other.join("steamapps/workshop/content/431960");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(content.join("123")).unwrap();
        fs::create_dir_all(content.join("456")).unwrap(); // orphaned directory in Steam manifest
        fs::write(content.join("123/scene.pkg"), b"test").unwrap();
        fs::write(
            root.join("appmanifest_431960.acf"),
            r#""appid" "431960" "name" "Wallpaper Engine""#,
        )
        .unwrap();
        fs::write(
            root.join("libraryfolders.vdf"),
            format!(r#""path" "{0}" "path" "{0}""#, other.display()),
        )
        .unwrap();
        fs::write(
            other.join("steamapps/workshop/appworkshop_431960.acf"),
            r#""WorkshopItemsInstalled" { "123" { "timeupdated" "2" } "456" { "size" "7" } }"#,
        )
        .unwrap();
        let mut st = State::open(top.join("profile")).unwrap();
        st.detect(top);
        assert_eq!(arr(&st.verified()["431960"]).len(), 1);
        assert_eq!(
            Path::new(s(&st.db["mods"]["123"], "path")),
            content.join("123")
        );
        assert!(st.db["mods"]["456"].is_null());
        assert!(st.destinations()["431960"]["path"].is_null());
        assert!(!st.destination("431960").exists());
        assert!(flag(&st.destinations()["431960"], "workshopManaged"));
        fs::rename(&content, content.with_file_name("removed")).unwrap();
        assert_eq!(arr(&st.verified()["431960"]).len(), 0);
        st.status();
        assert!(flag(&st.db["mods"]["123"], "missing"));
    }
    #[test]
    fn workshop_before_first_subscription_and_local_installation() {
        let d = tempfile::tempdir().unwrap();
        let base = d.path().join("steamapps");
        let folder = base.join("common/wallpaper_engine");
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            base.join("appmanifest_431960.acf"),
            r#""appid" "431960" "name" "Wallpaper Engine" "installdir" "wallpaper_engine""#,
        )
        .unwrap();
        fs::write(
            base.join("appmanifest_42.acf"),
            r#""appid" "42" "name" "Example""#,
        )
        .unwrap();
        let mut st = State::open(d.path().join("profile")).unwrap();
        st.detect(d.path());
        assert!(flag(&st.destinations()["431960"], "workshopManaged"));
        assert!(!flag(&st.destinations()["42"], "workshopManaged"));
        assert!(st.verified()["431960"].is_null());
        fs::rename(&folder, base.join("old")).unwrap();
        st.detect(d.path());
        assert!(!flag(&st.destinations()["431960"], "workshopManaged"));
    }
    #[test]
    fn game_root_is_not_mod_root() {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join("RimWorldWin64.exe"), []).unwrap();
        assert_eq!(resolve("294100", d.path()), d.path().join("Mods"));
        assert!(!d.path().join("Mods").exists());
    }
}
