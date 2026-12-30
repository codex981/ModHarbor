use crate::*;
use std::time::Duration;

fn unknown(m: &Value) -> bool {
    m["source"] == "manual"
        && !flag(m, "dismissed")
        && !flag(m, "missing")
        && !valid(s(m, "approvedId"))
        && (!valid(s(&m["local"], "id"))
            || flag(m, "unavailable")
            || s(&m["local"], "title").starts_with("Workshop #"))
}
fn normalize(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}
fn candidate(m: &Value) -> Value {
    let mut i = m["local"].clone();
    if let Ok((sig, bytes, names)) = files::fingerprint(Path::new(s(m, "path"))) {
        i["sampleHash"] = json!(sig);
        i["size"] = json!(bytes);
        i["localNames"] = json!(names);
    }
    i
}
fn evidence(m: &Value, mut item: Value, files: &HashSet<String>) -> Value {
    let i = &m["local"];
    let (a, b) = (normalize(s(i, "title")), normalize(s(&item, "title")));
    let name = !a.is_empty() && a == b;
    let partial =
        a.chars().count() >= 5 && b.chars().count() >= 5 && (a.contains(&b) || b.contains(&a));
    let exact = num(i, "size") > 0 && i["size"] == item["size"];
    let sample = !s(i, "signature").is_empty() && i["signature"] == item["sampleHash"];
    let shared = arr(&item["localNames"])
        .iter()
        .filter_map(Value::as_str)
        .filter(|n| {
            files.contains(&n.to_lowercase())
                && !matches!(
                    n.to_lowercase().as_str(),
                    "preview.jpg"
                        | "preview.png"
                        | "manifest.json"
                        | "about.xml"
                        | "project.json"
                        | "scene.pkg"
                        | "mod.info"
                        | "readme.txt"
                )
        })
        .count();
    let file = shared > 0 || files.contains(&s(&item, "fileName").to_lowercase());
    let hint = valid(s(m, "hint")) && m["hint"] == item["id"];
    let score = 120 * (hint as usize)
        + 100 * (sample as usize)
        + 42 * (name as usize)
        + 25 * (exact as usize)
        + 20 * (file as usize)
        + 12 * ((partial && !name) as usize)
        + shared.min(8);
    if let Some(o) = item.as_object_mut() {
        o.remove("sampleHash");
        o.remove("localNames");
        o.remove("art");
    }
    json!({"item":item,"name":name,"file":file,"size":exact,"sample":sample,"score":score,"shared":shared})
}
fn local_pool(st: &State, game: &str) -> Vec<Value> {
    let mut seen = HashSet::new();
    obj(&st.db["mods"])
        .values()
        .chain(st.subscriptions.values())
        .filter(|m| {
            m["local"]["app"] == game
                && valid(s(&m["local"], "id"))
                && !flag(m, "missing")
                && !flag(m, "dismissed")
                && !flag(m, "unavailable")
                && seen.insert(s(&m["local"], "id").to_owned())
        })
        .cloned()
        .collect()
}
async fn pool(refs: Vec<Value>) -> Vec<Value> {
    tokio::task::spawn_blocking(move || refs.iter().map(candidate).collect())
        .await
        .unwrap_or_default()
}
fn rank(m: &Value, items: impl Iterator<Item = Value>) -> Vec<Value> {
    let names = files::fingerprint(Path::new(s(m, "path")))
        .unwrap_or_default()
        .2
        .into_iter()
        .map(|n| n.to_lowercase())
        .collect();
    let mut rows: Vec<_> = items
        .filter(|i| {
            i["app"] == m["local"]["app"] && valid(s(i, "id")) && i["id"] != m["local"]["id"]
        })
        .map(|i| evidence(m, i, &names))
        .collect();
    rows.sort_by_key(|r| std::cmp::Reverse(num(r, "score")));
    let mut seen = HashSet::new();
    rows.retain(|r| seen.insert(s(&r["item"], "id").to_owned()));
    rows.truncate(20);
    rows
}
async fn lookup(
    app: &App,
    m: &Value,
    term: &str,
    local: &[Value],
    online: bool,
) -> Result<Vec<Value>> {
    let id = s(&m["local"], "app");
    let text = if term.is_empty() {
        s(&m["local"], "title")
    } else {
        term
    }
    .trim();
    let mut offline = !online || app.lock().db["offline"] == true;
    let mut rows: Vec<_> = local
        .iter()
        .filter(|i| {
            term.is_empty()
                || s(i, "title").to_lowercase().contains(&term.to_lowercase())
                || s(i, "id") == term
        })
        .cloned()
        .collect();
    if term.is_empty() {
        if let Some(i) = m["recommendation"].get("item") {
            rows.push(i.clone())
        }
        offline |= rows
            .iter()
            .any(|i| i["sampleHash"].is_string() && i["sampleHash"] == m["local"]["signature"]);
    }
    // Never submit a path, file inventory or a fingerprint. Automatic search uses only the public ID or display title.
    if !offline && !text.is_empty() && text.len() <= 500 {
        let target = if term.is_empty() && valid(s(m, "hint")) {
            s(m, "hint")
        } else {
            text
        };
        if let Ok(ids) = steam::parse(target) {
            if let Ok(items) = steam::details(app, &ids).await {
                rows.extend(items.into_values())
            }
        } else if !target.contains(['\\', '/']) || !term.is_empty() {
            let q = json!({"id":id,"text":target,"page":1});
            match steam::browse(app, &q).await {
                Ok(v) => rows.extend_from_slice(arr(&v["items"])),
                Err(e) if rows.is_empty() => return Err(e),
                _ => (),
            }
        }
    }
    let mut ranked = rank(m, rows.into_iter());
    if term.is_empty() && offline {
        ranked.retain(|r| num(r, "score") > 0);
    }
    Ok(ranked)
}
pub async fn search(app: &App, id: &str, term: &str) -> Result<Value> {
    let (m, known) = {
        let st = app.lock();
        let m = st.db["mods"][id].clone();
        ensure!(unknown(&m));
        let game = s(&m["local"], "app");
        (m.clone(), local_pool(&st, game))
    };
    let candidates = pool(known).await;
    let rows = lookup(app, &m, term, &candidates, true).await?;
    let mut st = app.lock();
    for row in &rows {
        let i = &row["item"];
        st.previews.insert(s(i, "id").into(), i.clone());
    }
    Ok(Value::Array(rows))
}
pub fn recommend(app: &Arc<App>, scope: &str, online: bool) {
    let (groups, generation) = {
        let mut st = app.lock();
        if st.matching || st.reset {
            return;
        }
        let mut groups: HashMap<String, Vec<Value>> = HashMap::new();
        for m in obj(&st.db["mods"]).values().filter(|m| {
            unknown(m)
                && (scope.is_empty() || m["local"]["app"] == scope)
                && !arr(&st.db["hidden"]).contains(&m["local"]["app"])
        }) {
            groups
                .entry(s(&m["local"], "app").into())
                .or_default()
                .push(m.clone());
        }
        if groups.is_empty() {
            return;
        }
        st.matching = true;
        app.send(st.snapshot());
        (groups, st.offline_generation)
    };
    let app = app.clone();
    tokio::spawn(async move {
        let mut count = 0;
        'games: for (game, mods) in groups {
            let known = local_pool(&app.lock(), &game);
            let local = pool(known).await;
            for m in mods {
                {
                    let st = app.lock();
                    if st.reset || generation != st.offline_generation {
                        break 'games;
                    }
                }
                let id = s(&m["local"], "id");
                if let Ok(rows) = lookup(&app, &m, "", &local, online).await {
                    let mut st = app.lock();
                    let cur = &mut st.db["mods"][id];
                    if !unknown(cur)
                        || cur["path"] != m["path"]
                        || cur["local"]["signature"] != m["local"]["signature"]
                    {
                        continue;
                    }
                    if let Some(best) = rows.first().filter(|r| num(r, "score") >= 20) {
                        cur["recommendation"] = best.clone();
                        count += 1;
                        if count == 1 || count % 8 == 0 {
                            app.send(st.snapshot())
                        }
                    }
                }
                if online && !flag(&app.lock().db, "offline") {
                    tokio::time::sleep(Duration::from_millis(350)).await
                }
            }
        }
        let mut st = app.lock();
        st.matching = false;
        if !st.reset {
            let _ = app.update(&st);
        }
    });
}
pub fn approve(st: &mut State, id: &str, q: &Value) -> Result<bool> {
    let target = s(q, "target");
    let mut m = st.db["mods"][id].clone();
    ensure!(flag(q, "approved") && valid(target) && unknown(&m) && files::present(&m));
    let i = st
        .previews
        .get(target)
        .ok_or_else(|| anyhow!("لم تتوفر بيانات صالحة. حاول مجددًا."))?;
    ensure!(i["app"] == m["local"]["app"]);
    m["online"] = i.clone();
    m["approvedId"] = json!(target);
    m["recommendation"] = Value::Null;
    if s(&m["local"], "title").is_empty() {
        m["local"]["title"] = i["title"].clone();
    }
    m["local"]["image"] = i["image"].clone();
    m["unavailable"] = json!(false);
    let key = if st.db["mods"][target].is_null() || target == id {
        target
    } else {
        id
    };
    m["local"]["id"] = json!(key);
    st.db["mods"].as_object_mut().unwrap().remove(id);
    st.db["mods"][key] = m;
    Ok(files::write_index(st, key).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_item_survives_match_and_prioritizes_file_sample() {
        let d = tempfile::tempdir().unwrap();
        let mut st = State::open(d.path().join("profile")).unwrap();
        game(&mut st.db, "431960", "Wallpaper Engine");
        let root = st.destination("431960");
        let p = root.join("External");
        let steam = d.path().join("steam");
        for dir in [&p, &steam] {
            fs::create_dir_all(dir).unwrap();
            fs::write(dir.join("project.json"),r#"{"general":{"name":"ignore"},"title":"City lights","version":"3.1.2","preview":"city.jpg"}"#).unwrap();
            fs::write(dir.join("city.jpg"), b"\xff\xd8\xfftest").unwrap();
            fs::write(dir.join("lights.pkg"), b"sample").unwrap();
        }
        st.scan_local("431960").unwrap();
        let id = obj(&st.db["mods"]).keys().next().unwrap().clone();
        let m = st.db["mods"][&id].clone();
        assert!(unknown(&m));
        assert_eq!(m["local"]["version"], "3.1.2");
        assert_eq!(m["local"]["title"], "City lights");
        assert!(num(&m["local"], "size") > 0);
        assert_eq!(files::thumbnail(&st, &id).unwrap().0, "image/jpeg");
        let installed = json!({"source":"steam","path":steam,"local":{"id":"123","title":"City Nights","app":"431960"}});
        st.db["mods"]["123"] = installed.clone();
        let rows = rank(
            &m,
            vec![
                json!({"id":"124","title":"City lights","app":"431960"}),
                candidate(&installed),
            ]
            .into_iter(),
        );
        assert_eq!(rows[0]["item"]["id"], "123");
        assert!(flag(&rows[0], "sample") && flag(&rows[0], "size") && flag(&rows[0], "file"));
        st.previews.insert("123".into(), rows[0]["item"].clone());
        assert!(approve(&mut st, &id, &json!({"target":"123","approved":false})).is_err());
        assert!(approve(&mut st, &id, &json!({"target":"123","approved":true})).unwrap());
        assert_eq!(st.db["mods"]["123"]["source"], "steam");
        assert_eq!(st.db["mods"][&id]["approvedId"], "123");
        assert!(files::thumbnail(&st, &id).is_some());
    }
    #[test]
    fn art_never_follows_relative_escape() {
        let d = tempfile::tempdir().unwrap();
        let mut st = State::open(d.path().join("profile")).unwrap();
        let p = st.destination("431960").join("mod");
        fs::create_dir_all(&p).unwrap();
        fs::write(p.parent().unwrap().join("secret.png"), b"\x89PNG\r\n\x1a\n").unwrap();
        fs::write(
            p.join("project.json"),
            r#"{"preview":"../secret.png","workshopid":123,"title":"Hello"}"#,
        )
        .unwrap();
        st.scan_local("431960").unwrap();
        assert_eq!(st.db["mods"]["123"]["local"]["title"], "Hello");
        assert!(files::thumbnail(&st, "123").is_none());
    }
}
