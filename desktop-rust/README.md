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
- **Windows installer (`StreamAny-Setup-x86_64-v0.1.2.exe`)**: **Nothing extra to install!** Bundles a trimmed **OpenJDK 17 Runtime** (`jre\`), **FFmpeg** (`ffmpeg.exe` + `ffprobe.exe`), **native Windows audio** (`winmm.dll` / `waveOut`), and `cs3-host-all.jar`. (`mpv` or `VLC` are optional external players.)
- **Linux**: Requires **Java 17+** (`java` on `PATH` or `~/.local/bin/java`), **FFmpeg**, and `pw-cat` (PipeWire) or `aplay` (ALSA) for built-in audio (`mpv` or `VLC` optional).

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
mkdir dist\StreamAny-Windows-x86_64-v0.1.2
copy target\release\stream-any.exe dist\StreamAny-Windows-x86_64-v0.1.2\StreamAny.exe
copy ..\cs3-host\build\libs\cs3-host-all.jar dist\StreamAny-Windows-x86_64-v0.1.2\cs3-host-all.jar
copy ..\LICENSE dist\StreamAny-Windows-x86_64-v0.1.2\
copy README.md dist\StreamAny-Windows-x86_64-v0.1.2\
makensis /DAPP_VERSION=0.1.2 /DSTAGING_DIR=dist\StreamAny-Windows-x86_64-v0.1.2 /DOUT_FILE=dist\StreamAny-Setup-x86_64-v0.1.2.exe installer\stream-any.nsi
```
`build.rs` embeds `assets/icon-windows.ico` and version metadata automatically. Optional: place `jre\`, `ffmpeg.exe`, and `ffprobe.exe` inside the staging folder before running `makensis` to bundle them inside the installer.

### Automated Releases
[`.github/workflows/desktop-release.yml`](../.github/workflows/desktop-release.yml) builds `cs3-host-all.jar`, tests and compiles both Linux (`.tar.gz` & `.deb`) and Windows (`StreamAny-Setup-x86_64-v<ver>.exe` NSIS installer & portable `.zip`), and attaches SHA-256 checksums.
