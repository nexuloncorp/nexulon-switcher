<p align="center">
  <img src="assets/nexulon.png" alt="Nexulon Switcher" width="104">
</p>

<h1 align="center">Nexulon Switcher</h1>

<p align="center">
  <strong>Accounts, switched.</strong><br>
  One small app for every game launcher, browser and desktop login.
</p>

<p align="center">
  <img alt="Windows 10 / 11" src="https://img.shields.io/badge/Windows-10%20%2F%2011-0078D6?logo=windows&logoColor=white">
  <img alt="Linux" src="https://img.shields.io/badge/Linux-x86__64-FCC624?logo=linux&logoColor=black">
  <img alt="macOS 11+" src="https://img.shields.io/badge/macOS-11%2B-000000?logo=apple&logoColor=white">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-stable-000000?logo=rust&logoColor=white">
  <img alt="License: free to use" src="https://img.shields.io/badge/license-free%20to%20use-blue">
  <img alt="Version 1.0.0" src="https://img.shields.io/badge/version-1.0.0-2ea44f">
</p>

<p align="center">
  <a href="https://github.com/nexuloncorp/nexulon-switcher/releases/latest">
    <img alt="Download for Windows" src="https://img.shields.io/badge/Download%20for%20Windows-latest%20release-2ea44f?style=for-the-badge&logo=windows&logoColor=white">
  </a>
  <a href="https://github.com/nexuloncorp/nexulon-switcher/releases/latest">
    <img alt="Download for Linux" src="https://img.shields.io/badge/Download%20for%20Linux-x86__64-FCC624?style=for-the-badge&logo=linux&logoColor=black">
  </a>
  <a href="https://github.com/nexuloncorp/nexulon-switcher/releases/latest">
    <img alt="Download for macOS" src="https://img.shields.io/badge/Download%20for%20macOS-universal-000000?style=for-the-badge&logo=apple&logoColor=white">
  </a>
</p>

> Built for people who keep more than one account per launcher.

Double-click an account and you are signed in — no separate Login button, no
copying gigabytes of browser data. The window is native (**WebView2**,
**WebKitGTK**, **WKWebView**) and the whole interface is compiled into one small
executable, so there is no local server and no loose files.

**45 services on Windows**, 16 on Linux and 15 on macOS: game launchers, games,
browsers, AI, chat, cloud and media.

## Highlights

| | |
| --- | --- |
| **Double-click switching**<br>Sign in from the card, with no extra step. | **Batch selection**<br>Tick accounts and export them as one package. |
| **Session packages**<br>Move accounts between PCs with `.nexulon` files. | **Scheduled backups**<br>Daily, weekly or 30-day snapshots with retention. |
| **Browser profiles**<br>Chrome and Firefox switch by profile, never by copy. | **Riot cards**<br>Valorant card art, rank, RR and level on the card. |
| **Drag to reorder**<br>Arrange the roster and keep it across launches. | **Eight themes**<br>Five dark, three light, six tone-aware accents. |
| **Recoverable delete**<br>Deleted sessions wait in a `.trash` folder. | **Quiet details**<br>IDs, notes and artwork live in the account menu. |

## Screenshots

| Grid | Tiles | Details |
| :---: | :---: | :---: |
| <img src="docs/screenshots/grid-view.png" alt="Grid view" width="100%"> | <img src="docs/screenshots/tiles-view.png" alt="Tiles view" width="100%"> | <img src="docs/screenshots/details-view.png" alt="Details view" width="100%"> |

## Install

Grab the latest build from the [Releases page](https://github.com/nexuloncorp/nexulon-switcher/releases/latest).

- **Windows 10 / 11** — `Nexulon Switcher.exe` portable, or `Nexulon Switcher Setup.exe` for an all-users install. WebView2 is added by the installer when missing.
- **Linux x86_64** — run `./nexulon-switcher`; needs WebKitGTK 4.1 and GTK 3.
- **macOS 11+** — drag **Nexulon Switcher.app** to Applications. It is ad-hoc signed, so right-click and choose **Open** on first launch.

Data lives in `%APPDATA%\Nexulon Switcher`, `~/.local/share/nexulon-switcher`
or `~/Library/Application Support/Nexulon Switcher`. `NEXULON_DATA_DIR`
overrides the root.

## Themes

Five dark — **Circuit**, **Aurora**, **Ember**, **Void** (true black), **Mono** -
and three light — **Frost**, **Daylight**, **Sakura**. Compact density and
reduced motion are one switch away, and on Windows the title bar is painted to
match the active theme.

## Build from source

```bash
cargo build --release
```

- Windows: output in `target\release\nexulon-switcher.exe`.
- Linux: install `pkg-config libgtk-3-dev libwebkit2gtk-4.1-dev libdbus-1-dev` first.
- macOS: run `xcode-select --install`; build both `*-apple-darwin` targets and
  `lipo -create` them for a universal binary.

The Windows installer is built with `installer\build_setup.ps1 -WixDir <wix314>`.
CI builds and tests Windows, Ubuntu 24.04 and macOS.

## Docs

- [CONTRIBUTING.md](CONTRIBUTING.md) — what to include, and what never to attach.
- [SECURITY.md](SECURITY.md) — report vulnerabilities privately.
- [LICENSE](LICENSE) — free to download and use, not open source.

Copyright (C) 2026 Nexulon Corp. All rights reserved.
