<p align="center">
  <img src="assets/nexulon.png" alt="Nexulon Switcher" width="112">
</p>

# Nexulon Switcher

[![build](https://github.com/nexuloncorp/nexulon-switcher/actions/workflows/build.yml/badge.svg)](https://github.com/nexuloncorp/nexulon-switcher/actions/workflows/build.yml)

Small app to switch accounts on **Windows, Linux and macOS**.

> **Double-click an account to sign in.** There is no separate Login button.

The window is native: **WebView2** on Windows, **WebKitGTK** on Linux and
**WKWebView** on macOS. The page, styles and scripts are compiled into the
executable, so there is no local web server and no loose web files.

- **45 services on Windows**, **16 on Linux** and **15 on macOS**: game
  launchers and games, browsers (Chrome, Edge, Firefox, Brave, Vivaldi,
  Chromium, LibreWolf, Waterfox), AI (Claude Code, Claude Desktop, ChatGPT),
  chat (Discord, Slack, Teams, Telegram, Signal), Notion, Spotify and more.
- Browsers switch by **opening a chosen profile**, not by copying gigabytes of
  profile data.
- Per-account **avatar and cover**; Riot accounts can fetch their Valorant card,
  rank, RR and level (Windows only).
- **Batch selection**, `.nexulon` packages, scheduled backups, drag-to-reorder
  custom order and eight themes (five dark, three light).
- Delete is instant but safe: the session moves to a recoverable `.trash`
  folder on disk.

## Screenshots

![Grid view of Nexulon Switcher](docs/screenshots/grid-view.png)

| Tiles view | Details view |
| --- | --- |
| ![Tiles view](docs/screenshots/tiles-view.png) | ![Details view](docs/screenshots/details-view.png) |

## Requirements

| | |
| --- | --- |
| OS | Windows 10/11 (64-bit), Linux on x86_64, or macOS 11+ (Apple silicon or Intel) |
| Windows | Microsoft Edge WebView2; the installer adds it silently when missing (Windows 11 ships it) |
| Linux | WebKitGTK 4.1 and GTK 3, usually already installed |
| macOS | The system WKWebView, nothing to install |

The Windows exe links the static C runtime, so it needs no Visual C++
redistributable.

## Install

### Windows

**Portable** — run `Nexulon Switcher.exe` from anywhere. Settings and saved
logins live in `%APPDATA%\Nexulon Switcher`; the WebView2 profile goes to
`%LOCALAPPDATA%\Nexulon Switcher\WebView2`, so the exe can even run from
`Program Files`.

**Installer** — run `Nexulon Switcher Setup.exe` and approve the UAC prompt. It
installs for all users to `C:\Program Files\Nexulon Switcher`, adds Start Menu
and desktop shortcuts, registers in Apps & features, and upgrades in place
without touching `%APPDATA%`. The WebView2 runtime is installed only when no
machine-wide copy exists.

### Linux

```bash
./nexulon-switcher
```

Same features, with native replacements for the Windows pieces: **WebKitGTK**
for the window, **XDG portals** for pickers, `/proc` + signals for process
control, **XDG autostart** for start-at-login, and `xdg-open` for folders and
logs. The pack covers Steam, eight Chromium/Firefox browsers, Discord, Slack,
Telegram, Signal, OBS Studio, Spotify and Claude Code. Riot integrations are
Windows-only and hidden.

Data lives in XDG folders: saved logins, settings, packages and artwork in
`${XDG_DATA_HOME:-~/.local/share}/nexulon-switcher`, the autostart entry in
`~/.config/autostart/nexulon-switcher.desktop`. `NEXULON_DATA_DIR` overrides the
root.

### macOS

The release is a universal `.app` bundle. Move **Nexulon Switcher.app** to
Applications and double-click it. It is ad-hoc signed, not notarized, so on
first launch right-click → **Open** (or allow it in System Settings → Privacy &
Security).

**WKWebView** hosts the window, the system **NSOpenPanel/NSSavePanel** powers
the pickers, `ps` + signals handle processes, start-at-login writes a
**LaunchAgent**, and `open` reveals folders and logs. The pack covers Steam, the
same eight browsers, Discord, Slack, Signal, OBS Studio, Spotify and Claude
Desktop; Claude Code is left out because macOS keeps its credentials in the
Keychain.

Data lives in `~/Library/Application Support/Nexulon Switcher`, with the
LaunchAgent at `~/Library/LaunchAgents/com.nexuloncorp.nexulon-switcher.plist`.
`NEXULON_DATA_DIR` overrides the root.

## Using it

- The top bar groups services into **category folders** (Launchers, Games,
  Browsers, AI, Chat, Cloud, Creation, Media, Other). Click a folder to pick a
  service, or turn folders off in **Settings → Platforms**.
- **Double-click** an account, or select it and press `Enter`, to sign in. On
  Riot accounts a single click opens the profile after a short delay.
- **Select** in the platform header starts a batch: tick cards, use **Select
  all** / **Clear**, then **Export selected**. `Ctrl+A` selects everything,
  `Space`/`Enter` toggles a card, `Esc` cancels.
- **Grid / Tiles / Details** switches the roster layout; the choice is
  remembered.
- **Drag a card** (or use **Move to top/up/down/bottom**) to arrange the
  roster; the layout is saved as **Custom order**. The signed-in account is
  promoted to the first card and returns to its slot afterwards.
- The `⋯` menu holds the account ID, **Export this session…**, **Import
  sessions…**, **Rename / Notes / Open folder / Delete** and the **Artwork**
  actions.
- **Add account** captures whatever is signed in now; **Detect folder** finds
  the launcher install. The gear opens **General**, **Look**, **Platforms** and
  **About**.

### Artwork

Every card can show an **avatar** and a wide **cover**, chosen per account and
stored in the data folder. The cover fades into the card and the avatar overlaps
it. Without a chosen picture the cover is cropped into the avatar circle, and a
fetched Valorant card also supplies its square icon as the avatar.

### Session packages

**Export** writes saved sessions as a `.nexulon` package: an uncompressed ZIP
with a `nexulon.json` manifest and account folders under `files/`. Each account
keeps its ID, notes, avatar and cover, so a package restores on another PC
without copying the whole data folder.

- Export one account from its `⋯` menu, a **selected batch** from the header,
  every account of a service, or every session from Settings → General.
- **Import sessions…** accepts several packages at once. The preview merges
  platforms, lists accounts and counts name clashes; existing names get an
  **"(imported)"** suffix unless **Replace accounts that already exist** is
  ticked. A Replace import first writes a **Before import …** safety package.
- Exports are read back and verified before replacing an older file. Unreadable
  packages are reported without blocking the rest of a batch.
- Browser profiles are not copied, so profile-mode services are skipped.
- Packages contain saved logins: treat them like passwords.

### Backups

Settings → General → **Backups** can snapshot every session automatically.
Enable **Scheduled backups**, then pick daily, weekly or 30-day snapshots, a
folder (default: the app's `Backups` folder) and a retention count. A due backup
runs shortly after launch and is checked at most hourly. **Back up now** writes
one immediately; **Open** shows the folder.

Snapshots are ordinary `.nexulon` packages, and pruning only removes files this
feature created.

### Browser profiles

Chrome-family and Firefox-family browsers switch by launching a profile:

| Platform | Profile root (Windows) |
| --- | --- |
| Chrome / Beta / Canary | `%LocalAppData%\Google\Chrome*` |
| Edge | `%LocalAppData%\Microsoft\Edge\User Data` |
| Brave | `%LocalAppData%\BraveSoftware\Brave-Browser\User Data` |
| Vivaldi | `%LocalAppData%\Vivaldi\User Data` |
| Chromium | `%LocalAppData%\Chromium\User Data` |
| Firefox / LibreWolf / Waterfox | `%AppData%\Mozilla\Firefox\Profiles`, `librewolf`, `Waterfox` |

Linux uses `$XDG_CONFIG_HOME/...` and `~/.mozilla`, `~/.librewolf`; macOS uses
`~/Library/Application Support/...`. These platforms show a **Profiles** chip
instead of *Add account*; **Reload profiles** re-reads the list and **Open this
profile** launches it. Rename and delete are disabled because the profile
belongs to the browser.

### Themes

Eight themes in Settings → Look, split by tone: **dark** — Cyber Circuit,
Aurora, Ember, Void, Mono — and **light** — Frost, Daylight, Sakura. Void is a
true-black OLED palette; each theme has its own panel, glass, input and shadow
tokens. Six accents adapt to the active tone. Cards can be comfortable or
compact, motion can be reduced, and each card takes a hue from its own name.

On Windows the native title bar is repainted through DWM to the active theme, so
there is no second dark strip above the app. Linux and macOS keep the desktop's
own window decoration.

### Feature highlights

| Feature | What it does |
| --- | --- |
| Command palette | `Ctrl+K` fuzzy search across accounts, platforms and actions |
| Sort modes | Recent first, Name A–Z, Name Z–A, Most used, Custom order |
| Batch selection | Tick cards, select all or clear, export them as one package |
| Scheduled backups | Daily, weekly or 30-day `.nexulon` snapshots with retention |
| Live search | Filters names, account IDs and notes as you type |
| Per-account notes | Free-text notes stored with the saved session |
| Valorant cards | Opt-in fetch of the equipped card art for the signed-in Riot account |
| Riot rank badges | Current tier, RR and level on the card, plus a profile drawer |
| Local metadata | Steam, Chrome, Firefox and Claude names/pictures from local files |
| Quiet account IDs | IDs live in the account menu, not on the card face |
| Non-blocking toasts | Results with an action button where one makes sense |

### Keyboard

| Keys | Action |
| --- | --- |
| `Ctrl+K` | Command palette |
| `Ctrl+F` or `/` | Focus search |
| `Ctrl+1` … `Ctrl+9` | Jump to platform 1–9 |
| `←` `→` `↑` `↓` | Move across the roster |
| `Ctrl+↑` / `Ctrl+↓` | Move the selected account in Custom order |
| `Enter` | Sign in; in selection mode, tick or untick |
| `Space` | Tick or untick while selecting |
| `Ctrl+A` | Select every account |
| `Esc` | Cancel selection, clear search, close a menu or settings |

## Data

Everything the app owns lives in one folder (`%APPDATA%\Nexulon Switcher` on
Windows; XDG data or `~/Library/Application Support` elsewhere):

| Path | Contents |
| --- | --- |
| `LoginCache` | Saved logins, plus `<Platform>\order.json` and `.trash` |
| `Backups` | Scheduled and pre-import `.nexulon` snapshots |
| `Artwork\<Platform>` | Per-account avatars and covers |
| `Profiles\<Platform>` | Cached Riot rank, level, title, card and sprays |
| `Platforms.json` / `WindowSettings.json` | Platform definitions and window state |
| `Settings\*.json` | App and per-platform preferences |
| `logs\nexulon-switcher.log` | Switch log |

On first launch the app creates the folder and imports `Platforms.json`,
`WindowSettings.json`, `LoginCache` and `Settings` once from an earlier
switcher's folder, guarded by a `.initialized` marker. The bundled platform pack
is merged additively: new services are added and enabled, existing entries are
never overwritten.

A trashed session keeps a `.nexulon-trash.json` marker so **Undo** can restore
both the login and its account ID. Artwork is keyed by account name and follows
renames.

`NEXULON_DATA_DIR` overrides the data root and skips the one-time import.

## Build

**Windows**

```powershell
cargo build --release
```

The binary lands in `target\release\nexulon-switcher.exe`; `build.rs` embeds the
icon and version info, and `.cargo\config.toml` enables the static CRT.

**Linux**

```bash
sudo apt-get install --no-install-recommends \
  build-essential pkg-config libgtk-3-dev libwebkit2gtk-4.1-dev libdbus-1-dev
cargo build --release
```

Fedora uses `gtk3-devel webkit2gtk4.1-devel dbus-devel`; Arch uses
`gtk3 webkit2gtk-4.1 dbus`.

**macOS**

```bash
xcode-select --install
cargo build --release
```

For a universal build, add both targets, build each and `lipo -create` the two
binaries into one:

```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo build --release --target aarch64-apple-darwin
cargo build --release --target x86_64-apple-darwin
lipo -create target/aarch64-apple-darwin/release/nexulon-switcher \
  target/x86_64-apple-darwin/release/nexulon-switcher -output /tmp/nexulon-switcher
```

GitHub Actions builds and tests Windows, Ubuntu 24.04 and macOS and packages a
universal `.app` zip, ad-hoc signed. A Developer ID certificate can be added to
the `codesign` step for notarized distribution.

**Installer** — WiX 3.14 binaries are not committed. Extract
`wix314-binaries.zip` from <https://github.com/wixtoolset/wix3/releases>, then:

```powershell
powershell -ExecutionPolicy Bypass -File installer\build_setup.ps1 -WixDir D:\path\to\wix314
```

The script embeds the compiled MSI in `Nexulon Switcher Setup.exe`; the MSI is
left in `installer\payload` for managed deployment.

## Layout

| Path | Purpose |
| --- | --- |
| `src/main.rs` | tao window + wry WebView host, IPC workers, `--dump` |
| `src/bridge.rs` | JSON command dispatch |
| `src/engine.rs` | Switching engine: copy out/in, clear, launch, trash/restore |
| `src/platforms.rs` | `Platforms.json` model, categories, profile discovery |
| `src/config.rs` | Data-folder resolution, platform-pack merge, one-time import |
| `src/session.rs` | `.nexulon` package writer/reader and collision-safe import |
| `src/riot.rs` / `src/profile.rs` | Riot card fetch and cached rank/profile data |
| `src/localmeta.rs` | Steam/Chrome/Firefox/Claude names and pictures |
| `src/http*.rs` / `src/dialog*.rs` | Per-OS HTTP and file pickers |
| `web/` | `index.html`, `style.css` and `app.js` compiled into the app |
| `data/Platforms.*.json` | Windows, Linux and macOS platform packs |
| `installer/` | WiX source, setup wrapper and build scripts |
| `tools/` | Sandbox test, icon/artwork builders, screenshot helpers |

## Debug helpers

`--dump` is compiled out of release builds, so use the debug binary:

```powershell
cargo build
target\debug\nexulon-switcher.exe --dump accounts "Riot Games"
target\debug\nexulon-switcher.exe --dump switch '{"platform":"Riot Games","account":"Name"}'
target\debug\nexulon-switcher.exe --dump session_export '{"platform":"Steam","account":"Name","path":"D:/Name.nexulon"}'
target\debug\nexulon-switcher.exe --dump session_import '{"paths":["D:/One.nexulon"],"replace":false}'
```

Run the full sandbox round trip (add/switch/rename/notes/reorder/export/import/
delete/restore) with:

```powershell
$env:NEXULON_EXE = "target\debug\nexulon-switcher.exe"
python tools\sandbox_test.py
```

`NEXULON_EVAL` runs one JavaScript snippet after startup for automated UI
checks and is also debug-only. The `tools/` screenshot and window helpers use
Win32 and are Windows-only. Never point `--dump switch` at real data unless you
intend to switch.

## Behaviour notes

- Switching kills the launcher processes, optionally clears the live login
  files, copies the saved account over them and relaunches the launcher.
- Profile-mode browsers are closed and relaunched with the chosen profile, then
  that profile is recorded as `LastAccount`.
- Rename, notes and delete operate on the saved logins in the Nexulon folder;
  delete renames the session into `.trash` and never erases it.
- Packages are store-only ZIPs with a JSON manifest; import accepts only
  relative paths, verifies every CRC and never overwrites without **Replace**.
- Launcher folders support `%AppData%`, `%LocalAppData%`, `%ProgramFiles%` on
  Windows and `~`, `$HOME`, `$XDG_CONFIG_HOME`, `$XDG_DATA_HOME` elsewhere.
- Riot fetches read only the currently signed-in client, prefer its loopback API
  and never touch tokens saved for other accounts.

## Contributing

Bugs and ideas go to [Issues](https://github.com/nexuloncorp/nexulon-switcher/issues).
See [CONTRIBUTING.md](CONTRIBUTING.md) for what to include — never attach saved
logins, session files or tokens.

## Security

Report vulnerabilities privately through
[Security advisories](https://github.com/nexuloncorp/nexulon-switcher/security/advisories/new),
not a public issue. See [SECURITY.md](SECURITY.md) for scope.

## License

Copyright (C) 2026 Nexulon Corp. All rights reserved.

Nexulon Switcher is **free to download and use**, personally or commercially.
It is **not open source**: you may not modify it, create derivative works, or
publish, redistribute or sell the app or any modified build. The source is
published for transparency only. See [LICENSE](LICENSE) for the full terms.

Bundled platform logos remain trademarks of their owners.
