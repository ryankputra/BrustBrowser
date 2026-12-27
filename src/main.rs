#![windows_subsystem = "windows"]

mod state;
mod store;
mod ui_assets;
mod update;

#[cfg(target_os = "windows")]
mod download;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use tao::{
    dpi::{LogicalPosition, LogicalSize, Size},
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::WindowBuilder,
};
use wry::{Rect, WebContext, WebViewBuilder};
#[cfg(target_os = "windows")]
use wry::{WebViewBuilderExtWindows, WebViewExtWindows};

#[cfg(target_os = "windows")]
use webview2_com::{
    DownloadStartingEventHandler,
    Microsoft::Web::WebView2::Win32::ICoreWebView2_4,
};
#[cfg(target_os = "windows")]
use windows::core::{Interface, PWSTR};
#[cfg(target_os = "windows")]
use windows::Win32::System::Com::CoTaskMemFree;
#[cfg(target_os = "windows")]
use windows::Win32::System::WinRT::EventRegistrationToken;

use state::{
    host_title, js_str, load_home_js, lock_state, normalize_url, now_secs, parse_cmd, BrowserState,
    Tab, UiCmd, HOME_HTML, HOME_URL,
};
use store::{data_dir, load_session, save_json, save_session, store_file, store_load_js};
use ui_assets::{make_icon, BAR_HTML};
use update::{fetch_update_manifest, pick_json_string};

const AD_HIDE_JS: &str = r#"(function(){if(document.getElementById('__brust_ad'))return;var s=document.createElement('style');s.id='__brust_ad';s.textContent='[id*="google_ads"],[class*="google_ads"],ins.adsbygoogle,iframe[src*="doubleclick"],iframe[src*="googlesyndication"],iframe[src*="googleadservices"],[aria-label="Ads"],[data-ad],[data-ads],.adsbygoogle,div[id^="div-gpt-ad"]{display:none!important}';(document.head||document.documentElement).appendChild(s);})();"#;

const BLOCKED_HOSTS: &[&str] = &[
    "doubleclick.net",
    "googlesyndication.com",
    "googleadservices.com",
    "adservice.google.",
    "taboola.com",
    "outbrain.com",
    "criteo.com",
    "adnxs.com",
    "pubmatic.com",
    "rubiconproject.com",
    "moatads.com",
    "serving-sys.com",
    "adform.net",
    "openx.net",
    "smartadserver.com",
    "scorecardresearch.com",
    "quantserve.com",
    "bluekai.com",
    "adcolony.com",
    "popads.net",
    "propellerads.com",
    "adsrvr.org",
    "advertising.com",
];

fn is_blocked(url: &str) -> bool {
    let Ok(parsed) = url::Url::parse(url) else {
        return false;
    };
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let host = host.to_lowercase();
    BLOCKED_HOSTS.iter().any(|d| {
        if d.ends_with('.') {
            host.starts_with(d)
        } else {
            host == *d || host.ends_with(&format!(".{d}"))
        }
    })
}

const DEFAULT_UPDATE_URL: &str =
    "https://raw.githubusercontent.com/ryankputra/BrustBrowser/master/update.json";
const BANNER_HEIGHT: f64 = 44.0;
const LOW_MEM_ARGS: &str = "--disable-features=msSmartScreenProtection,Translate,OptimizationHints,MediaRouter --disable-background-networking --renderer-process-limit=2 --disk-cache-size=52428800 --js-flags=--max-old-space-size=256";

#[cfg(target_os = "windows")]
#[link(name = "user32")]
extern "system" {
    fn LoadImageW(
        hinst: isize,
        name: *const u16,
        img_type: u32,
        cx: i32,
        cy: i32,
        fu_load: u32,
    ) -> isize;
    fn SendMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn SetClassLongPtrW(hwnd: isize, index: i32, new_long: isize) -> isize;
    fn GetSystemMetrics(index: i32) -> i32;
}

#[cfg(target_os = "windows")]
#[link(name = "shell32")]
extern "system" {
    fn SetCurrentProcessExplicitAppUserModelID(app_id: *const u16) -> i32;
}

#[cfg(target_os = "windows")]
fn apply_taskbar_icon(window: &tao::window::Window) {
    use std::os::windows::ffi::OsStrExt;
    use tao::platform::windows::WindowExtWindows;
    const IMAGE_ICON: u32 = 1;
    const LR_LOADFROMFILE: u32 = 0x0010;
    const WM_SETICON: u32 = 0x0080;
    const ICON_SMALL: usize = 0;
    const ICON_BIG: usize = 1;
    const GCLP_HICON: i32 = -14;
    const GCLP_HICONSM: i32 = -34;
    const SM_CXICON: i32 = 11;
    const SM_CYICON: i32 = 12;
    const SM_CXSMICON: i32 = 49;
    const SM_CYSMICON: i32 = 50;

    unsafe {
        let aumid: Vec<u16> = std::ffi::OsStr::new("RyStudio.BrustBrowser")
            .encode_wide()
            .chain(Some(0))
            .collect();
        let _ = SetCurrentProcessExplicitAppUserModelID(aumid.as_ptr());

        let ico_path = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("brust.ico")))
            .filter(|p| p.exists())
            .or_else(|| {
                let p = store_file("brust.ico");
                p.exists().then_some(p)
            });
        let Some(ico_path) = ico_path else { return };
        let wide: Vec<u16> = ico_path.as_os_str().encode_wide().chain(Some(0)).collect();
        let hwnd = window.hwnd();
        let big = LoadImageW(
            0,
            wide.as_ptr(),
            IMAGE_ICON,
            GetSystemMetrics(SM_CXICON),
            GetSystemMetrics(SM_CYICON),
            LR_LOADFROMFILE,
        );
        let small = LoadImageW(
            0,
            wide.as_ptr(),
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_LOADFROMFILE,
        );
        if big != 0 {
            SendMessageW(hwnd, WM_SETICON, ICON_BIG, big);
            SetClassLongPtrW(hwnd, GCLP_HICON, big);
        }
        if small != 0 {
            SendMessageW(hwnd, WM_SETICON, ICON_SMALL, small);
            SetClassLongPtrW(hwnd, GCLP_HICONSM, small);
        }
    }
}

#[cfg(target_os = "windows")]
static NEXT_DL_ID: AtomicU64 = AtomicU64::new(1);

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
        Err(e) => {
            eprintln!("Brust: gagal buat window: {e}");
            return Ok(());
        }
    };

    let window = Arc::new(window);
    #[cfg(target_os = "windows")]
    apply_taskbar_icon(&window);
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
    let light_mode = Arc::new(AtomicBool::new(false));
    let menu_open = Arc::new(AtomicBool::new(false));
    let banner_open = Arc::new(AtomicBool::new(false));
    // Kebijakan tidur tab otomatis (menit); 0 = mati. Default 30 menit.
    let sleep_minutes = Arc::new(AtomicU64::new(30));

    let mut web_context = WebContext::new(Some(data_dir()));

    let mut content_builder = WebViewBuilder::new_as_child(&window)
        .with_web_context(&mut web_context)
        .with_html(HOME_HTML)
        .with_bounds(content_bounds)
        .with_initialization_script(AD_HIDE_JS)
        .with_devtools(true);
    #[cfg(target_os = "windows")]
    {
        content_builder = content_builder.with_additional_browser_args(LOW_MEM_ARGS);
    }
    let content = content_builder
        .with_navigation_handler({
            let state = state.clone();
            let proxy = proxy.clone();
            let shield_on = shield_on.clone();
            move |url: String| {
                if shield_on.load(Ordering::Relaxed) && is_blocked(&url) {
                    return false;
                }
                // Map internal/home navigations to clean home URL
                let lower = url.to_lowercase();
                let mapped = if lower == "about:blank" || lower.starts_with("data:text/html") {
                    HOME_URL.to_string()
                } else {
                    url.clone()
                };
                if let Ok(mut st) = state.lock() {
                    let a = st.active;
                    if let Some(tab) = st.tabs.get_mut(a) {
                        tab.url = mapped.clone();
                        tab.title = if mapped == HOME_URL {
                            "Beranda".to_string()
                        } else {
                            host_title(&mapped)
                        };
                        tab.last_active = now_secs();
                        tab.sleeping = false;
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

    #[cfg(target_os = "windows")]
    let downloads = download::new_list();

    #[cfg(target_os = "windows")]
    unsafe {
        if let Ok(core) = content.controller().CoreWebView2() {
            if let Ok(webview4) = core.cast::<ICoreWebView2_4>() {
                let mut token = EventRegistrationToken::default();
                let dls = downloads.clone();
                let _ = webview4.add_DownloadStarting(
                    &DownloadStartingEventHandler::create(Box::new(move |_sender, args| {
                        let Some(args) = args else { return Ok(()) };
                        let op = match args.DownloadOperation() {
                            Ok(o) => o,
                            Err(_) => return Ok(()),
                        };
                        let mut uri = PWSTR::null();
                        if op.Uri(&mut uri).is_err() {
                            return Ok(());
                        }
                        let url = if uri.is_null() {
                            String::new()
                        } else {
                            let s = uri.to_string().unwrap_or_default();
                            CoTaskMemFree(Some(uri.0 as _));
                            s
                        };
                        let mut path = PWSTR::null();
                        if args.ResultFilePath(&mut path).is_err() {
                            return Ok(());
                        }
                        let path = if path.is_null() {
                            String::new()
                        } else {
                            let s = path.to_string().unwrap_or_default();
                            CoTaskMemFree(Some(path.0 as _));
                            s
                        };
                        let _ = args.SetHandled(true);
                        let id = NEXT_DL_ID.fetch_add(1, Ordering::Relaxed);
                        let mut list = dls.borrow_mut();
                        list.push(download::DlEntry {
                            id,
                            url,
                            path,
                            op,
                            done: false,
                        });
                        Ok(())
                    })),
                    &mut token,
                );
            }
        }
    }

    let proxy_for_bar = proxy.clone();
    let bar_html = BAR_HTML.to_string();
    let mut bar_builder = WebViewBuilder::new_as_child(&window)
        .with_web_context(&mut web_context)
        .with_html(bar_html)
        .with_bounds(bar_bounds);
    #[cfg(target_os = "windows")]
    {
        bar_builder = bar_builder.with_additional_browser_args(LOW_MEM_ARGS);
    }
    let bar = bar_builder
        .with_ipc_handler(move |req: wry::http::Request<String>| {
            let body = req.body().to_string();
            if let Some(rest) = body.strip_prefix("persist:") {
                if let Some((name, json)) = rest.split_once(':') {
                    let file = match name {
                        "history" => "history.json",
                        "bookmarks" => "bookmarks.json",
                        "settings" => "settings.json",
                        "downloads" => "downloads.json",
                        _ => return,
                    };
                    save_json(file, json);
                }
                return;
            }
            if let Some(cmd) = parse_cmd(&body) {
                let _ = proxy_for_bar.send_event(cmd);
            }
        })
        .with_devtools(false)
        .build()?;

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

    let load_home_with_theme = |c: &wry::WebView, lm: &AtomicBool| {
        let _ = c.evaluate_script(&load_home_js());
        let mode = if lm.load(Ordering::Relaxed) {
            "light"
        } else {
            "dark"
        };
        let js = format!("window.__setTheme&&window.__setTheme({});", js_str(mode));
        let _ = c.evaluate_script(&js);
    };

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        let mut exiting = false;

        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                if let Ok(st) = state.lock() {
                    save_session(&st);
                }
                exiting = true;
                *control_flow = ControlFlow::Exit;
            }
            Event::WindowEvent {
                event: WindowEvent::Resized(new_size),
                ..
            } => {
                let size = new_size.to_logical::<f64>(window.scale_factor());
                let cur_bar_h = bar_height
                    + if banner_open.load(Ordering::Relaxed) {
                        BANNER_HEIGHT
                    } else {
                        0.0
                    };
                let bh = if menu_open.load(Ordering::Relaxed) {
                    size.height
                } else {
                    cur_bar_h
                };
                let _ = bar.set_bounds(Rect {
                    position: LogicalPosition::new(0.0, 0.0).into(),
                    size: LogicalSize::new(size.width, bh).into(),
                });
                let _ = content.set_bounds(Rect {
                    position: LogicalPosition::new(0.0, cur_bar_h).into(),
                    size: LogicalSize::new(size.width, (size.height - cur_bar_h).max(0.0)).into(),
                });
            }
            Event::UserEvent(cmd) => match cmd {
                UiCmd::Go(url) => {
                    if let Some(real) = url.strip_prefix("__sync_only__") {
                        let real = if real.to_lowercase() == "about:blank"
                            || real.to_lowercase().starts_with("data:text/html")
                        {
                            HOME_URL
                        } else {
                            real
                        };
                        let mut st = lock_state(&state);
                        let a = st.active;
                        if let Some(tab) = st.tabs.get_mut(a) {
                            tab.url = real.to_string();
                            tab.title = if real == HOME_URL {
                                "Beranda".to_string()
                            } else {
                                host_title(real)
                            };
                        }
                        st.touch_active();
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
                        if let Some(tab) = st.tabs.get_mut(a) {
                            tab.url = u.clone();
                            tab.title = if u == HOME_URL {
                                "Beranda".to_string()
                            } else {
                                host_title(&u)
                            };
                        }
                        st.touch_active();
                        let _ = bar.evaluate_script(&st.push_state_js());
                        save_session(&st);
                    }
                    let js = format!("window.__setUrl && window.__setUrl({});", js_str(&u));
                    let _ = bar.evaluate_script(&js);
                    let _ = bar.evaluate_script("window.__setLoading&&window.__setLoading(true);");
                    if u == HOME_URL {
                        load_home_with_theme(&content, &light_mode);
                        let _ = bar.evaluate_script("window.__setLoading&&window.__setLoading(false);");
                    } else {
                        let _ = content.load_url(&u);
                    }
                }
                UiCmd::Back => {
                    let _ = content.evaluate_script("history.back()");
                }
                UiCmd::Forward => {
                    let _ = content.evaluate_script("history.forward()");
                }
                UiCmd::Reload => {
                    let _ = bar.evaluate_script("window.__setLoading&&window.__setLoading(true);");
                    let _ = content.evaluate_script("location.reload()");
                }
                UiCmd::Home => {
                    let home = HOME_URL.to_string();
                    {
                        let mut st = lock_state(&state);
                        let a = st.active;
                        if let Some(tab) = st.tabs.get_mut(a) {
                            tab.url = home.clone();
                            tab.title = "Beranda".to_string();
                        }
                        st.touch_active();
                        let _ = bar.evaluate_script(&st.push_state_js());
                        save_session(&st);
                    }
                    let js = format!("window.__setUrl && window.__setUrl({});", js_str(&home));
                    let _ = bar.evaluate_script(&js);
                    let _ = bar.evaluate_script("window.__setLoading&&window.__setLoading(true);");
                    load_home_with_theme(&content, &light_mode);
                    let _ = bar.evaluate_script("window.__setLoading&&window.__setLoading(false);");
                }
                UiCmd::NewTab => {
                    let home = HOME_URL.to_string();
                    {
                        let mut st = lock_state(&state);
                        st.tabs.push(Tab::new(&home, "Beranda"));
                        st.active = st.tabs.len() - 1;
                        st.touch_active();
                        let _ = bar.evaluate_script(&st.push_state_js());
                        save_session(&st);
                    }
                    let js = format!("window.__setUrl && window.__setUrl({});", js_str(&home));
                    let _ = bar.evaluate_script(&js);
                    let _ = bar.evaluate_script("window.__setLoading&&window.__setLoading(true);");
                    load_home_with_theme(&content, &light_mode);
                    let _ = bar.evaluate_script("window.__setLoading&&window.__setLoading(false);");
                }
                UiCmd::SwitchTab(idx) => {
                    let (url, woke) = {
                        let mut st = lock_state(&state);
                        if idx >= st.tabs.len() {
                            return;
                        }
                        st.active = idx;
                        let woke = st.tabs[idx].sleeping;
                        st.touch_active();
                        let u = st.tabs[idx].url.clone();
                        let _ = bar.evaluate_script(&st.push_state_js());
                        save_session(&st);
                        (u, woke)
                    };
                    if woke {
                        // Tab dorman dimuat ulang dari URL tersimpan saat diklik.
                        let _ = bar.evaluate_script("window.toast&&window.toast('Tab tidur dimuat ulang');");
                    }
                    let js = format!("window.__setUrl && window.__setUrl({});", js_str(&url));
                    let _ = bar.evaluate_script(&js);
                    let _ = bar.evaluate_script("window.__setLoading&&window.__setLoading(true);");
                    if url == HOME_URL {
                        load_home_with_theme(&content, &light_mode);
                        let _ = bar.evaluate_script("window.__setLoading&&window.__setLoading(false);");
                    } else {
                        let _ = content.load_url(&url);
                    }
                }
                UiCmd::CloseTab(idx) => {
                    let url = {
                        let mut st = lock_state(&state);
                        if st.tabs.len() <= 1 {
                            st.tabs[0] = Tab::new(HOME_URL, "Beranda");
                            st.active = 0;
                            st.touch_active();
                            let _ = bar.evaluate_script(&st.push_state_js());
                            save_session(&st);
                            st.tabs[0].url.clone()
                        } else {
                            if idx < st.tabs.len() {
                                st.tabs.remove(idx);
                            }
                            if st.active >= st.tabs.len() {
                                st.active = st.tabs.len() - 1;
                            }
                            st.touch_active();
                            let u = st.tabs[st.active].url.clone();
                            let _ = bar.evaluate_script(&st.push_state_js());
                            save_session(&st);
                            u
                        }
                    };
                    let js = format!("window.__setUrl && window.__setUrl({});", js_str(&url));
                    let _ = bar.evaluate_script(&js);
                    let _ = bar.evaluate_script("window.__setLoading&&window.__setLoading(true);");
                    if url == HOME_URL {
                        load_home_with_theme(&content, &light_mode);
                        let _ = bar.evaluate_script("window.__setLoading&&window.__setLoading(false);");
                    } else {
                        let _ = content.load_url(&url);
                    }
                }
                UiCmd::PinTab(idx) => {
                    let mut st = lock_state(&state);
                    if let Some(tab) = st.tabs.get_mut(idx) {
                        tab.pinned = !tab.pinned;
                        let _ = bar.evaluate_script(&st.push_state_js());
                        save_session(&st);
                    }
                }
                UiCmd::SleepTab(idx) => {
                    let mut st = lock_state(&state);
                    let can = idx < st.tabs.len() && idx != st.active;
                    if can {
                        let tab = &mut st.tabs[idx];
                        if !tab.pinned {
                            tab.sleeping = true;
                        }
                    }
                    let _ = bar.evaluate_script(&st.push_state_js());
                    if can {
                        save_session(&st);
                        let _ = bar.evaluate_script("window.toast&&window.toast('Tab ditidurkan');");
                    }
                }
                UiCmd::SleepTimer(minutes) => {
                    sleep_minutes.store(minutes.min(24 * 60), Ordering::Relaxed);
                }
                UiCmd::Zoom(v) => {
                    let v = v.clamp(50, 200);
                    let _ = content.zoom(v as f64 / 100.0);
                }
                UiCmd::Shield(on) => {
                    shield_on.store(on, Ordering::Relaxed);
                }
                UiCmd::MemSaver(_on) => {
                    // memory saver state kept in UI; low-mem WebView2 flags are active
                }
                UiCmd::Theme(t) => {
                    let is_light = t == "light";
                    light_mode.store(is_light, Ordering::Relaxed);
                    let js = format!(
                        "window.__setTheme&&window.__setTheme({});",
                        js_str(if is_light { "light" } else { "dark" })
                    );
                    let _ = content.evaluate_script(&js);
                }
                UiCmd::ClearData => {
                    let _ = content.evaluate_script("try{localStorage.clear();sessionStorage.clear();}catch(e){}; try{caches&&caches.keys().then(ks=>ks.forEach(k=>caches.delete(k)));}catch(e){};");
                    let home = HOME_URL.to_string();
                    {
                        let mut st = lock_state(&state);
                        let a = st.active;
                        if let Some(tab) = st.tabs.get_mut(a) {
                            tab.url = home.clone();
                            tab.title = "Beranda".to_string();
                        }
                        st.touch_active();
                        let _ = bar.evaluate_script(&st.push_state_js());
                        save_session(&st);
                    }
                    let js = format!("window.__setUrl && window.__setUrl({});", js_str(&home));
                    let _ = bar.evaluate_script(&js);
                    let _ = bar.evaluate_script("window.__setLoading&&window.__setLoading(true);");
                    load_home_with_theme(&content, &light_mode);
                    let _ = bar.evaluate_script("window.__setLoading&&window.__setLoading(false);");
                }
                UiCmd::OpenDownloads => {
                    let dl = std::env::var_os("USERPROFILE")
                        .map(std::path::PathBuf::from)
                        .unwrap_or_else(std::env::temp_dir)
                        .join("Downloads");
                    let _ = std::process::Command::new("explorer.exe").arg(dl).spawn();
                }
                UiCmd::PrintPage => {
                    let _ = content.evaluate_script("window.print()");
                }
                UiCmd::Find(q) => {
                    let js = format!("try{{window.find({});}}catch(e){{}}", js_str(&q));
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
                    let cur_bar_h = bar_height
                        + if banner_open.load(Ordering::Relaxed) {
                            BANNER_HEIGHT
                        } else {
                            0.0
                        };
                    let size = window.inner_size().to_logical::<f64>(window.scale_factor());
                    let _ = bar.set_bounds(Rect {
                        position: LogicalPosition::new(0.0, 0.0).into(),
                        size: LogicalSize::new(size.width, cur_bar_h).into(),
                    });
                }
                UiCmd::BannerOpen => {
                    banner_open.store(true, Ordering::Relaxed);
                    let cur_bar_h = bar_height + BANNER_HEIGHT;
                    let size = window.inner_size().to_logical::<f64>(window.scale_factor());
                    let bh = if menu_open.load(Ordering::Relaxed) {
                        size.height
                    } else {
                        cur_bar_h
                    };
                    let _ = bar.set_bounds(Rect {
                        position: LogicalPosition::new(0.0, 0.0).into(),
                        size: LogicalSize::new(size.width, bh).into(),
                    });
                    let _ = content.set_bounds(Rect {
                        position: LogicalPosition::new(0.0, cur_bar_h).into(),
                        size: LogicalSize::new(size.width, (size.height - cur_bar_h).max(0.0))
                            .into(),
                    });
                }
                UiCmd::BannerClose => {
                    banner_open.store(false, Ordering::Relaxed);
                    let size = window.inner_size().to_logical::<f64>(window.scale_factor());
                    let bh = if menu_open.load(Ordering::Relaxed) {
                        size.height
                    } else {
                        bar_height
                    };
                    let _ = bar.set_bounds(Rect {
                        position: LogicalPosition::new(0.0, 0.0).into(),
                        size: LogicalSize::new(size.width, bh).into(),
                    });
                    let _ = content.set_bounds(Rect {
                        position: LogicalPosition::new(0.0, bar_height).into(),
                        size: LogicalSize::new(size.width, (size.height - bar_height).max(0.0))
                            .into(),
                    });
                }
                UiCmd::Inspect => {
                    content.open_devtools();
                }
                UiCmd::DownloadCancel(id) => {
                    #[cfg(target_os = "windows")]
                    download::cancel_download(&downloads, id);
                    #[cfg(not(target_os = "windows"))]
                    let _ = id;
                }
                UiCmd::OpenPath(p) => {
                    let p = p.trim();
                    if !p.is_empty() && std::path::Path::new(p).exists() {
                        let _ = std::process::Command::new("explorer.exe").arg(p).spawn();
                    }
                }
                UiCmd::StoreLoad => {
                    let js = store_load_js();
                    let _ = bar.evaluate_script(&js);
                }
                UiCmd::CheckUpdate => {
                    let proxy2 = proxy.clone();
                    std::thread::spawn(move || {
                        // local manifest
                        let local_path = store_file("update.json");
                        if let Ok(text) = std::fs::read_to_string(&local_path) {
                            let t = text.trim().to_string();
                            if t.starts_with('{') {
                                let _ = proxy2.send_event(UiCmd::UpdateManifest(format!(
                                    "LOCAL:{}",
                                    t
                                )));
                            }
                        }
                        // remote manifest URL from settings.json (fallback ke DEFAULT_UPDATE_URL)
                        let settings_path = store_file("settings.json");
                        let mut remote = std::fs::read_to_string(&settings_path)
                            .ok()
                            .map(|s| pick_json_string(&s, "updateUrl"))
                            .unwrap_or_default();
                        if remote.trim().is_empty() {
                            remote = DEFAULT_UPDATE_URL.to_string();
                        }
                        if remote.trim().is_empty() {
                            let _ = proxy2.send_event(UiCmd::UpdateManifest(
                                "STATUS:URL pembaruan belum diatur. Isi URL manifest di Setelan."
                                    .to_string(),
                            ));
                            return;
                        }
                        match fetch_update_manifest(&remote) {
                            Ok((v, dl, notes)) => {
                                let json = format!(
                                    "{{\"version\":{},\"url\":{},\"notes\":{}}}",
                                    js_str(&v),
                                    js_str(&dl),
                                    js_str(&notes)
                                );
                                let _ = proxy2.send_event(UiCmd::UpdateManifest(format!(
                                    "REMOTE:{}",
                                    json
                                )));
                            }
                            Err(e) => {
                                let msg = e.replace('\n', " ");
                                let _ = proxy2.send_event(UiCmd::UpdateManifest(format!(
                                    "STATUS:Gagal cek pembaruan: {}",
                                    msg
                                )));
                            }
                        }
                    });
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
                        let js = format!(
                            "try{{window.__applyLocalUpdateManifest&&window.__applyLocalUpdateManifest(JSON.parse({}));}}catch(e){{}}",
                            js_str(json)
                        );
                        let _ = bar.evaluate_script(&js);
                    } else if let Some(json) = payload.strip_prefix("REMOTE:") {
                        let js = format!(
                            "try{{window.__applyRemoteUpdateManifest&&window.__applyRemoteUpdateManifest(JSON.parse({}));}}catch(e){{}}",
                            js_str(json)
                        );
                        let _ = bar.evaluate_script(&js);
                    } else if let Some(msg) = payload.strip_prefix("STATUS:") {
                        let js = format!(
                            "window.__setUpdateStatus&&window.__setUpdateStatus({});",
                            js_str(msg)
                        );
                        let _ = bar.evaluate_script(&js);
                    }
                }
                UiCmd::Exit => {
                    if let Ok(st) = state.lock() {
                        save_session(&st);
                    }
                    exiting = true;
                    *control_flow = ControlFlow::Exit;
                }
            },
            Event::NewEvents(_) => {
                #[cfg(target_os = "windows")]
                if !downloads.borrow().is_empty() {
                    download::poll_downloads(&downloads, &bar);
                }
                // Sapu tab background yang lewat batas tidur (event-driven).
                let timeout = sleep_minutes.load(Ordering::Relaxed).saturating_mul(60);
                let mut st = lock_state(&state);
                if st.sweep_sleep(now_secs(), timeout) {
                    let _ = bar.evaluate_script(&st.push_state_js());
                    save_session(&st);
                }
            }
            _ => {}
        }
        if exiting {
            return;
        }
        // Jadwalkan event berikutnya saja: unduhan aktif (300ms) atau deadline tidur tab.
        // Saat idle tidak ada timer aktif -> Wait murni (zero busy-polling).
        let now = std::time::Instant::now();
        let mut next: Option<std::time::Instant> = None;
        #[cfg(target_os = "windows")]
        {
            if downloads.borrow().iter().any(|d| !d.done) {
                next = Some(now + std::time::Duration::from_millis(300));
            }
        }
        let timeout = sleep_minutes.load(Ordering::Relaxed).saturating_mul(60);
        if let Some(deadline_secs) = lock_state(&state).next_sleep_deadline(timeout) {
            let wait_secs = deadline_secs.saturating_sub(now_secs()).max(1);
            let at = now + std::time::Duration::from_secs(wait_secs);
            next = Some(next.map_or(at, |cur| cur.min(at)));
        }
        if let Some(at) = next {
            *control_flow = ControlFlow::WaitUntil(at);
        }
    });
}


