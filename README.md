# Brust Browser (Rust + WebView2)

Browser ringan basis **Rust + tao + wry (WebView2 sistem Windows)**.  
Tampilan mirip Brave (bar gelap, accent oranye, tab, address bar, tombol shield "Ringan").  
Tidak bundel Chromium; pakai WebView2 yang sudah ada di Windows -> ukuran kecil & hemat memori.

## Fitur MVP
- Bar atas gaya Brave: tab, back/forward/reload/home, address bar, tombol Buka
- Navigasi URL / kata kunci (fallback ke Brave Search)
- Shortcut: `Ctrl+L` fokus address bar, `Alt+Left/Right` back/forward, `Ctrl+R` reload
- Profil rilis kecil: `opt-level="z"`, LTO, strip, panic=abort

## Kenapa ringan
- Pakai engine WebView2 (Edge) bawaan OS, bukan Chromium bundel sendiri
- 1 window + 2 webview (UI bar + konten) = overhead minimal
- Tanpa ekstensi/background service bawaan

## Build (Windows)
Perlu Rust toolchain (belum terpasang di PC ini saat dibuat).

```powershell
# 1) Pasang Rust (sekali)
winget install Rustlang.Rustup

# 2) Build release
cd C:\Users\Ryan\OpenBot\Agents\agent-e7bdd64d-6f9a-4f1d-aab2-731b28c08b22\rust-browser
cargo build --release

# 3) Jalankan
.\target\release\brust-browser.exe
```

## Struktur
- `src/main.rs` - window tao + 2 webview wry + IPC command
- `ui/bar.html` - UI bar (Brave-like)
- `Cargo.toml` - deps + profile release kecil

## Catatan / batas MVP
- Satu tab aktif (tombol + membuka home). Untuk multi-tab penuh: tambah state tab di Rust dan ganti webview konten per tab.
- Sync judul/URL otomatis dari konten -> bar bisa ditambah lewat navigation callback + `evaluate_script`.
- Adblock/shield nyata butuh filter list (mis. kosmetik/network) di sisi native; saat ini label "Ringan" = mode shell ringan.
- `ponytail:` multi-tab penuh + adblock engine + sleep-tab manager = tambah saat dibutuhkan; fondasi sudah siap.

## Cek cepat
```powershell
cargo check
```
