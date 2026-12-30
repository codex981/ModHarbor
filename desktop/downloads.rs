use crate::*;
use futures_util::{StreamExt, stream};
use sha1::{Digest, Sha1};
use std::time::Duration;
use steamwire::{
    cdn::{CdnClient, ChunkData, Server},
    enums::EDepotFileFlag,
};
use tokio::io::AsyncWriteExt;

struct Stage(PathBuf);
impl Drop for Stage {
    fn drop(&mut self) {
        if scan::ordinary(&self.0) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}
struct Meter {
    start: Instant,
    last: Option<Instant>,
    done: u64,
    net: u64,
    total: u64,
}
impl Meter {
    fn add(&mut self, app: &App, amount: u64, cached: bool) {
        self.done += amount;
        if !cached {
            self.net += amount
        }
        if self.last.is_some_and(|t| t.elapsed().as_millis() < 140) && self.done < self.total {
            return;
        }
        self.last = Some(Instant::now());
        let elapsed = self.start.elapsed();
        let speed = (self.net as f64 / elapsed.as_secs_f64().max(0.1)) as u64;
        let v = json!({"percent":self.done.saturating_mul(100)/self.total.max(1),"done":self.done,"total":self.total,"elapsed":elapsed.as_secs(),"bytesPerSecond":speed,"seconds":self.total.saturating_sub(self.done).checked_div(speed)});
        app.lock().transfer = v.clone();
        app.send(json!({"transfer":v}));
    }
}
struct Source<'a> {
    client: &'a CdnClient,
    servers: &'a [Server],
    key: &'a [u8],
    depot: u32,
    ticket: Option<String>,
    cache: PathBuf,
}
fn correct(data: &[u8], chunk: &ChunkData) -> bool {
    data.len() == chunk.uncompressed_length as usize && Sha1::digest(data)[..] == chunk.chunk_id
}
impl Source<'_> {
    async fn chunk(&self, c: &ChunkData) -> Result<(Vec<u8>, bool)> {
        ensure!(
            c.chunk_id.len() == 20
                && c.uncompressed_length <= 16 * 1024 * 1024
                && c.compressed_length <= 32 * 1024 * 1024,
            "بيانات الملف غير متسقة."
        );
        let path = self.cache.join(hex::encode(&c.chunk_id));
        if scan::ordinary(&path) && path.metadata()?.len() == c.uncompressed_length as u64 {
            if let Ok(data) = tokio::fs::read(&path).await {
                if correct(&data, c) {
                    return Ok((data, true));
                }
            }
        }
        for (i, server) in self.servers.iter().take(4).enumerate() {
            let ticket = if i == 0 { self.ticket.as_deref() } else { None };
            if let Ok(Ok(data)) = tokio::time::timeout(
                Duration::from_secs(30),
                self.client.download_depot_chunk(
                    self.depot,
                    c,
                    server,
                    Some(self.key),
                    None,
                    ticket,
                ),
            )
            .await
            {
                if !correct(&data, c) {
                    continue;
                }
                let tmp = self.cache.join(unique());
                tokio::fs::write(&tmp, &data).await?;
                tokio::fs::rename(tmp, &path).await?;
                return Ok((data, false));
            }
        }
        bail!("تعذّر الاتصال بخدمة Steam. تحقّق من الإنترنت وأعد المحاولة.")
    }
}
fn relative(name: &str) -> Result<PathBuf> {
    ensure!(
        name.split(['\\', '/']).all(safe_name),
        "اسم ملف غير صالح في الحزمة."
    );
    Ok(PathBuf::from(name.replace('/', "\\")))
}
async fn download(app: &App, job: &Value) -> Result<()> {
    let mut item = job["item"].clone();
    let game = s(&item, "app").to_owned();
    let id = s(&item, "id").to_owned();
    ensure!(
        app_id(&game) && valid(&id) && valid(s(&item, "manifest")),
        "لم يسمح Steam بتنزيل هذه النسخة. قد تتطلب اللعبة حسابًا يملكها أو قد تكون النسخة غير متاحة."
    );
    let appid = game.parse::<u32>()?;
    let mid = num_string(&item, "manifest")?;
    let (root, cache) = {
        let st = app.lock();
        st.online()?;
        let root = st.destination(&game);
        valid_root(&root, &st.home)?;
        ensure!(Path::new(s(job, "root")) == root);
        (
            root,
            st.home
                .join("Partial")
                .join(&game)
                .join(&id)
                .join(mid.to_string()),
        )
    };
    let c = app.steam.get(app, false).await?;
    ensure!(
        !flag(job, "account") || app.lock().signed,
        "سجّل الدخول لاستئناف مهام الحساب."
    );
    let depot = c
        .pics_get_product_info(&[appid.into()], &[])
        .await
        .ok()
        .and_then(|r| {
            r.apps.get(&appid)?.key_values["depots"]["workshopdepot"]
                .as_str()?
                .parse::<u32>()
                .ok()
        })
        .filter(|&id| id > 0)
        .unwrap_or(appid);
    let (key, code, servers) = tokio::try_join!(
        c.get_depot_decryption_key(depot, appid),
        c.get_manifest_request_code(depot, appid, mid, None, None),
        c.get_servers_for_steam_pipe(None, None)
    )?;
    ensure!(code != 0);
    let mut servers: Vec<_> = servers
        .into_iter()
        .filter(|s| {
            matches!(s.server_type.as_str(), "SteamCache" | "CDN")
                && (s.allowed_app_ids.is_empty() || s.allowed_app_ids.contains(&appid))
        })
        .take(6)
        .collect();
    let cdn = &app.cdn;
    let mut selected = None;
    for (n, server) in servers.iter().enumerate() {
        let mut ticket = None;
        let mut info = cdn
            .download_manifest(depot, mid, code, server, Some(&key), None, None)
            .await;
        if info.is_err() {
            if let Ok(auth) = c.get_cdn_auth_token(appid, depot, &server.host).await {
                ticket = Some(auth.token);
                info = cdn
                    .download_manifest(
                        depot,
                        mid,
                        code,
                        server,
                        Some(&key),
                        None,
                        ticket.as_deref(),
                    )
                    .await;
            }
        }
        if let Ok(m) = info {
            if m.depot_id == depot && m.manifest_gid == mid && !m.filenames_encrypted {
                selected = Some((n, m, ticket));
                break;
            }
        }
    }
    let (idx,m,ticket)=selected.ok_or_else(||anyhow!("لم يسمح Steam بتنزيل هذه النسخة. قد تتطلب اللعبة حسابًا يملكها أو قد تكون النسخة غير متاحة."))?;
    servers.swap(0, idx);
    for ancestor in cache.ancestors() {
        if ancestor.symlink_metadata().is_ok() {
            ensure!(scan::ordinary(ancestor))
        }
    }
    fs::create_dir_all(&cache)?;
    fs::create_dir_all(&root)?;
    let stage = Stage(root.join(format!(".modharbor-{}", unique())));
    fs::create_dir(&stage.0)?;
    let source = Source {
        client: cdn,
        servers: &servers,
        depot,
        key: &key,
        ticket,
        cache: cache.clone(),
    };
    let mut seen = HashSet::new();
    let mut meter = Meter {
        start: Instant::now(),
        last: None,
        done: 0,
        net: 0,
        total: m.total_uncompressed_size,
    };
    meter.add(app, 0, false);
    for mut file in m.files {
        ensure!(
            !file.flags.contains(EDepotFileFlag::Symlink)
                && file.link_target.as_deref().unwrap_or_default().is_empty(),
            "الحزمة تحتوي على رابط أو ملف متكرر."
        );
        if file.flags.contains(EDepotFileFlag::Directory) {
            continue;
        }
        let path = stage.0.join(relative(&file.file_name)?);
        ensure!(seen.insert(path.to_string_lossy().to_lowercase()));
        tokio::fs::create_dir_all(path.parent().unwrap()).await?;
        let mut f = tokio::fs::File::create_new(&path).await?;
        let mut hash = Sha1::new();
        file.chunks.sort_by_key(|c| c.offset);
        let mut bytes = 0;
        for c in &file.chunks {
            ensure!(
                c.offset == bytes
                    && c.offset <= file.total_size
                    && u64::from(c.uncompressed_length) <= file.total_size - c.offset
            );
            bytes += u64::from(c.uncompressed_length)
        }
        ensure!(bytes == file.total_size);
        let mut jobs = stream::iter(
            file.chunks
                .iter()
                .map(|c| source.chunk(c))
                .collect::<Vec<_>>(),
        )
        .buffered(6);
        while let Some(chunk) = jobs.next().await {
            let (data, cached) = chunk?;
            f.write_all(&data).await?;
            hash.update(&data);
            meter.add(app, data.len() as u64, cached);
        }
        f.flush().await?;
        ensure!(
            hash.finalize()[..] == file.file_hash,
            "فشل التحقق من سلامة ملف المود."
        );
    }
    ensure!(
        !seen.is_empty() && meter.done == meter.total,
        "الملف غير مكتمل."
    );
    item["size"] = json!(meter.done);
    {
        let mut st = app.lock();
        let kind = if flag(job, "historical") {
            "older"
        } else if st.db["mods"][&id]["source"] == "managed" {
            "update"
        } else {
            "download"
        };
        st.install(&item, &stage.0, kind)?;
        st.save()?;
    }
    let _ = fs::remove_dir_all(cache);
    Ok(())
}
fn num_string(item: &Value, key: &str) -> Result<u64> {
    Ok(s(item, key).parse()?)
}
pub fn enqueue(st: &mut State, items: Vec<Value>, historical: bool) -> Result<usize> {
    st.online()?;
    let mut jobs = vec![];
    for i in items {
        let (game, id) = (s(&i, "app"), s(&i, "id"));
        ensure!(app_id(game) && valid(id) && !st.db["games"][game].is_null());
        if arr(&st.db["queue"])
            .iter()
            .chain(&jobs)
            .any(|j| j["item"]["id"] == id)
        {
            continue;
        }
        let root = st.destination(game);
        valid_root(&root, &st.home)?;
        jobs.push(json!({"item":i,"root":root,"account":st.signed,"historical":historical}));
    }
    let n = jobs.len();
    list(&mut st.db["queue"]).extend(jobs);
    Ok(n)
}
pub fn start(app: &Arc<App>) {
    let app = app.clone();
    {
        let mut st = app.lock();
        if st.running || st.paused || flag(&st.db, "offline") || arr(&st.db["queue"]).is_empty() {
            return;
        }
        st.running = true;
    }
    tokio::spawn(async move {
        loop {
            let (job, stop) = {
                let mut st = app.lock();
                let job = st.db["queue"][0].clone();
                if flag(&job, "account") && !st.signed {
                    st.paused = true;
                    app.notice(&mut st, 103, "")
                }
                if job.is_null() || st.paused || flag(&st.db, "offline") {
                    st.running = false;
                    st.phase.clear();
                    st.cancel = None;
                    if !st.paused {
                        st.transfer = Value::Null
                    }
                    let _ = app.update(&st);
                    break;
                }
                st.phase = ui::label(s(&st.db, "language"), 111);
                st.transfer = Value::Null;
                let stop = Arc::new(Notify::new());
                st.cancel = Some(stop.clone());
                app.send(st.snapshot());
                (job, stop)
            };
            let run = async {
                let mut attempts = 0;
                loop {
                    match download(&app, &job).await {
                        Ok(()) => return Ok(()),
                        Err(e)
                            if attempts >= 4
                                || e.downcast_ref::<std::io::Error>().is_some()
                                || e.to_string().contains("لم يسمح")
                                || !valid(s(&job["item"], "manifest")) =>
                        {
                            return Err(e);
                        }
                        Err(_) => {
                            attempts += 1;
                            for left in (1..=5 * attempts).rev() {
                                app.send(json!({"retrySeconds":left}));
                                tokio::select! {_=app.retry.notified()=>break,_=tokio::time::sleep(Duration::from_secs(1))=>{}}
                            }
                            app.send(json!({"retrySeconds":0}));
                        }
                    }
                }
            };
            let result = tokio::select! {biased; r=run=>Some(r),_=stop.notified()=>None};
            let mut st = app.lock();
            st.cancel = None;
            let title = s(&job["item"], "title");
            match result {
                Some(Ok(())) => app.notice(&mut st, 104, title),
                Some(Err(e)) => {
                    let msg = ui::error(s(&st.db, "language"), &e);
                    st.paused = true;
                    app.notice(&mut st, 110, title);
                    app.send(json!({"toast":msg,"failed":true}));
                    list(&mut st.db["history"]).insert(
                        0,
                        json!({"item":job["item"],"kind":"failed","date":now(),"error":msg}),
                    );
                    continue;
                }
                None if st.paused => continue,
                None => list(&mut st.db["history"])
                    .insert(0, json!({"item":job["item"],"kind":"cancel","date":now()})),
            }
            list(&mut st.db["queue"]).remove(0);
            if st.save().is_err() {
                st.paused = true
            }
        }
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_file_escape() {
        for path in [
            "../x",
            r"C:\file",
            r"\\host\share",
            "CON.txt",
            "abc:meta",
            "a/.. /file",
        ] {
            assert!(relative(path).is_err());
        }
        assert!(relative("About/About.xml").is_ok());
    }
}
