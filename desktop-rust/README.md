# Stream Any Desktop (Rust — Low Memory)

Native **Linux** and **Windows** desktop client for **Stream Any**, written in Rust with `eframe` / `egui` (`glow` OpenGL) and `ureq` (`rustls`) — **no Chromium, no WebView2/WebKitGTK, no JVM, and no Tokio runtime overhead**.

## Why Rust + Glow + External Player?
- **Low RAM footprint**: avoids launching a 150–400 MB browser engine or JVM. Poster thumbnails are downscaled to max `220x320` before GPU upload inside a bounded LRU cache (default `32 MB`, configurable `8–128 MB`, plus an **Ultra-Low-RAM** toggle that skips poster downloads).
- **Real-time RAM readout** right in the header and **Settings → Memory & Performance** (`/proc/self/statm` on Linux, `K32GetProcessMemoryInfo` on Windows).
- **External player playback**: auto-detects `mpv` → `vlc` → `ffplay` (or custom binary / system browser) and passes HTTP `Referer` and `User-Agent` headers. Supports MKV, MP4, HLS (`.m3u8`), HDR, and subtitles with zero embedded codec bloat.

## Features
- **Pure Liquid Glass Floating Capsule Navigation**: `Home`, `Search`, `Library`, `Extensions`, `Settings`.
- **Theme-Faithful Modes**: **Pure Dark** (`#111111`), **AMOLED Black** (`#000000`, zero blue wash), **Light** (`#F2F2F7`), **Dracula**, and **Silent Blue** + 8 accent color presets.
- **Live Zero-Key Discovery & Search**: Movies (Cinemeta), Series (TVMaze), Anime (Jikan v4), M3U/M3U8 streams, and installed HTTP addons.
- **32 Built-in CloudStream Repositories**: mirrors Android `RepositoryManager.kt` (Megix Repo first with its 5 pre-installed plugin entries). You can inspect repo JSON manifests, filter plugins, add custom repos, and download `.cs3` files.
  - **Honest note on `.cs3` extensions**: CloudStream `.cs3` packages contain compiled **Android Dalvik/DEX bytecode (`classes.dex`)**, which executes natively on **Stream Any Android**. On Desktop, native low-memory streaming uses **HTTP JSON Addons** (Stremio-compatible `/manifest.json`, `/catalog/...`, `/meta/...`, `/stream/...`) and **M3U / M3U8 playlists / Quick Play direct URLs**.
- **Library & History**: `Watching`, `Plan to Watch`, `Completed`, `Favorite`, and Watch History persisted to:
  - Linux: `~/.config/stream-any/state.json`
  - Windows: `%APPDATA%\StreamAny\state.json`
- **Support UPI QR**: native `qrcode` rendering (`8271390895@ybl`) + copy button.
- **Update Check**: checks GitHub Releases (`tmk69545-gif/stream-any`).

## Building

### Linux
```bash
cd desktop-rust
cargo test
cargo build --release
./target/release/stream-any
```
Optional runtime recommendation: install `mpv` or `vlc` for full codec/HLS/header playback.

### Windows (x86_64)
```powershell
cd desktop-rust
cargo test
cargo build --release
.\target\release\stream-any.exe
```
`build.rs` automatically embeds `assets/icon-windows.ico` and version metadata on Windows builds.

## Automated Linux & Windows Releases
GitHub Actions workflow [`.github/workflows/desktop-release.yml`](../.github/workflows/desktop-release.yml) builds and tests:
- **Linux (`ubuntu-latest`)**: `StreamAny-Linux-x86_64-v<ver>.tar.gz` and `.deb`
- **Windows (`windows-latest`)**: `StreamAny-Windows-x86_64-v<ver>.zip` (`StreamAny.exe`)

Push a tag matching `desktop-v*.*.*` (e.g. `desktop-v0.1.0`) or run the workflow manually via `workflow_dispatch`.
