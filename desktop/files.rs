use crate::*;
use regex::Regex;
use sha2::{Digest, Sha256};
use std::io::Read;
fn key(app: &str, path: &Path) -> String {
    let hash = hex::encode_upper(Sha256::digest(format!(
        "{app}|{}",
        path.to_string_lossy().to_uppercase()
    )));
    format!("local-{}", &hash[..24])
}
fn index(path: &Path, app: &str) -> PathBuf {
    let hash = hex::encode_upper(Sha256::digest(filename(path).to_uppercase()));
    path.parent()
        .unwrap()
        .join(".modharbor")
        .join(format!("{app}-{hash}.json"))
}
fn fingerprint(path: &Path) -> Result<(String, u64, Vec<String>)> {
    let mut todo = vec![(path.to_owned(), 0)];
    let mut files = vec![];
    while let Some((p, depth)) = todo.pop() {
        if !scan::ordinary(&p) {
            continue;
        }
        if p.is_file() {
            files.push(p);
            if files.len() > 5000 {
                break;
            }
        } else if depth <= 12 {
            todo.extend(
                dirs(&p)
                    .filter(|p| !filename(p).starts_with('.'))
                    .map(|p| (p, depth + 1)),
            )
        }
    }
    files.sort_by_cached_key(|f| f.to_string_lossy().to_lowercase());
    let mut size = 0;
    let mut sha = Sha256::new();
    ensure!(!files.is_empty());
    for (n, p) in files.iter().enumerate() {
        let rel = if p == path {
            format!(".{}", p.extension().unwrap_or_default().to_string_lossy())
        } else {
            p.strip_prefix(path)?.to_string_lossy().into_owned()
        };
        let len = p.metadata()?.len();
        sha.update(format!("{}\0{len}\0", rel.to_lowercase()));
        size += len;
        if n < 12 {
            let mut buf = [0; 8192];
            let slice = &mut buf[..len.min(8192) as usize];
            fs::File::open(p)?.read_exact(slice)?;
            sha.update(slice);
        }
    }
    Ok((
        hex::encode_upper(sha.finalize()),
        size,
        files.iter().take(250).map(|p| filename(p)).collect(),
    ))
}
pub fn evidence(path: &Path, item: &Value, title: &str) -> Value {
    let (_, size, files) = fingerprint(path).unwrap_or_default();
    let norm = |v: &str| {
        v.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect::<String>()
    };
    json!({"item":item,"name":norm(title)==norm(s(item,"title")),"file":files.iter().any(|n|n.eq_ignore_ascii_case(s(item,"fileName"))),"size":size!=0&&size==num(item,"size")})
}
fn identity(p: &Path, app: &str) -> Option<Value> {
    let f = index(p, app);
    if !scan::ordinary(f.parent()?) {
        return None;
    }
    let data: Value = serde_json::from_str(&bounded(&f, 16384)?).ok()?;
    let i = &data["item"];
    if data["schema"] != 1
        || data["name"] != filename(p)
        || !valid(s(i, "id"))
        || i["app"] != app
        || s(&data, "signature") != fingerprint(p).ok()?.0
    {
        return None;
    }
    Some(
        json!({"id":i["id"],"app":app,"title":s(i,"title"),"time":num(i,"time"),"size":num(i,"size"),"manifest":s(i,"manifest")}),
    )
}
fn external(p: &Path, app: &str) -> Value {
    if let Some(item) = identity(p, app) {
        return item;
    }
    static MID: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)(?:publishedfileid|workshopid|remotefileid|steamidworkshop)["\s:=<>]+([0-9]{1,20})"#).unwrap()
    });
    static TITLE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)(?:^|<|")\s*(?:title|name|displayname)["\s:=<>]+([^"<\r\n]{1,220})"#)
            .unwrap()
    });
    let mut id = filename(p);
    let mut title = id.clone();
    for f in [
        "About/PublishedFileId.txt",
        "PublishedFileId.txt",
        "WorkshopId.txt",
        "project.json",
        "manifest.json",
        "modinfo.json",
        "mod.json",
        "info.json",
        "metadata.json",
        "About/About.xml",
        "ModInfo.xml",
        "mod.xml",
        "descriptor.mod",
        "mod.info",
        "mod.ini",
        "modinfo.ini",
    ] {
        let Some(text) = bounded(&p.join(f), 524288) else {
            continue;
        };
        if valid(text.trim()) {
            id = text.trim().into()
        }
        if let Some(c) = MID.captures(&text) {
            id = c[1].into()
        }
        if let Some(c) = TITLE.captures(&text) {
            title = c[1].trim().into()
        }
    }
    if !valid(&id) {
        id = key(app, p)
    }
    json!({"id":id,"title":title,"app":app,"size":if p.is_file(){p.metadata().map(|f|f.len()).unwrap_or(0)}else{0},"time":0})
}
pub fn transfer(st: &mut State, path: &Path) -> Result<usize> {
    let mut n = 0;
    let records = path.join(".modharbor");
    if !scan::ordinary(&records) {
        return Ok(0);
    }
    for p in dirs(&records).take(10000) {
        let Some(raw) = bounded(&p, 16384) else {
            continue;
        };
        let Ok(row) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        let app = s(&row["item"], "app");
        let name = s(&row, "name");
        if !app_id(app) || !safe_name(name) {
            continue;
        }
        let file = path.join(name);
        let Some(i) = identity(&file, app) else {
            continue;
        };
        let id = s(&i, "id");
        if !st.db["mods"][id].is_null() {
            continue;
        }
        game(&mut st.db, app, s(&row, "game"));
        st.db["mods"][id] = json!({"local":i,"source":"manual","path":file,"added":now()});
        n += 1;
    }
    Ok(n)
}
pub fn write_index(st: &State, id: &str) -> Result<()> {
    let m = &st.db["mods"][id];
    ensure!(valid(id) && m["source"] != "steam");
    let p = Path::new(s(m, "path"));
    let app = s(&m["local"], "app");
    ensure!(app_id(app) && scan::ordinary(p));
    let file = index(p, app);
    let folder = file.parent().unwrap();
    valid_root(folder, &st.home)?;
    fs::create_dir_all(folder)?;
    let rec = json!({"schema":1,"game":st.db["games"][app]["name"],"name":filename(p),"item":m["local"],"signature":fingerprint(p)?.0});
    let tmp = folder.join(unique());
    serde_json::to_writer(fs::File::create_new(&tmp)?, &rec)?;
    fs::rename(tmp, file)?;
    Ok(())
}
impl State {
    pub fn scan_local(&mut self, app: &str) -> Result<usize> {
        ensure!(app_id(app));
        let root = self.destination(app);
        if !root.is_dir() || valid_root(&root, &self.home).is_err() {
            return Ok(0);
        }
        let mut count = 0;
        let known: HashSet<_> = obj(&self.db["mods"])
            .values()
            .map(|m| s(m, "path").to_lowercase())
            .collect();
        for p in dirs(&root).take(50000) {
            let name = filename(&p).to_lowercase();
            if name.starts_with('.') || known.contains(&p.to_string_lossy().to_lowercase()) {
                continue;
            }
            if p.is_file()
                && !matches!(
                    name.rsplit('.').next().unwrap_or(""),
                    "pak"
                        | "zip"
                        | "rar"
                        | "7z"
                        | "scs"
                        | "tmod"
                        | "gma"
                        | "vpk"
                        | "bsp"
                        | "package"
                        | "ts4script"
                        | "sims3pack"
                        | "jar"
                        | "bsa"
                        | "ba2"
                        | "esp"
                        | "esl"
                        | "esm"
                        | "rpf"
                        | "asi"
                        | "mod"
                        | "mcpack"
                        | "mcaddon"
                        | "archive"
                        | "bundle"
                        | "wad"
                        | "pk3"
                        | "pbo"
                        | "vmod"
                        | "fbmod"
                        | "dll"
                        | "lua"
                        | "smod"
                        | "utoc"
                        | "map"
                )
            {
                continue;
            }
            let item = external(&p, app);
            let id = s(&item, "id").to_owned();
            if !self.db["mods"][&id].is_null() {
                continue;
            }
            self.db["mods"][&id] = json!({"local":item,"path":p,"source":"manual","added":now()});
            count += 1
        }
        Ok(count)
    }
    pub fn move_to(&mut self, app: &str, q: &Value) -> Result<()> {
        let target = self
            .pending
            .get(app)
            .ok_or_else(|| anyhow!("المجلد غير موجود."))?
            .clone();
        let old = self.destination(app);
        ensure!(
            !arr(&self.db["queue"])
                .iter()
                .any(|j| j["item"]["app"] == app),
            "انتظر اكتمال التنزيل."
        );
        valid_root(&target, &self.home)?;
        let mut plan = vec![];
        if target != old {
            for (id, m) in obj(&self.db["mods"]) {
                if m["local"]["app"] != app || m["source"] == "steam" {
                    continue;
                }
                let p = PathBuf::from(s(m, "path"));
                if p.parent() != Some(old.as_path()) || !scan::ordinary(&p) {
                    continue;
                }
                if (m["source"] == "managed" && flag(q, "move"))
                    || (m["source"] == "manual" && arr(&q["manual"]).contains(&json!(id)))
                {
                    let to = target.join(filename(&p));
                    ensure!(
                        !to.exists() && !target.starts_with(&p),
                        "المصدر والوجهة متداخلان."
                    );
                    plan.push((id.clone(), p, to))
                }
            }
        }
        fs::create_dir_all(&target)?;
        for (n, (_, from, to)) in plan.iter().enumerate() {
            if let Err(e) = fs::rename(from, to) {
                for (_, before, after) in plan[..n].iter().rev() {
                    let _ = fs::rename(after, before);
                }
                return Err(e.into());
            }
        }
        for (id, _, to) in plan {
            self.db["mods"][&id]["path"] = json!(to);
            let _ = write_index(self, &id);
        }
        let default = target == self.home.join("Mods").join(app);
        toggle(&mut self.db["defaultPaths"], app, default);
        self.db["games"][app]["folder"] = if default { json!("") } else { json!(target) };
        self.pending.remove(app);
        self.scan_local(app)?;
        self.status();
        Ok(())
    }
    pub fn install(&mut self, item: &Value, stage: &Path, kind: &str) -> Result<()> {
        let app = s(item, "app");
        let id = s(item, "id");
        ensure!(app_id(app) && valid(id) && scan::ordinary(stage));
        let root = self.destination(app);
        valid_root(&root, &self.home)?;
        let dest = root.join(id);
        let old = &self.db["mods"][id];
        let mut entry = json!({"item":item,"kind":kind,"date":now(),"path":dest});
        let mut backup = None;
        if dest.exists() {
            ensure!(
                scan::ordinary(&dest)
                    && old["source"] == "managed"
                    && old["local"]["app"] == app
                    && Path::new(s(old, "path")) == dest,
                "يوجد مجلد بهذا الرقم خارج إدارة البرنامج. اختر وجهة أخرى أو انقل المجلد الموجود أولًا."
            );
            let dir = root.join(".modharbor-backups");
            valid_root(&dir, &self.home)?;
            fs::create_dir_all(&dir)?;
            let b = dir.join(unique());
            fs::rename(&dest, &b)?;
            entry["previous"] = old["local"].clone();
            entry["backup"] = json!(b);
            backup = Some(b);
        }
        if let Err(e) = fs::rename(stage, &dest) {
            if let Some(b) = backup {
                fs::rename(b, &dest)?
            }
            return Err(e.into());
        }
        self.db["mods"][id] = json!({"local":item,"path":dest,"source":"managed","added":now(),"online":old["online"]});
        list(&mut self.db["history"]).insert(0, entry);
        if matches!(kind, "older" | "copy" | "restore") {
            toggle(&mut self.db["pinned"], id, true)
        }
        let _ = write_index(self, id);
        self.status();
        Ok(())
    }
    pub fn copy_local(&mut self, id: &str) -> Result<()> {
        let sub = self
            .subscriptions
            .get(id)
            .ok_or_else(|| anyhow!("المجلد غير موجود."))?
            .clone();
        let root = self.destination(s(&sub["local"], "app"));
        valid_root(&root, &self.home)?;
        let stage = root.join(format!(".modharbor-{}", unique()));
        fs::create_dir_all(&root)?;
        fs::create_dir(&stage)?;
        let result = copy_tree(Path::new(s(&sub, "path")), &stage)
            .and_then(|_| self.install(&sub["local"], &stage, "copy"));
        if result.is_err() {
            let _ = fs::remove_dir_all(stage);
        }
        result
    }
}
fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    ensure!(scan::ordinary(from) && !to.starts_with(from));
    for entry in from.read_dir()? {
        let entry = entry?;
        let path = entry.path();
        ensure!(scan::ordinary(&path));
        let target = to.join(entry.file_name());
        if path.is_dir() {
            fs::create_dir(&target)?;
            copy_tree(&path, &target)?
        } else {
            fs::copy(path, target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn install_update_restore_and_protect_external() {
        let dir = tempfile::tempdir().unwrap();
        let mut st = State::open(dir.path().join("data")).unwrap();
        game(&mut st.db, "431960", "Wallpaper Engine");
        let root = st.destination("431960");
        let stage = |text: &str| {
            let p = root.join(unique());
            fs::create_dir_all(&p).unwrap();
            fs::write(p.join("sample"), text).unwrap();
            p
        };
        let i = json!({"id":"123","app":"431960","title":"A","time":1});
        st.install(&i, &stage("first"), "download").unwrap();
        st.install(&i, &stage("second"), "update").unwrap();
        let backup = PathBuf::from(s(&st.db["history"][0], "backup"));
        st.install(&i, &backup, "restore").unwrap();
        assert_eq!(
            fs::read_to_string(root.join("123/sample")).unwrap(),
            "first"
        );
        let mut fresh = State::open(dir.path().join("second")).unwrap();
        assert_eq!(transfer(&mut fresh, &root).unwrap(), 1);
        assert_eq!(fresh.db["mods"]["123"]["source"], "manual");
        fresh.db["games"]["431960"]["folder"] = json!(root);
        assert!(fresh.install(&i, &stage("unrelated"), "download").is_err());
        assert_eq!(
            fs::read_to_string(root.join("123/sample")).unwrap(),
            "first"
        );
    }
    #[test]
    fn workshop_is_read_only() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("SteamApps/WorkShop/content/431960");
        assert!(valid_root(&p, d.path().join("profile").as_path()).is_err());
    }
    #[test]
    fn manual_move_leaves_steam_alone() {
        let d = tempfile::tempdir().unwrap();
        let mut st = State::open(d.path().join("data")).unwrap();
        game(&mut st.db, "294100", "RimWorld");
        let from = st.destination("294100");
        fs::create_dir_all(from.join("Example/About")).unwrap();
        fs::write(from.join("Example/About/PublishedFileId.txt"), "9123").unwrap();
        assert_eq!(st.scan_local("294100").unwrap(), 1);
        let to = d.path().join("Mods");
        st.pending.insert("294100".into(), to.clone());
        let steam_dir = from.join("SteamMod");
        fs::create_dir_all(&steam_dir).unwrap();
        st.db["mods"]["987"] =
            json!({"local":{"id":"987","app":"294100"},"source":"steam","path":steam_dir});
        st.move_to("294100", &json!({"move":true,"manual":["9123","987"]}))
            .unwrap();
        assert!(steam_dir.is_dir());
        assert!(to.join("Example/About/PublishedFileId.txt").is_file());
    }
}
