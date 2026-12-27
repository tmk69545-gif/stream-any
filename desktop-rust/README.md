# Stream Any Desktop (Rust — CloudStream Native)

Native **Linux** and **Windows** desktop client for **Stream Any**, written in Rust with `eframe` / `egui` (`glow` OpenGL) and `ureq` (`rustls`), paired with the lightweight headless `cs3-host` JVM bridge so real CloudStream `.cs3` plugins run directly on desktop.

## Key Features
- **CloudStream-Only Extensions**: Manage 32 built-in CloudStream repository catalogs (with Megix Repo pre-installed) and run `.cs3` plugins via the bundled `cs3-host-all.jar`.
- **Liquid Glass UI & Themes**: Pure Dark (`#111111`), AMOLED Black (`#000000`), Light, Dracula, Silent Blue, and Lavender themes with accent presets, scroll-linked hero parallax, kinetic inertia scrolling, and damped spring navigation.
- **Built-in Player & Disk Cache**: Hardware-accelerated OpenGL YUV420P video quad, 1 MiB chunked disk cache with background prefetch and seek-bar cache spans, auto-switching across mirrors while preserving resume position, embedded & external subtitles (SRT/WebVTT/ASS), multi-audio track switching, and `Auto` / `240p`–`4K` quality options.
- **Continue Watching & Episodes**: Auto-resume from where you stopped, hero Resume / Start Over / Next Episode actions, episode list drawer, and 5s auto-next countdown.
- **Low-Memory Engineering**: Pre-sized `260×380` JPEG poster cache, viewport culling across Home rows & cards, live RAM readout (`/proc/self/statm` on Linux, `K32GetProcessMemoryInfo` on Windows), and external player fallback (`mpv`, `vlc`, `ffplay`).
- **Support UPI QR**: Native `qrcode` rendering (`8271390895@ybl`) with one-click copy.

## Runtime Requirements
- **Java 17+** (`java` / `java.exe` on `PATH`, or bundled in `jre\`) to run `.cs3` CloudStream plugins via `cs3-host-all.jar`.
- **FFmpeg** (plus **mpv** or **VLC** recommended on Windows for full audio/codec support — `StreamAny.exe` automatically checks `ffmpeg.exe`, `ffprobe.exe`, and `mpv.exe` in the app folder, `bin\`, or `ffmpeg\bin\` before `PATH`).

## Building

### Linux
```bash
./gradlew :cs3-host:fatJar
cd desktop-rust
cargo test
cargo build --release
./target/release/stream-any
```

### Windows Installer (.exe via NSIS)
On Windows (or via `.github/workflows/desktop-release.yml` on `windows-latest`):
```powershell
.\gradlew.bat :cs3-host:fatJar
cd desktop-rust
cargo test
cargo build --release
mkdir dist\StreamAny-Windows-x86_64-v0.1.0
copy target\release\stream-any.exe dist\StreamAny-Windows-x86_64-v0.1.0\StreamAny.exe
copy ..\cs3-host\build\libs\cs3-host-all.jar dist\StreamAny-Windows-x86_64-v0.1.0\cs3-host-all.jar
copy ..\LICENSE dist\StreamAny-Windows-x86_64-v0.1.0\
copy README.md dist\StreamAny-Windows-x86_64-v0.1.0\
makensis /DAPP_VERSION=0.1.0 /DSTAGING_DIR=dist\StreamAny-Windows-x86_64-v0.1.0 /DOUT_FILE=dist\StreamAny-Setup-x86_64-v0.1.0.exe installer\stream-any.nsi
```
`build.rs` embeds `assets/icon-windows.ico` and version metadata automatically. Optional: place `jre\`, `ffmpeg.exe`, and `ffprobe.exe` inside the staging folder before running `makensis` to bundle them inside the installer.

### Automated Releases
[`.github/workflows/desktop-release.yml`](../.github/workflows/desktop-release.yml) builds `cs3-host-all.jar`, tests and compiles both Linux (`.tar.gz` & `.deb`) and Windows (`StreamAny-Setup-x86_64-v<ver>.exe` NSIS installer & portable `.zip`), and attaches SHA-256 checksums.
