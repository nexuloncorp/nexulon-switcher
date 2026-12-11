<p align="center">
  <img src="assets/nexulon.png" alt="Nexulon Switcher" width="96">
</p>

# Nexulon Switcher

[![build](https://github.com/nexuloncorp/nexulon-switcher/actions/workflows/build.yml/badge.svg)](https://github.com/nexuloncorp/nexulon-switcher/actions/workflows/build.yml)

Small app to switch accounts on **Windows, Linux and macOS**.

> **Double-click an account to sign in.** No separate Login button.

Native window (**WebView2**, **WebKitGTK**, **WKWebView**); the UI is compiled
into one executable, with no local server and no loose files.

- **45 services on Windows**, 16 on Linux, 15 on macOS: launchers, games,
  browsers, AI, chat, cloud and media.
- Browsers switch by opening a chosen **profile**, with no profile copies.
- **Batch selection** and `.nexulon` export/import, plus **scheduled backups**.
- Per-account **avatar and cover**; Riot accounts show Valorant card, rank and
  level on Windows.
- **Drag to reorder** with saved custom order, and eight themes (five dark,
  three light).
- Delete moves the session to a recoverable `.trash` folder.

## Screenshots

![Grid view](docs/screenshots/grid-view.png)

| Tiles | Details |
| --- | --- |
| ![Tiles view](docs/screenshots/tiles-view.png) | ![Details view](docs/screenshots/details-view.png) |

## Install

| OS | How |
| --- | --- |
| **Windows** | Run `Nexulon Switcher.exe` (portable) or `Nexulon Switcher Setup.exe` (all-users install). Needs WebView2; the installer adds it silently. |
| **Linux** | Run `./nexulon-switcher`. Needs WebKitGTK 4.1 and GTK 3. |
| **macOS** | Drag **Nexulon Switcher.app** to Applications. Ad-hoc signed: right-click → **Open** on first launch. |

Data lives in `%APPDATA%\Nexulon Switcher`, `~/.local/share/nexulon-switcher`
or `~/Library/Application Support/Nexulon Switcher`; `NEXULON_DATA_DIR`
overrides the root.

## Using it

- **Double-click** an account (or press `Enter`) to sign in.
- **Select** in the header starts a batch: tick cards, then **Export selected**.
- **Grid / Tiles / Details** changes the layout; **drag a card** to arrange it,
  saved as **Custom order**.
- The `⋯` menu holds the account ID, export/import, rename, notes, artwork and
  delete. **Add account** captures the current login; **Detect folder** finds
  the launcher.
- **Export** writes a `.nexulon` package (one account, a batch, a service or
  everything). **Import** accepts several packages, previews conflicts and can
  replace matches after writing a safety backup.
- **Backups** in Settings → General take daily, weekly or 30-day snapshots with
  a chosen folder and retention.

## Themes

Five dark — **Circuit, Aurora, Ember, Void (true black), Mono** — and three
light — **Frost, Daylight, Sakura**. Six tone-aware accents, compact density and
reduced motion. On Windows the native title bar is painted to match the theme.

## Build

```bash
cargo build --release
```

- **Windows**: output in `target\release\nexulon-switcher.exe`; static C runtime.
- **Linux**: install `pkg-config libgtk-3-dev libwebkit2gtk-4.1-dev libdbus-1-dev`
  first.
- **macOS**: run `xcode-select --install` first; add both `*-apple-darwin`
  targets and `lipo -create` them for a universal binary.

Windows installer: `installer\build_setup.ps1 -WixDir <wix314>` (WiX 3.14
binaries are not committed). CI builds Windows, Ubuntu 24.04 and macOS and
packages a universal `.app` zip.

## Docs

- [CONTRIBUTING.md](CONTRIBUTING.md) — never attach saved logins or tokens.
- [SECURITY.md](SECURITY.md) — report privately via Security advisories.
- [LICENSE](LICENSE) — free to download and use, not open source.

Copyright (C) 2026 Nexulon Corp. All rights reserved.
