//! The provider window has no application IPC, custom protocol, injected scripts or Steam context.
use super::{remote, vault};
use crate::*;
use reqwest::Url;
use std::{cell::RefCell, rc::Rc};
use tao::{event_loop::EventLoopWindowTarget, window::Window};

#[derive(Clone)]
pub struct Request {
    pub game: String,
    pub title: String,
    pub site: u8,
    pub url: String,
}
pub struct Panel {
    pub web: wry::WebView,
    pub window: Rc<Window>,
    pub site: u8,
    _ctx: WebContext,
}
fn domain(host: &str, base: &str) -> bool {
    host == base || host.strip_suffix(base).is_some_and(|s| s.ends_with('.'))
}
pub fn provider(u: &Url) -> Option<u8> {
    if u.scheme() != "https"
        || !u.username().is_empty()
        || u.password().is_some()
        || u.port().is_some()
    {
        return None;
    }
    let h = u.host_str()?;
    if domain(h, "nexusmods.com") || domain(h, "nexus-cdn.com") {
        Some(3)
    } else if domain(h, "curseforge.com") || domain(h, "forgecdn.net") {
        Some(4)
    } else if domain(h, "moddb.com") || domain(h, "dbolical.com") {
        Some(2)
    } else {
        None
    }
}
fn can_visit(site: u8, s: &str) -> bool {
    Url::parse(s)
        .ok()
        .is_some_and(|u| provider(&u) == Some(site))
}
pub fn is_direct(u: &Url) -> bool {
    let p = u.path().to_ascii_lowercase();
    match provider(u) {
        Some(2) => {
            p.ends_with(".zip")
                || p.starts_with("/downloads/mirror/")
                || p.starts_with("/addons/mirror/")
        }
        Some(3) => {
            p.ends_with(".zip")
                && u.host_str().is_some_and(|h| {
                    h.contains("files.")
                        || h.contains("filedelivery.")
                        || domain(h, "nexus-cdn.com")
                })
        }
        Some(4) => p.ends_with(".zip") && u.host_str().is_some_and(|h| domain(h, "forgecdn.net")),
        _ => false,
    }
}
pub fn target(id: &str, site: u8) -> Option<String> {
    Some(
        match (id, site) {
            ("367520", 3) => "https://www.nexusmods.com/hollowknight/",
            ("1030300", 3) => "https://www.nexusmods.com/hollowknightsilksong/",
            ("489830", 3) => "https://www.nexusmods.com/skyrimspecialedition/",
            ("72850", 3) => "https://www.nexusmods.com/skyrim/",
            ("377160", 3) => "https://www.nexusmods.com/games/fallout4/mods",
            ("413150", 3) => "https://www.nexusmods.com/stardewvalley/",
            (_, 2..=4) => remote::SITES[site as usize],
            _ => return None,
        }
        .into(),
    )
}
pub fn launch(app: &App, q: &Value) -> Result<Value> {
    let game = s(q, "id");
    ensure!(app_id(game), "@23");
    app.lock().online()?;
    let (site, url) = if !s(q, "text").is_empty() {
        let raw = s(q, "text").trim();
        ensure!(raw.len() < 4096, "@21");
        let parsed = Url::parse(raw).map_err(|_| anyhow!("@21"))?;
        (
            provider(&parsed).ok_or_else(|| anyhow!("@21"))?,
            parsed.to_string(),
        )
    } else {
        let site = u8::try_from(num(q, "site")).map_err(|_| anyhow!("@21"))?;
        (site, target(game, site).ok_or_else(|| anyhow!("@21"))?)
    };
    ensure!(can_visit(site, &url), "@21");
    let request = Request {
        game: game.to_owned(),
        title: s(q, "gameName").chars().take(150).collect(),
        site,
        url,
    };
    app.proxy
        .send_event(Message::Provider(request))
        .map_err(|_| anyhow!("@21"))?;
    Ok(json!(true))
}
pub fn report(app: &App, err: anyhow::Error) {
    let lang = s(&app.lock().db, "language").to_owned();
    app.send(json!({"toast":ui::error(&lang,&err),"failed":true}));
}
pub fn open(
    event_loop: &EventLoopWindowTarget<Message>,
    app: Arc<App>,
    rt: tokio::runtime::Handle,
    request: Request,
) -> Result<Panel> {
    let smoke = app.smoke;
    let site = request.site;
    let base = app.lock().home.join("Providers").join(site.to_string());
    let window = Rc::new(
        WindowBuilder::new()
            .with_visible(!smoke)
            .with_title("ModHarbor")
            .with_inner_size(tao::dpi::LogicalSize::new(1120., 800.))
            .build(event_loop)?,
    );
    let mut ctx = WebContext::new(Some(base));
    let view_window = Rc::downgrade(&window);
    let ipc = app.proxy.clone();
    let active = app.clone();
    let start = app.clone();
    let pending = Rc::new(RefCell::new(None::<(tempfile::TempDir, PathBuf, String)>));
    let incoming = pending.clone();
    let url = request.url.clone();
    let web = WebViewBuilder::new_with_web_context(&mut ctx)
        .with_devtools(false)
        .with_autoplay(false)
        .with_permission_handler(|_| wry::PermissionResponse::Deny)
        .with_navigation_handler(move |url| {
            if smoke {
                return url == "about:blank" || url.starts_with("data:");
            }
            if !can_visit(site, &url) || active.lock().online().is_err() {
                return false;
            }
            if let Some(win) = view_window.upgrade() {
                if let Ok(parsed) = Url::parse(&url) {
                    win.set_title(&format!(
                        "{}  ·  ModHarbor",
                        parsed.host_str().unwrap_or_default()
                    ));
                }
            }
            true
        })
        .with_new_window_req_handler(move |url, _| {
            if can_visit(site, &url) {
                let _ = ipc.send_event(Message::ProviderLink(site, url));
            }
            wry::NewWindowResponse::Deny
        })
        .with_download_started_handler(move |url, out| {
            let title = filename(out);
            let lower = title.to_ascii_lowercase();
            if incoming.borrow().is_some()
                || (!smoke && (!can_visit(site, &url) || start.lock().online().is_err()))
            {
                return false;
            }
            if !safe_name(&title) || !(lower.ends_with(".zip") || lower.ends_with(".dll")) {
                report(&start, anyhow!("@16"));
                return false;
            }
            let Ok(dir) = tempfile::tempdir() else {
                return false;
            };
            *out = dir.path().join(unique() + ".part");
            *incoming.borrow_mut() = Some((dir, out.clone(), title));
            start.send(json!({"providerStatus":"downloading"}));
            true
        })
        .with_download_completed_handler(move |url, path, ok| {
            let Some((dir, expected, title)) = pending.borrow_mut().take() else {
                return;
            };
            if !ok
                || (!smoke && !can_visit(site, &url))
                || path.as_ref() != Some(&expected)
                || !scan::ordinary(&expected)
            {
                report(&app, anyhow!("@21"));
                app.send(json!({"providerStatus":"error"}));
                return;
            }
            let app = app.clone();
            let request = request.clone();
            rt.spawn_blocking(move || {
                let _hold = dir;
                let work = (|| -> Result<()> {
                    let f = fs::File::open(&expected)?;
                    let f = if title.to_ascii_lowercase().ends_with(".dll") {
                        vault::wrap_dll(f, &title)?
                    } else {
                        f
                    };
                    vault::save(&app, &request.game, &request.title, f, &title, &[])?;
                    Ok(())
                })();
                match work {
                    Ok(()) => app.send(json!({"providerStatus":"saved","game":request.game})),
                    Err(e) => {
                        report(&app, super::error(e, "@16"));
                        app.send(json!({"providerStatus":"error"}));
                    }
                }
            });
        });
    let web=if smoke {
        use std::io::Write;
        use base64::Engine;
        let mut z=zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        z.start_file("Readme.txt",zip::write::SimpleFileOptions::default())?;
        z.write_all(b"Only a local fixture")?;
        let b64=base64::engine::general_purpose::STANDARD.encode(z.finish()?.into_inner());
        web.with_html(format!(r#"<a id="sample" download="Fixture.zip" href="data:application/zip;base64,{b64}">Fixture</a><script>document.getElementById('sample').click()</script>"#))
    }else{web.with_url(&url)}.build(window.as_ref())?;
    Ok(Panel {
        web,
        window,
        site,
        _ctx: ctx,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn boundaries() {
        for id in ["367520", "1030300", "489830", "377160"] {
            assert!(can_visit(3, &target(id, 3).unwrap()))
        }
        assert!(can_visit(3, "https://users.nexusmods.com/auth"));
        assert!(!can_visit(
            3,
            "https://nexusmods.com.bad.example/download.zip"
        ));
        assert!(!can_visit(2, "https://www.moddb.com@evil.example/"));
        assert!(!can_visit(2, "http://moddb.com/test"));
        assert!(!can_visit(4, "https://harbor.localhost/"));
        assert!(is_direct(
            &Url::parse("https://edge.forgecdn.net/files/123/456/name.zip").unwrap()
        ));
        assert!(is_direct(
            &Url::parse("https://www.moddb.com/downloads/mirror/123").unwrap()
        ));
        assert!(is_direct(
            &Url::parse("https://cf-files.nexusmods.com/file.zip?key=value").unwrap()
        ));
        assert!(!is_direct(
            &Url::parse("https://www.nexusmods.com/hollowknight/mods/1").unwrap()
        ));
    }
}
