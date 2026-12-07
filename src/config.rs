// Copyright (C) 2026 Nexulon Corp. All rights reserved.
// See LICENSE for the terms.

use std::path::{Path, PathBuf};

fn env_path(name: &str, fallback: impl FnOnce() -> PathBuf) -> PathBuf {
    match std::env::var_os(name) {
        Some(value) => PathBuf::from(value),
        None => fallback(),
    }
}

/// Read a config file as text, dropping a UTF-8 BOM that Windows editors may
/// prepend. `serde_json` rejects a leading BOM, which would otherwise reset
/// hand-edited preferences or platform folders back to their defaults.
pub fn read_config_text(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    Some(match text.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_string(),
        None => text,
    })
}

#[cfg(windows)]
pub fn home() -> PathBuf {
    env_path("USERPROFILE", || PathBuf::from(r"C:\Users\Default"))
}

#[cfg(not(windows))]
pub fn home() -> PathBuf {
    env_path("HOME", || PathBuf::from("/tmp"))
}

#[cfg(windows)]
pub fn appdata() -> PathBuf {
    env_path("APPDATA", || home().join(r"AppData\Roaming"))
}

/// Windows Roaming and the XDG config home serve the same purpose: small,
/// user-owned settings that should follow the account.
#[cfg(target_os = "linux")]
pub fn appdata() -> PathBuf {
    env_path("XDG_CONFIG_HOME", || home().join(".config"))
}

/// macOS keeps both settings and support files under Application Support.
#[cfg(target_os = "macos")]
pub fn appdata() -> PathBuf {
    home().join("Library").join("Application Support")
}

#[cfg(windows)]
pub fn localappdata() -> PathBuf {
    env_path("LOCALAPPDATA", || home().join(r"AppData\Local"))
}

/// Linux's XDG data home is the closest match for LocalAppData: machine-local
/// app data, caches and browser profiles.
#[cfg(target_os = "linux")]
pub fn localappdata() -> PathBuf {
    env_path("XDG_DATA_HOME", || home().join(".local").join("share"))
}

#[cfg(target_os = "macos")]
pub fn localappdata() -> PathBuf {
    home().join("Library").join("Application Support")
}

#[cfg(windows)]
pub fn programdata() -> PathBuf {
    env_path("PROGRAMDATA", || PathBuf::from(r"C:\ProgramData"))
}

#[cfg(target_os = "linux")]
pub fn programdata() -> PathBuf {
    PathBuf::from("/usr/share")
}

#[cfg(target_os = "macos")]
pub fn programdata() -> PathBuf {
    PathBuf::from("/Library/Application Support")
}

#[cfg(windows)]
pub fn programfiles() -> PathBuf {
    env_path("ProgramFiles", || PathBuf::from(r"C:\Program Files"))
}

#[cfg(target_os = "linux")]
pub fn programfiles() -> PathBuf {
    PathBuf::from("/usr")
}

#[cfg(target_os = "macos")]
pub fn programfiles() -> PathBuf {
    PathBuf::from("/Applications")
}

#[cfg(windows)]
pub fn programfiles_x86() -> PathBuf {
    env_path("ProgramFiles(x86)", || PathBuf::from(r"C:\Program Files (x86)"))
}

#[cfg(target_os = "linux")]
pub fn programfiles_x86() -> PathBuf {
    PathBuf::from("/usr")
}

#[cfg(target_os = "macos")]
pub fn programfiles_x86() -> PathBuf {
    PathBuf::from("/Applications")
}

pub fn documents() -> PathBuf {
    home().join("Documents")
}

#[cfg(windows)]
pub fn start_menu_programdata() -> PathBuf {
    programdata().join(r"Microsoft\Windows\Start Menu\Programs")
}

#[cfg(target_os = "linux")]
pub fn start_menu_programdata() -> PathBuf {
    localappdata().join("applications")
}

#[cfg(target_os = "macos")]
pub fn start_menu_programdata() -> PathBuf {
    home().join("Applications")
}

/// Everything this app owns lives in one folder, separate from any other
/// switcher's data. `NEXULON_DATA_DIR` overrides it (used by the sandbox
/// self-test).
#[cfg(windows)]
pub fn data_root() -> PathBuf {
    env_path("NEXULON_DATA_DIR", || appdata().join("Nexulon Switcher"))
}

/// Linux apps keep state under the XDG data home instead of `~/.config`.
#[cfg(target_os = "linux")]
pub fn data_root() -> PathBuf {
    env_path("NEXULON_DATA_DIR", || localappdata().join("nexulon-switcher"))
}

/// macOS apps keep their support folder under `~/Library/Application Support`.
#[cfg(target_os = "macos")]
pub fn data_root() -> PathBuf {
    env_path("NEXULON_DATA_DIR", || {
        appdata().join("Nexulon Switcher")
    })
}

/// A previous switcher's data folder, read once during the first-run import.
/// The folder name is a fixed compatibility path, not a product reference.
pub fn legacy_root() -> PathBuf {
    appdata().join("TcNo Account Switcher")
}

pub fn login_cache() -> PathBuf {
    data_root().join("LoginCache")
}

pub fn settings_dir() -> PathBuf {
    data_root().join("Settings")
}

pub fn window_settings() -> PathBuf {
    data_root().join("WindowSettings.json")
}

pub fn platforms_json() -> PathBuf {
    data_root().join("Platforms.json")
}

/// Per-account artwork (avatars and card covers) the user picked.
pub fn artwork_dir() -> PathBuf {
    data_root().join("Artwork")
}

/// The WebView keeps a browser profile on disk. It must live somewhere the
/// user can write, because a per-machine install sits in `Program Files`.
#[cfg(windows)]
pub fn webview_data_dir() -> PathBuf {
    env_path("NEXULON_WEBVIEW_DIR", || {
        localappdata().join("Nexulon Switcher").join("WebView2")
    })
}

/// `NEXULON_WEBVIEW_DIR` keeps screenshot checks and a portable copy from
/// fighting over the shared browser profile.
#[cfg(target_os = "linux")]
pub fn webview_data_dir() -> PathBuf {
    env_path("NEXULON_WEBVIEW_DIR", || {
        localappdata().join("nexulon-switcher").join("webview")
    })
}

#[cfg(target_os = "macos")]
pub fn webview_data_dir() -> PathBuf {
    env_path("NEXULON_WEBVIEW_DIR", || {
        localappdata().join("Nexulon Switcher").join("WebView")
    })
}

pub fn log_path() -> PathBuf {
    data_root().join("logs").join("nexulon-switcher.log")
}

/// Create the Nexulon data folder on first launch and, if a previous
/// switcher's folder exists, import its login cache/settings once. After this
/// the app never reads that folder again.
pub fn ensure_data_root() {
    if std::env::var_os("NEXULON_DATA_DIR").is_some() {
        return;
    }
    let root = data_root();
    let marker = root.join(".initialized");
    if marker.is_file() {
        return;
    }
    let _ = std::fs::create_dir_all(&root);

    let legacy = legacy_root();
    if legacy.is_dir() {
        for name in ["Platforms.json", "WindowSettings.json"] {
            let source = legacy.join(name);
            if source.is_file() {
                let _ = std::fs::copy(&source, root.join(name));
            }
        }
        for name in ["LoginCache", "Settings"] {
            let source = legacy.join(name);
            if source.is_dir() {
                copy_dir(&source, &root.join(name));
            }
        }
    }

    let _ = std::fs::write(
        &marker,
        "Nexulon Switcher data folder. Safe to delete to start fresh.\n",
    );
}

fn copy_dir(source: &Path, target: &Path) {
    let _ = std::fs::create_dir_all(target);
    let Ok(entries) = std::fs::read_dir(source) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let destination = target.join(entry.file_name());
        if path.is_dir() {
            copy_dir(&path, &destination);
        } else {
            let _ = std::fs::copy(&path, &destination);
        }
    }
}

/// Shipped platform definitions, compiled into the exe as the fallback.
#[cfg(windows)]
pub const BUNDLED_PLATFORMS: &str = include_str!("../data/Platforms.default.json");

/// Linux installs use XDG/Unix paths and only include services that exist on
/// Linux, so a fresh data folder never fills up with Windows-only launchers.
#[cfg(target_os = "linux")]
pub const BUNDLED_PLATFORMS: &str = include_str!("../data/Platforms.linux.json");

/// The macOS pack uses Application Support paths and the matching app bundles.
#[cfg(target_os = "macos")]
pub const BUNDLED_PLATFORMS: &str = include_str!("../data/Platforms.macos.json");

/// Add platforms that shipped after the user's `Platforms.json` was created.
///
/// Existing entries are never touched, so a hand-edited folder or identifier
/// survives an update; only names that are missing are copied in. The one
/// exception is the process list, which gains bundled executables once per
/// version because a missing game exe leaves a match running through a switch.
pub fn ensure_platforms() {
    let bundled: serde_json::Value = match serde_json::from_str(BUNDLED_PLATFORMS) {
        Ok(value) => value,
        Err(_) => return,
    };
    let path = platforms_json();
    let existing = read_config_text(&path);
    let mut live: serde_json::Value = existing
        .as_deref()
        .and_then(|text| serde_json::from_str(text).ok())
        .unwrap_or_else(|| bundled.clone());

    let Some(bundled_platforms) = bundled.get("Platforms").and_then(|v| v.as_object()) else {
        return;
    };
    let Some(root) = live.as_object_mut() else {
        return;
    };
    if !root.get("Platforms").map(|v| v.is_object()).unwrap_or(false) {
        root.insert("Platforms".into(), serde_json::json!({}));
    }
    let Some(live_platforms) = root.get_mut("Platforms").and_then(|v| v.as_object_mut()) else {
        return;
    };

    let mut added = 0;
    let mut added_ids: Vec<String> = Vec::new();
    for (name, body) in bundled_platforms {
        if !live_platforms.contains_key(name) {
            live_platforms.insert(name.clone(), body.clone());
            if let Some(id) = body
                .get("Identifiers")
                .and_then(|value| value.as_array())
                .and_then(|items| items.first())
                .and_then(|value| value.as_str())
            {
                added_ids.push(id.to_string());
            }
            added += 1;
        }
    }

    // A running game is a separate binary from its launcher, and older files
    // only knew the launcher. Without the game exe a switch left the match
    // running, so every stored list is topped up once with the bundled names.
    let mut updated = 0;
    for (name, body) in bundled_platforms {
        let Some(bundled_exes) = body.get("ExesToEnd").and_then(|value| value.as_array()) else {
            continue;
        };
        let Some(live_body) = live_platforms.get_mut(name).and_then(|value| value.as_object_mut())
        else {
            continue;
        };
        let version = live_body
            .get(PROCESS_LIST_VERSION_KEY)
            .and_then(|value| value.as_u64())
            .unwrap_or(1);
        if version >= PROCESS_LIST_VERSION {
            continue;
        }
        let list = live_body
            .entry("ExesToEnd")
            .or_insert_with(|| serde_json::json!([]));
        let Some(list) = list.as_array_mut() else {
            continue;
        };
        for exe in bundled_exes {
            if !list.iter().any(|value| value == exe) {
                list.push(exe.clone());
            }
        }
        live_body.insert(
            PROCESS_LIST_VERSION_KEY.into(),
            serde_json::json!(PROCESS_LIST_VERSION),
        );
        updated += 1;
    }

    if added == 0 && updated == 0 && existing.is_some() {
        return;
    }

    let _ = std::fs::create_dir_all(data_root());
    if let Ok(text) = serde_json::to_string_pretty(&live) {
        let _ = std::fs::write(&path, text);
    }
    enable_platforms(&added_ids);
}

/// A platform that ships later must also be switched on in the old window
/// settings, otherwise the rail would hide it behind the legacy filter.
fn enable_platforms(ids: &[String]) {
    if ids.is_empty() {
        return;
    }
    let path = window_settings();
    let Some(text) = read_config_text(&path) else {
        return;
    };
    let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return;
    };
    let Some(root) = value.as_object_mut() else {
        return;
    };
    let Some(list) = root
        .get_mut("EnabledBasicPlatforms")
        .and_then(|value| value.as_array_mut())
    else {
        return;
    };
    let mut changed = false;
    for id in ids {
        if !list.iter().any(|value| value.as_str() == Some(id.as_str())) {
            list.push(serde_json::json!(id));
            changed = true;
        }
    }
    if changed {
        if let Ok(text) = serde_json::to_string_pretty(&value) {
            let _ = std::fs::write(&path, text);
        }
    }
}

pub const ID_FILE: &str = "TcNoAccSwitcher-ID.instance";
pub const REG_FILE: &str = "reg.json";

/// Bumped when the bundled process list gains an executable that existing
/// installs must also end before a switch, so the top-up runs exactly once.
const PROCESS_LIST_VERSION_KEY: &str = "ProcessListVersion";
const PROCESS_LIST_VERSION: u64 = 2;

pub fn is_non_account(entry: &str) -> bool {
    matches!(
        entry.to_ascii_lowercase().as_str(),
        "shortcuts" | "order.json" | "ids.json" | "reg.json"
    )
}

#[cfg(test)]
mod tests {
    use super::read_config_text;

    #[test]
    fn config_text_ignores_a_utf8_bom() {
        let path = std::env::temp_dir().join(format!(
            "nexulon-bom-{}-{:?}.json",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::write(&path, "\u{feff}{\"theme\":\"void\"}").unwrap();
        let text = read_config_text(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(text, "{\"theme\":\"void\"}");
        assert!(serde_json::from_str::<serde_json::Value>(&text).is_ok());
    }
}
