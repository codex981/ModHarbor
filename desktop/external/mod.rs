//! External packages use a separate preview session. Do not import paths from JS or saved mod lists.
mod archive;
mod catalog;
pub mod portal;
mod recent;
mod remote;
mod vault;
use crate::*;
use std::io::Read;
#[derive(Default)]
pub struct Session {
    manual: Option<(String, PathBuf)>,
    choices: Vec<remote::Choice>,
    recent: Vec<recent::Zip>,
    index: HashMap<String, Vec<catalog::Item>>,
    plan: Option<(String, archive::Plan)>,
    receipts: HashMap<String, archive::Receipt>,
}
fn error(err: anyhow::Error, code: &str) -> anyhow::Error {
    if err.to_string().starts_with('@') {
        err
    } else {
        anyhow!("{code}")
    }
}
pub async fn handle(app: &Arc<App>, q: &Value) -> Result<Value> {
    let action = s(q, "action");
    let id = s(q, "id");
    let mut session = app.external.try_lock().map_err(|_| anyhow!("@25"))?;
    match action {
        "extSmokeBrowser" if app.smoke => {
            let _ = app.proxy.send_event(Message::Provider(portal::Request {
                game: "1030300".into(),
                title: "Hollow Knight: Silksong".into(),
                site: 0,
                url: String::new(),
            }));
        }
        "extSmoke" if app.smoke => {
            use std::io::Write;
            let home = app.lock().home.clone();
            let root = home.join("Mods").join("sandbox");
            fs::create_dir_all(&root)?;
            let mut zip = zip::ZipWriter::new(tempfile::tempfile()?);
            zip.start_file(
                "Fixture/readme.txt",
                zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Deflated),
            )?;
            zip.write_all(b"Offline fixture")?;
            let plan = archive::plan(
                zip.finish()?,
                &root,
                &home,
                "Fixture".to_owned(),
                vec![],
                true,
            )?;
            let mut summary = plan.summary();
            let token = unique();
            summary["token"] = json!(token);
            session.plan = Some((token, plan));
            return Ok(summary);
        }
        "extSmokeState" if app.smoke => {
            let file = app.lock().home.join("Mods/sandbox/Fixture/readme.txt");
            return Ok(json!(
                fs::read_to_string(file).ok().as_deref() == Some("Offline fixture")
            ));
        }
        "extPortal" => return portal::launch(app, q),
        "extRemoveSaved" => {
            ensure!(flag(q, "approved"), "@25");
            let mut st = app.lock();
            vault::remove(&mut st, id)?;
            app.send(st.snapshot());
        }
        "extSite" => {
            app.lock().online()?;
            let url = remote::SITES
                .get(id.parse::<usize>().unwrap_or(usize::MAX))
                .ok_or_else(|| anyhow!("@21"))?;
            commands::open(url)?;
        }
        "extIndex" => {
            if !session.index.contains_key(id) {
                app.lock().online()?;
                let rows = catalog::load(app, id).await.map_err(|e| error(e, "@21"))?;
                session.index.insert(id.into(), rows);
            }
            return Ok(Value::Array(
                session.index[id]
                    .iter()
                    .enumerate()
                    .map(|(index, row)| row.card(index))
                    .collect(),
            ));
        }
        "extRecent" => {
            session.recent = recent::downloads()
                .as_deref()
                .map(recent::list)
                .unwrap_or_default();
            return Ok(json!(
                session
                    .recent
                    .iter()
                    .map(recent::Zip::summary)
                    .collect::<Vec<_>>()
            ));
        }
        "extFolder" => {
            if let Some(dir) = rfd::AsyncFileDialog::new().pick_folder().await {
                let p = dir.path().to_owned();
                valid_root(&p, &app.lock().home)?;
                session.manual = Some((id.to_owned(), p.clone()));
                session.plan = None;
                return Ok(json!(p));
            }
        }
        "extCatalog" => {
            app.lock().online()?;
            if reqwest::Url::parse(s(q, "text").trim())
                .is_ok_and(|u| portal::provider(&u).is_some() && !portal::is_direct(&u))
            {
                portal::launch(app, q)?;
                return Ok(json!({"browser":true}));
            }
            session.choices.clear();
            session.plan = None;
            session.choices = remote::choices(app, s(q, "text"))
                .await
                .map_err(|e| error(e, "@21"))?;
            ensure!(!session.choices.is_empty(), "@16");
            return Ok(json!(
                session
                    .choices
                    .iter()
                    .map(|c| json!({"title":c.title,"deps":c.deps}))
                    .collect::<Vec<_>>()
            ));
        }
        "extPrepare" => {
            session.plan = None;
            let manual = flag(q, "manual") || id.is_empty();
            let (root, home) = {
                let st = app.lock();
                let root = if manual {
                    session
                        .manual
                        .as_ref()
                        .filter(|(key, _)| key == id)
                        .map(|(_, p)| p.clone())
                } else {
                    st.game_roots.get(id).filter(|p| p.is_dir()).cloned()
                };
                (root, st.home.clone())
            };
            let key = s(q, "saved");
            let (f, title, deps) = if !key.is_empty() {
                ensure!(root.is_some(), "@23");
                let row = arr(&app.lock().db["packages"])
                    .iter()
                    .find(|r| r["id"] == key && r["app"] == id)
                    .cloned()
                    .ok_or_else(|| anyhow!("@24"))?;
                let f = vault::load(&home, &row).map_err(|_| anyhow!("@24"))?;
                (
                    f,
                    s(&row, "title").to_owned(),
                    arr(&row["deps"])
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect(),
                )
            } else if let Some(index) = q["entry"].as_u64() {
                app.lock().online()?;
                let entry = session
                    .index
                    .get(id)
                    .and_then(|rows| rows.get(index as usize))
                    .ok_or_else(|| anyhow!("@21"))?;
                entry.download(app).await.map_err(|e| error(e, "@21"))?
            } else if flag(q, "local") || q["recent"].is_u64() {
                let p = if let Some(index) = q["recent"].as_u64() {
                    let file = session
                        .recent
                        .get(index as usize)
                        .ok_or_else(|| anyhow!("@24"))?;
                    ensure!(file.unchanged(), "@24");
                    file.path.clone()
                } else {
                    let Some(file) = rfd::AsyncFileDialog::new()
                        .add_filter("ZIP / DLL", &["zip", "dll"])
                        .pick_file()
                        .await
                    else {
                        return Ok(Value::Null);
                    };
                    file.path().to_owned()
                };
                ensure!(
                    p.is_absolute()
                        && !p.to_string_lossy().starts_with('\\')
                        && scan::ordinary(&p)
                        && p.is_file(),
                    "@16"
                );
                let mut out = tempfile::tempfile().map_err(|_| anyhow!("@16"))?;
                let input = fs::File::open(&p).map_err(|_| anyhow!("@16"))?;
                let bytes = std::io::copy(&mut input.take(remote::MAX + 1), &mut out)
                    .map_err(|_| anyhow!("@16"))?;
                ensure!(bytes <= remote::MAX, "@16");
                let title = filename(&p);
                let file = if title.to_ascii_lowercase().ends_with(".dll") {
                    vault::wrap_dll(out, &title)?
                } else {
                    out
                };
                (file, title, Vec::new())
            } else {
                app.lock().online()?;
                let i = q["index"].as_u64().ok_or_else(|| anyhow!("@21"))? as usize;
                let c = session.choices.get(i).ok_or_else(|| anyhow!("@21"))?;
                let f = remote::fetch(app, c).await.map_err(|e| error(e, "@21"))?;
                (f, c.title.clone(), c.deps.clone())
            };
            if key.is_empty() && (root.is_none() || flag(q, "later")) {
                let record = vault::save(app, id, s(q, "gameName"), f, &title, &deps)
                    .map_err(|e| error(e, "@16"))?;
                return Ok(json!({"saved":record}));
            }
            let root = root.ok_or_else(|| anyhow!("@23"))?;
            let p =
                archive::plan(f, &root, &home, title, deps, manual).map_err(|e| error(e, "@16"))?;
            let token = unique();
            let mut summary = p.summary();
            summary["token"] = json!(token);
            session.plan = Some((token, p));
            return Ok(summary);
        }
        "extInstall" => {
            let home = {
                let st = app.lock();
                ensure!(!st.reset && !st.running, "@25");
                st.home.clone()
            };
            let (token, plan) = session.plan.take().ok_or_else(|| anyhow!("@25"))?;
            ensure!(token == id && flag(q, "accepted"), "@25");
            let kind = plan.kind;
            let count = plan.paths.len();
            let receipt = tokio::task::spawn_blocking(move || plan.install(&home))
                .await
                .map_err(|_| anyhow!("@16"))?
                .map_err(|e| error(e, "@16"))?;
            let summary = json!({"id":token,"root":receipt.root,"title":receipt.title,"kind":kind,"count":count,"date":now()});
            session.receipts.insert(token, receipt);
            let mut st = app.lock();
            // Persist a display-only record. Undo still requires a receipt held in memory.
            let log = list(&mut st.db["externalLog"]);
            log.insert(0, summary.clone());
            log.truncate(100);
            if app.update(&st).is_err() {
                app.send(json!({"toast":ui::label(s(&st.db,"language"),39),"failed":true}));
            }
            app.notice(&mut st, 104, s(&summary, "title"));
            return Ok(summary);
        }
        "extUndo" => {
            let home = app.lock().home.clone();
            let r = session.receipts.get_mut(id).ok_or_else(|| anyhow!("@24"))?;
            r.undo(&home).map_err(|e| error(e, "@24"))?;
            session.receipts.remove(id);
            let mut st = app.lock();
            list(&mut st.db["externalLog"]).retain(|r| s(r, "id") != id);
            app.update(&st)?;
        }
        "extClearLog" => {
            ensure!(flag(q, "approved"), "@25");
            let mut st = app.lock();
            list(&mut st.db["externalLog"]).clear();
            app.update(&st)?;
        }
        "extDiscard" => {
            if session.plan.as_ref().is_some_and(|(key, _)| key == id) {
                session.plan = None;
            }
        }
        _ => bail!("@25"),
    }
    Ok(Value::Null)
}
pub fn site(url: &str) -> bool {
    remote::SITES.contains(&url)
}
