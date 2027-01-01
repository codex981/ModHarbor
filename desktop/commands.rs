use crate::*;
use sha2::{Digest, Sha256};
use std::process::Command;

fn draft(db: &mut Value, q: &Value) {
    for (key, values) in [
        (
            "theme",
            &["black", "harbor", "violet", "amber", "ocean"][..],
        ),
        ("accent", &["harbor", "ocean", "violet", "amber"][..]),
        ("pictures", &["full", "small", "off"][..]),
    ] {
        let raw = s(q, key);
        let custom = key != "pictures"
            && raw.len() == 7
            && raw.starts_with('#')
            && raw[1..].bytes().all(|b| b.is_ascii_hexdigit());
        if custom || values.contains(&raw) {
            db[key] = q[key].clone()
        }
    }
    for (from, to) in [
        ("findGames", "findGames"),
        ("alerts", "alerts"),
        ("folderWarnings", "folderWarnings"),
        ("lite", "lite"),
        ("check", "checkOnStart"),
        ("updates", "autoApp"),
        ("offline", "offline"),
        ("compatibility", "compatibility"),
    ] {
        if q[from].is_boolean() {
            db[to] = q[from].clone()
        }
    }
}
fn folder(path: &Path) -> Result<()> {
    let path = if path.is_file() {
        path.parent().unwrap()
    } else {
        path
    };
    ensure!(
        path.is_absolute() && path.is_dir() && !path.to_string_lossy().starts_with('\\'),
        "المجلد غير موجود."
    );
    let exe = PathBuf::from(std::env::var("WINDIR")?).join("explorer.exe");
    Command::new(exe).arg(path).spawn()?;
    Ok(())
}
pub(crate) fn open(url: &str) -> Result<()> {
    ensure!(
        external::site(url)
            || url.starts_with("https://steamcommunity.com/")
            || url.starts_with("https://github.com/codex981/ModHarbor")
    );
    let code = unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            std::ptr::null_mut(),
            wide("open").as_ptr(),
            wide(url).as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        )
    };
    ensure!(code as usize > 32);
    Ok(())
}
fn strings(v: &Value) -> Vec<String> {
    arr(v)
        .iter()
        .filter_map(Value::as_str)
        .filter(|s| valid(s))
        .map(str::to_owned)
        .collect()
}
fn includes(scope: &str, m: &Value) -> bool {
    scope.is_empty() || m["local"]["app"] == scope
}
fn warning(db: &Value, i: &Value) -> bool {
    let game = s(&db["games"][s(i, "app")], "gameVersion");
    let tags = arr(&i["versions"]);
    flag(i, "incompatible")
        || !game.is_empty()
            && !tags.is_empty()
            && !tags.iter().filter_map(Value::as_str).any(|tag| {
                tag == game
                    || game.starts_with(&(tag.to_owned() + "."))
                    || tag.starts_with(&(game.to_owned() + "."))
            })
}
fn missing(db: &Value, i: &Value) -> Vec<String> {
    strings(&i["requires"])
        .into_iter()
        .filter(|id| {
            let m = &db["mods"][id];
            i["id"] != *id
                && (m.is_null() || flag(m, "missing"))
                && !arr(&db["queue"]).iter().any(|j| j["item"]["id"] == *id)
        })
        .collect()
}
fn installed(st: &State, id: &str) -> Vec<String> {
    obj(&st.db["mods"])
        .iter()
        .filter(|(k, m)| {
            valid(k)
                && !flag(m, "missing")
                && !flag(m, "dismissed")
                && includes(id, m)
                && !arr(&st.db["hidden"]).contains(&m["local"]["app"])
        })
        .map(|(k, _)| k.to_string())
        .collect()
}
async fn preview(app: &App, mut ids: Vec<String>) -> Result<Value> {
    ensure!(!ids.is_empty() && ids.len() <= 2000);
    let mut items = steam::details(app, &ids).await?;
    let mut extra = vec![];
    for batch in ids
        .iter()
        .filter(|id| !items.contains_key(*id))
        .collect::<Vec<_>>()
        .chunks(50)
    {
        let mut pairs = vec![("collectioncount".to_owned(), batch.len().to_string())];
        for (n, id) in batch.iter().enumerate() {
            pairs.push((format!("publishedfileids[{n}]"), id.to_string()))
        }
        let r: Value = app
            .net
            .post("https://api.steampowered.com/ISteamRemoteStorage/GetCollectionDetails/v1/")
            .form(&pairs)
            .send()
            .await?
            .json()
            .await?;
        for c in arr(&r["response"]["collectiondetails"]) {
            for child in arr(&c["children"]) {
                let id = s(child, "publishedfileid");
                if valid(id) && !extra.iter().any(|x| x == id) && !ids.iter().any(|x| x == id) {
                    extra.push(id.to_owned());
                    ensure!(extra.len() + ids.len() <= 2000)
                }
            }
        }
    }
    if !extra.is_empty() {
        items.extend(steam::details(app, &extra).await?);
        ids.extend(extra);
    }
    ensure!(!items.is_empty(), "لم تتوفر بيانات صالحة. حاول مجددًا.");
    let skipped = ids.len().saturating_sub(items.len());
    let deps = {
        let st = app.lock();
        items
            .values()
            .flat_map(|i| missing(&st.db, i))
            .filter(|k| !ids.contains(k))
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .take(2000)
            .collect::<Vec<_>>()
    };
    let dep_items = steam::details(app, &deps).await.unwrap_or_default();
    let unresolved = deps.len().saturating_sub(dep_items.len());
    items.extend(dep_items);
    ids.extend(deps.iter().cloned());
    let rows: Vec<_> = ids.iter().filter_map(|id| items.get(id).cloned()).collect();
    let mut st = app.lock();
    for i in &rows {
        let id = s(i, "app");
        game(&mut st.db, id, &format!("Steam #{id}"));
        st.previews.insert(s(i, "id").into(), i.clone());
    }
    app.update(&st)?;
    Ok(json!({"items":rows,"dependencies":deps,"unresolved":unresolved,"skipped":skipped}))
}
async fn check(app: &Arc<App>, id: &str) -> Result<usize> {
    let ids = {
        let mut st = app.lock();
        st.online()?;
        ensure!(!st.checking, "الفحص جارٍ بالفعل.");
        if flag(&st.db, "findGames") && !app.smoke {
            if let Some(root) = steam_root() {
                st.detect(&root)
            }
        }
        if id.is_empty() {
            st.refresh(false)?;
        } else {
            st.scan_local(id)?;
            st.status();
        }
        st.checking = true;
        app.send(st.snapshot());
        installed(&st, id)
    };
    let online = steam::details(app, &ids).await;
    let mut st = app.lock();
    st.checking = false;
    app.send(st.snapshot());
    let online = online?;
    for key in &ids {
        let m = &mut st.db["mods"][key];
        if m.is_null() {
            continue;
        }
        if let Some(i) = online.get(key).filter(|i| i["app"] == m["local"]["app"]) {
            if m["source"] != "manual" || s(&m["local"], "title").starts_with("Workshop #") {
                m["local"]["title"] = i["title"].clone();
            }
            m["local"]["image"] = i["image"].clone();
            m["online"] = i.clone();
            m["unavailable"] = json!(false);
        } else {
            m["unavailable"] = json!(true)
        }
        m["checked"] = json!(now());
    }
    st.status();
    if id.is_empty() {
        st.db["lastCheck"] = json!(now())
    }
    let n = ids
        .iter()
        .filter(|id| flag(&st.db["mods"][*id], "update"))
        .count();
    if n > 0 {
        app.notice(&mut st, 107, &n.to_string())
    }
    app.update(&st)?;
    drop(st);
    crate::matching::recommend(app, id, true);
    Ok(n)
}
fn newer_stable(tag: &str, running: &str) -> bool {
    fn parse(input: &str) -> Option<[u32; 3]> {
        let mut it = input.split('.');
        let nums = [
            it.next()?.parse().ok()?,
            it.next()?.parse().ok()?,
            it.next()?.parse().ok()?,
        ];
        it.next().is_none().then_some(nums)
    }
    let (core, preview) = running
        .split_once('-')
        .map_or((running, false), |(v, _)| (v, true));
    match (parse(tag), parse(core)) {
        (Some(next), Some(current)) => next > current || (preview && next == current),
        _ => false,
    }
}
async fn releases(app: &App) -> Result<Value> {
    app.lock().online()?;
    let v: Value = app
        .net
        .get("https://api.github.com/repos/codex981/ModHarbor/releases")
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let rows=arr(&v).iter().filter(|r|!flag(r,"draft")&&!flag(r,"prerelease")).map(|r|{
        let tag=s(r,"tag_name").trim_start_matches('v');
        let newer=newer_stable(tag,env!("CARGO_PKG_VERSION"));
        let asset=arr(&r["assets"]).iter().find(|a|s(a,"name").ends_with(".exe")&&s(a,"digest").starts_with("sha256:"));
        json!({"tag":r["tag_name"],"date":r["published_at"],"body":s(r,"body"),"newer":newer,"asset":asset})
    }).collect();
    Ok(Value::Array(rows))
}
async fn upgrade(app: &App, r: &Value, automatic: bool) -> Result<bool> {
    let a = &r["asset"];
    let url = s(a, "browser_download_url");
    let name = s(a, "name");
    let digest = s(a, "digest");
    ensure!(
        flag(r, "newer")
            && url.starts_with("https://github.com/codex981/ModHarbor/releases/download/")
            && safe_name(name)
            && name.ends_with(".exe")
            && digest.len() == 71,
        "لم تتوفر بيانات صالحة. حاول مجددًا."
    );
    let dir = if automatic {
        app.lock().home.join("Updates")
    } else if let Some(dir) = rfd::AsyncFileDialog::new().pick_folder().await {
        dir.path().to_owned()
    } else {
        return Ok(false);
    };
    fs::create_dir_all(&dir)?;
    ensure!(scan::ordinary(&dir));
    let file = dir.join(name);
    if file.exists() {
        return Ok(false);
    }
    app.lock().online()?;
    let bytes = app
        .net
        .get(url)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    ensure!(format!("sha256:{}", hex::encode(Sha256::digest(&bytes))) == digest);
    use std::io::Write;
    fs::File::create_new(&file)?.write_all(&bytes)?;
    let mut st = app.lock();
    st.staged = automatic;
    app.notice(&mut st, 108, name);
    app.send(st.snapshot());
    Ok(true)
}
pub async fn automatic(app: &Arc<App>, start: bool) {
    let (check_mods, auto_mods, auto_app, alerts) = {
        let st = app.lock();
        let db = &st.db;
        if !flag(db, "setupDone") || flag(db, "offline") || app.smoke || st.reset {
            return;
        }
        (
            start && flag(db, "checkOnStart"),
            flag(db, "autoMods"),
            flag(db, "autoApp"),
            flag(db, "alerts"),
        )
    };
    if (check_mods || auto_mods) && check(app, "").await.is_ok() && auto_mods {
        let mut st = app.lock();
        let db = &st.db;
        let items = obj(&db["mods"])
            .iter()
            .filter(|(id, m)| {
                m["source"] == "managed"
                    && flag(m, "update")
                    && !flag(m, "missing")
                    && !arr(&db["pinned"]).contains(&json!(id))
                    && !arr(&db["hidden"]).contains(&m["local"]["app"])
                    && !warning(db, &m["online"])
                    && missing(db, &m["online"]).is_empty()
                    && Path::new(s(m, "path")) == st.destination(s(&m["local"], "app")).join(id)
            })
            .map(|(_, m)| m["online"].clone())
            .collect();
        if flag(&st.db, "autoMods") && downloads::enqueue(&mut st, items, false).is_ok() {
            let _ = app.update(&st);
            drop(st);
            downloads::start(app)
        }
    }
    if auto_app || alerts {
        if let Ok(list) = releases(app).await {
            app.send(json!({"releaseList":list}));
            if flag(&list[0], "newer") {
                app.notice(&mut app.lock(), 106, s(&list[0], "tag"));
                if auto_app {
                    let _ = upgrade(app, &list[0], true).await;
                }
            }
        }
    }
}
fn sync(app: &Arc<App>) {
    {
        let mut st = app.lock();
        if st.syncing || !st.signed {
            return;
        }
        st.syncing = true;
        app.send(st.snapshot());
    }
    let app = app.clone();
    tokio::spawn(async move {
        let data = steam::subscriptions(&app).await;
        let mut st = app.lock();
        st.syncing = false;
        if st.signed {
            match data {
                Ok(v) => {
                    app.send(json!({"subscriptionComplete":arr(&v["items"]).len()}));
                    st.db["cloud"] = v;
                }
                Err(_) => app.send(json!({"subscriptionFailed":true})),
            }
        }
        let _ = app.update(&st);
    });
}
fn begin(app: &Arc<App>) {
    let app = app.clone();
    tokio::spawn(async move {
        {
            let mut st = app.lock();
            let find = flag(&st.db, "findGames");
            if !app.smoke {
                let _ = st.refresh(find);
            }
            let _ = app.update(&st);
        }
        automatic(&app, true).await;
    });
}
pub async fn handle(app: &Arc<App>, q: &Value) -> Result<Value> {
    let (action, id, value) = (s(q, "action"), s(q, "id"), flag(q, "value"));
    ensure!(!app.lock().reset);
    match action {
        a if a.starts_with("ext") => return external::handle(app, q).await,
        "init" => {
            let st = app.lock();
            app.send(st.snapshot());
            if flag(&st.db, "setupDone") {
                begin(app)
            } else if app.smoke {
                app.send(json!({"smoke":true}))
            }
        }
        "smokeMissing" if app.smoke => {
            let mut st = app.lock();
            for n in 1..=226 {
                let id = n.to_string();
                let path = st.home.join("missing").join(&id);
                st.db["mods"][&id] = json!({"local":{"id":id,"app":"431960","title":format!("Entry {n}")},"path":path,"source":"steam"});
            }
            st.status();
            app.update(&st)?;
        }
        "smokeDone" if app.smoke => {
            if !value {
                eprintln!("UI error: {}", s(q, "issue"));
            }
            let _ = app.proxy.send_event(Message::Done(value));
        }
        "setup" => {
            let mut st = app.lock();
            if flag(&st.db, "setupDone") {
                return Ok(json!(false));
            }
            draft(&mut st.db, q);
            st.db["setupDone"] = json!(true);
            app.update(&st)?;
            drop(st);
            begin(app);
            return Ok(json!(true));
        }
        "language" => {
            ensure!(!ui::languages()[id].is_null());
            let mut st = app.lock();
            if !flag(&st.db, "setupDone") {
                draft(&mut st.db, &q["draft"]);
                draft(&mut st.db, q)
            }
            st.db["language"] = json!(id);
            st.save()?;
            let _ = app.proxy.send_event(Message::Reload);
        }
        "deepScan" => return scan::run(app, flag(q, "admin")).await,
        "stopScan" => {
            if let Some(stop) = &app.lock().scan {
                stop.notify_one()
            }
        }
        "signIn" => {
            let stop = Arc::new(Notify::new());
            {
                let mut st = app.lock();
                st.online()?;
                ensure!(!st.running && st.login.is_none());
                st.login = Some(stop.clone());
            }
            let res = tokio::select! {_=stop.notified()=>Err(anyhow!("أُلغيت العملية أو انتهت مهلة الاتصال.")),r=app.steam.get(app,true)=>r};
            app.lock().login = None;
            res?;
            sync(app);
            return Ok(json!(true));
        }
        "signOut" | "offline" => {
            {
                let mut st = app.lock();
                if action == "offline" {
                    if value {
                        let _ = app.proxy.send_event(Message::CloseProvider);
                    }
                    st.db["offline"] = json!(value)
                }
                if action == "signOut" || value {
                    st.offline_generation += 1;
                    st.signed = false;
                    if let Some(stop) = &st.login {
                        stop.notify_one()
                    }
                    if st.running {
                        st.paused = true;
                        if let Some(stop) = &st.cancel {
                            stop.notify_one()
                        }
                    }
                }
                app.update(&st)?;
            }
            app.steam.clear().await;
        }
        "abortLogin" => {
            if let Some(stop) = &app.lock().login {
                stop.notify_one()
            }
        }
        "sync" => sync(app),
        "releases" => return releases(app).await,
        "upgrade" => return Ok(json!(upgrade(app, &releases(app).await?[0], false).await?)),
        "lookupGame" => {
            ensure!(app_id(id), "رقم اللعبة غير صالح.");
            let name = steam::lookup(app, id)
                .await
                .unwrap_or_else(|_| format!("Steam #{id}"));
            return Ok(new_game(id, &name));
        }
        "search" => {
            let res = steam::search(app, s(q, "text")).await?;
            app.lock().search = res.clone();
            return Ok(res);
        }
        "add" | "chooseGame" => {
            ensure!(app_id(id), "رقم اللعبة غير صالح.");
            let (mut name, offline) = {
                let st = app.lock();
                (
                    arr(&st.search)
                        .iter()
                        .find(|g| g["id"] == id)
                        .map(|g| s(g, "name"))
                        .unwrap_or(s(q, "name"))
                        .to_owned(),
                    flag(&st.db, "offline"),
                )
            };
            if name.is_empty() && !offline {
                name = steam::lookup(app, id).await.unwrap_or_default()
            }
            if name.is_empty() {
                name = format!("Steam #{id}")
            }
            let mut st = app.lock();
            game(&mut st.db, id, &name);
            toggle(&mut st.db["hidden"], id, false);
            st.scan_local(id)?;
            app.update(&st)?;
            return Ok(json!(id));
        }
        "check" => return Ok(json!(check(app, id).await?)),
        "audit" => {
            if !flag(&app.lock().db, "offline") {
                let _ = check(app, id).await;
            }
            let mut st = app.lock();
            st.status();
            let rows=installed(&st,id).into_iter().filter_map(|key|{
                let m=&st.db["mods"][&key];if flag(m,"missing"){return None}
                let i=if m["online"].is_object(){&m["online"]}else{&m["local"]};
                Some(json!({"item":i,"missing":missing(&st.db,i),"warning":warning(&st.db,i),"unknown":arr(&i["versions"]).is_empty()||s(&st.db["games"][s(i,"app")],"gameVersion").is_empty()}))
            }).collect();
            return Ok(Value::Array(rows));
        }
        "workshopBrowse" => {
            let rows = steam::browse(app, q).await?;
            let mut st = app.lock();
            for i in arr(&rows["items"]) {
                st.previews.insert(s(i, "id").to_owned(), i.clone());
            }
            return Ok(rows);
        }
        "versions" => {
            let rows = steam::history(app, id, num(q, "page")).await?;
            app.lock().revisions.insert(id.to_owned(), rows.clone());
            return Ok(rows);
        }
        "preview" => return preview(app, steam::parse(s(q, "text"))?).await,
        "downloadList" => return preview(app, strings(&q["ids"])).await,
        "match" => return matching::search(app, id, s(q, "text")).await,
        "import" => {
            if let Some(file) = rfd::AsyncFileDialog::new()
                .add_filter("TXT", &["txt"])
                .pick_file()
                .await
            {
                return Ok(json!(
                    bounded(file.path(), 600000).ok_or_else(|| anyhow!("الملف كبير جدًا."))?
                ));
            }
        }
        "paste" => {
            return Ok(json!(
                clipboard_win::get_clipboard_string().unwrap_or_default()
            ));
        }
        "share" | "export" => {
            let ids = if action == "share" {
                strings(&q["ids"])
            } else {
                installed(&app.lock(), id)
            };
            ensure!(!ids.is_empty(), "لا توجد روابط للتصدير.");
            let text = match s(q, "kind") {
                "ids" => ids.join(","),
                "single" => format!("{}{}", steam::SHARE, ids.join("-")),
                _ => ids
                    .iter()
                    .map(|i| format!("{}{i}", steam::WORKSHOP))
                    .collect::<Vec<_>>()
                    .join("\r\n"),
            };
            if action == "export" || q["destination"] == "file" {
                let Some(file) = rfd::AsyncFileDialog::new()
                    .add_filter("TXT", &["txt"])
                    .set_file_name("ModHarbor.txt")
                    .save_file()
                    .await
                else {
                    return Ok(json!(false));
                };
                fs::write(file.path(), text)?;
            } else {
                clipboard_win::set_clipboard_string(&text).map_err(|_| anyhow!("تعذّرت العملية."))?
            }
            return Ok(json!(true));
        }
        "pick" | "discover" | "transfer" => {
            let Some(file) = rfd::AsyncFileDialog::new().pick_folder().await else {
                return Ok(Value::Null);
            };
            let mut st = app.lock();
            let p = file.path();
            if action == "pick" {
                ensure!(app_id(id));
                let dest = resolve(id, p);
                valid_root(&dest, &st.home)?;
                st.pending.insert(id.into(), dest.clone());
                return Ok(json!(dest));
            }
            let n = if action == "transfer" {
                files::transfer(&mut st, p)?
            } else {
                let n = obj(&st.db["games"]).len();
                st.inspect(p);
                for d in dirs(p).filter(|p| p.is_dir()).take(1000) {
                    st.inspect(&d)
                }
                obj(&st.db["games"]).len() - n
            };
            app.update(&st)?;
            return Ok(json!(n));
        }
        "enqueue" | "older" | "pause" => {
            let mut st = app.lock();
            st.online()?;
            let n = if action == "pause" {
                if st.paused && flag(&st.db["queue"][0], "account") {
                    ensure!(st.signed, "سجّل الدخول لاستئناف مهام الحساب.")
                }
                st.paused = !st.paused;
                if st.paused {
                    if let Some(stop) = &st.cancel {
                        stop.notify_one()
                    }
                }
                0
            } else {
                let old = action == "older";
                let ids = if old {
                    vec![id.to_string()]
                } else {
                    strings(&q["ids"])
                };
                let mut items = vec![];
                for key in ids {
                    let mut item = st
                        .previews
                        .get(&key)
                        .cloned()
                        .unwrap_or_else(|| st.db["mods"][&key]["local"].clone());
                    if old {
                        let rev = st
                            .revisions
                            .get(&key)
                            .and_then(|rows| {
                                arr(&rows["rows"])
                                    .iter()
                                    .find(|r| r["manifest"] == q["manifest"])
                            })
                            .ok_or_else(|| anyhow!("لم تتوفر بيانات صالحة. حاول مجددًا."))?;
                        ensure!(valid(s(rev, "manifest")));
                        item["time"] = rev["time"].clone();
                        item["manifest"] = rev["manifest"].clone();
                    }
                    items.push(item)
                }
                downloads::enqueue(&mut st, items, old)?
            };
            app.update(&st)?;
            drop(st);
            downloads::start(app);
            return Ok(json!(n));
        }
        "retryNow" => app.retry.notify_one(),
        "scan" | "scanAll" | "applyPath" => {
            let v = local(app, q)?;
            matching::recommend(app, id, false);
            return Ok(v);
        }
        _ => return local(app, q),
    }
    Ok(Value::Null)
}

fn local(app: &App, q: &Value) -> Result<Value> {
    let (action, id, value) = (s(q, "action"), s(q, "id"), flag(q, "value"));
    let mut st = app.lock();
    let mut result = Value::Null;
    match action {
        "preference" => {
            if matches!(
                id,
                "theme"
                    | "accent"
                    | "pictures"
                    | "lite"
                    | "compatibility"
                    | "alerts"
                    | "folderWarnings"
                    | "findGames"
            ) {
                draft(&mut st.db, &json!({(id):q["value"]}));
                if id == "findGames" && value {
                    st.refresh(true)?;
                }
            }
        }
        "autoApp" | "autoMods" => st.db[action] = json!(value),
        "startup" => st.db["checkOnStart"] = json!(value),
        "paths" => {
            st.status();
            app.send(st.snapshot());
            return Ok(result);
        }
        "removeMods" => {
            result = json!(files::remove_records(&mut st, q)?);
        }
        "restoreMods" => {
            for m in st.db["mods"].as_object_mut().unwrap().values_mut() {
                if includes(id, m) {
                    m["dismissed"] = json!(false);
                }
            }
            st.status();
        }
        "hide" => {
            ensure!(app_id(id));
            toggle(&mut st.db["hidden"], id, value)
        }
        "pin" => {
            ensure!(valid(id));
            toggle(&mut st.db["pinned"], id, value)
        }
        "gameVersion" => {
            let v = s(q, "value").trim();
            ensure!(
                app_id(id)
                    && !st.db["games"][id].is_null()
                    && (v.is_empty()
                        || regex::Regex::new(r"^\d{1,4}\.\d{1,4}(?:\.\d{1,6})?$")?.is_match(v)),
                "أدخل رقم الإصدار."
            );
            st.db["games"][id]["gameVersion"] = json!(v)
        }
        "scan" => {
            result = json!(st.scan_local(id)?);
            st.status();
        }
        "scanAll" => result = json!(st.refresh(true)?),
        "refreshLocal" => {
            if let Some(root) = steam_root() {
                st.detect(&root)
            }
            st.status();
            result = json!(st.subscriptions.len())
        }
        "chooseDetected" => {
            let group = arr(&st.detected)
                .iter()
                .find(|g| arr(&g["locations"]).iter().any(|l| l["key"] == id))
                .ok_or_else(|| anyhow!("المجلد غير موجود."))?
                .clone();
            let key = if group["id"] == "candidate" {
                s(q, "game")
            } else {
                s(&group, "id")
            };
            ensure!(app_id(key));
            let location = arr(&group["locations"])
                .iter()
                .find(|l| l["key"] == id)
                .unwrap();
            let p = Path::new(s(location, "path"));
            ensure!(p.is_dir() && scan::ordinary(p), "المجلد غير موجود.");
            game(&mut st.db, key, s(&group, "name"));
            toggle(&mut st.db["hidden"], key, false);
            let target = resolve(key, p);
            if target != p {
                valid_root(&target, &st.home)?;
                st.suggested[key] = json!(target)
            }
            result = json!(key)
        }
        "suggest" | "repair" | "reset" => {
            ensure!(app_id(id));
            let p = if action == "reset" {
                st.home.join("Mods").join(id)
            } else {
                PathBuf::from(s(&st.suggested, id))
            };
            valid_root(&p, &st.home)?;
            st.pending.insert(id.into(), p.clone());
            return Ok(json!(p));
        }
        "applyPath" => {
            ensure!(app_id(id) && !st.db["games"][id].is_null());
            st.move_to(id, q)?;
        }
        "openSteam" => {
            ensure!(app_id(id));
            let paths = st.verified();
            let path = paths[id][num(q, "index") as usize]
                .as_str()
                .ok_or_else(|| anyhow!("المجلد غير موجود."))?;
            ensure!(
                Path::new(path).is_dir() && scan::ordinary(Path::new(path)),
                "المجلد غير موجود."
            );
            folder(Path::new(path))?;
            return Ok(result);
        }
        "gameFolder" => {
            ensure!(app_id(id));
            let p = st.destination(id);
            valid_root(&p, &st.home)?;
            folder(&p)?;
            return Ok(result);
        }
        "modFolder" => {
            folder(Path::new(s(&st.db["mods"][id], "path")))?;
            return Ok(result);
        }
        "dataFolder" => {
            folder(&st.home)?;
            return Ok(result);
        }
        "updatesFolder" => {
            folder(&st.home.join("Updates"))?;
            return Ok(result);
        }
        "localFolder" => {
            folder(Path::new(s(
                st.subscriptions
                    .get(id)
                    .ok_or_else(|| anyhow!("المجلد غير موجود."))?,
                "path",
            )))?;
            return Ok(result);
        }
        "copyLocal" => {
            ensure!(!st.running);
            st.copy_local(id)?;
        }
        "saveList" => {
            let title = s(q, "name").trim();
            ensure!(!title.is_empty() && title.chars().count() <= 140);
            let items: Vec<_> = strings(&q["ids"])
                .iter()
                .filter_map(|id| {
                    let saved = match s(q, "source") {
                        "account" => arr(&st.db["cloud"]["items"])
                            .iter()
                            .find(|i| i["id"] == *id),
                        "device" => st.subscriptions.get(id).map(|m| &m["local"]),
                        "shop" => st.previews.get(id),
                        "library" => Some(&st.db["mods"][id]["local"]),
                        list => arr(&st.db["lists"])
                            .iter()
                            .find(|l| l["key"] == list)
                            .and_then(|l| arr(&l["items"]).iter().find(|i| i["id"] == *id)),
                    };
                    saved.filter(|i| i.is_object()).cloned()
                })
                .collect();
            ensure!(!items.is_empty());
            result = json!(unique());
            list(&mut st.db["lists"])
                .push(json!({"name":title,"key":result,"saved":now(),"items":items}));
        }
        "deleteList" => list(&mut st.db["lists"]).retain(|l| l["key"] != id),
        "approveMatch" => {
            result = json!(matching::approve(&mut st, id, q)?);
        }
        "writeIndex" => {
            let mut ok = 0;
            let mut failed = 0;
            for key in installed(&st, id) {
                if st.db["mods"][&key]["source"] != "steam" {
                    if files::write_index(&st, &key).is_ok() {
                        ok += 1
                    } else {
                        failed += 1
                    }
                }
            }
            return Ok(json!({"recorded":ok,"failed":failed}));
        }
        "cancel" => {
            if st.running && st.db["queue"][0]["item"]["id"] == id {
                if let Some(stop) = &st.cancel {
                    stop.notify_one()
                }
            } else {
                list(&mut st.db["queue"]).retain(|j| j["item"]["id"] != id)
            }
        }
        "clearHistory" => {
            ensure!(flag(q, "approved"));
            let index = q["index"].as_i64().unwrap_or(-2);
            let rows = list(&mut st.db["history"]);
            let removed = if index == -1 && id.is_empty() {
                std::mem::take(rows)
            } else {
                ensure!(index >= 0 && (index as usize) < rows.len());
                let h = &rows[index as usize];
                ensure!(h["item"]["id"] == id && num(h, "date").to_string() == s(q, "time"));
                vec![rows.remove(index as usize)]
            };
            list(&mut st.db["restorePoints"])
                .extend(removed.into_iter().filter(|h| h["previous"].is_object()));
        }
        "backups" | "restore" => {
            let backups: Vec<_> = arr(&st.db["history"])
                .iter()
                .chain(arr(&st.db["restorePoints"]))
                .filter(|h| {
                    h["item"]["id"] == id
                        && h["previous"].is_object()
                        && Path::new(s(h, "backup")).is_dir()
                })
                .cloned()
                .collect();
            if action == "backups" {
                return Ok(Value::Array(backups.iter().map(|h|json!({"key":filename(Path::new(s(h,"backup"))),"date":h["date"],"item":h["previous"]})).collect()));
            }
            ensure!(valid(id) && !st.running);
            let h = backups
                .iter()
                .find(|h| {
                    s(q, "key").is_empty() || filename(Path::new(s(h, "backup"))) == s(q, "key")
                })
                .ok_or_else(|| anyhow!("لا توجد نسخة احتياطية متاحة."))?;
            let p = Path::new(s(h, "backup"));
            ensure!(
                p.parent()
                    == Some(
                        st.destination(s(&h["previous"], "app"))
                            .join(".modharbor-backups")
                            .as_path()
                    )
                    && h["previous"]["id"] == id
            );
            st.install(&h["previous"], p, "restore")?;
        }
        "workshop" | "browse" | "onlineSubscriptions" | "github" => {
            st.online()?;
            ensure!(valid(id) || id.is_empty());
            let url = match action {
                "github" => "https://github.com/codex981/ModHarbor/releases".into(),
                "workshop" => format!("{}{id}", steam::WORKSHOP),
                "browse" => format!("https://steamcommunity.com/workshop/browse/?appid={id}"),
                _ => format!(
                    "https://steamcommunity.com/my/myworkshopfiles/?browsesort=mysubscriptions&appid={id}"
                ),
            };
            open(&url)?;
            return Ok(result);
        }
        "armReset" => {
            st.arm = value.then(Instant::now);
            return Ok(json!(value));
        }
        "resetData" => {
            ensure!(
                value
                    && !st.running
                    && !st.syncing
                    && st.scan.is_none()
                    && app.external.try_lock().is_ok()
                    && st.arm.take().is_some_and(|t| t.elapsed().as_secs() >= 5),
                "انتظر اكتمال التنزيل."
            );
            st.reset = true;
            let _ = app.proxy.send_event(Message::Reset);
            return Ok(result);
        }
        "license" => {
            return Ok(json!(concat!(
                include_str!("../licenses/Plex.txt"),
                "\n",
                include_str!("../licenses/Lucide.txt"),
                "\n",
                include_str!("../licenses/WebView2.txt"),
                "\n",
                include_str!("../licenses/LGPL.txt")
            )));
        }
        _ => bail!("لم تتوفر بيانات صالحة. حاول مجددًا."),
    }
    app.update(&st)?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compare_stable_releases() {
        assert!(!newer_stable("2.0.0", "2.0.0"));
        assert!(newer_stable("2.0.0", "2.0.0-alpha.2"));
        assert!(newer_stable("2.10.0", "2.9.0"));
        assert!(!newer_stable("2.0.0", "2.1.0-alpha.1"));
        assert!(!newer_stable("2.x.3.4", "2.0.0"));
    }
    #[test]
    fn first_run_choices_persist_independently() {
        let tmp = tempfile::tempdir().unwrap();
        let mut st = State::open(tmp.path().into()).unwrap();
        draft(
            &mut st.db,
            &json!({"theme":"black","accent":"violet","findGames":false,"compatibility":false,"check":true,"alerts":false,"folderWarnings":false}),
        );
        st.db["setupDone"] = json!(true);
        st.save().unwrap();
        let st = State::open(tmp.path().into()).unwrap();
        assert!(flag(&st.db, "setupDone") && flag(&st.db, "checkOnStart"));
        assert!(!flag(&st.db, "compatibility") && !flag(&st.db, "findGames"));
        assert!(!flag(&st.db, "folderWarnings") && !flag(&st.db, "alerts"));
        assert_eq!(st.db["theme"], "black");
        assert_eq!(st.db["accent"], "violet");
    }
    #[test]
    fn detect_dependency_and_mismatch() {
        let mut db = initial();
        game(&mut db, "1", "Game");
        db["games"]["1"]["gameVersion"] = json!("1.6.2");
        let i = json!({"id":"5","app":"1","versions":["1.4"],"requires":["7","5"]});
        assert!(warning(&db, &i));
        assert_eq!(missing(&db, &i), ["7"]);
    }
}

#[cfg(test)]
mod regression {
    use super::*;
    #[test]
    fn empty_workshop_226_missing_not_installed() {
        let tmp = tempfile::tempdir().unwrap();
        let mut st = State::open(tmp.path().join("profile")).unwrap();
        game(&mut st.db, "431960", "Wallpaper Engine");
        let ids = (1..=226).map(|n| n.to_string()).collect::<Vec<_>>();
        for id in &ids {
            let p = tmp.path().join(id);
            fs::create_dir(&p).unwrap();
            let m = json!({"path":p,"local":{"id":id,"app":"431960","time":1},"source":"steam","online":{"time":2}});
            st.db["mods"][id] = m.clone();
            st.subscriptions.insert(id.clone(), m);
        }
        st.status();
        assert!(installed(&st, "431960").is_empty() && st.subscriptions.is_empty());
        assert!(
            obj(&st.db["mods"])
                .values()
                .all(|m| flag(m, "missing") && !flag(m, "update"))
        );
        assert!(
            files::remove_records(&mut st, &json!({"approved":false,"id":"431960","ids":ids}))
                .is_err()
        );
        let n = files::remove_records(
            &mut st,
            &json!({"approved":true,"id":"431960","ids":ids,"missingOnly":true}),
        )
        .unwrap();
        assert_eq!(n, 226);
        st.save().unwrap();
        assert!(obj(&State::open(st.home.clone()).unwrap().db["mods"]).is_empty());
        assert!(tmp.path().join("1").exists());
    }
    #[test]
    fn recommendations_need_explicit_choice_and_hex_is_validated() {
        let d = tempfile::tempdir().unwrap();
        let mut st = State::open(d.path().join("profile")).unwrap();
        let target = d.path().join("game/Mods");
        st.suggest("294100", "RimWorld", target.clone());
        assert_eq!(st.suggested["294100"], json!(target));
        assert!(!target.exists());
        assert!(!flag(&st.destinations()["294100"], "chosen"));
        draft(&mut st.db, &json!({"theme":"#fafafa","accent":"#1f02D0"}));
        draft(
            &mut st.db,
            &json!({"theme":"#999999;bad","accent":"#-nothex"}),
        );
        assert_eq!(st.db["theme"], "#fafafa");
        assert_eq!(st.db["accent"], "#1f02D0");
        st.pending.insert("294100".into(), target.clone());
        st.move_to("294100", &json!({})).unwrap();
        assert!(flag(&st.destinations()["294100"], "chosen") && target.is_dir());
    }
}
