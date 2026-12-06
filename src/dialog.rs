// Copyright (C) 2026 Nexulon Corp. All rights reserved.
// See LICENSE for the terms.

//! Native file pickers.
//!
//! The app deliberately carries no UI toolkit beyond the WebView, so the common
//! Windows dialogs are called directly. They are blocking calls and therefore
//! only ever run on the IPC worker thread, never on the window thread.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

#[repr(C)]
struct OpenFileNameW {
    l_struct_size: u32,
    hwnd_owner: *mut std::ffi::c_void,
    h_instance: *mut std::ffi::c_void,
    lpstr_filter: *const u16,
    lpstr_custom_filter: *mut u16,
    n_max_cust_filter: u32,
    n_filter_index: u32,
    lpstr_file: *mut u16,
    n_max_file: u32,
    lpstr_file_title: *mut u16,
    n_max_file_title: u32,
    lpstr_initial_dir: *const u16,
    lpstr_title: *const u16,
    flags: u32,
    n_file_offset: u16,
    n_file_extension: u16,
    lpstr_def_ext: *const u16,
    l_cust_data: isize,
    lpfn_hook: *mut std::ffi::c_void,
    lp_template_name: *const u16,
    pv_reserved: *mut std::ffi::c_void,
    dw_reserved: u32,
    flags_ex: u32,
}

#[repr(C)]
struct BrowseInfoW {
    hwnd_owner: *mut std::ffi::c_void,
    pidl_root: *mut std::ffi::c_void,
    display_name: *mut u16,
    title: *const u16,
    flags: u32,
    callback: *mut std::ffi::c_void,
    callback_data: isize,
    image: i32,
}

#[link(name = "comdlg32")]
unsafe extern "system" {
    fn GetOpenFileNameW(dialog: *mut OpenFileNameW) -> i32;
    fn GetSaveFileNameW(dialog: *mut OpenFileNameW) -> i32;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHBrowseForFolderW(info: *mut BrowseInfoW) -> *mut std::ffi::c_void;
    fn SHGetPathFromIDListW(pidl: *const std::ffi::c_void, path: *mut u16) -> i32;
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: *mut std::ffi::c_void, mode: u32) -> i32;
    fn CoUninitialize();
    fn CoTaskMemFree(pointer: *mut std::ffi::c_void);
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn filter_wide(description: &str) -> Vec<u16> {
    description.encode_utf16().collect()
}

const OFN_OVERWRITEPROMPT: u32 = 0x0000_0002;
const OFN_ALLOWMULTISELECT: u32 = 0x0000_0200;
const OFN_FILEMUSTEXIST: u32 = 0x0000_1000;
const OFN_PATHMUSTEXIST: u32 = 0x0000_0800;
const OFN_NOCHANGEDIR: u32 = 0x0000_0008;
const OFN_EXPLORER: u32 = 0x0008_0000;

fn empty_dialog() -> OpenFileNameW {
    OpenFileNameW {
        l_struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
        hwnd_owner: std::ptr::null_mut(),
        h_instance: std::ptr::null_mut(),
        lpstr_filter: std::ptr::null(),
        lpstr_custom_filter: std::ptr::null_mut(),
        n_max_cust_filter: 0,
        n_filter_index: 1,
        lpstr_file: std::ptr::null_mut(),
        n_max_file: 0,
        lpstr_file_title: std::ptr::null_mut(),
        n_max_file_title: 0,
        lpstr_initial_dir: std::ptr::null(),
        lpstr_title: std::ptr::null(),
        flags: 0,
        n_file_offset: 0,
        n_file_extension: 0,
        lpstr_def_ext: std::ptr::null(),
        l_cust_data: 0,
        lpfn_hook: std::ptr::null_mut(),
        lp_template_name: std::ptr::null(),
        pv_reserved: std::ptr::null_mut(),
        dw_reserved: 0,
        flags_ex: 0,
    }
}

fn chosen_path(buffer: &[u16]) -> Option<PathBuf> {
    let length = buffer.iter().position(|value| *value == 0).unwrap_or(0);
    if length == 0 {
        return None;
    }
    Some(PathBuf::from(OsString::from_wide(&buffer[..length])))
}

/// A multi-select dialog stores the folder first, then each chosen file name,
/// each NUL-terminated. A single selection stores one complete path instead.
fn chosen_paths(buffer: &[u16]) -> Vec<PathBuf> {
    let mut parts: Vec<OsString> = Vec::new();
    let mut start = 0usize;
    for (index, value) in buffer.iter().enumerate() {
        if *value != 0 {
            continue;
        }
        if index == start {
            break;
        }
        parts.push(OsString::from_wide(&buffer[start..index]));
        start = index + 1;
    }
    if parts.is_empty() {
        return Vec::new();
    }
    if parts.len() == 1 {
        return vec![PathBuf::from(parts.remove(0))];
    }
    let folder = PathBuf::from(&parts[0]);
    if folder.is_dir() {
        parts
            .into_iter()
            .skip(1)
            .map(|name| folder.join(name))
            .collect()
    } else {
        parts.into_iter().map(PathBuf::from).collect()
    }
}

/// Show the picker and return the chosen image, or `None` if it was cancelled.
pub fn pick_image() -> Option<PathBuf> {
    let filter = filter_wide(
        "Pictures\0*.png;*.jpg;*.jpeg;*.webp;*.gif;*.bmp\0All files\0*.*\0\0",
    );
    let title = wide("Choose a picture");
    let mut buffer = vec![0u16; 32_768];

    let mut dialog = empty_dialog();
    dialog.lpstr_filter = filter.as_ptr();
    dialog.lpstr_file = buffer.as_mut_ptr();
    dialog.n_max_file = buffer.len() as u32;
    dialog.lpstr_title = title.as_ptr();
    dialog.flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER;

    let chosen = unsafe { GetOpenFileNameW(&mut dialog) };
    if chosen == 0 {
        return None;
    }
    chosen_path(&buffer)
}

/// Pick one or more Nexulon session packages to import.
pub fn pick_sessions() -> Option<Vec<PathBuf>> {
    let filter = filter_wide(
        "Nexulon sessions (*.nexulon)\0*.nexulon\0All files\0*.*\0\0",
    );
    let title = wide("Import sessions");
    let mut buffer = vec![0u16; 65_536];

    let mut dialog = empty_dialog();
    dialog.lpstr_filter = filter.as_ptr();
    dialog.lpstr_file = buffer.as_mut_ptr();
    dialog.n_max_file = buffer.len() as u32;
    dialog.lpstr_title = title.as_ptr();
    dialog.flags = OFN_ALLOWMULTISELECT
        | OFN_FILEMUSTEXIST
        | OFN_PATHMUSTEXIST
        | OFN_NOCHANGEDIR
        | OFN_EXPLORER;

    let chosen = unsafe { GetOpenFileNameW(&mut dialog) };
    if chosen == 0 {
        return None;
    }
    let paths = chosen_paths(&buffer);
    if paths.is_empty() { None } else { Some(paths) }
}

/// Pick where to save a session package. The suggested name is pre-filled so
/// the native dialog already points at a useful file name.
pub fn save_session(default_name: &str) -> Option<PathBuf> {
    let filter = filter_wide(
        "Nexulon sessions (*.nexulon)\0*.nexulon\0\0",
    );
    let title = wide("Export sessions");
    let extension = wide("nexulon");
    let mut buffer = vec![0u16; 32_768];

    let suggested: Vec<u16> = default_name
        .encode_utf16()
        .take(buffer.len().saturating_sub(1))
        .collect();
    for (slot, value) in buffer.iter_mut().zip(suggested.iter()) {
        *slot = *value;
    }

    let mut dialog = empty_dialog();
    dialog.lpstr_filter = filter.as_ptr();
    dialog.lpstr_file = buffer.as_mut_ptr();
    dialog.n_max_file = buffer.len() as u32;
    dialog.lpstr_title = title.as_ptr();
    dialog.lpstr_def_ext = extension.as_ptr();
    dialog.flags = OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER;

    let chosen = unsafe { GetSaveFileNameW(&mut dialog) };
    if chosen == 0 {
        return None;
    }
    chosen_path(&buffer)
}

/// Pick a folder for automatic backups. The shell folder browser is the only
/// common dialog that returns a directory rather than a file.
pub fn pick_folder() -> Option<PathBuf> {
    const BIF_RETURNONLYFSDIRS: u32 = 0x0000_0001;
    const BIF_EDITBOX: u32 = 0x0000_0010;
    const BIF_NEWDIALOGSTYLE: u32 = 0x0000_0040;
    const COINIT_APARTMENTTHREADED: u32 = 0x2;

    let title = wide("Choose a backup folder");
    let initialized = unsafe { CoInitializeEx(std::ptr::null_mut(), COINIT_APARTMENTTHREADED) } >= 0;
    let mut info = BrowseInfoW {
        hwnd_owner: std::ptr::null_mut(),
        pidl_root: std::ptr::null_mut(),
        display_name: std::ptr::null_mut(),
        title: title.as_ptr(),
        flags: BIF_RETURNONLYFSDIRS | BIF_EDITBOX | BIF_NEWDIALOGSTYLE,
        callback: std::ptr::null_mut(),
        callback_data: 0,
        image: 0,
    };
    let pidl = unsafe { SHBrowseForFolderW(&mut info) };
    let mut buffer = vec![0u16; 32_768];
    let valid = !pidl.is_null()
        && unsafe { SHGetPathFromIDListW(pidl, buffer.as_mut_ptr()) } != 0;
    if !pidl.is_null() {
        unsafe { CoTaskMemFree(pidl) };
    }
    if initialized {
        unsafe { CoUninitialize() };
    }
    if !valid {
        return None;
    }
    chosen_path(&buffer)
}
