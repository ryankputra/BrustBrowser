# Brust Browser (Rust + WebView2)

Browser ringan basis **Rust + tao + wry (WebView2 sistem Windows)**.
Tampilan gelap, accent oranye, tab, address bar, menu setelan. Tidak bundel Chromium; pakai WebView2 bawaan Windows.

## Fitur
- Tab: tambah/pindah/tutup, sematkan/tidurkan tab, auto-sleep background (15/30/60 menit atau mati), restore sesi aktif saat buka lagi (tab lain hanya metadata + dorman sampai diklik)
- Navigasi: back/forward/reload/home, address bar (URL atau cari Google)
- Landing page: `brust://home` ("powered by RyStudio")
- Shield dasar: blok domain iklan/tracker umum + hide elemen iklan
- Panel: riwayat, favorit, unduhan (progres), setelan
- Utilitas: cari di halaman, cetak, zoom, mode hemat memori (UI), mode pribadi ringan, hapus data
- Update: cek manifest lokal/remote, banner notifikasi, download lewat download manager
- Persistensi lokal: `%LOCALAPPDATA%\BrustBrowser\` (`session.txt`, `history.json`, `bookmarks.json`, `settings.json`, `downloads.json`)

## Build (Windows)
```powershell
cd rust-browser
cargo +stable-x86_64-pc-windows-gnu check --target x86_64-pc-windows-gnu
cargo +stable-x86_64-pc-windows-gnu build --release --target x86_64-pc-windows-gnu
```

Output: `target\x86_64-pc-windows-gnu\release\brust-browser.exe`

## Struktur
- `src/main.rs` - entry, wiring window/webview/event loop
- `src/state.rs` - model tab/state, command parser, URL/helper JS
- `src/store.rs` - path data lokal, save/load sesi, load JSON store
- `src/download.rs` - tracking unduhan WebView2 (Windows)
- `src/update.rs` - cek manifest pembaruan
- `src/ui_assets.rs` - icon window + HTML bar
- `ui/bar.html` - UI toolbar/menu/panel
- `ui/home.html` - landing page

## Batasan
- Engine: WebView2 (bukan Chromium bundel). 1 webview konten = bukan isolasi penuh per tab.
- Restore sesi (format v2 session.txt, atomic write) memuat tab aktif; tab lain hanya metadata dan dorman (lazy) sampai tab diklik.
- Adblock domain/CSS dasar (bukan full filter-list engine).
- Mode pribadi ringan (riwayat tidak disimpan), bukan sandbox/profil terisolasi penuh.


