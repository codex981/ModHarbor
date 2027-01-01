#![cfg_attr(not(test), windows_subsystem = "windows")]
#![recursion_limit = "512"]
use anyhow::{Result, anyhow, bail, ensure};
use serde_json::{Map, Value, json};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex, MutexGuard},
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use tao::{
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    window::WindowBuilder,
};
use tokio::sync::Notify;
use wry::{WebContext, WebViewBuilder, WebViewBuilderExtWindows};
mod commands;
mod downloads;
mod external;
mod files;
mod library;
mod matching;
mod scan;
mod steam;
mod ui;
use library::*;
const VERSION: &str = env!("CARGO_PKG_VERSION");
fn s<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_default()
}
fn num(v: &Value, k: &str) -> u64 {
    v[k].as_u64().unwrap_or_default()
}
fn flag(v: &Value, k: &str) -> bool {
    v[k].as_bool().unwrap_or(false)
}
fn arr(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn obj(v: &Value) -> &Map<String, Value> {
    static EMPTY: LazyLock<Map<String, Value>> = LazyLock::new(Map::new);
    v.as_object().unwrap_or(&EMPTY)
}
fn list(v: &mut Value) -> &mut Vec<Value> {
    v.as_array_mut().expect("array")
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn unique() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}
fn filename(p: &Path) -> String {
    p.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string()
}
fn wide(v: &str) -> Vec<u16> {
    v.encode_utf16().chain([0]).collect()
}
fn valid(id: &str) -> bool {
    !id.starts_with('0') && id.bytes().all(|c| c.is_ascii_digit()) && id.parse::<u64>().is_ok()
}
fn app_id(id: &str) -> bool {
    valid(id) && id.parse::<u32>().is_ok()
}
fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && !name.ends_with([' ', '.'])
        && !name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|'])
        && !name.chars().any(char::is_control)
        && {
            let upper = name.split('.').next().unwrap().trim_end().to_uppercase();
            !matches!(
                upper.as_str(),
                "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
            ) && !(upper.chars().count() == 4
                && (upper.starts_with("COM") || upper.starts_with("LPT"))
                && upper.ends_with(|c: char| c.is_numeric()))
        }
}
fn toggle(v: &mut Value, key: &str, on: bool) {
    let rows = list(v);
    rows.retain(|r| r != key);
    if on {
        rows.push(json!(key))
    }
}
fn initial() -> Value {
    json!({"games":{},"mods":{},"packages":[],"externalLog":[],"history":[],"restorePoints":[],"queue":[],"hidden":[],"pinned":[],"defaultPaths":[],"lists":[],"language":ui::locale(),"theme":"black","accent":"violet","pictures":"full","alerts":true,"folderWarnings":true,"compatibility":true,"findGames":true,"checkOnStart":false,"lite":false,"offline":false,"autoApp":false,"autoMods":false,"setupDone":false,"lastCheck":0})
}
#[derive(Default)]
struct State {
    home: PathBuf,
    db: Value,
    game_roots: HashMap<String, PathBuf>,
    workshop_apps: std::collections::HashSet<String>,
    workshops: HashMap<String, Vec<PathBuf>>,
    subscriptions: HashMap<String, Value>,
    covers: HashMap<String, PathBuf>,
    suggested: Value,
    detected: Value,
    scan: Option<Arc<Notify>>,
    previews: HashMap<String, Value>,
    pending: HashMap<String, PathBuf>,
    search: Value,
    revisions: HashMap<String, Value>,
    alerts: Vec<Value>,
    paused: bool,
    running: bool,
    checking: bool,
    matching: bool,
    signed: bool,
    syncing: bool,
    login: Option<Arc<Notify>>,
    arm: Option<Instant>,
    transfer: Value,
    staged: bool,
    cancel: Option<Arc<Notify>>,
    reset: bool,
    phase: String,
    offline_generation: u64,
}
impl State {
    fn open(home: PathBuf) -> Result<Self> {
        fs::create_dir_all(&home)?;
        let mut db = initial();
        let file = home.join("library.json");
        if file.exists() {
            let read = |p: PathBuf| -> Result<Value> {
                let data: Value = serde_json::from_slice(&fs::read(p)?)?;
                ensure!(data["games"].is_object() && data["mods"].is_object());
                Ok(data)
            };
            let saved = read(file.clone()).or_else(|_| read(home.join("library.bak")))?;
            for (key, val) in obj(&saved) {
                if (db[key].is_array() && !val.is_array())
                    || (db[key].is_object() && !val.is_object())
                {
                    continue;
                }
                if key != "hoverSelect" {
                    db[key] = val.clone();
                }
            }
            if ui::languages()[s(&db, "language")].is_null() {
                db["language"] = json!(ui::locale())
            }
            db["games"]
                .as_object_mut()
                .unwrap()
                .retain(|k, v| app_id(k) && v["id"] == *k);
            db["mods"]
                .as_object_mut()
                .unwrap()
                .retain(|k, v| v["local"]["id"] == *k && app_id(s(&v["local"], "app")));
        }
        let paused = !arr(&db["queue"]).is_empty();
        Ok(Self {
            home,
            db,
            paused,
            suggested: json!({}),
            ..Default::default()
        })
    }
    fn save(&self) -> Result<()> {
        if self.reset {
            return Ok(());
        }
        let path = self.home.join("library.json");
        let tmp = self.home.join(unique() + ".tmp");
        let mut file = fs::File::create_new(&tmp)?;
        serde_json::to_writer(&mut file, &self.db)?;
        file.sync_all()?;
        drop(file);
        if path.exists() {
            fs::copy(&path, self.home.join("library.bak"))?;
        }
        fs::rename(tmp, path)?;
        Ok(())
    }
    fn online(&self) -> Result<()> {
        ensure!(!flag(&self.db, "offline"), "الاتصال متوقف.");
        Ok(())
    }
    fn snapshot(&self) -> Value {
        json!({"data":self.db,"running":self.running,"paused":self.paused,"checking":self.checking,"matching":self.matching,"phase":self.phase,"transfer":self.transfer,"alerts":self.alerts,"covers":self.covers.keys().collect::<Vec<_>>(),"signed":self.signed,"subscriptions":self.subscriptions.values().collect::<Vec<_>>(),"stagedUpdate":self.staged,"syncing":self.syncing,"cloudVisible":!self.db["cloud"].is_null(),"languages":ui::languages(),"suggested":self.suggested,"workshops":self.verified(),"gameRoots":self.game_roots,"destinations":self.destinations(),"version":VERSION,"ready":true})
    }
}
enum Message {
    Provider(external::portal::Request),
    ProviderLink(u8, String),
    CloseProvider,
    Data(String),
    Reload,
    Reset,
    Done(bool),
    Balloon(String, String),
}
struct App {
    state: Mutex<State>,
    proxy: EventLoopProxy<Message>,
    external: tokio::sync::Mutex<external::Session>,
    steam: steam::Session,
    net: reqwest::Client,
    cdn: steamwire::cdn::CdnClient,
    retry: Notify,
    smoke: bool,
}
impl App {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn send(&self, v: Value) {
        let _ = self.proxy.send_event(Message::Data(v.to_string()));
    }
    fn update(&self, st: &State) -> Result<()> {
        st.save()?;
        self.send(st.snapshot());
        Ok(())
    }
    fn notice(&self, st: &mut State, i: usize, detail: &str) {
        if !flag(&st.db, "alerts") {
            return;
        }
        let title = ui::label(s(&st.db, "language"), i);
        let notice = json!({"title":title,"detail":detail,"time":now()});
        if !self.smoke {
            let _ = self
                .proxy
                .send_event(Message::Balloon(title, detail.to_owned()));
        }
        st.alerts.insert(0, notice.clone());
        st.alerts.truncate(50);
        self.send(json!({"notice":notice,"alerts":st.alerts}));
    }
}
fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if let [action, nonce] = args.as_slice() {
        if action == "--read-game-folders" || action == "--pipe-probe" {
            std::process::exit(if scan::worker(nonce, action == "--pipe-probe").is_ok() {
                0
            } else {
                1
            })
        }
    }
    let test_lang = args.first().and_then(|a| a.strip_prefix("--smoke-test="));
    let smoke = args == ["--smoke-test"] || test_lang.is_some();
    if let Err(err) = launch(smoke, test_lang.unwrap_or("ar")) {
        if smoke {
            eprintln!("{err:?}");
        } else {
            rfd::MessageDialog::new()
                .set_title("ModHarbor")
                .set_description(err.to_string())
                .show();
        }
        std::process::exit(1)
    }
}
fn launch(smoke: bool, test_lang: &str) -> Result<()> {
    use windows_sys::Win32::{Foundation::GetLastError, System::Threading::CreateMutexW};
    if !smoke {
        let h = unsafe {
            CreateMutexW(
                std::ptr::null(),
                1,
                wide(r"Local\ModHarbor.External.Preview").as_ptr(),
            )
        };
        ensure!(
            !h.is_null() && unsafe { GetLastError() } != 183,
            "التطبيق مفتوح بالفعل."
        );
    }
    let home = if smoke {
        std::env::temp_dir().join(format!("ModHarbor-test-{}", unique()))
    } else {
        PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or_else(|| anyhow!("LOCALAPPDATA"))?)
            .join("ModHarbor-External-Preview")
    };
    let mut state = State::open(home.clone())?;
    if smoke {
        ensure!(!ui::languages()[test_lang].is_null());
        state.db["language"] = json!(test_lang);
        state.db["offline"] = json!(true);
        state.db["findGames"] = json!(false)
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()?;
    if smoke {
        runtime.block_on(scan::probe())?;
    }
    let event_loop = EventLoopBuilder::<Message>::with_user_event().build();
    let app = Arc::new(App {
        state: Mutex::new(state),
        proxy: event_loop.create_proxy(),
        external: Default::default(),
        steam: Default::default(),
        cdn: steamwire::cdn::CdnClient::new(),
        net: reqwest::Client::builder()
            .user_agent("ModHarbor-Rust")
            .https_only(true)
            .timeout(std::time::Duration::from_secs(40))
            .build()?,
        retry: Notify::new(),
        smoke,
    });
    let window = WindowBuilder::new()
        .with_title(format!("ModHarbor · {VERSION}"))
        .with_visible(!smoke)
        .with_inner_size(tao::dpi::LogicalSize::new(1216., 800.))
        .with_min_inner_size(tao::dpi::LogicalSize::new(810., 580.))
        .build(&event_loop)?;
    let mut ctx = WebContext::new(Some(home.join("Browser")));
    let (resources, commands, rt) = (app.clone(), app.clone(), runtime.handle().clone());
    let mut view = Some(
        WebViewBuilder::new_with_web_context(&mut ctx)
            .with_https_scheme(true)
            .with_custom_protocol("harbor".into(), move |_, r| {
                ui::serve(&resources, r.uri().path())
            })
            .with_devtools(false)
            .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
            .with_download_started_handler(|_, _| false)
            .with_navigation_handler(|url| {
                matches!(
                    url.as_str(),
                    "https://harbor.localhost/" | "harbor://localhost/" | "harbor://localhost"
                )
            })
            .with_ipc_handler(move |r| {
                if r.uri().host() != Some("harbor.localhost") || r.body().len() > 700000 {
                    return;
                }
                let Ok(req) = serde_json::from_str::<Value>(r.body()) else {
                    return;
                };
                let app = commands.clone();
                rt.spawn(async move {
                    let seq = num(&req, "seq");
                    let result = commands::handle(&app, &req).await;
                    match result {
                        Ok(value) => app.send(json!({"seq":seq,"result":value})),
                        Err(e) => {
                            let msg = ui::error(s(&app.lock().db, "language"), &e);
                            app.send(json!({"seq":seq,"error":msg}));
                        }
                    }
                });
            })
            .with_url("harbor://localhost/")
            .build(&window)?,
    );
    if smoke {
        let proxy = event_loop.create_proxy();
        runtime.spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(20)).await;
            let _ = proxy.send_event(Message::Done(false));
        });
    } else {
        let instance = app.clone();
        runtime.spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
                commands::automatic(&instance, false).await;
            }
        });
    }
    let mut panel: Option<external::portal::Panel> = None;
    event_loop.run(move |event, target, flow| {
        let _keep_alive = &runtime;
        *flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(Message::Provider(req)) => {
                if (smoke && req.site == 0) || (!smoke && app.lock().online().is_ok()) {
                    if let Some(ref p) = panel {
                        p.window.set_focus();
                        external::portal::report(&app, anyhow!("@25"));
                    } else {
                        match external::portal::open(
                            target,
                            app.clone(),
                            runtime.handle().clone(),
                            req,
                        ) {
                            Ok(p) => panel = Some(p),
                            Err(_) => external::portal::report(&app, anyhow!("@21")),
                        }
                    }
                }
            }
            Event::UserEvent(Message::ProviderLink(site, url)) => {
                if let Some(p) = panel.as_ref().filter(|p| p.site == site) {
                    let _ = p.web.load_url(&url);
                }
            }
            Event::UserEvent(Message::CloseProvider) => {
                panel = None;
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                window_id,
                ..
            } if window_id != window.id() => {
                if panel.as_ref().is_some_and(|p| p.window.id() == window_id) {
                    panel = None;
                }
            }
            Event::UserEvent(Message::Data(v)) => {
                if let Some(web) = &view {
                    let _ = web.evaluate_script(&format!("window.receive?.({v});"));
                }
            }
            Event::UserEvent(Message::Reload) => {
                if let Some(web) = &view {
                    let _ = web.evaluate_script("location.reload()");
                }
            }
            Event::UserEvent(Message::Done(ok)) if smoke => {
                drop(panel.take());
                drop(view.take());
                let _ = fs::remove_dir_all(&home);
                std::process::exit(if ok { 0 } else { 2 })
            }
            Event::UserEvent(Message::Balloon(title, body)) => {
                ui::balloon(&window, Some((&title, &body)))
            }
            Event::LoopDestroyed => ui::balloon(&window, None),
            Event::UserEvent(Message::Reset) => {
                panel = None;
                drop(view.take());
                for f in ["library.json", "library.bak"] {
                    let _ = fs::remove_file(home.join(f));
                }
                for d in ["Partial", "Browser", "Updates", "Providers"] {
                    let p = home.join(d);
                    if scan::ordinary(&p) {
                        let _ = fs::remove_dir_all(p);
                    }
                }
                *flow = ControlFlow::Exit;
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                let mut st = app.lock();
                if st.running {
                    st.paused = true;
                    if let Some(c) = &st.cancel {
                        c.notify_one()
                    }
                }
                let _ = st.save();
                *flow = ControlFlow::Exit;
            }
            _ => (),
        }
    })
}
