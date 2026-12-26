#![windows_subsystem = "windows"]

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::sync::atomic::{AtomicBool, Ordering};

fn lock_state(m: &Mutex<BrowserState>) -> MutexGuard<'_, BrowserState> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

use tao::{
    dpi::{LogicalPosition, LogicalSize, Size},
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::{Icon, WindowBuilder},
};
use wry::{Rect, WebViewBuilder};
#[cfg(target_os = "windows")]
use wry::WebViewExtWindows;
#[cfg(target_os = "windows")]
use webview2_com::{
    DownloadStartingEventHandler,
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_DOWNLOAD_STATE, COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED,
        COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED,
        ICoreWebView2_4, ICoreWebView2DownloadOperation,
    },
};
#[cfg(target_os = "windows")]
use windows::core::{Interface, PWSTR};
#[cfg(target_os = "windows")]
use windows::Win32::System::WinRT::EventRegistrationToken;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Debug, Clone)]
enum UiCmd {
    Go(String),
    Back,
    Forward,
    Reload,
    Home,
    NewTab,
    SwitchTab(usize),
    CloseTab(usize),
    Zoom(i32),
    Shield(bool),
    MemSaver(bool),
    ClearData,
    OpenDownloads,
    PrintPage,
    Find(String),
    MenuOpen,
    MenuClose,
    Exit,
    Inspect,
    DownloadCancel(u64),
    OpenPath(String),
    StoreLoad,
    CheckUpdate,
    DownloadUpdate(String),
    UpdateManifest(String),
}

fn parse_cmd(s: &str) -> Option<UiCmd> {
    if let Some(url) = s.strip_prefix("go:") {
        return Some(UiCmd::Go(url.to_string()));
    }
    if let Some(idx) = s.strip_prefix("switch:") {
        return idx.parse().ok().map(UiCmd::SwitchTab);
    }
    if let Some(idx) = s.strip_prefix("close:") {
        return idx.parse().ok().map(UiCmd::CloseTab);
    }
    if let Some(v) = s.strip_prefix("zoom:") {
        return v.parse().ok().map(UiCmd::Zoom);
    }
    if let Some(v) = s.strip_prefix("find:") {
        return Some(UiCmd::Find(v.to_string()));
    }
    if let Some(idx) = s.strip_prefix("dl-cancel:") {
        return idx.parse().ok().map(UiCmd::DownloadCancel);
    }
    if let Some(p) = s.strip_prefix("dl-open:") {
        return Some(UiCmd::OpenPath(p.to_string()));
    }
    if let Some(u) = s.strip_prefix("download-update:") {
        return Some(UiCmd::DownloadUpdate(u.to_string()));
    }
    if s == "check-update" || s.starts_with("check-update:") {
        return Some(UiCmd::CheckUpdate);
    }
    match s {
        "back" => Some(UiCmd::Back),
        "forward" => Some(UiCmd::Forward),
        "reload" => Some(UiCmd::Reload),
        "home" => Some(UiCmd::Home),
        "new-tab" | "newtab" => Some(UiCmd::NewTab),
        "shield:on" => Some(UiCmd::Shield(true)),
        "shield:off" => Some(UiCmd::Shield(false)),
        "mem:on" => Some(UiCmd::MemSaver(true)),
        "mem:off" => Some(UiCmd::MemSaver(false)),
        "clear-data" => Some(UiCmd::ClearData),
        "open-downloads" => Some(UiCmd::OpenDownloads),
        "print" => Some(UiCmd::PrintPage),
        "menu:open" => Some(UiCmd::MenuOpen),
        "menu:close" => Some(UiCmd::MenuClose),
        "inspect" => Some(UiCmd::Inspect),
        "store:load" => Some(UiCmd::StoreLoad),
        "exit" => Some(UiCmd::Exit),
        _ => None,
    }
}

fn normalize_url(input: &str) -> String {
    let t = input.trim();
    if t.is_empty() {
        return "https://www.google.com/".to_string();
    }
    if t.contains("://") {
        return t.to_string();
    }
    if t.contains('.') && !t.contains(' ') {
        return format!("https://{}", t);
    }
    let q = url::form_urlencoded::byte_serialize(t.as_bytes()).collect::<String>();
    format!("https://www.google.com/search?q={}", q)
}

#[derive(Clone)]
struct Tab { url: String, title: String }

struct BrowserState { tabs: Vec<Tab>, active: usize }

const HOME_URL: &str = "brust://home";
const HOME_HTML: &str = include_str!("../ui/home.html");

fn load_home_js() -> String {
    format!("document.open();document.write({});document.close();", js_str(HOME_HTML))
}

impl BrowserState {
    fn new() -> Self {
        Self { tabs: vec![Tab { url: HOME_URL.into(), title: "Beranda".into() }], active: 0 }
    }
    fn active_url(&self) -> String { self.tabs[self.active].url.clone() }
    fn push_state_js(&self) -> String {
        let tabs: Vec<String> = self.tabs.iter().map(|t| {
            format!("{{url:{},title:{}}}", js_str(&t.url), js_str(&t.title))
        }).collect();
        format!("window.__setTabs && window.__setTabs([{}], {});", tabs.join(","), self.active)
    }
}

#[allow(dead_code)]
fn cmp_ver(a: &str, b: &str) -> i32 {
    fn parts(v: &str) -> Vec<i32> {
        v.trim().trim_start_matches('v').trim_start_matches('V')
            .split('.')
            .map(|x| x.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse::<i32>().unwrap_or(0))
            .collect()
    }
    let pa = parts(a); let pb = parts(b);
    let n = pa.len().max(pb.len());
    for i in 0..n {
        let da = *pa.get(i).unwrap_or(&0);
        let db = *pb.get(i).unwrap_or(&0);
        if da > db { return 1; }
        if da < db { return -1; }
    }
    0
}

fn fetch_update_manifest(url: &str) -> Result<(String, String, String), String> {
    let u = url.trim();
    if u.is_empty() { return Err("URL pembaruan belum diatur".into()); }
    let script = format!(
        "$ErrorActionPreference='Stop'; $u='{}'; $r=Invoke-RestMethod -Uri $u -UseBasicParsing; $v=@($r.version,$r.latest | Where-Object {{ $_ }}) | Select-Object -First 1; $d=@($r.url,$r.download,$r.download_url | Where-Object {{ $_ }}) | Select-Object -First 1; $n=$r.notes; [pscustomobject]@{{version=[string]$v;url=[string]$d;notes=[string]$n}} | ConvertTo-Json -Compress",
        u.replace("'", "''")
    );
    let mut cmd = std::process::Command::new("powershell");
    cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &script]);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        let e = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if e.is_empty() { "gagal cek pembaruan".into() } else { e.chars().take(180).collect() });
    }
    let body = String::from_utf8_lossy(&out.stdout).trim().to_string();
    fn pick(json: &str, key: &str) -> String {
        let pat = format!("\"{}\":\"", key);
        if let Some(i) = json.find(&pat) {
            let rest = &json[i + pat.len()..];
            if let Some(j) = rest.find('"') { return rest[..j].replace("\\/", "/").replace("\\n", " "); }
        }
        String::new()
    }
    let v = pick(&body, "version");
    let d = pick(&body, "url");
    let n = pick(&body, "notes");
    if v.is_empty() { return Err("manifest pembaruan tidak valid".into()); }
    Ok((v, d, n))
}

fn js_str(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn host_title(url: &str) -> String {
    let host = url.split('/').nth(2).unwrap_or(url);
    let host = host.strip_prefix("www.").unwrap_or(host);
    host.chars().take(28).collect()
}

fn app_dir() -> std::path::PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("BrustBrowser")
}

fn store_file(name: &str) -> std::path::PathBuf {
    app_dir().join(name)
}

fn data_dir() -> std::path::PathBuf {
    app_dir().join("WebView2")
}

fn session_file() -> std::path::PathBuf {
    app_dir().join("session.txt")
}

fn save_session(st: &BrowserState) {
    let mut out = String::new();
    for t in st.tabs.iter().take(50) { // ponytail: cap 50 tabs; raise if real tab model exists
        let u = t.url.replace(['\n','\r','\t'], " ");
        let title = t.title.replace(['\n','\r','\t'], " ");
        out.push_str(&u);
        out.push('\t');
        out.push_str(&title);
        out.push('\n');
    }
    out.push_str(&format!("ACTIVE\t{}\n", st.active.min(st.tabs.len().saturating_sub(1))));
    let path = session_file();
    if let Some(parent) = path.parent() { let _ = std::fs::create_dir_all(parent); }
    let tmp = path.with_extension("txt.tmp");
    if std::fs::write(&tmp, out).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
}

fn load_session() -> Option<BrowserState> {
    let text = std::fs::read_to_string(session_file()).ok()?;
    let mut tabs: Vec<Tab> = Vec::new();
    let mut active: usize = 0;
    for line in text.lines().take(60) { // ponytail: cap 60 lines; matches save cap
        if let Some(a) = line.strip_prefix("ACTIVE\t") {
            active = a.trim().parse().unwrap_or(0);
            continue;
        }
        if line.trim().is_empty() { continue; }
        let mut parts = line.splitn(2, '\t');
        let url = parts.next().unwrap_or("").trim().to_string();
        let title = parts.next().unwrap_or("").trim().to_string();
        if url.is_empty() { continue; }
        let title = if title.is_empty() { host_title(&url) } else { title.chars().take(120).collect() };
        let url = if url.starts_with("http://") || url.starts_with("https://") || url.starts_with("brust://") || url.starts_with("file://") { url } else { continue };
        tabs.push(Tab { url, title });
        if tabs.len() >= 50 { break; }
    }
    if tabs.is_empty() { return None; }
    if active >= tabs.len() { active = tabs.len() - 1; }
    Some(BrowserState { tabs, active })
}

#[cfg(target_os = "windows")]
struct DlEntry {
    id: u64,
    url: String,
    path: String,
    op: ICoreWebView2DownloadOperation,
    done: bool,
}

#[cfg(target_os = "windows")]
fn dl_file_name(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or("file").to_string()
}

#[cfg(target_os = "windows")]
fn poll_downloads(dls: &Rc<RefCell<Vec<DlEntry>>>, bar: &wry::WebView) {
    let mut list = dls.borrow_mut();
    for d in list.iter_mut() {
        if d.done { continue; }
        unsafe {
            let mut state = COREWEBVIEW2_DOWNLOAD_STATE::default();
            let _ = d.op.State(&mut state);
            let mut received: i64 = 0;
            let mut total: i64 = 0;
            let _ = d.op.BytesReceived(&mut received);
            let _ = d.op.TotalBytesToReceive(&mut total);
            let st = if state == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED { "done" }
                else if state == COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED { "failed" }
                else { "progress" };
            if st != "progress" { d.done = true; }
            let js = format!("window.__dlEvent&&window.__dlEvent({{id:{},url:{},name:{},path:{},received:{},total:{},state:{}}});",
                d.id, js_str(&d.url), js_str(&dl_file_name(&d.path)), js_str(&d.path),
                received.max(0), total.max(0), js_str(st));
            let _ = bar.evaluate_script(&js);
        }
    }
}

fn store_load_js() -> String {
    let mut parts: Vec<String> = Vec::new();
    for key in ["history", "bookmarks", "settings", "downloads"] {
        let file = match key {
            "history" => "history.json",
            "bookmarks" => "bookmarks.json",
            "settings" => "settings.json",
            _ => "downloads.json",
        };
        let raw = std::fs::read_to_string(store_file(file))
            .ok()
            .filter(|x| x.trim_start().starts_with('[') || x.trim_start().starts_with('{'))
            .unwrap_or_else(|| "null".to_string());
        parts.push(format!("{}:JSON.parse({})", key, js_str(&raw)));
    }
    let mut js = String::from("try{window.__hydrate&&window.__hydrate({");
    js.push_str(&parts.join(","));
    js.push_str("});}catch(e){}");
    js
}

fn make_icon() -> Option<Icon> {
    // 32x32 RGBA: orange rounded-rect with white "B"
    let (w, h): (u32, u32) = (32, 32);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    let (pad, rad) = (3.0f32, 6.0f32);
    let (x0, y0, x1, y1) = (pad, pad, w as f32 - pad, h as f32 - pad);
    let inside_rr = |px: f32, py: f32| {
        let cx = px.clamp(x0 + rad, x1 - rad);
        let cy = py.clamp(y0 + rad, y1 - rad);
        let dx = px - cx; let dy = py - cy;
        dx * dx + dy * dy <= rad * rad
    };
    for y in 0..h {
        for x in 0..w {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            if inside_rr(px, py) {
                let t = ((x + y) as f32) / ((2 * w) as f32);
                let cr = (255.0 + (230.0 - 255.0) * t).round() as u8;
                let cg = (122.0 + (63.0 - 122.0) * t).round() as u8;
                let cb = (69.0 + (31.0 - 69.0) * t).round() as u8;
                let idx = ((y * w + x) * 4) as usize;
                rgba[idx] = cr; rgba[idx + 1] = cg; rgba[idx + 2] = cb; rgba[idx + 3] = 255;
            }
        }
    }
    // draw white B
    let (bx0, by0, by1) = (10.5f32, 9.0f32, 23.0f32);
    let mid = (by0 + by1) / 2.0;
    let stem_w = 2.2f32;
    let top_cy = (by0 + mid) / 2.0;
    let top_r = (mid - by0) / 2.0;
    let bot_cy = (mid + by1) / 2.0;
    let bot_r = (by1 - mid) / 2.0;
    let bowl_cx = bx0 + stem_w;
    for y in 0..h {
        for x in 0..w {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            if !inside_rr(px, py) { continue; }
            let in_stem = px >= bx0 && px <= bx0 + stem_w && py >= by0 && py <= by1;
            let dx = px - bowl_cx; let dy = py - top_cy;
            let in_top = px >= bx0 && (dx*dx + dy*dy) <= top_r*top_r && py <= mid - 0.4;
            let dx2 = px - bowl_cx; let dy2 = py - bot_cy;
            let in_bot = px >= bx0 && (dx2*dx2 + dy2*dy2) <= bot_r*bot_r && py >= mid + 0.4;
            let inner_r = top_r - stem_w;
            let in_hole_top = px >= bx0 + stem_w && (dx*dx + dy*dy) <= inner_r*inner_r && py >= by0 + stem_w && py <= mid - stem_w*0.6;
            let inner_rb = bot_r - stem_w;
            let in_hole_bot = px >= bx0 + stem_w && (dx2*dx2 + dy2*dy2) <= inner_rb*inner_rb && py >= mid + stem_w*0.6 && py <= by1 - stem_w;
            if (in_stem || in_top || in_bot) && !(in_hole_top || in_hole_bot) {
                let idx = ((y * w + x) * 4) as usize;
                rgba[idx] = 255; rgba[idx+1] = 255; rgba[idx+2] = 255; rgba[idx+3] = 255;
            }
        }
    }
    Icon::from_rgba(rgba, w, h).ok()
}

fn main() -> wry::Result<()> {
    let event_loop = EventLoopBuilder::<UiCmd>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let _ = std::fs::create_dir_all(data_dir());

    let mut builder = WindowBuilder::new()
        .with_title("Brust - Light Browser")
        .with_inner_size(Size::Logical(LogicalSize::new(1200.0, 800.0)));
    if let Some(icon) = make_icon() {
        builder = builder.with_window_icon(Some(icon));
    }
    let window = match builder.build(&event_loop) {
        Ok(w) => w,
        Err(e) => { eprintln!("Brust: gagal buat window: {e}"); return; }
    };

    let window = Arc::new(window);
    let bar_height: f64 = 88.0;

    let size = window.inner_size().to_logical::<f64>(window.scale_factor());
    let bar_bounds = Rect {
        position: LogicalPosition::new(0.0, 0.0).into(),
        size: LogicalSize::new(size.width, bar_height).into(),
    };
    let content_bounds = Rect {
        position: LogicalPosition::new(0.0, bar_height).into(),
        size: LogicalSize::new(size.width, (size.height - bar_height).max(0.0)).into(),
    };

    let state = Arc::new(Mutex::new(load_session().unwrap_or_else(BrowserState::new)));
    let init_url = lock_state(&state).active_url();
    let shield_on = Arc::new(AtomicBool::new(true));
    let menu_open = Arc::new(AtomicBool::new(false));

    let ad_hide_js = r#"(function(){const sels=['[id*="google_ads"]','[class*="google_ads"]','ins.adsbygoogle','iframe[src*="doubleclick"]','iframe[src*="googlesyndication"]','iframe[src*="googleadservices"]','[aria-label="Ads"]','[data-ad]','[data-ads]','.adsbygoogle','div[id^="div-gpt-ad"]'];function hide(){try{sels.forEach(s=>document.querySelectorAll(s).forEach(el=>{el.style.setProperty('display','none','important');}));}catch(e){}}hide();new MutationObserver(hide).observe(document.documentElement,{childList:true,subtree:true});})();"#;

    let content = WebViewBuilder::new_as_child(&window)
        .with_html(HOME_HTML)
        .with_bounds(content_bounds)
        .with_initialization_script(ad_hide_js)
        .with_devtools(true)
        .with_navigation_handler({
            let state = state.clone();
            let proxy = proxy.clone();
            let shield_on = shield_on.clone();
            move |url: String| {
                let lower = url.to_lowercase();
                if shield_on.load(Ordering::Relaxed) {
                    let blocked = [
                        "doubleclick.net", "googlesyndication.com", "googleadservices.com",
                        "adservice.google.", "taboola.com", "outbrain.com", "criteo.com",
                        "adnxs.com", "pubmatic.com", "rubiconproject.com", "moatads.com",
                        "serving-sys.com", "adform.net", "openx.net", "smartadserver.com",
                        "scorecardresearch.com", "quantserve.com", "bluekai.com", "adcolony.com",
                        "popads.net", "propellerads.com", "adsrvr.org", "advertising.com",
                    ].iter().any(|d| lower.contains(d));
                    if blocked {
                        return false;
                    }
                }
                // Map internal/home navigations to clean home URL
                let mapped = if lower == "about:blank" || lower.starts_with("data:text/html") {
                    HOME_URL.to_string()
                } else {
                    url.clone()
                };
                if let Ok(mut st) = state.lock() {
                    let a = st.active;
                    if let Some(tab) = st.tabs.get_mut(a) {
                        tab.url = mapped.clone();
                        tab.title = if mapped == HOME_URL { "Beranda".to_string() } else { host_title(&mapped) };
                    }
                }
                let _ = proxy.send_event(UiCmd::Go(format!("__sync_only__{}", mapped)));
                true
            }
        })
        .with_new_window_req_handler({
            let proxy = proxy.clone();
            move |url: String| {
                let _ = proxy.send_event(UiCmd::Go(url));
                false
            }
        })
        .build()?;
    let content = Arc::new(content);

    #[cfg(target_os = "windows")]
    let downloads: Rc<RefCell<Vec<DlEntry>>> = Rc::new(RefCell::new(Vec::new()));

    #[cfg(target_os = "windows")]
    unsafe {
        if let Ok(core) = content.controller().CoreWebView2() {
            if let Ok(webview4) = core.cast::<ICoreWebView2_4>() {
                let mut token = EventRegistrationToken::default();
                let dls = downloads.clone();
                let _ = webview4.add_DownloadStarting(
                    &DownloadStartingEventHandler::create(Box::new(move |_sender, args| {
                        let Some(args) = args else { return Ok(()) };
                        let op = match args.DownloadOperation() { Ok(o) => o, Err(_) => return Ok(()) };
                        let mut uri = PWSTR::null();
                        if op.Uri(&mut uri).is_err() { return Ok(()); }
                        let url = if uri.is_null() { String::new() } else { uri.to_string().unwrap_or_default() };
                        let mut path = PWSTR::null();
                        if args.ResultFilePath(&mut path).is_err() { return Ok(()); }
                        let path = if path.is_null() { String::new() } else { path.to_string().unwrap_or_default() };
                        let _ = args.SetHandled(true);
                        let id = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_millis() as u64)
                            .unwrap_or(0);
                        let mut list = dls.borrow_mut();
                        list.push(DlEntry { id, url, path, op, done: false });
                        Ok(())
                    })),
                    &mut token,
                );
            }
        }
    }

    let proxy_for_bar = proxy.clone();
    let bar_html = include_str!("../ui/bar.html").to_string();
    let bar = WebViewBuilder::new_as_child(&window)
        .with_html(bar_html)
        .with_bounds(bar_bounds)
        .with_ipc_handler(move |req: wry::http::Request<String>| {
            let body = req.body().to_string();
            if let Some(rest) = body.strip_prefix("persist:") {
                if let Some((name, json)) = rest.split_once(':') {
                    let file = match name {
                        "history" => "history.json",
                        "bookmarks" => "bookmarks.json",
                        "settings" => "settings.json",
                        "downloads" => "downloads.json",
                        _ => { return; }
                    };
                    let t = json.trim_start();
                    if t.starts_with('[') || t.starts_with('{') {
                        let _ = std::fs::write(store_file(file), json);
                    }
                }
                return;
            }
            if let Some(cmd) = parse_cmd(&body) {
                let _ = proxy_for_bar.send_event(cmd);
            }
        })
        .with_devtools(false)
        .build()?;
    let bar = Arc::new(bar);

    {
        let st = lock_state(&state);
        let _ = bar.evaluate_script(&st.push_state_js());
        let u = st.active_url();
        let js = format!("window.__setUrl && window.__setUrl({});", js_str(&u));
        let _ = bar.evaluate_script(&js);
    }
    // Restore active tab content (session restore)
    if init_url != HOME_URL {
        let _ = content.load_url(&init_url);
    }

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;

        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                if let Ok(st) = state.lock() { save_session(&st); }
                *control_flow = ControlFlow::Exit;
            }
            Event::WindowEvent { event: WindowEvent::Resized(new_size), .. } => {
                let size = new_size.to_logical::<f64>(window.scale_factor());
                let bh = if menu_open.load(Ordering::Relaxed) { size.height } else { bar_height };
                let _ = bar.set_bounds(Rect {
                    position: LogicalPosition::new(0.0, 0.0).into(),
                    size: LogicalSize::new(size.width, bh).into(),
                });
                let _ = content.set_bounds(Rect {
                    position: LogicalPosition::new(0.0, bar_height).into(),
                    size: LogicalSize::new(size.width, (size.height - bar_height).max(0.0)).into(),
                });
            }
            Event::UserEvent(cmd) => match cmd {
                UiCmd::Go(url) => {
                    if let Some(real) = url.strip_prefix("__sync_only__") {
                        let real = if real.to_lowercase() == "about:blank" || real.to_lowercase().starts_with("data:text/html") {
                            HOME_URL
                        } else {
                            real
                        };
                        let mut st = lock_state(&state);
                        let a = st.active;
                        if let Some(tab) = st.tabs.get_mut(a) {
                            tab.url = real.to_string();
                            tab.title = if real == HOME_URL { "Beranda".to_string() } else { host_title(real) };
                        }
                        let js = format!("window.__setUrl && window.__setUrl({});", js_str(real));
                        let _ = bar.evaluate_script(&js);
                        let _ = bar.evaluate_script(&st.push_state_js());
                        let _ = bar.evaluate_script("window.__setLoading&&window.__setLoading(false);");
                        save_session(&st);
                        return;
                    }
                    let u = normalize_url(&url);
                    {
                        let mut st = lock_state(&state);
                        let a = st.active;
                        st.tabs[a].url = u.clone();
                        st.tabs[a].title = if u == HOME_URL { "Beranda".to_string() } else { host_title(&u) };
                        let _ = bar.evaluate_script(&st.push_state_js());
                        save_session(&st);
                    }
                    let js = format!("window.__setUrl && window.__setUrl({});", js_str(&u));
                    let _ = bar.evaluate_script(&js);
                    let _ = bar.evaluate_script("window.__setLoading&&window.__setLoading(true);");
                    if u == HOME_URL { let _ = content.evaluate_script(&load_home_js()); let _ = bar.evaluate_script("window.__setLoading&&window.__setLoading(false);"); }
                    else { let _ = content.load_url(&u); }
                }
                UiCmd::Back => { let _ = content.evaluate_script("history.back()"); }
                UiCmd::Forward => { let _ = content.evaluate_script("history.forward()"); }
                UiCmd::Reload => { let _ = bar.evaluate_script("window.__setLoading&&window.__setLoading(true);"); let _ = content.evaluate_script("location.reload()"); }
                UiCmd::Home => {
                    let home = HOME_URL.to_string();
                    {
                        let mut st = lock_state(&state);
                        let a = st.active;
                        st.tabs[a].url = home.clone();
                        st.tabs[a].title = "Beranda".to_string();
                        let _ = bar.evaluate_script(&st.push_state_js());
                        save_session(&st);
                    }
                    let js = format!("window.__setUrl && window.__setUrl({});", js_str(&home));
                    let _ = bar.evaluate_script(&js);
                    let _ = bar.evaluate_script("window.__setLoading&&window.__setLoading(true);");
                    let _ = content.evaluate_script(&load_home_js());
                    let _ = bar.evaluate_script("window.__setLoading&&window.__setLoading(false);");
                }
                UiCmd::NewTab => {
                    let home = HOME_URL.to_string();
                    {
                        let mut st = lock_state(&state);
                        st.tabs.push(Tab { url: home.clone(), title: "Beranda".to_string() });
                        st.active = st.tabs.len() - 1;
                        let _ = bar.evaluate_script(&st.push_state_js());
                        save_session(&st);
                    }
                    let js = format!("window.__setUrl && window.__setUrl({});", js_str(&home));
                    let _ = bar.evaluate_script(&js);
                    let _ = bar.evaluate_script("window.__setLoading&&window.__setLoading(true);");
                    let _ = content.evaluate_script(&load_home_js());
                    let _ = bar.evaluate_script("window.__setLoading&&window.__setLoading(false);");
                }
                UiCmd::SwitchTab(idx) => {
                    let url = {
                        let mut st = lock_state(&state);
                        if idx >= st.tabs.len() { return; }
                        st.active = idx;
                        let u = st.tabs[idx].url.clone();
                        let _ = bar.evaluate_script(&st.push_state_js());
                        save_session(&st);
                        u
                    };
                    let js = format!("window.__setUrl && window.__setUrl({});", js_str(&url));
                    let _ = bar.evaluate_script(&js);
                    let _ = bar.evaluate_script("window.__setLoading&&window.__setLoading(true);");
                    if url == HOME_URL { let _ = content.evaluate_script(&load_home_js()); let _ = bar.evaluate_script("window.__setLoading&&window.__setLoading(false);"); }
                    else { let _ = content.load_url(&url); }
                }
                UiCmd::CloseTab(idx) => {
                    let url = {
                        let mut st = lock_state(&state);
                        if st.tabs.len() <= 1 {
                            st.tabs[0] = Tab { url: HOME_URL.into(), title: "Beranda".into() };
                            st.active = 0;
                            let _ = bar.evaluate_script(&st.push_state_js());
                            save_session(&st);
                            st.tabs[0].url.clone()
                        } else {
                            if idx < st.tabs.len() { st.tabs.remove(idx); }
                            if st.active >= st.tabs.len() { st.active = st.tabs.len() - 1; }
                            let u = st.tabs[st.active].url.clone();
                            let _ = bar.evaluate_script(&st.push_state_js());
                            save_session(&st);
                            u
                        }
                    };
                    let js = format!("window.__setUrl && window.__setUrl({});", js_str(&url));
                    let _ = bar.evaluate_script(&js);
                    let _ = bar.evaluate_script("window.__setLoading&&window.__setLoading(true);");
                    if url == HOME_URL { let _ = content.evaluate_script(&load_home_js()); let _ = bar.evaluate_script("window.__setLoading&&window.__setLoading(false);"); }
                    else { let _ = content.load_url(&url); }
                }
                UiCmd::Zoom(v) => {
                    let v = v.clamp(50, 200);
                    let _ = content.zoom(v as f64 / 100.0);
                }
                UiCmd::Shield(on) => {
                    shield_on.store(on, Ordering::Relaxed);
                }
                UiCmd::MemSaver(_on) => {
                    // memory saver state kept in UI; low-mem WebView2 is default build mode
                }
                UiCmd::ClearData => {
                    let _ = content.evaluate_script("try{localStorage.clear();sessionStorage.clear();}catch(e){}; try{caches&&caches.keys().then(ks=>ks.forEach(k=>caches.delete(k)));}catch(e){};");
                    let home = HOME_URL.to_string();
                    {
                        let mut st = lock_state(&state);
                        let a = st.active;
                        st.tabs[a].url = home.clone();
                        st.tabs[a].title = "Beranda".to_string();
                        let _ = bar.evaluate_script(&st.push_state_js());
                        save_session(&st);
                    }
                    let js = format!("window.__setUrl && window.__setUrl({});", js_str(&home));
                    let _ = bar.evaluate_script(&js);
                    let _ = bar.evaluate_script("window.__setLoading&&window.__setLoading(true);");
                    let _ = content.evaluate_script(&load_home_js());
                    let _ = bar.evaluate_script("window.__setLoading&&window.__setLoading(false);");
                }
                UiCmd::OpenDownloads => {
                    let dl = std::env::var_os("USERPROFILE").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir).join("Downloads");
                    let _ = std::process::Command::new("explorer.exe").arg(dl).spawn();
                }
                UiCmd::PrintPage => {
                    let _ = content.evaluate_script("window.print()");
                }
                UiCmd::Find(q) => {
                    let q = q.replace('\\', "\\\\").replace('\'', "\\'");
                    let js = format!("try{{window.find('{}');}}catch(e){{}}", q);
                    let _ = content.evaluate_script(&js);
                }
                UiCmd::MenuOpen => {
                    menu_open.store(true, Ordering::Relaxed);
                    let size = window.inner_size().to_logical::<f64>(window.scale_factor());
                    let _ = bar.set_bounds(Rect {
                        position: LogicalPosition::new(0.0, 0.0).into(),
                        size: LogicalSize::new(size.width, size.height).into(),
                    });
                }
                UiCmd::MenuClose => {
                    menu_open.store(false, Ordering::Relaxed);
                    let size = window.inner_size().to_logical::<f64>(window.scale_factor());
                    let _ = bar.set_bounds(Rect {
                        position: LogicalPosition::new(0.0, 0.0).into(),
                        size: LogicalSize::new(size.width, bar_height).into(),
                    });
                }
                UiCmd::Inspect => {
                    let _ = content.open_devtools();
                }
                UiCmd::DownloadCancel(id) => {
                    #[cfg(target_os = "windows")]
                    {
                        let mut list = downloads.borrow_mut();
                        if let Some(d) = list.iter_mut().find(|d| d.id == id) {
                            unsafe { let _ = d.op.Cancel(); }
                        }
                    }
                    #[cfg(not(target_os = "windows"))]
                    let _ = id;
                }
                UiCmd::OpenPath(p) => {
                    if !p.is_empty() {
                        let _ = std::process::Command::new("explorer.exe").arg(&p).spawn();
                    }
                }
                UiCmd::StoreLoad => {
                    let js = store_load_js();
                    let _ = bar.evaluate_script(&js);
                }
                UiCmd::CheckUpdate => {
                    let proxy2 = proxy.clone();
                    let bar2 = bar.clone();
                    std::thread::spawn(move || {
                        // local manifest
                        let local_path = store_file("update.json");
                        if let Ok(text) = std::fs::read_to_string(&local_path) {
                            let t = text.trim().to_string();
                            if t.starts_with('{') {
                                let _ = proxy2.send_event(UiCmd::UpdateManifest(format!("LOCAL:{}", t)));
                            }
                        }
                        // remote manifest URL from settings.json
                        let mut remote = String::new();
                        let settings_path = store_file("settings.json");
                        if let Ok(s) = std::fs::read_to_string(&settings_path) {
                            let pat = "\"updateUrl\":\"";
                            if let Some(i) = s.find(pat) {
                                let rest = &s[i + pat.len()..];
                                if let Some(j) = rest.find('"') { remote = rest[..j].replace("\\/", "/"); }
                            }
                        }
                        if remote.trim().is_empty() {
                            let _ = proxy2.send_event(UiCmd::UpdateManifest("STATUS:URL pembaruan belum diatur. Isi URL manifest di Setelan.".to_string()));
                            return;
                        }
                        match fetch_update_manifest(&remote) {
                            Ok((v, dl, notes)) => {
                                let json = format!("{{\"version\":\"{}\",\"url\":\"{}\",\"notes\":\"{}\"}}",
                                    v.replace('"',""), dl.replace('"',""), notes.replace('"',"'"));
                                let _ = proxy2.send_event(UiCmd::UpdateManifest(format!("REMOTE:{}", json)));
                            }
                            Err(e) => {
                                let msg = e.replace('"',"'").replace('\n', " ");
                                let _ = proxy2.send_event(UiCmd::UpdateManifest(format!("STATUS:Gagal cek pembaruan: {}", msg)));
                            }
                        }
                    });
                    let _ = bar2; // keep clone alive in scope
                }
                UiCmd::DownloadUpdate(url) => {
                    let u = url.trim().to_string();
                    if u.starts_with("http://") || u.starts_with("https://") {
                        let _ = content.load_url(&u);
                        let js = "window.toast&&window.toast('Mengunduh pembaruan...');window.openDownloads&&window.openDownloads();".to_string();
                        let _ = bar.evaluate_script(&js);
                    } else if !u.is_empty() {
                        let _ = std::process::Command::new("explorer.exe").arg(&u).spawn();
                    }
                }
                UiCmd::UpdateManifest(payload) => {
                    if let Some(json) = payload.strip_prefix("LOCAL:") {
                        let js = format!("window.__applyLocalUpdateManifest&&window.__applyLocalUpdateManifest({});", json);
                        let _ = bar.evaluate_script(&js);
                    } else if let Some(json) = payload.strip_prefix("REMOTE:") {
                        let js = format!("window.__applyRemoteUpdateManifest&&window.__applyRemoteUpdateManifest({});", json);
                        let _ = bar.evaluate_script(&js);
                    } else if let Some(msg) = payload.strip_prefix("STATUS:") {
                        let js = format!("window.__setUpdateStatus&&window.__setUpdateStatus({});", js_str(msg));
                        let _ = bar.evaluate_script(&js);
                    }
                }
                UiCmd::Exit => {
                    if let Ok(st) = state.lock() { save_session(&st); }
                    *control_flow = ControlFlow::Exit;
                }
            },
            Event::NewEvents(_) => {
                #[cfg(target_os = "windows")]
                poll_downloads(&downloads, &bar);
            }
            _ => {}
        }
        #[cfg(target_os = "windows")]
        {
            if downloads.borrow().iter().any(|d| !d.done) {
                *control_flow = ControlFlow::WaitUntil(std::time::Instant::now() + std::time::Duration::from_millis(300));
            }
        }
    });
}

















#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_url_defaults_to_google() {
        assert_eq!(normalize_url(""), "https://www.google.com/");
        assert_eq!(normalize_url("   "), "https://www.google.com/");
    }

    #[test]
    fn normalize_url_keeps_scheme_and_domain() {
        assert_eq!(normalize_url("https://example.com/x"), "https://example.com/x");
        assert_eq!(normalize_url("example.com"), "https://example.com");
    }

    #[test]
    fn normalize_url_searches_google() {
        let u = normalize_url("rust webview");
        assert!(u.starts_with("https://www.google.com/search?q="));
        assert!(u.contains("rust+webview"));
    }

    #[test]
    fn parse_cmd_basic() {
        assert!(matches!(parse_cmd("back"), Some(UiCmd::Back)));
        assert!(matches!(parse_cmd("new-tab"), Some(UiCmd::NewTab)));
        assert!(matches!(parse_cmd("switch:2"), Some(UiCmd::SwitchTab(2))));
        assert!(matches!(parse_cmd("check-update"), Some(UiCmd::CheckUpdate)));
    }

    #[test]
    fn js_str_escapes() {
        assert_eq!(js_str("a\"b\\c\n"), "\"a\\\"b\\\\c\\n\"");
    }

    #[test]
    fn cmp_ver_orders() {
        assert_eq!(cmp_ver("0.1.0", "0.2.0"), -1);
        assert_eq!(cmp_ver("1.0.0", "1.0.0"), 0);
        assert_eq!(cmp_ver("v2.0.0", "1.9.9"), 1);
    }
}
