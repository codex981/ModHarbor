//! Public catalog requests. URLs from the webview and package metadata never go straight to the downloader.
use crate::*;
use reqwest::{Client, Url};
use std::{io::Write, time::Duration};
pub const MAX: u64 = 256 * 1024 * 1024;
pub const SITES: [&str; 9] = [
    "https://thunderstore.io/",
    "https://gamebanana.com/mods",
    "https://www.moddb.com/mods",
    "https://www.nexusmods.com/",
    "https://www.curseforge.com/",
    "https://smapi.io/",
    "https://github.com/BepInEx/BepInEx/releases",
    "https://skse.silverlock.org/",
    "https://github.com/hk-modding/api/releases",
];
#[derive(Debug, PartialEq)]
enum Link {
    Thunder(String, String, Option<String>),
    Mod(String),
    File(String),
    Release(String, String),
}
fn word(s: &str) -> bool {
    !s.is_empty() && s.len() <= 100 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}
fn link(text: &str) -> Option<Link> {
    if text.len() > 4096 {
        return None;
    }
    let u = Url::parse(text.trim()).ok()?;
    if u.scheme() != "https"
        || !u.username().is_empty()
        || u.password().is_some()
        || u.port().is_some()
    {
        return None;
    }
    if super::portal::is_direct(&u) {
        let label = u
            .path_segments()
            .and_then(|mut s| s.next_back())
            .filter(|s| s.to_ascii_lowercase().ends_with(".zip") && s.len() < 160)
            .unwrap_or("ZIP");
        return Some(Link::Release(
            format!("{} · {label}", u.host_str()?),
            u.to_string(),
        ));
    }
    let p: Vec<_> = u.path().trim_matches('/').split('/').collect();
    match (u.host_str()?, p.as_slice()) {
        ("thunderstore.io", ["c", _, "p", o, n] | ["package", o, n]) if word(o) && word(n) => {
            Some(Link::Thunder(o.to_string(), n.to_string(), None))
        }
        (
            "thunderstore.io",
            ["package", "download", o, n, v] | ["c", _, "p", o, n, v] | ["package", o, n, v],
        ) if word(o) && word(n) && version(v) => Some(Link::Thunder(
            o.to_string(),
            n.to_string(),
            Some(v.to_string()),
        )),
        ("github.com", [owner, repo, "releases", "download", tag, file])
            if [owner, repo, tag, file].iter().all(|v| {
                !v.is_empty()
                    && v.len() <= 150
                    && v.bytes().all(|c| {
                        c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-' | b'+')
                    })
            }) && file.to_ascii_lowercase().ends_with(".zip")
                && u.query().is_none()
                && u.fragment().is_none() =>
        {
            Some(Link::Release(
                format!("{owner}/{repo} · {file}"),
                u.to_string(),
            ))
        }
        ("gamebanana.com", ["mods", id]) if valid(id) => Some(Link::Mod(id.to_string())),
        ("gamebanana.com", ["dl", id]) if valid(id) => Some(Link::File(id.to_string())),
        _ => None,
    }
}
pub(super) fn valid_package(url: &str) -> bool {
    url.starts_with("https://thunderstore.io/package/download/")
        && matches!(link(url), Some(Link::Thunder(_, _, Some(_))))
        && !url.contains(['?', '#'])
}
fn version(v: &str) -> bool {
    v.len() <= 40
        && v.split('.').count() == 3
        && v.split('.')
            .all(|x| x.parse::<u32>().is_ok() && x.bytes().all(|b| b.is_ascii_digit()))
}
fn provider(url: &Url) -> Option<u8> {
    if url.scheme() != "https"
        || url.password().is_some()
        || !url.username().is_empty()
        || url.port().is_some()
    {
        return None;
    }
    if let Some(id) = super::portal::provider(url) {
        return Some(10 + id);
    }
    match url.host_str()? {
        "thunderstore.io" | "ccdn.thunderstore.io" | "gcdn.thunderstore.io" => Some(0),
        "gamebanana.com" => Some(1),
        "raw.githubusercontent.com" => Some(5),
        "github.com" | "release-assets.githubusercontent.com" | "objects.githubusercontent.com" => {
            Some(2)
        }
        h if h
            .strip_suffix(".gamebanana.com")?
            .strip_prefix("filecache")?
            .parse::<u16>()
            .is_ok() =>
        {
            Some(1)
        }
        _ => None,
    }
}
pub(super) fn client() -> Result<Client> {
    Ok(Client::builder()
        .user_agent("ModHarbor/2.1 (Windows; github.com/codex981/ModHarbor)")
        .https_only(true)
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(180))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            let first = attempt.previous().first().and_then(provider);
            if attempt.previous().len() < 5 && first.is_some() && first == provider(attempt.url()) {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()?)
}
fn online(app: &App, generation: u64) -> Result<()> {
    let st = app.lock();
    ensure!(!st.reset && st.offline_generation == generation, "@21");
    st.online()
}
pub(super) async fn receive(
    app: &App,
    url: &str,
    mut output: impl Write,
    limit: u64,
) -> Result<()> {
    let address = Url::parse(url)?;
    ensure!(provider(&address).is_some(), "@21");
    let generation = app.lock().offline_generation;
    online(app, generation)?;
    let mut r = client()?.get(url).send().await?;
    let total = r.content_length().unwrap_or(0);
    ensure!(r.status().is_success() && total <= limit, "@21");
    let mut count = 0u64;
    let mut tick = Instant::now();
    while let Some(bytes) = r.chunk().await? {
        online(app, generation)?;
        count += bytes.len() as u64;
        ensure!(count <= limit, "@21");
        output.write_all(&bytes)?;
        if limit == MAX && tick.elapsed().as_millis() >= 180 {
            app.send(json!({"externalProgress":{"received":count,"total":total}}));
            tick = Instant::now();
        }
    }
    ensure!(count > 0 && (total == 0 || count == total), "@21");
    Ok(())
}
pub struct Choice {
    pub title: String,
    pub url: String,
    pub deps: Vec<String>,
}
async fn get(app: &App, url: &str) -> Result<Value> {
    let mut output = Vec::new();
    receive(app, url, &mut output, 2 * 1024 * 1024).await?;
    Ok(serde_json::from_slice(&output)?)
}
fn banana(v: &Value) -> Vec<Choice> {
    arr(&v["_aFiles"])
        .iter()
        .filter(|f| {
            s(f, "_sFile").to_ascii_lowercase().ends_with(".zip")
                && !flag(f, "_bIsTrashed")
                && !flag(f, "_bIsDeleted")
                && !flag(f, "_bIsPrivate")
        })
        .filter_map(|f| {
            let id = num(f, "_idRow").to_string();
            if !valid(&id) || link(s(f, "_sDownloadUrl")) != Some(Link::File(id.clone())) {
                return None;
            }
            Some(Choice {
                title: format!("{} · {}", s(v, "_sName"), s(f, "_sFile")),
                url: format!("https://gamebanana.com/dl/{id}"),
                deps: vec![],
            })
        })
        .take(40)
        .collect()
}
pub async fn choices(app: &App, text: &str) -> Result<Vec<Choice>> {
    match link(text).ok_or_else(|| anyhow!("@21"))? {
        Link::Thunder(o, n, pin) => {
            let mut url = format!("https://thunderstore.io/api/experimental/package/{o}/{n}/");
            if let Some(v) = &pin {
                url.push_str(&format!("{v}/"))
            }
            let data = get(app, &url).await?;
            let v = if pin.is_some() {
                &data
            } else {
                &data["latest"]
            };
            let number = s(v, "version_number");
            ensure!(
                version(number)
                    && flag(v, "is_active")
                    && s(v, "namespace") == o
                    && s(v, "name") == n
                    && pin.as_deref().is_none_or(|p| p == number),
                "@21"
            );
            let deps = arr(&v["dependencies"])
                .iter()
                .filter_map(Value::as_str)
                .take(100)
                .map(String::from)
                .collect();
            Ok(vec![Choice {
                title: format!("{o} · {n} {number}"),
                url: format!("https://thunderstore.io/package/download/{o}/{n}/{number}/"),
                deps,
            }])
        }
        Link::Mod(id) => {
            let v = get(
                app,
                &format!("https://gamebanana.com/apiv11/Mod/{id}?_csvProperties=_sName,_aFiles"),
            )
            .await?;
            Ok(banana(&v))
        }
        Link::Release(title, url) => Ok(vec![Choice {
            title,
            url,
            deps: vec![],
        }]),
        Link::File(id) => Ok(vec![Choice {
            title: format!("GameBanana #{id}"),
            url: format!("https://gamebanana.com/dl/{id}"),
            deps: vec![],
        }]),
    }
}
pub async fn fetch(app: &App, c: &Choice) -> Result<fs::File> {
    let mut f = tempfile::tempfile()?;
    receive(app, &c.url, &mut f, MAX).await?;
    Ok(f)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    #[ignore = "Reads two public loader ZIPs into temporary files and checks layouts without installing them."]
    async fn live_loader_plans() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        fs::create_dir(root.join("fixture_Data"))?;
        fs::write(root.join("fixture.exe"), [])?;
        let client = client()?;
        for package in [
            "silksong_modding/BepInExPack_Silksong",
            "denikson/BepInExPack_Valheim",
            "BepInEx/BepInExPack",
        ] {
            let api = format!("https://thunderstore.io/api/experimental/package/{package}/");
            let meta: Value = client
                .get(api)
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            let num = s(&meta["latest"], "version_number");
            ensure!(version(num));
            let url = format!("https://thunderstore.io/package/download/{package}/{num}/");
            let mut r = client.get(&url).send().await?.error_for_status()?;
            let mut file = tempfile::tempfile()?;
            let mut n = 0;
            while let Some(chunk) = r.chunk().await? {
                n += chunk.len();
                ensure!(n < 32 * 1024 * 1024);
                file.write_all(&chunk)?;
            }
            let plan = super::super::archive::plan(
                file,
                root,
                &root.join("profile"),
                package.into(),
                vec![],
                false,
            )?;
            assert_eq!(plan.kind, "BepInExPack");
            assert!(plan.paths.contains(&PathBuf::from("winhttp.dll")));
            assert!(plan.paths.contains(&PathBuf::from("doorstop_config.ini")));
            assert!(!root.join("winhttp.dll").exists());
        }
        Ok(())
    }
    #[test]
    fn provider_limits() {
        assert!(matches!(
            link("https://thunderstore.io/c/valheim/p/denikson/BepInExPack_Valheim/"),
            Some(Link::Thunder(..))
        ));
        assert!(matches!(
            link("https://gamebanana.com/mods/5101?x=y"),
            Some(Link::Mod(_))
        ));
        for bad in [
            "https://github.com/example/repo/releases/download/v1/thing.exe",
            "https://github.com/example/repo/releases/download/v1/thing.zip?token=test",
            "http://gamebanana.com/dl/3",
            "https://thunderstore.io@example.com/package/Hi/Test/",
            "https://gamebanana.com:8443/dl/2",
            "https://thunderstore.io/package/%2e/name/",
            "https://gamebanana.com/dl/0",
        ] {
            assert!(link(bad).is_none())
        }
        assert!(provider(&Url::parse("https://filecache12.gamebanana.com/foo").unwrap()).is_some());
        assert!(
            provider(&Url::parse("https://filecache12.gamebanana.com.example.com/foo").unwrap())
                .is_none()
        );
        assert!(provider(&Url::parse("https://127.0.0.1/").unwrap()).is_none());
    }
    #[test]
    fn public_release_zips() {
        assert!(matches!(
            link("https://github.com/example/mod/releases/download/v1.0/tool-1.0.zip"),
            Some(Link::Release(..))
        ));
        assert_ne!(
            provider(&Url::parse("https://github.com/").unwrap()),
            provider(&Url::parse("https://gamebanana.com/").unwrap())
        );
    }
    #[test]
    fn filter_files() {
        let v = json!({"_aFiles":[{"_sFile":"my.rar","_idRow":4,"_sDownloadUrl":"https://gamebanana.com/dl/4"},{"_sFile":"my.zip","_idRow":5,"_sDownloadUrl":"https://gamebanana.com/dl/5"},{"_sFile":"bad.zip","_idRow":1,"_sDownloadUrl":"https://foo.com/dl/1"}]});
        assert_eq!(banana(&v).len(), 1);
    }
}
