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
pub fn fingerprint(path: &Path) -> Result<(String, u64, Vec<String>)> {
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
pub fn present(m: &Value) -> bool {
    let p = Path::new(s(m, "path"));
    if p.is_file() {
        return scan::ordinary(p);
    }
    if !p.is_dir() || !scan::ordinary(p) {
        return false;
    }
    // Empty content directories can remain after Steam removes an item.
    if m["source"] == "steam" {
        return dirs(p).any(|f| {
            !matches!(
                filename(&f).to_ascii_lowercase().as_str(),
                "desktop.ini" | "thumbs.db" | ".modharbor"
            )
        });
    }
    true
}

pub fn remove_records(st: &mut State, q: &Value) -> Result<usize> {
    ensure!(flag(q, "approved"), "لم تتوفر بيانات صالحة. حاول مجددًا.");
    let ids = arr(&q["ids"]);
    ensure!(!ids.is_empty());
    let mut keys = HashSet::new();
    for key in ids {
        let id = key.as_str().ok_or_else(|| anyhow!("رقم Steam غير صالح."))?;
        let m = &st.db["mods"][id];
        ensure!(
            m.is_object()
                && !flag(m, "dismissed")
                && (s(q, "id").is_empty() || m["local"]["app"] == q["id"])
        );
        ensure!(
            !arr(&st.db["queue"]).iter().any(|j| j["item"]["id"] == id),
            "انتظر اكتمال التنزيل."
        );
        ensure!(
            !flag(q, "missingOnly") || !present(m),
            "لم تتوفر بيانات صالحة. حاول مجددًا."
        );
        keys.insert(id);
    }
    for &key in &keys {
        if present(&st.db["mods"][key]) {
            // Retain managed ownership for an explicit restore. Do not touch files or subscriptions.
            st.db["mods"][key]["dismissed"] = json!(true);
            st.db["mods"][key]["update"] = json!(false);
        } else {
            st.db["mods"].as_object_mut().unwrap().remove(key);
            toggle(&mut st.db["pinned"], key, false);
            if st.subscriptions.get(key).is_some_and(|m| !present(m)) {
                st.subscriptions.remove(key);
            }
        }
        st.previews.remove(key);
    }
    st.status();
    Ok(keys.len())
}

fn metadata_file(root: &Path, relative: &str) -> Option<PathBuf> {
    if !relative.split(['\\', '/']).all(safe_name) {
        return None;
    }
    let mut p = root.to_owned();
    for part in relative.split(['\\', '/']) {
        p.push(part);
        if !scan::ordinary(&p) {
            return None;
        }
    }
    p.is_file().then_some(p)
}
fn image_path(path: &Path, name: &str) -> Option<PathBuf> {
    let base = if path.is_file() {
        if !name.starts_with(&format!("{}.", path.file_stem()?.to_str()?)) {
            return None;
        }
        path.parent()?
    } else {
        path
    };
    if !scan::ordinary(base)
        || !["png", "jpg", "jpeg", "webp", "gif", "bmp"]
            .contains(&name.rsplit('.').next()?.to_lowercase().as_str())
    {
        return None;
    }
    let file = metadata_file(base, name)?;
    (file.metadata().ok()?.len() <= 12 * 1024 * 1024).then_some(file)
}
pub fn thumbnail(st: &State, id: &str) -> Option<(&'static str, Vec<u8>)> {
    let m = &st.db["mods"][id];
    if flag(m, "missing") || flag(m, "dismissed") {
        return None;
    }
    let p = image_path(Path::new(s(m, "path")), s(&m["local"], "art"))?;
    let mut buf = Vec::new();
    fs::File::open(p)
        .ok()?
        .take(12 * 1024 * 1024 + 1)
        .read_to_end(&mut buf)
        .ok()?;
    if buf.len() > 12 * 1024 * 1024 {
        return None;
    }
    let mime = if buf.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else if buf.starts_with(b"\xff\xd8\xff") {
        "image/jpeg"
    } else if buf.starts_with(b"GIF8") {
        "image/gif"
    } else if buf.starts_with(b"BM") {
        "image/bmp"
    } else if buf.starts_with(b"RIFF") && buf.get(8..12) == Some(b"WEBP") {
        "image/webp"
    } else {
        return None;
    };
    Some((mime, buf))
}
fn attr(v: &Value, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some((_, value)) = obj(v).iter().find(|(k, _)| k.eq_ignore_ascii_case(key)) {
            let t = match value {
                Value::String(t) => t.trim().to_owned(),
                Value::Number(n) => n.to_string(),
                _ => continue,
            };
            if !t.is_empty() && t.len() < 768 {
                return Some(t);
            }
        }
    }
    None
}
fn read_info(p: &Path) -> Value {
    static TAG: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?im)(?:^|\n|<)\s*(publishedfileid|workshopid|steamworkshopid|remotefileid|remote_file_id|steamidworkshop|displayname|title|name|modversion|version|preview|thumbnail|icon|picture)\s*(?:>|[:=])\s*["']?([^"'<\r\n]{1,255})"#).unwrap()
    });
    let mut data = json!({});
    let mut paths = vec![];
    if p.is_file() {
        if p.extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("mod"))
        {
            paths.push(p.to_owned())
        }
        for ext in ["json", "ini", "xml"] {
            paths.push(p.with_extension(ext))
        }
    } else {
        for name in [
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
            "package.json",
        ] {
            if let Some(path) = metadata_file(p, name) {
                paths.push(path)
            }
        }
    }
    for path in paths {
        let Some(raw) = bounded(&path, 1024 * 1024) else {
            continue;
        };
        let text = raw.trim_start_matches('\u{feff}').trim();
        if valid(text) && path.extension().is_some_and(|ext| ext == "txt") {
            data["workshopId"] = json!(text);
            continue;
        }
        let doc = serde_json::from_str::<Value>(text).unwrap_or_else(|_| {
            let mut v = json!({});
            for cap in TAG.captures_iter(text) {
                v[cap[1].to_lowercase()] = json!(cap[2].trim())
            }
            v
        });
        for (key, names) in [
            (
                "workshopId",
                &[
                    "workshopid",
                    "workshop_id",
                    "publishedfileid",
                    "published_file_id",
                    "steamworkshopid",
                    "steam_workshop_id",
                    "remotefileid",
                    "remote_file_id",
                    "steamidworkshop",
                ][..],
            ),
            ("title", &["title", "displayname", "name"][..]),
            (
                "version",
                &["modversion", "version", "versionnumber", "mod_version"][..],
            ),
            (
                "art",
                &[
                    "preview",
                    "previewfile",
                    "preview_image",
                    "thumbnail",
                    "image",
                    "icon",
                    "picture",
                ][..],
            ),
        ] {
            if !data[key].is_null() {
                continue;
            }
            if let Some(t) = attr(&doc, names).or_else(|| attr(&doc["mod"], names)) {
                if key == "workshopId" && !valid(&t) {
                    continue;
                }
                if key == "version" && t.len() > 80 {
                    continue;
                }
                if key == "art" && image_path(p, &t).is_none() {
                    continue;
                }
                data[key] = json!(t);
            }
        }
    }
    if data["art"].is_null() {
        let stems = if p.is_file() {
            vec![p.file_stem().and_then(|s| s.to_str()).unwrap_or("")]
        } else {
            vec![
                "preview",
                "About/Preview",
                "thumbnail",
                "cover",
                "icon",
                "image",
                "thumb",
                "poster",
            ]
        };
        'art: for base in stems {
            for ext in ["png", "jpg", "jpeg", "webp", "gif", "bmp"] {
                let name = format!("{base}.{ext}");
                if image_path(p, &name).is_some() {
                    data["art"] = json!(name);
                    break 'art;
                }
            }
        }
    }
    data
}
pub fn decorate(p: &Path, item: &mut Value) {
    let data = read_info(p);
    for key in ["art", "version", "title"] {
        if !data[key].is_null() && (key != "title" || s(item, "title").starts_with("Workshop #")) {
            item[key] = data[key].clone()
        }
    }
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
    let mut item = identity(p, app).unwrap_or_else(|| json!({"app":app,"time":0}));
    let info = read_info(p);
    for key in ["title", "version", "art"] {
        if !info[key].is_null() {
            item[key] = info[key].clone()
        }
    }
    if s(&item, "title").is_empty() {
        item["title"] = json!(if p.is_file() {
            p.file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        } else {
            filename(p)
        });
    }
    if !valid(s(&item, "id")) {
        item["id"] = if valid(s(&info, "workshopId")) {
            info["workshopId"].clone()
        } else if valid(&filename(p)) {
            json!(filename(p))
        } else {
            json!(key(app, p))
        };
    }
    if let Ok((digest, size, files)) = fingerprint(p) {
        item["size"] = json!(size);
        item["signature"] = json!(digest);
        item["fileCount"] = json!(files.len());
    }
    item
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
    let workshop = if valid(s(m, "approvedId")) {
        s(m, "approvedId")
    } else {
        id
    };
    ensure!(valid(workshop) && m["source"] != "steam");
    let p = Path::new(s(m, "path"));
    let app = s(&m["local"], "app");
    ensure!(app_id(app) && scan::ordinary(p));
    let file = index(p, app);
    let folder = file.parent().unwrap();
    valid_root(folder, &st.home)?;
    fs::create_dir_all(folder)?;
    let mut portable = m["local"].clone();
    portable["id"] = json!(workshop);
    let rec = json!({"schema":1,"game":st.db["games"][app]["name"],"name":filename(p),"item":portable,"signature":fingerprint(p)?.0});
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
        let known: HashMap<_, _> = obj(&self.db["mods"])
            .iter()
            .filter(|(_, m)| m["local"]["app"] == app)
            .map(|(k, m)| (s(m, "path").to_lowercase(), k.clone()))
            .collect();
        for p in dirs(&root).take(50000) {
            let name = filename(&p).to_lowercase();
            if name.starts_with('.') {
                continue;
            }
            if let Some(old_id) = known.get(&p.to_string_lossy().to_lowercase()) {
                let m = &mut self.db["mods"][old_id];
                if m["source"] == "manual" && !flag(m, "dismissed") {
                    let mut i = external(&p, app);
                    if valid(old_id) || m["approvedId"].is_string() {
                        i["id"] = json!(old_id);
                        i["image"] = m["local"]["image"].clone();
                    } else if valid(s(&i, "id")) {
                        m["hint"] = i["id"].clone();
                        i["id"] = json!(old_id);
                    }
                    if i["signature"] != m["local"]["signature"] {
                        m["recommendation"] = Value::Null;
                    }
                    i["id"] = json!(old_id);
                    m["local"] = i;
                }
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
            let mut item = external(&p, app);
            let mut id = s(&item, "id").to_owned();
            let mut hint = Value::Null;
            if !self.db["mods"][&id].is_null() {
                hint = json!(id);
                id = key(app, &p);
                item["id"] = json!(id);
            }
            self.db["mods"][&id] =
                json!({"local":item,"path":p,"hint":hint,"source":"manual","added":now()});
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
