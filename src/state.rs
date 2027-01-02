use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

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
    PinTab(usize),
    SleepTab(usize),
    SleepTimer(u64),
    Zoom(i32),
    Shield(bool),
    MemSaver(bool),
    Theme(String),
    ShieldEdit,
    ShieldReload,
    NewPrivateWindow,
    NewProfile(String),
    ExportData,
    ImportData,
    ClearData,
    OpenDownloads,
    PrintPage,
    Find(String),
    MenuOpen,
    MenuClose,
    BannerOpen,
    BannerClose,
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
    if let Some(idx) = s.strip_prefix("pin:") {
        return idx.parse().ok().map(UiCmd::PinTab);
    }
    if let Some(idx) = s.strip_prefix("sleep-tab:") {
        return idx.parse().ok().map(UiCmd::SleepTab);
    }
    if let Some(v) = s.strip_prefix("sleep:") {
        return v.parse().ok().map(UiCmd::SleepTimer);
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
    if let Some(name) = s.strip_prefix("new-profile:") {
        return Some(UiCmd::NewProfile(name.to_string()));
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
        "theme:light" => Some(UiCmd::Theme("light".to_string())),
        "theme:dark" => Some(UiCmd::Theme("dark".to_string())),
        "shield:edit" => Some(UiCmd::ShieldEdit),
        "shield:reload" => Some(UiCmd::ShieldReload),
        "new-private" => Some(UiCmd::NewPrivateWindow),
        "export-data" => Some(UiCmd::ExportData),
        "import-data" => Some(UiCmd::ImportData),
        "clear-data" => Some(UiCmd::ClearData),
        "open-downloads" => Some(UiCmd::OpenDownloads),
        "print" => Some(UiCmd::PrintPage),
        "menu:open" => Some(UiCmd::MenuOpen),
        "menu:close" => Some(UiCmd::MenuClose),
        "banner:open" => Some(UiCmd::BannerOpen),
        "banner:close" => Some(UiCmd::BannerClose),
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
    if (t == "localhost" || t.starts_with("localhost:") || t.starts_with("localhost/"))
        && !t.contains(' ')
    {
        return format!("http://{}", t);
    }
    let q = url::form_urlencoded::byte_serialize(t.as_bytes()).collect::<String>();
    format!("https://www.google.com/search?q={}", q)
}

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub url: String,
    pub title: String,
    pub pinned: bool,
    pub sleeping: bool,
    pub last_active: u64,
}

impl Tab {
    pub fn new(url: &str, title: &str) -> Self {
        Self {
            url: url.to_string(),
            title: title.to_string(),
            pinned: false,
            sleeping: false,
            last_active: now_secs(),
        }
    }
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
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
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
            tabs: vec![Tab::new(HOME_URL, "Beranda")],
            active: 0,
        }
    }

    pub fn active_url(&self) -> String {
        self.tabs.get(self.active).map(|t| t.url.clone()).unwrap_or_else(|| HOME_URL.to_string())
    }

    /// Tab aktif baru saja dipakai: segarkan waktu aktif dan pastikan bangun.
    pub fn touch_active(&mut self) {
        let now = now_secs();
        if let Some(tab) = self.tabs.get_mut(self.active) {
            tab.last_active = now;
            tab.sleeping = false;
        }
    }

    /// Tandai tab background yang sudah lewat batas waktu sebagai tidur.
    /// Aktif, pinned, dan yang sudah tidur dilewati. `timeout_secs == 0` = kebijakan mati.
    pub fn sweep_sleep(&mut self, now: u64, timeout_secs: u64) -> bool {
        if timeout_secs == 0 {
            return false;
        }
        let mut changed = false;
        for (i, tab) in self.tabs.iter_mut().enumerate() {
            if i == self.active || tab.pinned || tab.sleeping || tab.last_active == 0 {
                continue;
            }
            if now.saturating_sub(tab.last_active) >= timeout_secs {
                tab.sleeping = true;
                changed = true;
            }
        }
        changed
    }

    /// Deadline berikutnya (unix secs) kapan satu tab perlu ditidurkan, untuk WaitUntil event-driven.
    pub fn next_sleep_deadline(&self, timeout_secs: u64) -> Option<u64> {
        if timeout_secs == 0 {
            return None;
        }
        self.tabs
            .iter()
            .enumerate()
            .filter(|(i, t)| *i != self.active && !t.pinned && !t.sleeping && t.last_active > 0)
            .map(|(_, t)| t.last_active.saturating_add(timeout_secs))
            .min()
    }

    pub fn push_state_js(&self) -> String {
        let tabs: Vec<String> = self
            .tabs
            .iter()
            .map(|t| {
                format!(
                    "{{url:{},title:{},pinned:{},sleeping:{}}}",
                    js_str(&t.url),
                    js_str(&t.title),
                    t.pinned,
                    t.sleeping
                )
            })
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

    fn tab(url: &str, last_active: u64) -> Tab {
        Tab {
            url: url.into(),
            title: url.into(),
            pinned: false,
            sleeping: false,
            last_active,
        }
    }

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
        assert!(matches!(parse_cmd("reload"), Some(UiCmd::Reload)));
    }

    #[test]
    fn parse_cmd_sleep_and_pin() {
        assert!(matches!(parse_cmd("sleep:30"), Some(UiCmd::SleepTimer(30))));
        assert!(matches!(parse_cmd("sleep:0"), Some(UiCmd::SleepTimer(0))));
        assert!(matches!(parse_cmd("sleep-tab:4"), Some(UiCmd::SleepTab(4))));
        assert!(matches!(parse_cmd("pin:1"), Some(UiCmd::PinTab(1))));
        assert!(parse_cmd("sleep:abc").is_none());
        assert!(parse_cmd("pin:x").is_none());
    }

    #[test]
    fn js_str_escapes() {
        assert_eq!(js_str("a\"b\\c\n"), "\"a\\\"b\\\\c\\n\"");
    }

    #[test]
    fn sweep_sleeps_only_idle_background_tabs() {
        let mut st = BrowserState {
            tabs: vec![
                tab("https://active", 0),
                tab("https://idle", 1000),
                tab("https://fresh", 1700),
                tab("https://pinned", 1000),
            ],
            active: 0,
        };
        st.tabs[3].pinned = true;
        // 30 menit = 1800s
        let changed = st.sweep_sleep(2800, 1800);
        assert!(changed);
        assert!(!st.tabs[0].sleeping);
        assert!(st.tabs[1].sleeping);
        assert!(!st.tabs[2].sleeping);
        assert!(!st.tabs[3].sleeping);
        // sudah tidur tidak berubah lagi
        assert!(!st.sweep_sleep(2800, 1800));
    }

    #[test]
    fn sweep_disabled_when_timeout_zero() {
        let mut st = BrowserState {
            tabs: vec![tab("https://a", 0), tab("https://idle", 1)],
            active: 0,
        };
        assert!(!st.sweep_sleep(100000, 0));
        assert!(!st.tabs[1].sleeping);
    }

    #[test]
    fn next_deadline_picks_earliest_eligible_tab() {
        let mut st = BrowserState {
            tabs: vec![
                tab("https://active", 10),
                tab("https://pinned", 20),
                tab("https://idle1", 100),
                tab("https://idle2", 50),
            ],
            active: 0,
        };
        st.tabs[1].pinned = true;
        assert_eq!(st.next_sleep_deadline(1800), Some(1850));
        assert_eq!(st.next_sleep_deadline(0), None);
        st.tabs[2].sleeping = true;
        st.tabs[3].sleeping = true;
        assert_eq!(st.next_sleep_deadline(1800), None);
    }

    #[test]
    fn touch_active_wakes_and_stamps() {
        let mut st = BrowserState {
            tabs: vec![tab("https://a", 1), tab("https://b", 2)],
            active: 1,
        };
        st.tabs[1].sleeping = true;
        st.touch_active();
        assert!(!st.tabs[1].sleeping);
        assert!(st.tabs[1].last_active > 2);
    }
}
