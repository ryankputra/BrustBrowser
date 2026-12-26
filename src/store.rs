use crate::state::{host_title, js_str, BrowserState, Tab};

pub fn app_dir() -> std::path::PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("BrustBrowser")
}

pub fn store_file(name: &str) -> std::path::PathBuf {
    app_dir().join(name)
}

pub fn data_dir() -> std::path::PathBuf {
    app_dir().join("WebView2")
}

pub fn session_file() -> std::path::PathBuf {
    app_dir().join("session.txt")
}

pub fn save_session(st: &BrowserState) {
    let mut out = String::new();
    for t in st.tabs.iter().take(50) {
        // ponytail: cap 50 tabs; raise if real tab model exists
        let u = t.url.replace(['\n', '\r', '\t'], " ");
        let title = t.title.replace(['\n', '\r', '\t'], " ");
        out.push_str(&u);
        out.push('\t');
        out.push_str(&title);
        out.push('\n');
    }
    out.push_str(&format!(
        "ACTIVE\t{}\n",
        st.active.min(st.tabs.len().saturating_sub(1))
    ));
    let path = session_file();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("txt.tmp");
    if std::fs::write(&tmp, out).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
}

pub fn load_session() -> Option<BrowserState> {
    let text = std::fs::read_to_string(session_file()).ok()?;
    let mut tabs: Vec<Tab> = Vec::new();
    let mut active: usize = 0;
    for line in text.lines().take(60) {
        // ponytail: cap 60 lines; matches save cap
        if let Some(a) = line.strip_prefix("ACTIVE\t") {
            active = a.trim().parse().unwrap_or(0);
            continue;
        }
        if line.trim().is_empty() {
            continue;
        }
        let mut parts = line.splitn(2, '\t');
        let url = parts.next().unwrap_or("").trim().to_string();
        let title = parts.next().unwrap_or("").trim().to_string();
        if url.is_empty() {
            continue;
        }
        let title = if title.is_empty() {
            host_title(&url)
        } else {
            title.chars().take(120).collect()
        };
        let url = if url.starts_with("http://")
            || url.starts_with("https://")
            || url.starts_with("brust://")
            || url.starts_with("file://")
        {
            url
        } else {
            continue;
        };
        tabs.push(Tab { url, title });
        if tabs.len() >= 50 {
            break;
        }
    }
    if tabs.is_empty() {
        return None;
    }
    if active >= tabs.len() {
        active = tabs.len() - 1;
    }
    Some(BrowserState { tabs, active })
}

pub fn store_load_js() -> String {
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
