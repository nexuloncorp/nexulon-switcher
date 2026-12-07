// Copyright (C) 2026 Nexulon Corp. All rights reserved.
// See LICENSE for the terms.

//! Native file pickers for Linux and macOS.
//!
//! On Linux the `xdg-portal` backend talks to the desktop's file chooser over
//! D-Bus, so the app does not need to spin up GTK on the IPC worker thread.
//! macOS uses the system `NSOpenPanel` / `NSSavePanel` through the same rfd
//! surface. Blocking calls are used because every caller already runs off the
//! window thread.

use std::path::PathBuf;

pub fn pick_image() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Choose a picture")
        .add_filter("Pictures", &["png", "jpg", "jpeg", "webp", "gif", "bmp"])
        .add_filter("All files", &["*"])
        .pick_file()
}

/// Pick one or more Nexulon session packages to import.
pub fn pick_sessions() -> Option<Vec<PathBuf>> {
    rfd::FileDialog::new()
        .set_title("Import sessions")
        .add_filter("Nexulon sessions", &["nexulon"])
        .pick_files()
}

/// Pick where to save a session package. The suggested name is pre-filled so
/// the native dialog already points at a useful file name.
pub fn save_session(default_name: &str) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Export sessions")
        .add_filter("Nexulon sessions", &["nexulon"])
        .set_file_name(default_name)
        .save_file()
}

/// Pick a folder for automatic backups.
pub fn pick_folder() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Choose a backup folder")
        .pick_folder()
}
