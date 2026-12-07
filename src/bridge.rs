// Copyright (C) 2026 Nexulon Corp. All rights reserved.
// See LICENSE for the terms.

//! Bridge between the WebView and the switching engine.
//!
//! The page talks to Rust with `window.ipc.postMessage(JSON)` and receives a
//! single call back into `window.__nexulonReply(id, ok, payload)`.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde_json::{Map, Value, json};

use crate::config;
use crate::engine;
use crate::platforms::{Book, Platform};

static BOOK: OnceLock<Book> = OnceLock::new();

fn book() -> &'static Book {
    BOOK.get_or_init(Book::load)
}

fn platform(params: &Value) -> Result<&'static Platform, String> {
    let name = params
        .get("platform")
        .and_then(Value::as_str)
        .unwrap_or_default();
    book().get(name).ok_or_else(|| format!("Unknown platform: {name}"))
}

fn account_name(params: &Value) -> Result<String, String> {
    let name = params
        .get("account")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    if name.trim().is_empty() {
        return Err("No account given.".into());
    }
    Ok(name)
}

fn flag(params: &Value, key: &str, fallback: bool) -> bool {
    params.get(key).and_then(Value::as_bool).unwrap_or(fallback)
}

// ---------------------------------------------------------------------------
// preferences (app-wide, independent of any single platform)
// ---------------------------------------------------------------------------
fn prefs_path() -> std::path::PathBuf {
    config::settings_dir().join("Nexulon Switcher.json")
}

fn load_prefs() -> Map<String, Value> {
    let mut prefs = Map::new();
    prefs.insert("clearOldLogin".into(), json!(true));
    prefs.insert("startLauncher".into(), json!(true));
    // Stored values are only copied over keys that already exist here, so every
    // saved preference needs its default listed or it silently resets at boot.
    prefs.insert("autoProfile".into(), json!(true));
    prefs.insert("backupEnabled".into(), json!(false));
    prefs.insert("backupIntervalDays".into(), json!(7));
    prefs.insert("backupFolder".into(), json!(""));
    prefs.insert("backupKeep".into(), json!(7));
    prefs.insert("backupLast".into(), json!(0));
    prefs.insert("ui".into(), json!({}));
    if let Some(text) = config::read_config_text(&prefs_path()) {
        if let Ok(Value::Object(stored)) = serde_json::from_str::<Value>(&text) {
            for (key, value) in stored {
                if prefs.contains_key(&key) {
                    prefs.insert(key, value);
                }
            }
        }
    }
    prefs
}

fn set_prefs(params: &Value) -> Result<Value, String> {
    let mut prefs = load_prefs();
    for key in [
        "clearOldLogin",
        "startLauncher",
        "autoProfile",
        "backupEnabled",
    ] {
        if let Some(value) = params.get(key).and_then(Value::as_bool) {
            prefs.insert(key.into(), json!(value));
        }
    }
    if let Some(value) = params.get("backupFolder").and_then(Value::as_str) {
        prefs.insert("backupFolder".into(), json!(value.trim()));
    }
    for key in ["backupIntervalDays", "backupKeep"] {
        if let Some(value) = params.get(key).and_then(Value::as_u64) {
            prefs.insert(key.into(), json!(value));
        }
    }
    if let Some(patch) = params.get("ui").and_then(Value::as_object) {
        let slot = prefs.entry("ui".to_string()).or_insert_with(|| json!({}));
        if !slot.is_object() {
            *slot = json!({});
        }
        if let Some(map) = slot.as_object_mut() {
            for (key, value) in patch {
                map.insert(key.clone(), value.clone());
            }
        }
    }
    store_prefs(&prefs)?;
    Ok(Value::Object(prefs))
}

fn store_prefs(prefs: &Map<String, Value>) -> Result<(), String> {
    let dir = config::settings_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(&Value::Object(prefs.clone()))
        .map_err(|e| e.to_string())?;
    std::fs::write(prefs_path(), text).map_err(|e| e.to_string())
}

fn prefs_payload() -> Value {
    Value::Object(load_prefs())
}

// ---------------------------------------------------------------------------
// scheduled session backups
// ---------------------------------------------------------------------------
#[cfg(windows)]
#[repr(C)]
struct LocalTime {
    year: u16,
    month: u16,
    weekday: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    milliseconds: u16,
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetLocalTime(time: *mut LocalTime);
}

#[cfg(windows)]
fn backup_stamp() -> String {
    let mut time = LocalTime {
        year: 0,
        month: 0,
        weekday: 0,
        day: 0,
        hour: 0,
        minute: 0,
        second: 0,
        milliseconds: 0,
    };
    unsafe { GetLocalTime(&mut time) };
    format!(
        "{:04}-{:02}-{:02} {:02}-{:02}-{:02}",
        time.year, time.month, time.day, time.hour, time.minute, time.second
    )
}

/// Local wall-clock stamp for scheduled backup names.
#[cfg(not(windows))]
fn backup_stamp() -> String {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs() as libc::time_t)
        .unwrap_or(0);
    let mut out = std::mem::MaybeUninit::<libc::tm>::uninit();
    // SAFETY: `localtime_r` writes one `tm` into the supplied pointer.
    let filled = unsafe { libc::localtime_r(&seconds, out.as_mut_ptr()) };
    if filled.is_null() {
        return seconds.to_string();
    }
    let time = unsafe { out.assume_init() };
    format!(
        "{:04}-{:02}-{:02} {:02}-{:02}-{:02}",
        time.tm_year + 1900,
        time.tm_mon + 1,
        time.tm_mday,
        time.tm_hour,
        time.tm_min,
        time.tm_sec
    )
}

#[cfg(windows)]
fn open_in_shell(path: &Path) -> Result<(), String> {
    std::process::Command::new("explorer")
        .arg(path.display().to_string())
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

#[cfg(target_os = "linux")]
fn open_in_shell(path: &Path) -> Result<(), String> {
    std::process::Command::new("xdg-open")
        .arg(path.display().to_string())
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("Could not open {}: {error}", path.display()))
}

#[cfg(target_os = "macos")]
fn open_in_shell(path: &Path) -> Result<(), String> {
    std::process::Command::new("open")
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("Could not open {}: {error}", path.display()))
}

#[cfg(windows)]
fn open_document(path: &Path) -> Result<(), String> {
    std::process::Command::new("notepad")
        .arg(path.display().to_string())
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

#[cfg(target_os = "linux")]
fn open_document(path: &Path) -> Result<(), String> {
    std::process::Command::new("xdg-open")
        .arg(path.display().to_string())
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("Could not open {}: {error}", path.display()))
}

#[cfg(target_os = "macos")]
fn open_document(path: &Path) -> Result<(), String> {
    open_in_shell(path)
}

fn now_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn backup_folder(prefs: &Map<String, Value>) -> std::path::PathBuf {
    let custom = prefs
        .get("backupFolder")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim();
    if custom.is_empty() {
        config::data_root().join("Backups")
    } else {
        std::path::PathBuf::from(custom)
    }
}

fn backup_interval_days(prefs: &Map<String, Value>) -> u64 {
    prefs
        .get("backupIntervalDays")
        .and_then(Value::as_u64)
        .unwrap_or(7)
        .clamp(1, 365)
}

fn backup_keep(prefs: &Map<String, Value>) -> usize {
    prefs
        .get("backupKeep")
        .and_then(Value::as_u64)
        .unwrap_or(7)
        .clamp(1, 100) as usize
}

/// Delete the oldest automatic snapshots, leaving the newest `keep` files.
/// Only files this feature created are touched.
fn prune_backups(folder: &Path, keep: usize) -> usize {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return 0;
    };
    let mut files: Vec<std::path::PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .map(|name| {
                    let name = name.to_string_lossy();
                    name.starts_with("Nexulon backup ") && name.ends_with(".nexulon")
                })
                .unwrap_or(false)
        })
        .collect();
    files.sort_by_key(|path| {
        path.metadata()
            .and_then(|meta| meta.modified())
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH)
    });
    let mut removed = 0;
    while files.len() > keep {
        if std::fs::remove_file(files.remove(0)).is_ok() {
            removed += 1;
        }
    }
    removed
}

fn backup_run(force: bool) -> Result<Value, String> {
    let mut prefs = load_prefs();
    let enabled = prefs
        .get("backupEnabled")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let interval = backup_interval_days(&prefs);
    let last = prefs
        .get("backupLast")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let now = now_seconds();
    let next = last.saturating_add(interval * 86_400);
    if !force && (!enabled || now < next) {
        return Ok(json!({
            "ran": false,
            "enabled": enabled,
            "last": last,
            "next": next,
            "intervalDays": interval,
        }));
    }

    let folder = backup_folder(&prefs);
    std::fs::create_dir_all(&folder).map_err(|error| {
        format!(
            "Could not create the backup folder {}: {error}",
            folder.display()
        )
    })?;
    let stem = format!("Nexulon backup {}", backup_stamp());
    let mut target = folder.join(format!("{stem}.nexulon"));
    let mut number = 2;
    while target.exists() {
        target = folder.join(format!("{stem} ({number}).nexulon"));
        number += 1;
    }
    let exported = match crate::session::export(book(), None, None, &target) {
        Ok(value) => value,
        Err(error) if error.contains("no saved sessions") => {
            return Ok(json!({
                "ran": false,
                "enabled": enabled,
                "empty": true,
                "last": last,
            }));
        }
        Err(error) => return Err(format!("The backup failed: {error}")),
    };
    prefs.insert("backupLast".into(), json!(now));
    store_prefs(&prefs)?;
    let removed = prune_backups(&folder, backup_keep(&prefs));
    let path = target.display().to_string();
    engine::log(&format!(
        "scheduled backup saved to {path} ({} accounts, {removed} old file(s) removed)",
        exported.get("accounts").and_then(Value::as_u64).unwrap_or(0)
    ));
    Ok(json!({
        "ran": true,
        "enabled": enabled,
        "path": path,
        "accounts": exported.get("accounts").cloned().unwrap_or(json!(0)),
        "bytes": exported.get("bytes").cloned().unwrap_or(json!(0)),
        "removed": removed,
        "last": now,
        "next": now.saturating_add(interval * 86_400),
        "intervalDays": interval,
    }))
}

fn backup_folder_pick() -> Result<Value, String> {
    match crate::dialog::pick_folder() {
        Some(path) => Ok(json!({ "path": path.display().to_string() })),
        None => Ok(json!({ "path": Value::Null })),
    }
}

fn backup_open() -> Result<Value, String> {
    let folder = backup_folder(&load_prefs());
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    open_in_shell(&folder)?;
    Ok(json!({ "path": folder.display().to_string() }))
}

// ---------------------------------------------------------------------------
// launch-at-login (per-user Run key, no elevation needed)
// ---------------------------------------------------------------------------
#[cfg(windows)]
const AUTOSTART_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(windows)]
const AUTOSTART_NAME: &str = "Nexulon Switcher";

#[cfg(windows)]
fn autostart_enabled() -> bool {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(AUTOSTART_KEY)
        .and_then(|key| key.get_value::<String, _>(AUTOSTART_NAME))
        .is_ok()
}

#[cfg(windows)]
fn set_autostart(enabled: bool) -> Result<Value, String> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_SET_VALUE};
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu
        .open_subkey_with_flags(AUTOSTART_KEY, KEY_SET_VALUE)
        .map_err(|e| e.to_string())?;
    if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let command = format!("\"{}\"", exe.display());
        key.set_value(AUTOSTART_NAME, &command)
            .map_err(|e| e.to_string())?;
    } else {
        match key.delete_value(AUTOSTART_NAME) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.to_string()),
        }
    }
    Ok(json!({ "enabled": enabled }))
}

/// Linux follows the XDG autostart spec: one .desktop file in the user's
/// config home, no registry and no elevation.
#[cfg(target_os = "linux")]
fn autostart_file() -> PathBuf {
    config::appdata()
        .join("autostart")
        .join("nexulon-switcher.desktop")
}

#[cfg(target_os = "linux")]
fn autostart_enabled() -> bool {
    autostart_file().is_file()
}

#[cfg(target_os = "linux")]
fn set_autostart(enabled: bool) -> Result<Value, String> {
    let path = autostart_file();
    if !enabled {
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.to_string()),
        }
        return Ok(json!({ "enabled": false }));
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let quoted = exe.display().to_string().replace('\\', "\\\\").replace('"', "\\\"");
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let desktop = format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Nexulon Switcher\n\
         Comment=Switch accounts for game launchers, browsers and desktop apps\n\
         Exec=\"{quoted}\"\n\
         Terminal=false\n\
         X-GNOME-Autostart-enabled=true\n\
         Categories=Utility;\n"
    );
    std::fs::write(&path, desktop).map_err(|e| e.to_string())?;
    Ok(json!({ "enabled": true }))
}

/// macOS uses a per-user LaunchAgent in `~/Library/LaunchAgents`.
#[cfg(target_os = "macos")]
fn autostart_file() -> PathBuf {
    config::home()
        .join("Library")
        .join("LaunchAgents")
        .join("com.nexuloncorp.nexulon-switcher.plist")
}

#[cfg(target_os = "macos")]
fn autostart_enabled() -> bool {
    autostart_file().is_file()
}

#[cfg(target_os = "macos")]
fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(target_os = "macos")]
fn set_autostart(enabled: bool) -> Result<Value, String> {
    let path = autostart_file();
    if !enabled {
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.to_string()),
        }
        return Ok(json!({ "enabled": false }));
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let plist = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
         \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n\
         <dict>\n\
         \x20 <key>Label</key><string>com.nexuloncorp.nexulon-switcher</string>\n\
         \x20 <key>ProgramArguments</key>\n\
         \x20 <array><string>{}</string></array>\n\
         \x20 <key>RunAtLoad</key><true/>\n\
         \x20 <key>LimitLoadToSessionType</key><string>Aqua</string>\n\
         </dict>\n\
         </plist>\n",
        xml_escape(&exe.display().to_string())
    );
    std::fs::write(&path, plist).map_err(|e| e.to_string())?;
    Ok(json!({ "enabled": true }))
}

fn autostart(params: &Value) -> Result<Value, String> {
    match params.get("enabled").and_then(Value::as_bool) {
        Some(enabled) => set_autostart(enabled),
        None => Ok(json!({ "enabled": autostart_enabled() })),
    }
}

// ---------------------------------------------------------------------------
// asset helpers
// ---------------------------------------------------------------------------
fn mime_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        _ => "image/jpeg",
    }
}

fn data_uri(path: &Path) -> Option<String> {
    use base64::Engine;
    let bytes = std::fs::read(path).ok()?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    Some(format!("data:{};base64,{}", mime_for(path), encoded))
}

fn platform_icon(platform: &Platform) -> Value {
    // The shipped artwork is monochrome. The page inlines it so CSS can tint
    // each logo to the active theme instead of drawing black on a dark panel.
    match engine::platform_icon(platform) {
        Some(svg) => json!(svg),
        None => Value::Null,
    }
}

fn platform_payload(platform: &Platform) -> Value {
    let accounts = engine::list_accounts(platform);
    json!({
        "name": platform.name,
        "icon": platform_icon(platform),
        "accounts": accounts.len(),
        "accountNames": accounts,
        "installed": book().is_installed(platform),
        "folder": platform.folder_path(),
        "exe": platform.exe_path(),
        "mode": platform.switch_mode(),
        "category": platform.category(),
    })
}

// ---------------------------------------------------------------------------
// handlers
// ---------------------------------------------------------------------------
fn platforms() -> Value {
    let mut items: Vec<Value> = book()
        .enabled()
        .into_iter()
        .map(platform_payload)
        .collect();
    // Platforms with saved accounts float to the top; installed ones next.
    items.sort_by_key(|item| {
        let accounts = item.get("accounts").and_then(Value::as_u64).unwrap_or(0);
        let installed = item.get("installed").and_then(Value::as_bool).unwrap_or(false);
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_ascii_lowercase();
        (!(accounts > 0), !installed, name)
    });
    json!(items)
}

fn accounts(params: &Value) -> Result<Value, String> {
    let platform = platform(params)?;
    let names = engine::list_accounts(platform);
    let current = engine::current_account(platform);
    let current_id = current
        .as_ref()
        .map(|(id, _)| id.clone())
        .unwrap_or_default();

    let mut items = Vec::with_capacity(names.len());
    for name in &names {
        let id = engine::account_id(platform, name);
        let (avatar_path, cover_path) = engine::artwork(platform, name);
        let meta = crate::localmeta::for_account(platform, name);
        let avatar = avatar_path
            .as_deref()
            .and_then(data_uri)
            .or_else(|| meta.avatar.as_deref().and_then(data_uri));
        items.push(json!({
            "name": name,
            "label": meta.name.clone().unwrap_or_else(|| name.clone()),
            "detail": meta.detail,
            "id": id,
            "current": !current_id.is_empty() && id == current_id,
            "avatar": avatar,
            "cover": cover_path.as_deref().and_then(data_uri),
            "notes": engine::notes_for(platform, name),
            "profile": crate::profile::summary(platform, name),
        }));
    }

    let settings = platform.settings();
    let prefs = load_prefs();
    Ok(json!({
        "platform": platform.name,
        "icon": platform_icon(platform),
        "accounts": items,
        "current": current.map(|(id, name)| json!({"id": id, "name": name})),
        "mode": platform.switch_mode(),
        "settings": {
            "folder": platform.folder_path(),
            "exe": platform.exe_path(),
            "installed": book().is_installed(platform),
            "autoStart": settings.get("AutoStart").and_then(Value::as_bool).unwrap_or(true),
            "clearOldLogin": prefs.get("clearOldLogin").and_then(Value::as_bool).unwrap_or(true),
        }
    }))
}

fn switch(params: &Value) -> Result<Value, String> {
    let platform = platform(params)?;
    let name = account_name(params)?;
    let clear = flag(params, "clear", true);
    let start = flag(params, "start", true);
    let result = engine::switch(platform, &name, clear, start)?;
    Ok(Value::Object(result))
}

fn prepare_login(params: &Value) -> Result<Value, String> {
    let platform = platform(params)?;
    let result = engine::prepare_login(platform)?;
    Ok(Value::Object(result))
}

fn add(params: &Value) -> Result<Value, String> {
    let platform = platform(params)?;
    let name = params
        .get("name")
        .or_else(|| params.get("account"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    if name.trim().is_empty() {
        return Err("No account name given.".into());
    }
    let saved = engine::add_current(platform, &name)?;
    Ok(json!({ "name": saved }))
}

fn delete(params: &Value) -> Result<Value, String> {
    let platform = platform(params)?;
    let name = account_name(params)?;
    let trash = engine::delete_account(platform, &name)?;
    Ok(json!({ "deleted": name, "trash": trash }))
}

fn restore(params: &Value) -> Result<Value, String> {
    let platform = platform(params)?;
    let name = account_name(params)?;
    let token = params
        .get("trash")
        .and_then(Value::as_str)
        .unwrap_or_default();
    engine::restore_account(platform, token, &name)?;
    Ok(json!({ "restored": name }))
}

fn rename(params: &Value) -> Result<Value, String> {
    let platform = platform(params)?;
    let name = account_name(params)?;
    let new_name = params
        .get("new_name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    if new_name.trim().is_empty() {
        return Err("The new name is empty.".into());
    }
    let saved = engine::rename_account(platform, &name, &new_name)?;
    Ok(json!({ "name": saved }))
}

/// Persist a user-defined account order. The page sends every visible account
/// after a drag; unknown names are dropped and anything missing is appended so
/// a concurrent add can never make an account disappear from the roster.
fn reorder(params: &Value) -> Result<Value, String> {
    let platform = platform(params)?;
    if platform.is_profile_mode() {
        return Err("Browser profiles are ordered by the browser, not by Nexulon.".into());
    }
    let existing = engine::list_accounts(platform);
    let requested: Vec<String> = params
        .get("names")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let mut order: Vec<String> = Vec::with_capacity(existing.len());
    for name in requested {
        if existing.iter().any(|candidate| candidate == &name)
            && !order.iter().any(|candidate| candidate == &name)
        {
            order.push(name);
        }
    }
    for name in existing {
        if !order.iter().any(|candidate| candidate == &name) {
            order.push(name);
        }
    }
    engine::write_order(platform, &order);
    Ok(json!({ "order": order }))
}

// ---------------------------------------------------------------------------
// portable session packages
// ---------------------------------------------------------------------------
fn session_export(params: &Value) -> Result<Value, String> {
    let platform_name = params
        .get("platform")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim();
    let account = params
        .get("account")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let accounts: Option<Vec<String>> = match params.get("accounts").and_then(Value::as_array) {
        Some(list) => Some(
            list.iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string)
                .collect(),
        ),
        None => account.map(|name| vec![name.to_string()]),
    };
    if accounts.is_some() && platform_name.is_empty() {
        return Err("Choose a platform before exporting selected accounts.".into());
    }
    if accounts.as_ref().is_some_and(Vec::is_empty) {
        return Err("Choose at least one account to export.".into());
    }
    let platform = if platform_name.is_empty() {
        None
    } else {
        Some(platform(params)?)
    };
    let single = accounts
        .as_ref()
        .filter(|list| list.len() == 1)
        .and_then(|list| list.first())
        .map(String::as_str);
    let count = accounts.as_ref().map(Vec::len).unwrap_or(0);

    let target = match params
        .get("path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(path) => Path::new(path).to_path_buf(),
        None => {
            let suggested = crate::session::suggested_name(platform, single, count);
            match crate::dialog::save_session(&suggested) {
                Some(path) => path,
                None => return Ok(json!({ "cancelled": true })),
            }
        }
    };

    crate::session::export(book(), platform, accounts.as_deref(), &target)
}

fn session_pick() -> Result<Value, String> {
    let Some(paths) = crate::dialog::pick_sessions() else {
        return Ok(json!({ "cancelled": true }));
    };
    crate::session::inspect_many(book(), &paths)
}

/// Inspect one or more packages at known paths. Used by the sandbox test; the
/// interface always reaches `inspect` through the native picker above.
fn session_inspect(params: &Value) -> Result<Value, String> {
    let paths: Vec<PathBuf> = match params.get("paths").and_then(Value::as_array) {
        Some(list) => list
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .collect(),
        None => {
            let path = params
                .get("path")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim();
            if path.is_empty() {
                return Err("No session package was chosen.".into());
            }
            vec![PathBuf::from(path)]
        }
    };
    if paths.is_empty() {
        return Err("No session package was chosen.".into());
    }
    crate::session::inspect_many(book(), &paths)
}

fn session_import(params: &Value) -> Result<Value, String> {
    let paths: Vec<String> = match params.get("paths").and_then(Value::as_array) {
        Some(list) => list
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .collect(),
        None => {
            let path = params
                .get("path")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_string();
            if path.is_empty() {
                return Err("No session package was chosen.".into());
            }
            vec![path]
        }
    };
    if paths.is_empty() {
        return Err("No session package was chosen.".into());
    }
    let replace = flag(params, "replace", false);
    let mut imported = Vec::new();
    let mut skipped = Vec::new();
    let mut errors = Vec::new();
    let mut backups: Vec<String> = Vec::new();
    for path in &paths {
        match crate::session::import(book(), Path::new(path), replace) {
            Ok(mut result) => {
                for key in ["imported", "skipped", "errors"] {
                    let Some(items) = result.get_mut(key).and_then(Value::as_array_mut) else {
                        continue;
                    };
                    for item in items.iter_mut() {
                        if let Some(object) = item.as_object_mut() {
                            object.insert("package".into(), json!(path));
                        }
                    }
                }
                if let Some(list) = result.get("imported").and_then(Value::as_array) {
                    imported.extend(list.iter().cloned());
                }
                if let Some(list) = result.get("skipped").and_then(Value::as_array) {
                    skipped.extend(list.iter().cloned());
                }
                if let Some(list) = result.get("errors").and_then(Value::as_array) {
                    errors.extend(list.iter().cloned());
                }
                if let Some(backup) = result.get("backup").and_then(Value::as_str) {
                    backups.push(backup.to_string());
                }
            }
            Err(error) => errors.push(json!({
                "package": path,
                "message": error,
            })),
        }
    }
    Ok(json!({
        "imported": imported,
        "skipped": skipped,
        "errors": errors,
        "accounts": imported.len(),
        "backup": backups.first().map(|path| json!(path)).unwrap_or(Value::Null),
        "backups": backups,
        "packages": paths.len(),
    }))
}

fn notes(params: &Value) -> Result<Value, String> {
    let platform = platform(params)?;
    let name = account_name(params)?;
    let text = params
        .get("notes")
        .and_then(Value::as_str)
        .unwrap_or_default();
    engine::set_notes(platform, &name, text)?;
    Ok(json!({ "ok": true }))
}

fn artwork_pick() -> Result<Value, String> {
    match crate::dialog::pick_image() {
        Some(path) => Ok(json!({ "path": path.display().to_string() })),
        None => Ok(json!({ "path": Value::Null })),
    }
}

fn artwork_set(params: &Value) -> Result<Value, String> {
    let platform = platform(params)?;
    let name = account_name(params)?;
    let kind = params
        .get("kind")
        .and_then(Value::as_str)
        .unwrap_or("avatar");
    let path = params
        .get("path")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if path.is_empty() {
        return Err("No picture was chosen.".into());
    }
    engine::set_artwork(platform, &name, kind, Path::new(path))?;
    let (avatar, cover) = engine::artwork(platform, &name);
    Ok(json!({
        "avatar": avatar.as_deref().and_then(data_uri),
        "cover": cover.as_deref().and_then(data_uri),
    }))
}

fn artwork_clear(params: &Value) -> Result<Value, String> {
    let platform = platform(params)?;
    let name = account_name(params)?;
    let kind = params.get("kind").and_then(Value::as_str);
    engine::clear_artwork(platform, &name, kind)?;
    Ok(json!({ "ok": true }))
}

fn valorant_status() -> Result<Value, String> {
    Ok(crate::riot::status_json())
}

/// Which saved account the Riot Client is signed in as right now.
///
/// The launch check needs this because the live session names itself
/// (`Name#TAG`) while the saved folder can be called anything. An empty
/// `account` means nobody is signed in or no saved account matches.
fn riot_live_account(params: &Value) -> Result<Value, String> {
    let platform = platform(params)?;
    let Ok((live_name, puuid)) = crate::riot::signed_in() else {
        return Ok(json!({ "account": Value::Null, "liveName": Value::Null }));
    };
    let account = crate::engine::list_accounts(platform)
        .into_iter()
        .find(|name| crate::profile::same_account(platform, name, &puuid, &live_name));
    Ok(json!({
        "account": account,
        "liveName": live_name,
    }))
}

fn valorant_card(params: &Value) -> Result<Value, String> {
    let platform = platform(params)?;
    let name = account_name(params)?;
    let card = crate::riot::fetch_card(platform, &name)?;
    Ok(json!({
        "liveName": card.live_name,
        "cardName": card.card_name,
        "cover": data_uri(&card.cover),
        "avatar": card.avatar.as_deref().and_then(data_uri),
    }))
}

fn riot_profile(params: &Value) -> Result<Value, String> {
    let platform = platform(params)?;
    let name = account_name(params)?;
    let force = params.get("force").and_then(Value::as_bool).unwrap_or(false);
    match crate::profile::fetch(platform, &name, force)? {
        crate::profile::Outcome::Fetched(profile) => Ok(json!({
            "profile": profile,
            "summary": crate::profile::summary(platform, &name),
        })),
        crate::profile::Outcome::Mismatch { live, saved } => Ok(json!({
            "mismatch": true,
            "liveName": live,
            "savedName": saved,
        })),
    }
}

fn profile_get(params: &Value) -> Result<Value, String> {
    let platform = platform(params)?;
    let name = account_name(params)?;
    Ok(crate::profile::cached(platform, &name).unwrap_or(Value::Null))
}

fn folder(params: &Value) -> Result<Value, String> {
    let platform = platform(params)?;
    let path = params
        .get("path")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_string();

    if !path.is_empty() {
        let expanded = engine::expand(&path, None);
        let target = Path::new(&expanded);
        if !target.is_dir() {
            return Err(format!("Not a folder: {expanded}"));
        }
        platform.set_folder_path(&path);
    } else {
        platform.set_folder_path("");
    }

    Ok(platform_payload(platform))
}

fn auto_detect(params: &Value) -> Result<Value, String> {
    let platform = platform(params)?;
    if book().is_installed(platform) {
        return Ok(json!({ "folder": platform.folder_path(), "found": true }));
    }
    // Walk the usual install roots for the launcher executable name.
    let exe_name = Path::new(&platform.exe_default())
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    #[cfg(windows)]
    let mut roots = vec![
        config::programfiles(),
        config::programfiles_x86(),
        config::localappdata(),
        config::appdata(),
    ];
    #[cfg(windows)]
    for drive in ["C:", "D:", "E:", "F:", "G:", "H:", "I:", "J:"] {
        roots.push(Path::new(drive).to_path_buf());
    }
    #[cfg(target_os = "linux")]
    let mut roots = vec![
        Path::new("/usr/bin").to_path_buf(),
        Path::new("/usr/local/bin").to_path_buf(),
        Path::new("/opt").to_path_buf(),
        Path::new("/usr/lib").to_path_buf(),
        config::localappdata().join("bin"),
        config::localappdata().join("applications"),
        config::home().join(".local").join("bin"),
    ];
    #[cfg(target_os = "macos")]
    let mut roots = vec![
        Path::new("/Applications").to_path_buf(),
        config::home().join("Applications"),
        Path::new("/opt/homebrew/bin").to_path_buf(),
        Path::new("/usr/local/bin").to_path_buf(),
    ];
    if exe_name.is_empty() {
        return Ok(json!({ "folder": "", "found": false }));
    }
    // macOS app bundles add `Foo.app/Contents/MacOS/` in front of the binary.
    let depth = if cfg!(target_os = "macos") { 4 } else { 3 };
    for root in roots.drain(..) {
        if let Some(found) = find_file(&root, &exe_name, depth) {
            let folder = found
                .parent()
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            platform.set_folder_path(&folder);
            return Ok(json!({ "folder": folder, "found": true }));
        }
    }
    Ok(json!({ "folder": "", "found": false }))
}

fn find_file(root: &Path, exe_name: &str, depth: usize) -> Option<std::path::PathBuf> {
    if depth == 0 {
        return None;
    }
    if root.join(exe_name).is_file() {
        return Some(root.join(exe_name));
    }
    let entries = std::fs::read_dir(root).ok()?;
    let mut dirs = Vec::new();
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
        if is_dir {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            // Skip noisy system trees.
            if matches!(
                name.as_str(),
                "windows"
                    | "winsxs"
                    | "system32"
                    | "node_modules"
                    | "$recycle.bin"
                    | "temp"
                    | "proc"
                    | "sys"
                    | "dev"
                    | "run"
                    | "snap"
                    | "cache"
            ) {
                continue;
            }
            if path.join(exe_name).is_file() {
                return Some(path.join(exe_name));
            }
            dirs.push(path);
        }
    }
    for dir in dirs {
        if let Some(found) = find_file(&dir, exe_name, depth - 1) {
            return Some(found);
        }
    }
    None
}

fn reveal(params: &Value) -> Result<Value, String> {
    let platform = platform(params)?;
    let target = match params.get("account").and_then(Value::as_str) {
        Some(name) if !name.is_empty() => {
            if platform.is_profile_mode() {
                let root = engine::expand(&platform.profile_root(), Some(platform));
                std::path::PathBuf::from(root).join(engine::account_id(platform, name))
            } else {
                engine::account_dir(platform, name)
            }
        }
        _ => engine::platform_dir(platform),
    };
    if !target.exists() {
        return Err("That folder does not exist yet.".into());
    }
    open_in_shell(&target)?;
    Ok(json!({ "ok": true }))
}

fn log() -> Value {
    json!(engine::recent_log(200))
}

fn open_data() -> Result<Value, String> {
    let path = config::data_root();
    std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
    open_in_shell(&path)?;
    Ok(json!({ "ok": true }))
}

fn open_log() -> Result<Value, String> {
    let path = config::log_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if !path.exists() {
        let _ = std::fs::write(&path, "");
    }
    open_document(&path)?;
    Ok(json!({ "ok": true }))
}

fn quit() -> Value {
    std::process::exit(0);
}

// ---------------------------------------------------------------------------
// entry point
// ---------------------------------------------------------------------------
pub fn dispatch(method: &str, params: &Value) -> Result<Value, String> {
    match method {
        "bootstrap" => Ok(json!({
            "platforms": platforms(),
            "prefs": prefs_payload(),
            "autostart": autostart_enabled(),
            "version": env!("CARGO_PKG_VERSION"),
            "riotSupported": cfg!(windows),
            "logo": crate::assets::logo_data_uri(),
            "mark": crate::assets::mark_data_uri(),
            "wordmark": crate::assets::wordmark_data_uri(),
            "dataRoot": config::data_root().display().to_string(),
            "logPath": config::log_path().display().to_string(),
        })),
        "platforms" => Ok(platforms()),
        "accounts" => accounts(params),
        "switch" => switch(params),
        "add" => add(params),
        "prepare_login" => prepare_login(params),
        "delete" => delete(params),
        "restore" => restore(params),
        "rename" => rename(params),
        "reorder" => reorder(params),
        "session_export" => session_export(params),
        "session_pick" => session_pick(),
        "session_inspect" => session_inspect(params),
        "session_import" => session_import(params),
        "notes" => notes(params),
        "artwork_pick" => artwork_pick(),
        "artwork_set" => artwork_set(params),
        "artwork_clear" => artwork_clear(params),
        "valorant_status" => valorant_status(),
        "riot_live_account" => riot_live_account(params),
        "valorant_card" => valorant_card(params),
        "riot_profile" => riot_profile(params),
        "profile" => profile_get(params),
        "folder" => folder(params),
        "detect" => auto_detect(params),
        "reveal" => reveal(params),
        "prefs" => set_prefs(params),
        "backup_check" => backup_run(false),
        "backup_now" => backup_run(true),
        "backup_folder_pick" => backup_folder_pick(),
        "backup_open" => backup_open(),
        "autostart" => autostart(params),
        "log" => Ok(log()),
        "open_data" => open_data(),
        "open_log" => open_log(),
        "quit" => Ok(quit()),
        other => Err(format!("Unknown method: {other}")),
    }
}

