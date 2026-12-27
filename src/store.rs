use crate::state::{host_title, js_str, now_secs, BrowserState, Tab};

pub const MAX_TABS: usize = 50;

use std::sync::OnceLock;

struct RuntimeDirs {
    profile_dir: std::path::PathBuf,
    private_mode: bool,
    profile_name: String,
}

static RUNTIME_DIRS: OnceLock<RuntimeDirs> = OnceLock::new();

pub fn sanitize_profile_name(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(32)
        .collect()
}

pub fn init_runtime_from_args() {
    let args: Vec<String> = std::env::args().collect();
    let mut private_mode = false;
    let mut profile_name = String::new();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--private" | "--incognito" => private_mode = true,
            "--profile" => {
                if let Some(n) = args.get(i + 1) {
                    profile_name = sanitize_profile_name(n);
                    i += 1;
                }
            }
            other => {
                if let Some(n) = other.strip_prefix("--profile=") {
                    profile_name = sanitize_profile_name(n);
                }
            }
        }
        i += 1;
    }
    let root = base_app_dir();
    let profile_dir = if private_mode {
        std::env::temp_dir().join(format!("BrustBrowser-private-{}", std::process::id()))
    } else if !profile_name.is_empty() && profile_name != "default" {
        root.join("profiles").join(&profile_name)
    } else {
        root
    };
    let _ = RUNTIME_DIRS.set(RuntimeDirs {
        profile_dir,
        private_mode,
        profile_name,
    });
}

pub fn is_private_mode() -> bool {
    RUNTIME_DIRS.get().map(|d| d.private_mode).unwrap_or(false)
}

pub fn active_profile_name() -> String {
    RUNTIME_DIRS
        .get()
        .map(|d| d.profile_name.clone())
        .unwrap_or_default()
}

pub fn base_app_dir() -> std::path::PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("BrustBrowser")
}

pub fn app_dir() -> std::path::PathBuf {
    RUNTIME_DIRS
        .get()
        .map(|d| d.profile_dir.clone())
        .unwrap_or_else(base_app_dir)
}

pub fn store_file(name: &str) -> std::path::PathBuf {
    // update.json & blocklist.txt tetap dibagikan lintas profil
    if name == "update.json" || name == "blocklist.txt" {
        return base_app_dir().join(name);
    }
    app_dir().join(name)
}

pub fn data_dir() -> std::path::PathBuf {
    app_dir().join("WebView2")
}

pub fn session_file() -> std::path::PathBuf {
    app_dir().join("session.txt")
}

pub fn cleanup_private_dir() {
    if is_private_mode() {
        let _ = std::fs::remove_dir_all(app_dir());
    }
}

pub fn load_custom_blocklist() -> Vec<String> {
    let path = store_file("blocklist.txt");
    if !path.exists() {
        let _ = std::fs::create_dir_all(base_app_dir());
        let starter = "# Daftar domain tambahan untuk diblokir Shield Brust Browser
# Satu domain per baris, baris diawali # diabaikan.
# Contoh:
# ads.example.com
";
        let _ = std::fs::write(&path, starter);
        return Vec::new();
    }
    std::fs::read_to_string(&path)
        .unwrap_or_default()
        .lines()
        .map(|l| l.trim().to_lowercase())
        .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.contains(' '))
        .take(5000)
        .collect()
}

pub fn downloads_dir() -> std::path::PathBuf {
    std::env::var_os("USERPROFILE")
        .map(|p| std::path::PathBuf::from(p).join("Downloads"))
        .unwrap_or_else(std::env::temp_dir)
}

pub fn export_backup() -> Result<std::path::PathBuf, String> {
    let read_or = |name: &str, fallback: &str| {
        std::fs::read_to_string(store_file(name))
            .ok()
            .filter(|x| {
                let t = x.trim_start();
                t.starts_with('[') || t.starts_with('{')
            })
            .unwrap_or_else(|| fallback.to_string())
    };
    let bookmarks = read_or("bookmarks.json", "[]");
    let history = read_or("history.json", "[]");
    let settings = read_or("settings.json", "{}");
    let combined = format!(
        "{{\n  \"bookmarks\": {},\n  \"history\": {},\n  \"settings\": {}\n}}\n",
        bookmarks.trim(),
        history.trim(),
        settings.trim()
    );
    let out = downloads_dir().join("brust-backup.json");
    std::fs::write(&out, combined).map_err(|e| e.to_string())?;
    Ok(out)
}

pub fn import_backup() -> Result<(), String> {
    let path = downloads_dir().join("brust-backup.json");
    if !path.exists() {
        return Err("File brust-backup.json tidak ditemukan di folder Downloads".into());
    }
    let _raw = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let script = format!(
        "$ErrorActionPreference='Stop'; $j=Get-Content -Raw -Encoding UTF8 -LiteralPath '{}'|ConvertFrom-Json; $dir='{}'; New-Item -ItemType Directory -Force -Path $dir|Out-Null; if($null -ne $j.bookmarks){{($j.bookmarks|ConvertTo-Json -Depth 12 -Compress)|Set-Content -Encoding UTF8 (Join-Path $dir 'bookmarks.json')}}; if($null -ne $j.history){{($j.history|ConvertTo-Json -Depth 12 -Compress)|Set-Content -Encoding UTF8 (Join-Path $dir 'history.json')}}; if($null -ne $j.settings){{($j.settings|ConvertTo-Json -Depth 12 -Compress)|Set-Content -Encoding UTF8 (Join-Path $dir 'settings.json')}}",
        path.to_string_lossy().replace("'", "''"),
        app_dir().to_string_lossy().replace("'", "''")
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
        return Err("Format brust-backup.json tidak valid".into());
    }
    Ok(())
}

fn clean_field(s: &str) -> String {
    s.replace(['\n', '\r', '\t'], " ")
}

fn allowed_url(url: &str) -> bool {
    url.starts_with("http://")
        || url.starts_with("https://")
        || url.starts_with("brust://")
        || url.starts_with("file://")
}

/// Format v2: `P\turl\ttitle\tpinned\tsleeping\tlast_active` per tab + `ACTIVE\tN`.
pub fn encode_session(st: &BrowserState) -> String {
    let mut out = String::from("#v2\n");
    for t in st.tabs.iter().take(MAX_TABS) {
        // ponytail: cap 50 tabs; raise if real tab model exists
        out.push_str(&format!(
            "P\t{}\t{}\t{}\t{}\t{}\n",
            clean_field(&t.url),
            clean_field(&t.title),
            u8::from(t.pinned),
            u8::from(t.sleeping),
            t.last_active
        ));
    }
    out.push_str(&format!(
        "ACTIVE\t{}\n",
        st.active.min(st.tabs.len().saturating_sub(1))
    ));
    out
}

/// Baca v2 atau format lama (`url\ttitle`). Semua field dibatasi/disanitasi.
pub fn decode_session(text: &str) -> Option<BrowserState> {
    let mut tabs: Vec<Tab> = Vec::new();
    let mut active: usize = 0;
    for line in text.lines().take(MAX_TABS + 4) {
        if let Some(a) = line.strip_prefix("ACTIVE\t") {
            active = a.trim().parse().unwrap_or(0);
            continue;
        }
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split('\t');
        let first = parts.next().unwrap_or("").trim();
        let (url, title, pinned, sleeping, last_active) = if first == "P" {
            let url = parts.next().unwrap_or("").trim().to_string();
            let title = parts.next().unwrap_or("").trim().to_string();
            let pinned = parts.next().map(|v| v.trim() == "1").unwrap_or(false);
            let sleeping = parts.next().map(|v| v.trim() == "1").unwrap_or(false);
            let last_active = parts.next().and_then(|v| v.trim().parse().ok()).unwrap_or(0);
            (url, title, pinned, sleeping, last_active)
        } else {
            // format lama: url\ttitle
            let title = parts.next().unwrap_or("").trim().to_string();
            (first.to_string(), title, false, false, 0)
        };
        if url.is_empty() || !allowed_url(&url) {
            continue;
        }
        let title = if title.is_empty() {
            host_title(&url)
        } else {
            title.chars().take(120).collect()
        };
        tabs.push(Tab {
            url,
            title,
            pinned,
            sleeping,
            last_active,
        });
        if tabs.len() >= MAX_TABS {
            break;
        }
    }
    if tabs.is_empty() {
        return None;
    }
    if active >= tabs.len() {
        active = tabs.len() - 1;
    }
    // Lazy restore: hanya tab aktif yang dimuat; tab lain dorman sampai diklik.
    let now = now_secs();
    for (i, tab) in tabs.iter_mut().enumerate() {
        if i == active {
            tab.sleeping = false;
            tab.last_active = now;
        } else {
            tab.sleeping = true;
        }
    }
    Some(BrowserState { tabs, active })
}

pub fn save_session(st: &BrowserState) {
    if is_private_mode() {
        return;
    }
    let path = session_file();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("txt.tmp");
    if std::fs::write(&tmp, encode_session(st)).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
}

pub fn load_session() -> Option<BrowserState> {
    if is_private_mode() {
        return None;
    }
    let text = std::fs::read_to_string(session_file()).ok()?;
    decode_session(&text)
}

pub fn save_json(file: &str, json: &str) {
    if is_private_mode() {
        return;
    }
    if json.len() > 8 * 1024 * 1024 {
        return;
    }
    let t = json.trim_start();
    if !(t.starts_with('[') || t.starts_with('{')) {
        return;
    }
    let path = store_file(file);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("json.tmp");
    if std::fs::write(&tmp, json).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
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
        parts.push(format!("{}:_p({})", key, js_str(&raw)));
    }
    let mut js = String::from(
        "try{var _p=function(s){try{return JSON.parse(s)}catch(e){return null}};window.__hydrate&&window.__hydrate({",
    );
    js.push_str(&parts.join(","));
    js.push_str("});}catch(e){}");
    js
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> BrowserState {
        BrowserState {
            tabs: vec![
                Tab {
                    url: "https://one.example/x".into(),
                    title: "One".into(),
                    pinned: true,
                    sleeping: false,
                    last_active: 111,
                },
                Tab {
                    url: "https://two.example/y".into(),
                    title: "Two".into(),
                    pinned: false,
                    sleeping: false,
                    last_active: 222,
                },
            ],
            active: 1,
        }
    }

    #[test]
    fn roundtrip_v2_keeps_metadata_and_lazy_marks_background_sleeping() {
        let text = encode_session(&state());
        let back = decode_session(&text).expect("session harus valid");
        assert_eq!(back.active, 1);
        assert_eq!(back.tabs.len(), 2);
        assert_eq!(back.tabs[0].url, "https://one.example/x");
        assert!(back.tabs[0].pinned);
        // tab background dipulihkan dorman (lazy), tab aktif bangun
        assert!(back.tabs[0].sleeping);
        assert!(!back.tabs[1].sleeping);
        assert!(back.tabs[1].last_active >= 222);
        assert_eq!(back.tabs[0].last_active, 111);
    }

    #[test]
    fn decode_accepts_legacy_format() {
        let text = "https://legacy.example/\tLegacy\nhttps://b.example\t\nACTIVE\t1\n";
        let back = decode_session(text).expect("legacy valid");
        assert_eq!(back.tabs.len(), 2);
        assert_eq!(back.active, 1);
        assert_eq!(back.tabs[0].title, "Legacy");
        assert_eq!(back.tabs[1].title, "b.example");
        assert!(back.tabs[0].sleeping);
        assert!(!back.tabs[1].sleeping);
    }

    #[test]
    fn decode_rejects_bad_scheme_and_clamps() {
        let text = "P\tjavascript:alert(1)\tx\t0\t0\t0\nP\thttps://ok.example\tOk\t1\t0\t5\nACTIVE\t99\n";
        let back = decode_session(text).expect("satu tab valid");
        assert_eq!(back.tabs.len(), 1);
        assert_eq!(back.active, 0);
        assert!(!back.tabs[0].sleeping);
    }

    #[test]
    fn encode_caps_tabs_and_sanitizes_newlines() {
        let mut st = BrowserState::new();
        for i in 0..80 {
            st.tabs.push(Tab::new(&format!("https://e{}.example", i), "T\nX"));
        }
        st.tabs[0].title = "Bad\r\nTitle\tHere".into();
        let text = encode_session(&st);
        let back = decode_session(&text).expect("valid");
        assert!(back.tabs.len() <= MAX_TABS);
        assert!(!text.contains("Bad\n"));
        assert_eq!(back.tabs[0].title, "Bad  Title Here");
    }

    #[test]
    fn decode_rejects_empty() {
        assert!(decode_session("").is_none());
        assert!(decode_session("#v2\nACTIVE\t0\n").is_none());
    }
}
