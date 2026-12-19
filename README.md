<p align="center">
  <img src="app/src/main/res/drawable-xhdpi/stream_any_banner_art.png" alt="Stream Any Banner" width="720" />
</p>

<h1 align="center">Stream Any</h1>

<p align="center">
  A Pure Liquid Glass Android &amp; Android TV streaming app with 32+ built-in repositories, pre-installed Megix Repo providers, and an interactive first-run walkthrough.
</p>

<p align="center">
  <a href="https://github.com/tmk69545-gif/stream-any/releases/latest">
    <img src="https://img.shields.io/badge/Download-Latest%20APK-0091FF?style=for-the-badge&logo=android&logoColor=white" alt="Download Latest APK" />
  </a>
  <a href="https://github.com/tmk69545-gif/stream-any/releases">
    <img src="https://img.shields.io/badge/Version-v5.0.1-34C759?style=for-the-badge" alt="Version v5.0.1" />
  </a>
  <a href="LICENSE">
    <img src="https://img.shields.io/badge/License-GPL--3.0-blue?style=for-the-badge" alt="License GPL-3.0" />
  </a>
</p>

---

## Features

- **Pure Liquid Glass UI** — Apple-inspired translucent frosted surfaces, diagonal specular rims, adaptive Haze blur, floating glass bottom navigation capsule, and tactile press/focus animations (`liquid_touch_scale`).
- **Pre-installed Megix Repo** — Bundled out of the box with 5 ready-to-stream providers (`Bollyflix`, `CineStream`, `MoviesDrive`, `Moviesmod`, `VegaMovies`) plus automatic online updates. User deletions are respected.
- **32+ Built-in Repositories** — Curated live repositories available directly in **Settings → Extensions**.
- **Upgraded Movie & Series Info Pages** — Elevated poster hero, frosted metadata pills, Liquid Glass synopsis card, tactile episode cards, quick circular top actions, and pill CTAs for Watch / Resume / Next Episode.
- **Redesigned Setup & Home Guide** — All 5 setup screens use Stream Any Liquid Glass styling, followed by a 5-step first-time Home Screen walkthrough with progress dots, tips, and a **Skip** button (replayable anytime via **Settings → Updates → Home Screen Guide**).
- **8 Profile Accent Themes** — Liquid Glass avatar presets and matching profile theme accents.
- **Clean, Ad-Free Experience** — No ads, no tracking/analytics, stable releases only (no pre-release clutter), Phone & Android TV support, Chromecast, and offline downloads.
- **In-App Support** — Built-in UPI QR popup (`8271390895@ybl`) accessible from **Settings**.

---

## Installation

1. Open the [**Releases**](https://github.com/tmk69545-gif/stream-any/releases/latest) page and download the latest signed **`StreamAny-<version>.apk`**.
2. Enable **Install from unknown sources** for your browser or file manager if prompted.
3. Install the APK on your Android phone (Android 6.0+) or Android TV.
4. Launch **Stream Any**, complete or skip the setup & Home Screen guide, and start streaming with the pre-installed Megix providers.

> **Package ID:** `com.streamany.app` (Release) / `com.streamany.app.debug` (Debug)

---

## Version Control & GitHub Releases

Stream Any tracks versions in a single source of truth: [`gradle/libs.versions.toml`](gradle/libs.versions.toml).

| Key | Current Value | Purpose |
| --- | --- | --- |
| `versionName` | `5.0.1` | Human-readable SemVer (`MAJOR.MINOR.PATCH`), matched to git tag `vMAJOR.MINOR.PATCH` |
| `versionCode` | `70` | Monotonically increasing Android integer version code for in-place upgrades |

### In-App Update Checking (Manual GitHub Redirect)
- Checks `https://api.github.com/repos/tmk69545-gif/stream-any/releases/latest` (stable releases only).
- Compares semantic versions from the release tag (`vX.Y.Z`) and APK filename (`StreamAny-X.Y.Z.apk`) against the installed `versionName`, prompting only when a strictly newer release is published.
- Shows a **Pure Liquid Glass** update popup with the release changelog and an **Update on GitHub** button that opens the GitHub Release page in the browser (also works even if a release has no APK attached yet).
- **Download Updates (GitHub)** is also available anytime under **Settings → Updates**.
- **Note:** GitHub's unauthenticated REST API only serves releases for **public** repositories. Keep the repository public if you want in-app auto-updates to work without authentication.

### Automated Release Pipeline
- **CI (`.github/workflows/ci.yml`)** — Compiles `:shared` & `:desktopApp`, runs `:app:testStableDebugUnitTest`, and builds `:app:assembleStableDebug` on pushes to `master` and pull requests.
- **Release (`.github/workflows/release.yml`)** — Triggered when pushing a tag matching `v*.*.*` (or via manual `workflow_dispatch`):
  1. Verifies the git tag matches `versionName` in `gradle/libs.versions.toml`.
  2. Runs unit tests and builds `:app:assembleStableRelease`.
  3. Signs `StreamAny-<version>.apk` using GitHub Actions Secrets (`KEYSTORE_BASE64`, `KEYSTORE_PASSWORD`, `KEY_ALIAS`, `KEY_PASSWORD`) if configured, and generates a `.sha256` checksum.
  4. Publishes the APK and checksum to a GitHub Release with auto-generated release notes.

### Cutting a New Release
1. Bump `versionCode` and `versionName` in [`gradle/libs.versions.toml`](gradle/libs.versions.toml) and update [`CHANGELOG.md`](CHANGELOG.md).
2. Commit and push to `master`:
   ```bash
   git add gradle/libs.versions.toml CHANGELOG.md
   git commit -m "chore(release): v5.0.1"
   git tag -a v5.0.1 -m "Stream Any v5.0.1"
   git push origin master --tags
   ```

See [`CHANGELOG.md`](CHANGELOG.md) for version history.

---

## Building from Source

Requires **JDK 17** and **Android SDK** (compileSdk 37).

```bash
./gradlew :shared:compileKotlinJvm :desktopApp:compileKotlinJvm :app:testStableDebugUnitTest :app:assembleStableDebug :app:assembleStableRelease
```

To sign the release APK locally, place your keystore outside version control (`.gitignore` excludes `*.keystore` and `*.jks`) and sign with `zipalign` + `apksigner`.

---

## Reporting Issues

- **Bug Reports:** [Open a bug report](https://github.com/tmk69545-gif/stream-any/issues/new?template=application-bug.yml)
- **Feature Requests:** [Suggest a feature](https://github.com/tmk69545-gif/stream-any/issues/new?template=feature-request.yml)

---

## Credits & License

Stream Any is a customized fork based on [CloudStream](https://github.com/recloudstream/cloudstream) and is distributed under the **GNU General Public License v3.0** — see [`LICENSE`](LICENSE) for full terms.
