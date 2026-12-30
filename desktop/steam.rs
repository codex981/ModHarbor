use crate::*;
use base64::Engine;
use regex::Regex;
use sha2::{Digest, Sha256};
use steamwire::{
    Config, SteamClient,
    handlers::{auth::AuthSessionDetails, user::LogOnDetails},
    protos::steam::*,
};
use tokio::time::{Duration, timeout};

#[derive(Default)]
pub struct Session(tokio::sync::Mutex<Option<(Arc<SteamClient>, bool)>>);
fn qr(app: &App, url: &str) -> Result<()> {
    let code = qrcode::QrCode::new(url)?;
    let n = (code.width() + 8) * 6;
    let mut data = vec![255; n * n];
    for y in 0..code.width() {
        for x in 0..code.width() {
            if code[(x, y)] == qrcode::Color::Dark {
                for h in 0..6 {
                    let offset = ((y + 4) * 6 + h) * n + (x + 4) * 6;
                    data[offset..offset + 6].fill(0)
                }
            }
        }
    }
    let mut output = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut output, n as u32, n as u32);
        enc.set_color(png::ColorType::Grayscale);
        enc.write_header()?.write_image_data(&data)?;
    }
    app.send(json!({"qr":base64::engine::general_purpose::STANDARD.encode(output)}));
    Ok(())
}
impl Session {
    pub async fn clear(&self) {
        if let Some((c, _)) = self.0.lock().await.take() {
            let _ = c.log_off();
        }
    }
    pub async fn get(&self, app: &App, login: bool) -> Result<Arc<SteamClient>> {
        let mut lock = self.0.lock().await;
        let generation = {
            let st = app.lock();
            st.online()?;
            st.offline_generation
        };
        if let Some((client, signed)) = lock.as_ref() {
            if client.is_connected() && (!login || *signed) {
                return Ok(client.clone());
            }
            if *signed && !login {
                app.lock().signed = false;
                bail!("سجّل الدخول مجددًا لاستئناف هذا التنزيل.")
            }
        }
        if let Some((client, _)) = lock.take() {
            let _ = client.log_off();
        }
        let (client, mut events) = timeout(
            Duration::from_secs(25),
            SteamClient::connect(Config::default()),
        )
        .await??;
        tokio::spawn(async move { while events.recv().await.is_some() {} });
        if login {
            let mut auth = client
                .begin_auth_session_via_qr(&AuthSessionDetails {
                    persistent: false,
                    device_friendly_name: "ModHarbor Rust".into(),
                    ..Default::default()
                })
                .await?;
            qr(app, auth.challenge_url())?;
            let tokens = timeout(
                Duration::from_secs(180),
                auth.wait(|url| {
                    let _ = qr(app, url);
                }),
            )
            .await??;
            client
                .log_on(LogOnDetails {
                    username: tokens.account_name,
                    access_token: Some(tokens.refresh_token),
                    ..Default::default()
                })
                .await?;
        } else {
            timeout(Duration::from_secs(20), client.log_on_anonymous()).await??;
        }
        let mut st = app.lock();
        ensure!(st.offline_generation == generation && !flag(&st.db, "offline"));
        st.signed = login;
        let c = Arc::new(client);
        *lock = Some((c.clone(), login));
        Ok(c)
    }
}
fn item(f: &PublishedFileDetails) -> Option<Value> {
    if f.result() != 1 || f.file_type() == 2 || f.consumer_appid() == 0 || f.publishedfileid() == 0
    {
        return None;
    }
    static VER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^[vV]?(\d{1,4}\.\d{1,4}(?:\.\d{1,6})?)\.?[xX]?$").unwrap());
    let versions: Vec<_> = f
        .tags
        .iter()
        .filter_map(|t| VER.captures(t.tag()).map(|c| c[1].to_string()))
        .collect();
    let required: Vec<_> = f
        .children
        .iter()
        .filter(|c| {
            c.publishedfileid() != 0
                && c.publishedfileid() != f.publishedfileid()
                && c.file_type() != 2
        })
        .map(|c| c.publishedfileid().to_string())
        .collect();
    let votes = f.vote_data.as_ref();
    Some(
        json!({"id":f.publishedfileid().to_string(),"app":f.consumer_appid().to_string(),"title":f.title(),"time":f.time_updated(),"manifest":if f.hcontent_file()==0{String::new()}else{f.hcontent_file().to_string()},
    "size":f.file_size(),"image":f.preview_url(),"fileName":f.filename(),"requires":required,"versions":versions,"incompatible":f.incompatible(),"subscribers":f.lifetime_subscriptions(),"up":votes.map(|v|v.votes_up()),"down":votes.map(|v|v.votes_down()),"created":f.time_created()}),
    )
}
pub async fn details(app: &App, ids: &[String]) -> Result<HashMap<String, Value>> {
    let mut result = HashMap::new();
    if ids.is_empty() {
        return Ok(result);
    }
    let c = app.steam.get(app, false).await?;
    for batch in ids.chunks(50) {
        app.lock().online()?;
        let req = CPublishedFileGetDetailsRequest {
            publishedfileids: batch
                .iter()
                .map(|id| id.parse())
                .collect::<std::result::Result<_, _>>()?,
            includechildren: Some(true),
            includetags: Some(true),
            includevotes: Some(true),
            ..Default::default()
        };
        let r: CPublishedFileGetDetailsResponse =
            c.call_service("PublishedFile.GetDetails#1", req).await?;
        for i in r.publishedfiledetails.iter().filter_map(item) {
            result.insert(s(&i, "id").into(), i);
        }
    }
    Ok(result)
}
pub async fn browse(app: &App, q: &Value) -> Result<Value> {
    let id = s(q, "id");
    let page = num(q, "page").max(1);
    ensure!(app_id(id) && page <= 1000 && s(q, "text").len() < 700);
    let sort = s(q, "sort");
    let term = s(q, "text").trim();
    let order = match sort {
        "new" => 1,
        "updated" => 21,
        "trend" => 3,
        "popular" => 9,
        "votes" => 11,
        "rating" => 0,
        _ if !term.is_empty() => 12,
        _ => 0,
    };
    let days = num(q, "days") as u32;
    let mut req = CPublishedFileQueryFilesRequest {
        appid: Some(id.parse()?),
        page: Some(page as u32),
        numperpage: Some(18),
        search_text: Some(term.into()),
        return_details: Some(true),
        return_children: Some(true),
        return_vote_data: Some(true),
        return_tags: Some(true),
        query_type: Some(order),
        days: Some(if days == 0 { 30 } else { days }),
        ..Default::default()
    };
    if matches!(days, 1 | 7 | 30 | 365) {
        let dates = c_published_file_query_files_request::DateRange {
            timestamp_start: Some(now() as u32 - days * 86400),
            timestamp_end: Some(now() as u32),
        };
        if sort == "updated" {
            req.date_range_updated = Some(dates)
        } else {
            req.date_range_created = Some(dates)
        }
    }
    let c = app.steam.get(app, false).await?;
    let r: CPublishedFileQueryFilesResponse =
        c.call_service("PublishedFile.QueryFiles#1", req).await?;
    let items: Vec<_> = r
        .publishedfiledetails
        .iter()
        .filter_map(item)
        .filter(|i| i["app"] == id)
        .collect();
    Ok(json!({"total":r.total(),"items":items}))
}
pub async fn history(app: &App, id: &str, page: u64) -> Result<Value> {
    ensure!(valid(id) && page <= 10000);
    let c = app.steam.get(app, false).await?;
    let r: CPublishedFileGetChangeHistoryResponse = c
        .call_service(
            "PublishedFile.GetChangeHistory#1",
            CPublishedFileGetChangeHistoryRequest {
                publishedfileid: Some(id.parse()?),
                startindex: Some((page.saturating_sub(1) * 20) as u32),
                count: Some(20),
                ..Default::default()
            },
        )
        .await?;
    let rows:Vec<_>=r.changes.iter().map(|rev|json!({"time":rev.timestamp(),"manifest":if rev.manifest_id()==0{String::new()}else{rev.manifest_id().to_string()},"notes":rev.change_description(),"min":rev.snapshot_game_branch_min(),"max":rev.snapshot_game_branch_max()})).collect();
    Ok(json!({"rows":rows,"total":r.total()}))
}
pub async fn subscriptions(app: &App) -> Result<Value> {
    let c = app.steam.get(app, false).await?;
    ensure!(app.lock().signed);
    let uid = c.steam_id().ok_or_else(|| anyhow!("Steam"))?.as_u64();
    let mut items = Vec::new();
    let mut games = json!({});
    let mut seen = HashSet::new();
    let mut count = 0;
    for page in 1..=2000 {
        {
            let st = app.lock();
            st.online()?;
            ensure!(st.signed);
        }
        let req = CPublishedFileGetUserFilesRequest {
            steamid: Some(uid),
            appid: Some(0),
            r#type: Some("mysubscriptions".into()),
            page: Some(page),
            numperpage: Some(50),
            sortmethod: Some("lastupdated".into()),
            return_apps: Some(true),
            return_tags: Some(true),
            return_children: Some(true),
            ..Default::default()
        };
        let r: CPublishedFileGetUserFilesResponse =
            c.call_service("PublishedFile.GetUserFiles#1", req).await?;
        for g in &r.apps {
            games[g.appid().to_string()] = json!(g.name())
        }
        let before = seen.len();
        for f in &r.publishedfiledetails {
            if seen.insert(f.publishedfileid()) {
                if let Some(i) = item(f) {
                    items.push(i)
                }
            }
        }
        count += r.publishedfiledetails.len();
        app.send(json!({"subscriptionProgress":{"received":count,"total":r.total()}}));
        if count >= r.total() as usize {
            return Ok(
                json!({"owner":hex::encode(Sha256::digest(format!("ModHarbor/{uid}"))),"synced":now(),"items":items,"games":games}),
            );
        }
        ensure!(seen.len() > before);
    }
    bail!("تعذّر جلب الاشتراكات من حساب Steam.")
}
pub async fn search(app: &App, text: &str) -> Result<Value> {
    app.lock().online()?;
    let data: Value = app
        .net
        .get("https://store.steampowered.com/api/storesearch/")
        .query(&[("term", text), ("cc", "us"), ("l", "english")])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(Value::Array(
        arr(&data["items"])
            .iter()
            .filter(|g| num(g, "id") > 0)
            .map(|g| new_game(&num(g, "id").to_string(), s(g, "name")))
            .collect(),
    ))
}
pub async fn lookup(app: &App, id: &str) -> Result<String> {
    ensure!(app_id(id));
    app.lock().online()?;
    let data: Value = app
        .net
        .get("https://store.steampowered.com/api/appdetails")
        .query(&[("appids", id), ("filters", "basic")])
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    ensure!(flag(&data[id], "success"));
    Ok(s(&data[id]["data"], "name").to_owned())
}
pub const SHARE: &str = "https://github.com/codex981/ModHarbor#mods=";
pub const WORKSHOP: &str = "https://steamcommunity.com/sharedfiles/filedetails/?id=";
pub fn parse(text: &str) -> Result<Vec<String>> {
    let mut ids = vec![];
    let mut seen = HashSet::new();
    for word in text
        .split(|c: char| c.is_whitespace() || ",،;".contains(c))
        .filter(|s| !s.is_empty())
    {
        let keys = if let Some(list) = word.strip_prefix(SHARE) {
            list.split('-').map(str::to_owned).collect::<Vec<_>>()
        } else if let Ok(url) = reqwest::Url::parse(word) {
            ensure!(
                matches!(
                    url.host_str(),
                    Some("steamcommunity.com" | "www.steamcommunity.com")
                ) && matches!(
                    url.path().trim_end_matches('/'),
                    "/workshop/filedetails" | "/sharedfiles/filedetails"
                ),
                "رقم Steam غير صالح."
            );
            vec![
                url.query_pairs()
                    .find(|(k, _)| k == "id")
                    .map(|(_, v)| v.to_string())
                    .unwrap_or_default(),
            ]
        } else {
            vec![word.to_owned()]
        };
        for id in keys {
            ensure!(valid(&id), "رقم Steam غير صالح.");
            if seen.insert(id.clone()) {
                ids.push(id)
            }
        }
    }
    ensure!(
        (1..=2000).contains(&ids.len()),
        "أدخل من رابط واحد إلى 2000 رابط."
    );
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clipboard_formats() {
        assert_eq!(parse(&format!("{SHARE}5-10-5")).unwrap(), ["5", "10"]);
        assert!(parse("https://example.com/id=1").is_err());
        assert_eq!(parse(&format!("{WORKSHOP}123")).unwrap(), ["123"]);
    }
    #[tokio::test]
    #[ignore = "Public Steam service check. No account data."]
    async fn live_anonymous() {
        let (client, mut events) = SteamClient::connect(Config::default()).await.unwrap();
        tokio::spawn(async move { while events.recv().await.is_some() {} });
        client.log_on_anonymous().await.unwrap();
        let r: CPublishedFileGetDetailsResponse = client
            .call_service(
                "PublishedFile.GetDetails#1",
                CPublishedFileGetDetailsRequest {
                    publishedfileids: vec![2009463077],
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        let i = item(&r.publishedfiledetails[0]).unwrap();
        assert_eq!(i["app"], "294100");
        assert!(valid(s(&i, "manifest")));
        let _ = client.log_off();
    }
    #[tokio::test]
    #[ignore = "Requests an ephemeral challenge, never prints it or polls for account approval."]
    async fn live_challenge() {
        let (client, _) = SteamClient::connect(Config::default()).await.unwrap();
        let auth = client
            .begin_auth_session_via_qr(&AuthSessionDetails {
                persistent: false,
                device_friendly_name: "ModHarbor Rust".into(),
                ..Default::default()
            })
            .await
            .unwrap();
        assert!(!auth.challenge_url().is_empty());
        assert!(qrcode::QrCode::new(auth.challenge_url()).is_ok());
    }
}
