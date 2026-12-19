# Changelog

All notable changes to **Stream Any** are documented in this file.
Versioning follows [Semantic Versioning](https://semver.org/) (`vMAJOR.MINOR.PATCH`), synchronized with `versionName` and `versionCode` in [`gradle/libs.versions.toml`](gradle/libs.versions.toml).

## [5.0.1] - 2026-12-19 (`versionCode 70`)

### Changed
- **Manual GitHub Redirect Updates** — When a newer release is published on GitHub, the Pure Liquid Glass update popup now displays the changelog and opens the GitHub Release page directly in the browser (**Update on GitHub**), with no APK signing secrets required to trigger update prompts.
- Added **Download Updates (GitHub)** shortcut under **Settings → Updates** and **Open Releases** fallback on update check errors.
- Releases without an attached APK asset yet still notify users and redirect to the release page.

## [5.0.0] - 2026-12-19 (`versionCode 69`)

First official **Stream Any** release.

### Added
- **Pure Liquid Glass UI** across Compose and XML screens using Haze 2.0.1, frosted cards, specular rims, floating `MainNavGlassBar`, and tactile press animations (`liquid_touch_scale`).
- **Pre-installed Megix Repo** bundled in app assets (`Bollyflix`, `CineStream`, `MoviesDrive`, `Moviesmod`, `VegaMovies`) with one-time seeding and normal online update/delete support.
- **32+ built-in streaming repositories** ready out of the box.
- **5-step Home Screen Walkthrough Guide** (`HomeGuideDialog`) shown on first launch with step dots, tips, **Back** / **Next** / **Start Streaming**, and a **Skip** button, plus replay under **Settings → Updates → Home Screen Guide**.
- **8 Liquid Glass profile theme avatars** and redesigned profile switcher.
- **Support Stream Any** popup with UPI QR (`8271390895@ybl`) and quick pay actions.
- **GitHub version control & CI/CD** — Semantic version comparison in `GithubViewModel`, automated CI (`.github/workflows/ci.yml`), and tag-driven GitHub Release pipeline (`.github/workflows/release.yml`).

### Changed
- Rebranded app name (`Stream Any`), package ID (`com.streamany.app`), icons, TV banner, README, and issue templates.
- Replaced all legacy CloudStream logos and redesigned all 5 Setup screens with Liquid Glass cards and floating action docks.
- Upgraded Movie & Series Info pages (`fragment_result`, `fragment_result_swipe`, `fragment_result_tv`, episode cards, metadata pills, synopsis card, tags, recommendations, sync panel).
- Improved Settings pages, Compose preference widgets, dialogs, Extensions screen, and Installed Plugins page.
- Updated all in-app links and updater targets to `tmk69545-gif/stream-any`.

### Removed
- Removed pre-release update channel option, legacy CloudStream Discord/Wiki/QuickNovel links, and upstream-only GitHub workflows.
