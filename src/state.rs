use std::sync::{Mutex, MutexGuard, PoisonError};

#[derive(Debug, Clone)]
pub enum UiCmd {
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

pub fn parse_cmd(s: &str) -> Option<UiCmd> {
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

pub fn normalize_url(input: &str) -> String {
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
pub struct Tab {
    pub url: String,
    pub title: String,
}

pub struct BrowserState {
    pub tabs: Vec<Tab>,
    pub active: usize,
}

pub const HOME_URL: &str = "brust://home";
pub const HOME_HTML: &str = include_str!("../ui/home.html");

pub fn lock_state(m: &Mutex<BrowserState>) -> MutexGuard<'_, BrowserState> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn js_str(s: &str) -> String {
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

pub fn load_home_js() -> String {
    format!("document.open();document.write({});document.close();", js_str(HOME_HTML))
}

pub fn host_title(url: &str) -> String {
    let host = url.split('/').nth(2).unwrap_or(url);
    let host = host.strip_prefix("www.").unwrap_or(host);
    host.chars().take(28).collect()
}

impl BrowserState {
    pub fn new() -> Self {
        Self {
            tabs: vec![Tab {
                url: HOME_URL.into(),
                title: "Beranda".into(),
            }],
            active: 0,
        }
    }

    pub fn active_url(&self) -> String {
        self.tabs[self.active].url.clone()
    }

    pub fn push_state_js(&self) -> String {
        let tabs: Vec<String> = self
            .tabs
            .iter()
            .map(|t| format!("{{url:{},title:{}}}", js_str(&t.url), js_str(&t.title)))
            .collect();
        format!(
            "window.__setTabs && window.__setTabs([{}], {});",
            tabs.join(","),
            self.active
        )
    }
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
}
