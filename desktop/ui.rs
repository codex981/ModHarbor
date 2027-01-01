use crate::*;
use std::{borrow::Cow, sync::LazyLock};
use wry::http::Response;
static LABELS: LazyLock<Value> =
    LazyLock::new(|| serde_json::from_str(include_str!("../src/ui/labels.json")).unwrap());
static WORDS: LazyLock<Value> =
    LazyLock::new(|| serde_json::from_str(include_str!("../src/ui/preview.json")).unwrap());
static TEXT: LazyLock<Value> =
    LazyLock::new(|| serde_json::from_str(include_str!("../src/ui/languages.json")).unwrap());
pub fn languages() -> Value {
    json!({"ar":"العربية","en":"English","ru":"Русский","tr":"Türkçe","de":"Deutsch","fr":"Français","es":"Español","pt":"Português","it":"Italiano","zh":"简体中文","ja":"日本語","ko":"한국어","hi":"हिन्दी","id":"Bahasa Indonesia","vi":"Tiếng Việt","pl":"Polski","nl":"Nederlands","uk":"Українська","fa":"فارسی","th":"ไทย","bn":"বাংলা","he":"עברית","ur":"اردو","sv":"Svenska","cs":"Čeština","ro":"Română","el":"Ελληνικά","hu":"Magyar","da":"Dansk","fi":"Suomi","no":"Norsk","ms":"Bahasa Melayu"})
}
pub fn locale() -> String {
    let mut buffer = [0u16; 86];
    let count = unsafe {
        windows_sys::Win32::Globalization::GetUserDefaultLocaleName(buffer.as_mut_ptr(), 86)
    };
    let full = String::from_utf16_lossy(&buffer[..count.saturating_sub(1).max(0) as usize]);
    let code = match full.split('-').next().unwrap_or("") {
        "nb" | "nn" => "no",
        c => c,
    };
    if languages()[code].is_null() {
        "en".into()
    } else {
        code.to_string()
    }
}
pub fn label(lang: &str, i: usize) -> String {
    let v = LABELS[lang][i].as_str().unwrap_or_default();
    if lang == "ar" {
        arabic(v)
    } else {
        v.replace("SteamKit2", "Steam").replace("SteamKit", "Steam")
    }
}
fn arabic(v: &str) -> String {
    v.replace("Mod<span>Harbor", "مود <span>هاربور")
        .replace("ModHarbor", "مود هاربور")
        .replace("يتصل مكتبة ستيم", "يتصل البرنامج")
        .replace("حارس ستيم", "Steam Guard")
        .replace("ورشة ستيم", "Steam Workshop")
        .replace("بالورشة", "بـ Workshop")
        .replace("للورشة", "لـ Workshop")
        .replace("الورشة", "Workshop")
        .replace("ورشة", "Workshop")
        .replace("ستيم", "Steam")
        .replace("غيت هب", "GitHub")
        .replace("Language", "اللغة")
}
pub fn translate(lang: &str, v: &str, script: bool) -> String {
    if lang == "ar" {
        return arabic(v);
    }
    if !v.chars().any(|c| ('\u{600}'..='\u{6ff}').contains(&c)) {
        return v.into();
    }
    // Match the longest static phrase. Never substitute inside user content.
    let mut keys: Vec<_> = obj(&TEXT["en"]).keys().collect();
    keys.sort_unstable_by_key(|k| std::cmp::Reverse(k.len()));
    let mut rest = v;
    let mut out = String::new();
    while !rest.is_empty() {
        let c = rest.chars().next().unwrap();
        if ('\u{600}'..='\u{6ff}').contains(&c) {
            if let Some(k) = keys
                .iter()
                .find(|k| !k.is_empty() && rest.starts_with(k.as_str()))
            {
                let msg = TEXT[lang][*k]
                    .as_str()
                    .or_else(|| TEXT["en"][*k].as_str())
                    .unwrap_or(k);
                if script {
                    let enc = json!(msg).to_string();
                    out.push_str(
                        &enc[1..enc.len() - 1]
                            .replace('\'', "\\u0027")
                            .replace('\u{60}', "\\u0060")
                            .replace('$', "\\u0024")
                            .replace('<', "\\u003c"),
                    );
                } else {
                    out.push_str(msg)
                }
                rest = &rest[k.len()..];
                continue;
            }
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out.replace("ar-EG-u-nu-latn", lang)
}
pub fn error(lang: &str, err: &anyhow::Error) -> String {
    let value = err.to_string();
    if let Some(code) = value.strip_prefix('@') {
        let (key, num) = code.split_once(':').unwrap_or((code, ""));
        let i = key.parse::<usize>().unwrap_or(7);
        return format!(
            "{} {}",
            WORDS[lang][i]
                .as_str()
                .or(WORDS["en"][i].as_str())
                .unwrap_or("Windows"),
            num
        );
    }
    if value.chars().any(|c| ('\u{600}'..='\u{6ff}').contains(&c)) {
        return translate(lang, &value, false);
    }
    if let Some(io) = err.downcast_ref::<std::io::Error>() {
        return format!(
            "{} ({})",
            translate(lang, "المجلد غير موجود.", false),
            io.raw_os_error().unwrap_or(0)
        );
    }
    translate(
        lang,
        "تعذّر الاتصال بخدمة Steam. تحقّق من الإنترنت وأعد المحاولة.",
        false,
    )
}
macro_rules! resource {
    ($file:literal) => {
        include_bytes!(concat!("../src/ui/", $file)).to_vec()
    };
}
pub fn serve(app: &App, path: &str) -> Response<Cow<'static, [u8]>> {
    let lang = s(&app.lock().db, "language").to_owned();
    let name = path.trim_start_matches('/');
    let (mime, data) = match name {
        "" | "index.html" => {
            let dir = if matches!(lang.as_str(), "ar" | "fa" | "ur" | "he") {
                "rtl"
            } else {
                "ltr"
            };
            let text = include_str!("../src/ui/index.html").replace(
                "lang=\"ar\" dir=\"rtl\"",
                &format!("lang=\"{lang}\" dir=\"{dir}\""),
            );
            ("text/html", text.into_bytes())
        }
        "style.css" => ("text/css", resource!("style.css")),
        "harbor.svg" => ("image/svg+xml", resource!("harbor.svg")),
        "plex400.woff2" => ("font/woff2", resource!("plex400.woff2")),
        "plex500.woff2" => ("font/woff2", resource!("plex500.woff2")),
        "plex600.woff2" => ("font/woff2", resource!("plex600.woff2")),
        "plex700.woff2" => ("font/woff2", resource!("plex700.woff2")),
        "icons.js" => ("application/javascript", resource!("icons.js")),
        "terms.js" => {
            let terms: Vec<_> = (0..arr(&LABELS[&lang]).len())
                .map(|i| label(&lang, i))
                .collect();
            (
                "application/javascript",
                format!("const terms={},words={};", json!(terms), WORDS[&lang]).into_bytes(),
            )
        }
        n if n.starts_with("thumb/") => {
            files::thumbnail(&app.lock(), &n[6..]).unwrap_or(("image/png", Vec::new()))
        }
        n if n.starts_with("cover/") => (
            "image/jpeg",
            app.lock()
                .covers
                .get(&n[6..])
                .and_then(|p| fs::read(p).ok())
                .unwrap_or_default(),
        ),
        _ => {
            let raw = match name {
                "app.js" => include_str!("../src/ui/app.js"),
                "features.js" => include_str!("../src/ui/features.js"),
                "flow.js" => include_str!("../src/ui/flow.js"),
                "library.ui.js" => include_str!("../src/ui/library.ui.js"),
                "discover.js" => include_str!("../src/ui/discover.js"),
                "external.js" => include_str!("../src/ui/external.js"),
                "tools.js" => include_str!("../src/ui/tools.js"),
                _ => "",
            };
            (
                "application/javascript",
                translate(&lang, raw, true).into_bytes(),
            )
        }
    };
    Response::builder()
        .status(if data.is_empty() { 404 } else { 200 })
        .header("Content-Type", mime)
        .header("Cache-Control", "no-store")
        .header("X-Content-Type-Options", "nosniff")
        .body(Cow::Owned(data))
        .unwrap()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_locales() {
        for lang in obj(&languages()).keys() {
            assert!(arr(&WORDS[lang]).len() >= 32);
            assert!(arr(&LABELS[lang]).len() >= 155);
        }
        assert_eq!(arabic("تصفّح الورشة"), "تصفّح Workshop");
        assert_ne!(translate("en", "فحص الجهاز", true), "فحص الجهاز");
    }
}

/// Windows owns the balloon lifetime. The tray entry lives only while this window exists.
pub fn balloon(window: &tao::window::Window, notice: Option<(&str, &str)>) {
    use tao::platform::windows::WindowExtWindows;
    use windows_sys::Win32::UI::{
        Shell::*,
        WindowsAndMessaging::{IDI_APPLICATION, LoadIconW},
    };
    fn write(buf: &mut [u16], v: &str) {
        let len = buf.len() - 1;
        for (dst, ch) in buf.iter_mut().take(len).zip(v.encode_utf16()) {
            *dst = ch
        }
    }
    unsafe {
        let mut data: NOTIFYICONDATAW = std::mem::zeroed();
        data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = window.hwnd() as _;
        data.uID = 1;
        if let Some((title, body)) = notice {
            data.uFlags = NIF_ICON | NIF_TIP;
            data.hIcon = LoadIconW(std::ptr::null_mut(), IDI_APPLICATION);
            write(&mut data.szTip, "ModHarbor");
            Shell_NotifyIconW(NIM_ADD, &data);
            data.uFlags = NIF_INFO;
            data.dwInfoFlags = NIIF_INFO;
            write(&mut data.szInfoTitle, title);
            write(
                &mut data.szInfo,
                if body.is_empty() { "ModHarbor" } else { body },
            );
            Shell_NotifyIconW(NIM_MODIFY, &data);
        } else {
            Shell_NotifyIconW(NIM_DELETE, &data);
        }
    }
}
