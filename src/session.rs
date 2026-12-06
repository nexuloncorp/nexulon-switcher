// Copyright (C) 2026 Nexulon Corp. All rights reserved.
// See LICENSE for the terms.

//! Portable session packages.
//!
//! A package is a plain, uncompressed ZIP file with a small `nexulon.json`
//! manifest and the saved account folders under `files/<platform>/<account>/`.
//! Store-only ZIP keeps the feature dependency-free; the sessions themselves
//! are already compact files, and an uncompressed container avoids pulling a
//! DEFLATE implementation into the executable.
//!
//! Packages carry saved logins, so import never overwrites an account unless
//! the caller explicitly asks for it.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Cursor, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::config;
use crate::engine;
use crate::platforms::{Book, Platform};

const MANIFEST: &str = "nexulon.json";
const FORMAT: &str = "nexulon-sessions";
const VERSION: u64 = 1;
const MAX_ENTRIES: usize = 60_000;
const MAX_ENTRY_SIZE: u64 = 4 * 1024 * 1024 * 1024 - 1;
const MAX_MANIFEST_SIZE: u64 = 16 * 1024 * 1024;
const MAX_CENTRAL_SIZE: u64 = 64 * 1024 * 1024;

#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    #[serde(default)]
    format: String,
    #[serde(default)]
    version: u64,
    #[serde(default)]
    created_at: u64,
    #[serde(default)]
    scope: String,
    #[serde(default)]
    platforms: Vec<ManifestPlatform>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct ManifestPlatform {
    #[serde(default)]
    name: String,
    #[serde(default)]
    accounts: Vec<ManifestAccount>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct ManifestAccount {
    #[serde(default)]
    name: String,
    #[serde(default)]
    id: String,
    #[serde(default)]
    notes: String,
    #[serde(default)]
    artwork: HashMap<String, String>,
}

// ---------------------------------------------------------------------------
// checksums
// ---------------------------------------------------------------------------
fn crc_table() -> &'static [u32; 256] {
    static TABLE: OnceLock<[u32; 256]> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = [0u32; 256];
        for (index, slot) in table.iter_mut().enumerate() {
            let mut value = index as u32;
            for _ in 0..8 {
                value = if value & 1 != 0 {
                    0xedb8_8320 ^ (value >> 1)
                } else {
                    value >> 1
                };
            }
            *slot = value;
        }
        table
    })
}

fn crc32_update(mut crc: u32, data: &[u8]) -> u32 {
    let table = crc_table();
    for byte in data {
        crc = table[((crc ^ u32::from(*byte)) & 0xff) as usize] ^ (crc >> 8);
    }
    crc
}

// ---------------------------------------------------------------------------
// small ZIP writer (store method only)
// ---------------------------------------------------------------------------
struct CentralEntry {
    name: String,
    crc: u32,
    size: u32,
    offset: u32,
    time: u16,
    date: u16,
}

struct ZipWriter {
    out: BufWriter<File>,
    central: Vec<CentralEntry>,
    names: HashSet<String>,
    offset: u64,
}

impl ZipWriter {
    fn create(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let file = File::create(path).map_err(|error| error.to_string())?;
        Ok(Self {
            out: BufWriter::new(file),
            central: Vec::new(),
            names: HashSet::new(),
            offset: 0,
        })
    }

    fn add_bytes(&mut self, name: &str, bytes: &[u8]) -> Result<(), String> {
        let mut cursor = Cursor::new(bytes);
        self.add_reader(name, &mut cursor)
    }

    fn add_file(&mut self, name: &str, path: &Path) -> Result<(), String> {
        let file = File::open(path).map_err(|error| error.to_string())?;
        let mut reader = BufReader::new(file);
        self.add_reader(name, &mut reader)
    }

    fn add_reader<R: Read>(&mut self, name: &str, reader: &mut R) -> Result<(), String> {
        if self.names.contains(name) {
            return Err(format!("Two files want the same package path: {name}"));
        }
        if self.central.len() >= MAX_ENTRIES {
            return Err("This folder has too many files for one package.".into());
        }
        let name_bytes = name.as_bytes();
        if name_bytes.len() > u16::MAX as usize {
            return Err("A package file name is too long.".into());
        }
        let offset = self.offset;
        if offset > u32::MAX as u64 - 64 {
            return Err("The package would be larger than 4 GB.".into());
        }
        let (time, date) = dos_timestamp();

        let mut header = [0u8; 30];
        header[0..4].copy_from_slice(&0x0403_4b50u32.to_le_bytes());
        header[4..6].copy_from_slice(&20u16.to_le_bytes());
        header[6..8].copy_from_slice(&0x0800u16.to_le_bytes()); // names are UTF-8
        header[8..10].copy_from_slice(&0u16.to_le_bytes());
        header[10..12].copy_from_slice(&time.to_le_bytes());
        header[12..14].copy_from_slice(&date.to_le_bytes());
        header[26..28].copy_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        self.out
            .write_all(&header)
            .map_err(|error| error.to_string())?;
        self.out
            .write_all(name_bytes)
            .map_err(|error| error.to_string())?;
        self.offset += 30 + name_bytes.len() as u64;

        let mut crc = 0xffff_ffffu32;
        let mut size = 0u64;
        let mut buffer = [0u8; 64 * 1024];
        loop {
            let read = reader.read(&mut buffer).map_err(|error| error.to_string())?;
            if read == 0 {
                break;
            }
            size += read as u64;
            if size > MAX_ENTRY_SIZE {
                return Err("A session file is larger than 4 GB.".into());
            }
            crc = crc32_update(crc, &buffer[..read]);
            self.out
                .write_all(&buffer[..read])
                .map_err(|error| error.to_string())?;
            self.offset += read as u64;
        }
        let crc = crc ^ 0xffff_ffff;
        let end = self.offset;

        // The checksum is only known after streaming the file, so patch the
        // three fields the local header reserved for it.
        self.out
            .seek(SeekFrom::Start(offset + 14))
            .map_err(|error| error.to_string())?;
        self.out
            .write_all(&crc.to_le_bytes())
            .map_err(|error| error.to_string())?;
        self.out
            .write_all(&(size as u32).to_le_bytes())
            .map_err(|error| error.to_string())?;
        self.out
            .write_all(&(size as u32).to_le_bytes())
            .map_err(|error| error.to_string())?;
        self.out
            .seek(SeekFrom::Start(end))
            .map_err(|error| error.to_string())?;

        self.names.insert(name.to_string());
        self.central.push(CentralEntry {
            name: name.to_string(),
            crc,
            size: size as u32,
            offset: offset as u32,
            time,
            date,
        });
        Ok(())
    }

    fn finish(mut self) -> Result<(), String> {
        let central_start = self.offset;
        for entry in &self.central {
            let name = entry.name.as_bytes();
            let mut header = [0u8; 46];
            header[0..4].copy_from_slice(&0x0201_4b50u32.to_le_bytes());
            header[4..6].copy_from_slice(&20u16.to_le_bytes());
            header[6..8].copy_from_slice(&20u16.to_le_bytes());
            header[8..10].copy_from_slice(&0x0800u16.to_le_bytes());
            header[10..12].copy_from_slice(&0u16.to_le_bytes());
            header[12..14].copy_from_slice(&entry.time.to_le_bytes());
            header[14..16].copy_from_slice(&entry.date.to_le_bytes());
            header[16..20].copy_from_slice(&entry.crc.to_le_bytes());
            header[20..24].copy_from_slice(&entry.size.to_le_bytes());
            header[24..28].copy_from_slice(&entry.size.to_le_bytes());
            header[28..30].copy_from_slice(&(name.len() as u16).to_le_bytes());
            header[42..46].copy_from_slice(&entry.offset.to_le_bytes());
            self.out
                .write_all(&header)
                .map_err(|error| error.to_string())?;
            self.out
                .write_all(name)
                .map_err(|error| error.to_string())?;
        }
        let central_end = self
            .out
            .stream_position()
            .map_err(|error| error.to_string())?;
        let central_size = central_end - central_start;
        if central_start > u32::MAX as u64 || central_size > u32::MAX as u64 {
            return Err("The package would be larger than 4 GB.".into());
        }

        let mut end = [0u8; 22];
        end[0..4].copy_from_slice(&0x0605_4b50u32.to_le_bytes());
        end[8..10].copy_from_slice(&(self.central.len() as u16).to_le_bytes());
        end[10..12].copy_from_slice(&(self.central.len() as u16).to_le_bytes());
        end[12..16].copy_from_slice(&(central_size as u32).to_le_bytes());
        end[16..20].copy_from_slice(&(central_start as u32).to_le_bytes());
        self.out
            .write_all(&end)
            .map_err(|error| error.to_string())?;
        self.out.flush().map_err(|error| error.to_string())
    }
}

fn dos_timestamp() -> (u16, u16) {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let days = (seconds / 86_400) as i64;
    let remainder = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    let time = (((remainder / 3600) as u16) << 11)
        | ((((remainder % 3600) / 60) as u16) << 5)
        | ((remainder % 60) as u16 / 2);
    let year = year.clamp(1980, 2107) as u16;
    let date = ((year - 1980) << 9) | ((month as u16) << 5) | day as u16;
    (time, date)
}

/// Howard Hinnant's civil-from-days conversion, kept local so the exporter has
/// no date/time dependency.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let days = days + 719_468;
    let era = if days >= 0 { days } else { days - 146_096 } / 146_097;
    let day_of_era = (days - era * 146_097) as u64;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era as i64 + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_part = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_part + 2) / 5 + 1) as u32;
    let month = if month_part < 10 {
        month_part + 3
    } else {
        month_part - 9
    } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

// ---------------------------------------------------------------------------
// small ZIP reader (store method only)
// ---------------------------------------------------------------------------
#[derive(Clone)]
struct ZipEntry {
    name: String,
    crc: u32,
    size: u64,
    local_offset: u64,
}

struct ZipReader {
    path: PathBuf,
    entries: HashMap<String, ZipEntry>,
}

impl ZipReader {
    fn open(path: &Path) -> Result<Self, String> {
        let file_size = fs::metadata(path)
            .map_err(|error| error.to_string())?
            .len();
        if file_size < 22 {
            return Err("That file is not a Nexulon session package.".into());
        }
        let mut file = File::open(path).map_err(|error| error.to_string())?;
        let tail_length = file_size.min(65_557) as usize;
        let mut tail = vec![0u8; tail_length];
        file.seek(SeekFrom::Start(file_size - tail_length as u64))
            .map_err(|error| error.to_string())?;
        file.read_exact(&mut tail)
            .map_err(|error| error.to_string())?;

        let mut end = None;
        for index in (0..=tail.len().saturating_sub(22)).rev() {
            if u32_at(&tail, index) == Some(0x0605_4b50) {
                let comment = u16_at(&tail, index + 20).unwrap_or(0) as usize;
                if index + 22 + comment <= tail.len() {
                    end = Some(index);
                    break;
                }
            }
        }
        let Some(end) = end else {
            return Err("That file is not a Nexulon session package.".into());
        };
        let disk = u16_at(&tail, end + 4).unwrap_or(1);
        let central_disk = u16_at(&tail, end + 6).unwrap_or(1);
        let disk_entries = u16_at(&tail, end + 8).unwrap_or(0);
        let total_entries = u16_at(&tail, end + 10).unwrap_or(0);
        let central_size = u32_at(&tail, end + 12).unwrap_or(u32::MAX) as u64;
        let central_offset = u32_at(&tail, end + 16).unwrap_or(u32::MAX) as u64;
        if disk != 0 || central_disk != 0 || disk_entries != total_entries {
            return Err("Multi-disk ZIP packages are not supported.".into());
        }
        if total_entries == u16::MAX
            || central_size == u32::MAX as u64
            || central_offset == u32::MAX as u64
        {
            return Err("ZIP64 packages are not supported.".into());
        }
        if central_offset + central_size > file_size {
            return Err("The session package is damaged.".into());
        }
        if central_size > MAX_CENTRAL_SIZE {
            return Err("The session package's file list is too large.".into());
        }

        let mut central = vec![0u8; central_size as usize];
        file.seek(SeekFrom::Start(central_offset))
            .map_err(|error| error.to_string())?;
        file.read_exact(&mut central)
            .map_err(|error| error.to_string())?;

        let mut entries = HashMap::new();
        let mut cursor = 0usize;
        for _ in 0..total_entries {
            if u32_at(&central, cursor) != Some(0x0201_4b50) {
                return Err("The session package is damaged.".into());
            }
            let flags = u16_at(&central, cursor + 8).unwrap_or(0);
            let method = u16_at(&central, cursor + 10).unwrap_or(0);
            let crc = u32_at(&central, cursor + 16).unwrap_or(0);
            let compressed = u32_at(&central, cursor + 20).unwrap_or(0) as u64;
            let size = u32_at(&central, cursor + 24).unwrap_or(0) as u64;
            let name_length = u16_at(&central, cursor + 28).unwrap_or(0) as usize;
            let extra_length = u16_at(&central, cursor + 30).unwrap_or(0) as usize;
            let comment_length = u16_at(&central, cursor + 32).unwrap_or(0) as usize;
            let local_offset = u32_at(&central, cursor + 42).unwrap_or(0) as u64;
            let name_start = cursor + 46;
            let name_end = name_start + name_length;
            if name_end > central.len() {
                return Err("The session package is damaged.".into());
            }
            if flags & 1 != 0 {
                return Err("Encrypted ZIP packages are not supported.".into());
            }
            if method != 0 {
                return Err("Compressed ZIP packages are not supported.".into());
            }
            if compressed != size {
                return Err("The session package is damaged.".into());
            }
            let name = String::from_utf8(central[name_start..name_end].to_vec())
                .map_err(|_| "The session package has a non-UTF-8 file name.".to_string())?;
            if name.is_empty() || name.len() > 4_096 {
                return Err("The session package has an invalid file name.".into());
            }
            if entries.contains_key(&name) {
                return Err("The session package contains the same file twice.".into());
            }
            entries.insert(
                name.clone(),
                ZipEntry {
                    name,
                    crc,
                    size,
                    local_offset,
                },
            );
            cursor = name_end + extra_length + comment_length;
            if cursor > central.len() {
                return Err("The session package is damaged.".into());
            }
        }

        Ok(Self {
            path: path.to_path_buf(),
            entries,
        })
    }

    fn data_start(&self, entry: &ZipEntry) -> Result<u64, String> {
        let mut file = File::open(&self.path).map_err(|error| error.to_string())?;
        let mut header = [0u8; 30];
        file.seek(SeekFrom::Start(entry.local_offset))
            .map_err(|error| error.to_string())?;
        file.read_exact(&mut header)
            .map_err(|_| "The session package is damaged.".to_string())?;
        if u32_at(&header, 0) != Some(0x0403_4b50) {
            return Err("The session package is damaged.".into());
        }
        let name_length = u16_at(&header, 26).unwrap_or(0) as u64;
        let extra_length = u16_at(&header, 28).unwrap_or(0) as u64;
        entry
            .local_offset
            .checked_add(30 + name_length + extra_length)
            .ok_or_else(|| "The session package is damaged.".to_string())
    }

    fn read(&self, entry: &ZipEntry, limit: u64) -> Result<Vec<u8>, String> {
        if entry.size > limit {
            return Err("A file in the session package is unexpectedly large.".into());
        }
        let mut file = File::open(&self.path).map_err(|error| error.to_string())?;
        file.seek(SeekFrom::Start(self.data_start(entry)?))
            .map_err(|error| error.to_string())?;
        let mut bytes = vec![0u8; entry.size as usize];
        file.read_exact(&mut bytes)
            .map_err(|_| "The session package is damaged.".to_string())?;
        let crc = crc32_update(0xffff_ffff, &bytes) ^ 0xffff_ffff;
        if crc != entry.crc {
            return Err("A file in the session package failed its integrity check.".into());
        }
        Ok(bytes)
    }

    /// Stream every entry back through the checksum without holding it in
    /// memory. Used to verify an export before it replaces the previous file.
    fn verify_all(&self) -> Result<(), String> {
        let mut file = File::open(&self.path).map_err(|error| error.to_string())?;
        let mut buffer = [0u8; 64 * 1024];
        for entry in self.entries.values() {
            file.seek(SeekFrom::Start(self.data_start(entry)?))
                .map_err(|error| error.to_string())?;
            let mut remaining = entry.size;
            let mut crc = 0xffff_ffffu32;
            while remaining > 0 {
                let wanted = remaining.min(buffer.len() as u64) as usize;
                file.read_exact(&mut buffer[..wanted])
                    .map_err(|_| "The session package is damaged.".to_string())?;
                crc = crc32_update(crc, &buffer[..wanted]);
                remaining -= wanted as u64;
            }
            if (crc ^ 0xffff_ffff) != entry.crc {
                return Err("A file in the session package failed its integrity check.".into());
            }
        }
        Ok(())
    }

    fn extract(&self, entry: &ZipEntry, target: &Path) -> Result<(), String> {
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let mut file = File::open(&self.path).map_err(|error| error.to_string())?;
        file.seek(SeekFrom::Start(self.data_start(entry)?))
            .map_err(|error| error.to_string())?;
        let mut out = BufWriter::new(File::create(target).map_err(|error| error.to_string())?);
        let mut remaining = entry.size;
        let mut crc = 0xffff_ffffu32;
        let mut buffer = [0u8; 64 * 1024];
        while remaining > 0 {
            let wanted = remaining.min(buffer.len() as u64) as usize;
            file.read_exact(&mut buffer[..wanted])
                .map_err(|_| "The session package is damaged.".to_string())?;
            crc = crc32_update(crc, &buffer[..wanted]);
            out.write_all(&buffer[..wanted])
                .map_err(|error| error.to_string())?;
            remaining -= wanted as u64;
        }
        out.flush().map_err(|error| error.to_string())?;
        if (crc ^ 0xffff_ffff) != entry.crc {
            let _ = fs::remove_file(target);
            return Err("A file in the session package failed its integrity check.".into());
        }
        Ok(())
    }

    fn manifest(&self) -> Result<Manifest, String> {
        let entry = self
            .entries
            .get(MANIFEST)
            .ok_or_else(|| "That file is not a Nexulon session package.".to_string())?;
        let bytes = self.read(entry, MAX_MANIFEST_SIZE)?;
        let manifest: Manifest = serde_json::from_slice(&bytes)
            .map_err(|_| "The session package manifest is not valid.".to_string())?;
        if manifest.format != FORMAT {
            return Err("That file is not a Nexulon session package.".into());
        }
        if manifest.version == 0 || manifest.version > VERSION {
            return Err("This session package was made by a newer version.".into());
        }
        if manifest.platforms.len() > 500 {
            return Err("The session package has too many platforms.".into());
        }
        Ok(manifest)
    }
}

fn u16_at(bytes: &[u8], index: usize) -> Option<u16> {
    let slice = bytes.get(index..index + 2)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn u32_at(bytes: &[u8], index: usize) -> Option<u32> {
    let slice = bytes.get(index..index + 4)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

// ---------------------------------------------------------------------------
// export
// ---------------------------------------------------------------------------
pub fn export(
    book: &Book,
    platform: Option<&Platform>,
    accounts: Option<&[String]>,
    target: &Path,
) -> Result<Value, String> {
    let requested: Vec<String> = accounts
        .unwrap_or(&[])
        .iter()
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
        .collect();
    let has_request = accounts.is_some();
    if has_request && requested.is_empty() {
        return Err("Choose at least one account to export.".into());
    }
    let mut selected: Vec<(&Platform, Vec<String>)> = Vec::new();
    if let Some(platform) = platform {
        if platform.is_profile_mode() {
            return Err(format!(
                "{} switches browser profiles, so it has no session files to export.",
                platform.name
            ));
        }
        let names = engine::list_accounts(platform);
        if names.is_empty() {
            return Err(format!("{} has no saved accounts to export.", platform.name));
        }
        let names = if has_request {
            let mut chosen: Vec<String> = Vec::new();
            let mut seen: HashSet<String> = HashSet::new();
            for account in &requested {
                if !names.iter().any(|name| name == account) {
                    return Err(format!("No account named {account:?} was found."));
                }
                if seen.insert(account.to_lowercase()) {
                    chosen.push(account.clone());
                }
            }
            chosen
        } else {
            names
        };
        selected.push((platform, names));
    } else {
        if has_request {
            return Err("Choose a platform before exporting selected accounts.".into());
        }
        for platform in book.all() {
            if platform.is_profile_mode() {
                continue;
            }
            let names = engine::list_accounts(platform);
            if !names.is_empty() {
                selected.push((platform, names));
            }
        }
        selected.sort_by_key(|entry| entry.0.name.to_ascii_lowercase());
        if selected.is_empty() {
            return Err("There are no saved sessions to export yet.".into());
        }
    }

    let scope = if platform.is_none() {
        "all"
    } else if has_request {
        if selected.first().map(|(_, names)| names.len()).unwrap_or(0) == 1 {
            "account"
        } else {
            "selection"
        }
    } else {
        "platform"
    };
    write_selected(&selected, target, scope)
}

/// Write an already chosen set of platforms and accounts. Import uses this to
/// create a safety snapshot of just the accounts it is about to replace.
fn write_selected(
    selected: &[(&Platform, Vec<String>)],
    target: &Path,
    scope: &str,
) -> Result<Value, String> {
    let mut manifest = Manifest {
        format: FORMAT.to_string(),
        version: VERSION,
        created_at: now_seconds(),
        scope: scope.to_string(),
        platforms: Vec::new(),
    };

    // Build beside the destination first. A failed export must not destroy a
    // previous package the user chose to replace.
    let file_name = target
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "sessions.nexulon".into());
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let temporary = target.with_file_name(format!(
        ".{file_name}.{}.{stamp}.part",
        std::process::id()
    ));
    let backup = target.with_file_name(format!(
        ".{file_name}.{}.{stamp}.bak",
        std::process::id()
    ));
    let _ = fs::remove_file(&temporary);
    let _ = fs::remove_file(&backup);
    let mut writer = ZipWriter::create(&temporary)?;
    let mut total = 0usize;
    let result = (|| -> Result<(), String> {
        for (platform_index, (source_platform, names)) in selected.iter().enumerate() {
            let mut platform_entry = ManifestPlatform {
                name: source_platform.name.clone(),
                accounts: Vec::new(),
            };
            for (account_index, name) in names.iter().enumerate() {
                let folder = engine::account_dir(source_platform, name);
                let files = collect_files(&folder)?;
                let prefix = format!("files/{platform_index}/{account_index}");
                let mut manifest_account = ManifestAccount {
                    name: name.clone(),
                    id: engine::account_id(source_platform, name),
                    notes: engine::notes_for(source_platform, name),
                    artwork: HashMap::new(),
                };

                for file in &files {
                    let relative = relative_path(&folder, file);
                    writer.add_file(&format!("{prefix}/{relative}"), file)?;
                }

                let (avatar, cover) = engine::artwork(source_platform, name);
                for (kind, picture) in [("avatar", avatar), ("cover", cover)] {
                    let Some(picture) = picture else { continue };
                    let extension = picture
                        .extension()
                        .and_then(|value| value.to_str())
                        .unwrap_or_default()
                        .to_ascii_lowercase();
                    if extension.is_empty() {
                        continue;
                    }
                    writer.add_file(
                        &format!("artwork/{platform_index}/{account_index}/{kind}.{extension}"),
                        &picture,
                    )?;
                    manifest_account.artwork.insert(kind.to_string(), extension);
                }

                platform_entry.accounts.push(manifest_account);
                total += 1;
            }
            manifest.platforms.push(platform_entry);
        }
        let text = serde_json::to_vec_pretty(&manifest).map_err(|error| error.to_string())?;
        writer.add_bytes(MANIFEST, &text)?;
        writer.finish()?;
        Ok(())
    })();

    if let Err(error) = result {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    // Re-open the finished package before reporting success. This catches a
    // truncated write or a bad checksum while the previous package is still
    // untouched, instead of handing the user an archive that fails on import.
    let verified = (|| -> Result<(), String> {
        let reader = ZipReader::open(&temporary)?;
        reader.manifest()?;
        reader.verify_all()?;
        Ok(())
    })();
    if let Err(error) = verified {
        let _ = fs::remove_file(&temporary);
        return Err(format!("The exported package failed verification: {error}"));
    }
    // Swap the finished package into place through a backup. If the second
    // rename fails (a lock or a full disk), the previous package is restored
    // instead of being deleted outright.
    let had_target = target.is_file();
    if had_target
        && let Err(error) = fs::rename(target, &backup)
    {
        let _ = fs::remove_file(&temporary);
        return Err(format!("Could not replace the existing package: {error}"));
    }
    if let Err(error) = fs::rename(&temporary, target) {
        let _ = fs::remove_file(&temporary);
        if had_target {
            let _ = fs::rename(&backup, target);
        }
        return Err(format!("Could not finish the package: {error}"));
    }
    if had_target {
        let _ = fs::remove_file(&backup);
    }
    let bytes = fs::metadata(target).map(|meta| meta.len()).unwrap_or(0);
    let platform_count = manifest.platforms.len();
    engine::log(&format!(
        "exported {total} session(s) from {platform_count} platform(s) to {}",
        target.display()
    ));
    Ok(json!({
        "cancelled": false,
        "path": target.display().to_string(),
        "scope": manifest.scope,
        "accounts": total,
        "platforms": platform_count,
        "bytes": bytes,
    }))
}

fn collect_files(folder: &Path) -> Result<Vec<PathBuf>, String> {
    fn visit(current: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
        let entries = fs::read_dir(current).map_err(|error| error.to_string())?;
        let mut paths = Vec::new();
        for entry in entries {
            paths.push(entry.map_err(|error| error.to_string())?.path());
        }
        paths.sort_by(|a, b| {
            a.file_name()
                .map(|name| name.to_string_lossy().to_ascii_lowercase())
                .cmp(&b.file_name().map(|name| name.to_string_lossy().to_ascii_lowercase()))
        });
        for path in paths {
            // Sessions are plain files. Skipping links keeps a junction in a
            // saved folder from pulling unrelated files into a package or
            // looping the walk.
            let metadata = fs::symlink_metadata(&path).map_err(|error| error.to_string())?;
            if metadata.file_type().is_symlink() {
                continue;
            }
            if metadata.is_dir() {
                visit(&path, out)?;
            } else if metadata.is_file() {
                out.push(path);
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    if folder.is_dir() {
        visit(folder, &mut files)?;
    }
    Ok(files)
}

fn relative_path(root: &Path, file: &Path) -> String {
    file.strip_prefix(root)
        .ok()
        .map(|relative| {
            relative
                .components()
                .filter_map(|component| match component {
                    Component::Normal(part) => Some(part.to_string_lossy().to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("/")
        })
        .unwrap_or_else(|| {
            file.file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| "file".into())
        })
}

// ---------------------------------------------------------------------------
// inspect + import
// ---------------------------------------------------------------------------
pub fn inspect(book: &Book, path: &Path) -> Result<Value, String> {
    let reader = ZipReader::open(path)?;
    let manifest = reader.manifest()?;
    let mut total = 0usize;
    let mut platforms = Vec::new();
    for entry in &manifest.platforms {
        let known = book.get(&entry.name);
        let supported = known
            .map(|platform| !platform.is_profile_mode())
            .unwrap_or(false);
        let accounts: Vec<String> = entry
            .accounts
            .iter()
            .map(|account| account.name.clone())
            .collect();
        // Show which imported names already have a folder before anything is
        // written, so the Replace checkbox is an informed choice.
        let conflicts: Vec<String> = match known {
            Some(platform) if supported => entry
                .accounts
                .iter()
                .filter_map(|account| imported_account_name(&account.name))
                .filter(|name| engine::account_dir(platform, name).is_dir())
                .collect(),
            _ => Vec::new(),
        };
        total += accounts.len();
        platforms.push(json!({
            "name": entry.name,
            "count": accounts.len(),
            "accounts": accounts,
            "conflicts": conflicts.len(),
            "conflictNames": conflicts,
            "known": known.is_some(),
            "supported": supported,
        }));
    }
    Ok(json!({
        "path": path.display().to_string(),
        "scope": manifest.scope,
        "createdAt": manifest.created_at,
        "accounts": total,
        "platforms": platforms,
        "bytes": fs::metadata(path).map(|meta| meta.len()).unwrap_or(0),
    }))
}

/// Inspect several packages as one import preview. Platforms with the same
/// name are merged while keeping the order they first appeared in, so selecting
/// three packages from one game yields one row instead of three.
pub fn inspect_many(book: &Book, paths: &[PathBuf]) -> Result<Value, String> {
    if paths.is_empty() {
        return Err("No session packages were chosen.".into());
    }
    let mut packages = Vec::new();
    let mut failures = Vec::new();
    let mut platforms: Vec<Value> = Vec::new();
    let mut total = 0usize;
    let mut bytes = 0u64;
    let mut created_at = 0u64;

    for path in paths {
        let inspected = match inspect(book, path) {
            Ok(value) => value,
            Err(error) => {
                failures.push(json!({
                    "path": path.display().to_string(),
                    "message": error,
                }));
                continue;
            }
        };
        total += inspected
            .get("accounts")
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize;
        bytes += inspected.get("bytes").and_then(Value::as_u64).unwrap_or(0);
        created_at = created_at.max(
            inspected
                .get("createdAt")
                .and_then(Value::as_u64)
                .unwrap_or(0),
        );

        if let Some(incoming) = inspected.get("platforms").and_then(Value::as_array) {
            for entry in incoming {
                let name = entry.get("name").and_then(Value::as_str).unwrap_or_default();
                if let Some(existing) = platforms
                    .iter_mut()
                    .find(|platform| platform.get("name").and_then(Value::as_str) == Some(name))
                {
                    merge_names(existing, "accounts", entry);
                    merge_names(existing, "conflictNames", entry);
                    let count = existing
                        .get("accounts")
                        .and_then(Value::as_array)
                        .map(Vec::len)
                        .unwrap_or(0);
                    let conflicts = existing
                        .get("conflictNames")
                        .and_then(Value::as_array)
                        .map(Vec::len)
                        .unwrap_or(0);
                    existing["count"] = json!(count);
                    existing["conflicts"] = json!(conflicts);
                } else {
                    platforms.push(entry.clone());
                }
            }
        }
        packages.push(inspected);
    }

    if packages.is_empty() {
        let message = failures
            .first()
            .and_then(|failure| failure.get("message"))
            .and_then(Value::as_str)
            .unwrap_or("No session package could be read.");
        return Err(message.to_string());
    }
    let first = &packages[0];
    Ok(json!({
        "path": if packages.len() == 1 { first.get("path").cloned().unwrap_or(Value::Null) } else { Value::Null },
        "paths": packages
            .iter()
            .filter_map(|package| package.get("path").cloned())
            .collect::<Vec<Value>>(),
        "scope": if packages.len() == 1 { first.get("scope").cloned().unwrap_or(Value::Null) } else { json!("mixed") },
        "createdAt": created_at,
        "accounts": total,
        "platforms": platforms,
        "bytes": bytes,
        "packages": packages,
        "errors": failures,
    }))
}

fn merge_names(target: &mut Value, key: &str, incoming: &Value) {
    let Some(additions) = incoming.get(key).and_then(Value::as_array) else {
        return;
    };
    let Some(existing) = target.get_mut(key).and_then(Value::as_array_mut) else {
        return;
    };
    for name in additions {
        let Some(name) = name.as_str() else { continue };
        let already = existing.iter().any(|present| {
            present
                .as_str()
                .map(|value| value.eq_ignore_ascii_case(name))
                .unwrap_or(false)
        });
        if !already {
            existing.push(json!(name));
        }
    }
}

/// Accounts in this package that already exist on disk and would be replaced.
fn existing_targets<'a>(
    book: &'a Book,
    manifest: &Manifest,
) -> Vec<(&'a Platform, Vec<String>)> {
    let mut selection = Vec::new();
    for entry in &manifest.platforms {
        let Some(platform) = book.get(&entry.name) else {
            continue;
        };
        if platform.is_profile_mode() {
            continue;
        }
        let mut names: Vec<String> = Vec::new();
        for account in &entry.accounts {
            let Some(name) = imported_account_name(&account.name) else {
                continue;
            };
            if engine::account_dir(platform, &name).is_dir()
                && !names.iter().any(|existing| existing.eq_ignore_ascii_case(&name))
            {
                names.push(name);
            }
        }
        if !names.is_empty() {
            // Keep the live roster order so restoring a safety package after a
            // lost or corrupted data folder brings the cards back arranged the
            // way they were, not in manifest order.
            let roster = engine::list_accounts(platform);
            names.sort_by_key(|name| {
                roster
                    .iter()
                    .position(|entry| entry.eq_ignore_ascii_case(name))
                    .unwrap_or(usize::MAX)
            });
            selection.push((platform, names));
        }
    }
    selection
}

fn create_safety_backup(selection: &[(&Platform, Vec<String>)]) -> Result<String, String> {
    let folder = config::data_root().join("Backups");
    fs::create_dir_all(&folder).map_err(|error| {
        format!(
            "Could not create the backup folder {}: {error}",
            folder.display()
        )
    })?;
    let stem = format!("Before import {}", backup_stamp());
    let mut target = folder.join(format!("{stem}.nexulon"));
    let mut number = 2;
    while target.exists() {
        target = folder.join(format!("{stem} ({number}).nexulon"));
        number += 1;
    }
    let written = write_selected(selection, &target, "safety")?;
    let saved = written
        .get("path")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    engine::log(&format!("saved pre-import safety backup to {saved}"));
    Ok(saved)
}

fn backup_stamp() -> String {
    let seconds = now_seconds();
    let days = (seconds / 86_400) as i64;
    let remainder = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}-{:02}-{:02}",
        remainder / 3600,
        (remainder % 3600) / 60,
        remainder % 60
    )
}

pub fn import(book: &Book, path: &Path, replace: bool) -> Result<Value, String> {
    let reader = ZipReader::open(path)?;
    let manifest = reader.manifest()?;
    let mut imported = Vec::new();
    let mut skipped = Vec::new();
    let mut errors = Vec::new();

    // Replace is destructive, so snapshot the accounts it will overwrite before
    // the first delete. The package stays in the data folder even when the app
    // is closed or the import is interrupted.
    let mut backup = None;
    if replace {
        let selection = existing_targets(book, &manifest);
        if !selection.is_empty() {
            backup = Some(create_safety_backup(&selection)?);
        }
    }

    // Group the package's data entries once. Looking every account up by
    // scanning all entries would be quadratic on a large or hostile package.
    let mut files_by_account: HashMap<String, Vec<&ZipEntry>> = HashMap::new();
    for entry in reader.entries.values() {
        let mut parts = entry.name.splitn(3, '/');
        if parts.next() != Some("files") {
            continue;
        }
        let (Some(platform_index), Some(rest)) = (parts.next(), parts.next()) else {
            continue;
        };
        let Some((account_index, _)) = rest.split_once('/') else {
            continue;
        };
        let prefix = format!("files/{platform_index}/{account_index}/");
        files_by_account.entry(prefix).or_default().push(entry);
    }

    for (platform_index, platform_entry) in manifest.platforms.iter().enumerate() {
        let Some(platform) = book.get(&platform_entry.name) else {
            errors.push(json!({
                "platform": platform_entry.name,
                "message": "This platform is not in Platforms.json, so its sessions were skipped."
            }));
            continue;
        };
        if platform.is_profile_mode() {
            errors.push(json!({
                "platform": platform.name,
                "message": "Browser profiles live in the browser and cannot be imported as sessions."
            }));
            continue;
        }

        let mut imported_here: Vec<(String, Option<usize>)> = Vec::new();
        let mut claimed: HashSet<String> = HashSet::new();
        // Snapshot the custom order before any replacement deletes an entry.
        // Each delete rewrites order.json, so looking the slot up inside the
        // loop would shift the slots of accounts replaced later in the package.
        let order_slots: HashMap<String, usize> = engine::read_order(platform)
            .into_iter()
            .enumerate()
            .map(|(slot, name)| (name, slot))
            .collect();
        for (account_index, account) in platform_entry.accounts.iter().enumerate() {
            let Some(desired) = imported_account_name(&account.name) else {
                skipped.push(json!({
                    "platform": platform.name,
                    "account": account.name,
                    "reason": "The account name is not valid on Windows."
                }));
                continue;
            };
            let prefix = format!("files/{platform_index}/{account_index}/");

            let mut files: Vec<&ZipEntry> = files_by_account
                .get(&prefix)
                .map(|entries| {
                    entries
                        .iter()
                        .copied()
                        .filter(|entry| !entry.name.ends_with('/'))
                        .collect()
                })
                .unwrap_or_default();
            files.sort_by(|a, b| a.name.cmp(&b.name));
            if files.is_empty() {
                skipped.push(json!({
                    "platform": platform.name,
                    "account": account.name,
                    "reason": "The package has no files for this account."
                }));
                continue;
            }

            let mut planned: Vec<(&ZipEntry, PathBuf)> = Vec::new();
            let mut unsafe_path = false;
            for entry in files {
                let relative = &entry.name[prefix.len()..];
                let Some(relative) = safe_relative(relative) else {
                    unsafe_path = true;
                    break;
                };
                planned.push((entry, relative));
            }
            if unsafe_path {
                errors.push(json!({
                    "platform": platform.name,
                    "account": account.name,
                    "message": "The package contains an unsafe file path, so this account was skipped."
                }));
                continue;
            }

            let existing = engine::account_dir(platform, &desired);
            // Never replace a folder that this same package just imported.
            // Duplicate or case-only names must become separate copies.
            let already_claimed = claimed.contains(&desired.to_lowercase());
            let replacing = replace && existing.exists() && !already_claimed;
            let slot = if replacing {
                order_slots.get(&desired).copied()
            } else {
                None
            };
            let mut name = if existing.exists() && (!replace || already_claimed) {
                unique_account_name(platform, &desired)
            } else {
                desired.clone()
            };
            // Two manifest accounts can sanitize to the same folder name. Keep
            // both rather than letting the second replace the first one.
            if claimed.contains(&name.to_lowercase()) {
                name = unique_account_name(platform, &name);
            }

            // Extract the entire account into a hidden staging folder first.
            // A damaged package then leaves the existing account untouched,
            // and the roster never sees a half-written session.
            let staging = staging_directory(platform);
            if let Err(error) = fs::create_dir_all(&staging) {
                errors.push(json!({
                    "platform": platform.name,
                    "account": account.name,
                    "message": error.to_string()
                }));
                continue;
            }
            let mut failed = None;
            for (entry, relative) in &planned {
                let destination = staging.join(relative);
                if let Err(error) = reader.extract(entry, &destination) {
                    failed = Some(error);
                    break;
                }
            }
            if let Some(error) = failed {
                let _ = fs::remove_dir_all(&staging);
                errors.push(json!({
                    "platform": platform.name,
                    "account": account.name,
                    "message": error
                }));
                continue;
            }

            // Replace only after the package has fully extracted, so a bad
            // file cannot cost the user the account it was meant to update.
            let token = if replacing {
                match engine::delete_account(platform, &desired) {
                    Ok(token) => Some(token),
                    Err(error) => {
                        let _ = fs::remove_dir_all(&staging);
                        errors.push(json!({
                            "platform": platform.name,
                            "account": account.name,
                            "message": format!("Could not replace the existing account: {error}")
                        }));
                        continue;
                    }
                }
            } else {
                None
            };

            let target = engine::account_dir(platform, &name);
            if target.exists() {
                if let Some(token) = &token {
                    let _ = engine::restore_account(platform, token, &desired);
                }
                let _ = fs::remove_dir_all(&staging);
                errors.push(json!({
                    "platform": platform.name,
                    "account": account.name,
                    "message": "An account with this name appeared while the package was importing."
                }));
                continue;
            }
            if let Err(error) = fs::rename(&staging, &target) {
                if let Some(token) = &token {
                    let _ = engine::restore_account(platform, token, &desired);
                }
                let _ = fs::remove_dir_all(&staging);
                errors.push(json!({
                    "platform": platform.name,
                    "account": account.name,
                    "message": format!("Could not finish the account: {error}")
                }));
                continue;
            }

            claimed.insert(name.to_lowercase());
            if !account.id.trim().is_empty() {
                let mut ids = engine::read_ids(platform);
                let occupied = ids
                    .get(account.id.trim())
                    .and_then(Value::as_str)
                    .map(|existing| existing != name)
                    .unwrap_or(false);
                if !occupied {
                    ids.insert(account.id.trim().to_string(), json!(name));
                    engine::write_ids(platform, &ids);
                }
            }
            let _ = engine::set_notes(platform, &name, &account.notes);

            // The package is the source of truth for a session identity. Clear
            // any artwork left behind by a deleted or replaced account with the
            // same name, then restore only the pictures this package carries.
            let _ = engine::clear_artwork(platform, &name, None);

            for (kind, extension) in &account.artwork {
                let package_name = format!(
                    "artwork/{platform_index}/{account_index}/{kind}.{extension}"
                );
                let Some(entry) = reader.entries.get(&package_name) else {
                    continue;
                };
                let Ok(bytes) = reader.read(entry, 16 * 1024 * 1024) else {
                    continue;
                };
                let _ = engine::set_artwork_bytes(platform, &name, kind, &bytes, extension);
            }

            imported_here.push((name.clone(), slot));
            imported.push(json!({
                "platform": platform.name,
                "account": name,
                "from": account.name,
            }));
        }

        if !imported_here.is_empty() {
            let mut order = engine::read_order(platform);
            let live: HashSet<String> = engine::list_accounts(platform).into_iter().collect();
            order.retain(|name| live.contains(name));
            // Restore replaced slots from the lowest snapshot index upward.
            // Each insertion puts one account back before the next slot, so the
            // indices saved before the deletes stay valid. A package whose
            // accounts are in a different order than the live roster must still
            // leave the untouched accounts where they were.
            let mut insertions: Vec<&(String, Option<usize>)> = imported_here.iter().collect();
            insertions.sort_by_key(|(_, slot)| slot.map(|slot| (0usize, slot)).unwrap_or((1, usize::MAX)));
            for (name, slot) in insertions {
                if order.iter().any(|existing| existing == name) {
                    continue;
                }
                match slot {
                    // A replaced account keeps the slot it had before import;
                    // a new account goes to the end.
                    Some(slot) => order.insert((*slot).min(order.len()), name.clone()),
                    None => order.push(name.clone()),
                }
            }
            for name in engine::list_accounts(platform) {
                if !order.iter().any(|existing| existing == &name) {
                    order.push(name);
                }
            }
            engine::write_order(platform, &order);
        }
    }

    if imported.is_empty() && skipped.is_empty() && errors.is_empty() {
        return Err("The session package does not contain any accounts.".into());
    }
    engine::log(&format!(
        "imported {} session(s) from {} ({} skipped, {} error(s))",
        imported.len(),
        path.display(),
        skipped.len(),
        errors.len()
    ));
    Ok(json!({
        "imported": imported,
        "skipped": skipped,
        "errors": errors,
        "accounts": imported.len(),
        "backup": backup,
    }))
}

fn unique_account_name(platform: &Platform, desired: &str) -> String {
    let base = limit_account_name(desired);
    let base = if base.is_empty() {
        "Account".to_string()
    } else {
        base
    };
    let first = import_name_with_suffix(&base, " (imported)");
    if !engine::account_dir(platform, &first).exists() {
        return first;
    }
    for number in 2..10_000 {
        let candidate = import_name_with_suffix(&base, &format!(" (imported {number})"));
        if !engine::account_dir(platform, &candidate).exists() {
            return candidate;
        }
    }
    import_name_with_suffix(&base, &format!(" (imported {})", now_seconds()))
}

/// Append a collision suffix while staying inside the 96-character account
/// name limit, so an imported name can always be exported and imported again.
fn import_name_with_suffix(base: &str, suffix: &str) -> String {
    let room = 96usize.saturating_sub(suffix.chars().count());
    let mut stem = base.to_string();
    if let Some((index, _)) = stem.char_indices().nth(room) {
        stem.truncate(index);
    }
    let stem = stem.trim_end_matches(['.', ' ']).to_string();
    if stem.is_empty() {
        format!("Account{suffix}")
    } else {
        format!("{stem}{suffix}")
    }
}

fn limit_account_name(name: &str) -> String {
    let mut base = name.to_string();
    if let Some((index, _)) = base.char_indices().nth(96) {
        base.truncate(index);
    }
    base.trim_end_matches(['.', ' ']).to_string()
}

/// Clean a manifest name the same way the Add account dialog does, then check
/// the rules that keep the folder visible to the roster and safe on Windows.
fn imported_account_name(raw: &str) -> Option<String> {
    if raw.trim().is_empty() {
        return None;
    }
    let name = limit_account_name(&engine::clean_name(raw));
    if name.is_empty() || !engine::account_name_ok(&name) {
        return None;
    }
    Some(name)
}

/// A hidden folder beside the account directories. Import extracts here before
/// touching the real roster, so failed or replaced imports leave no debris.
fn staging_directory(platform: &Platform) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    engine::account_dir(platform, &format!(".import-{}-{stamp}", std::process::id()))
}

/// Accept only a normal relative path. This is the guard that stops a crafted
/// package from writing outside the imported account folder.
fn safe_relative(raw: &str) -> Option<PathBuf> {
    let normalized = raw.replace('\\', "/");
    if normalized.starts_with('/') || normalized.contains('\0') {
        return None;
    }
    let mut out = PathBuf::new();
    for part in normalized.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        // Windows strips trailing dots and spaces when it resolves a path, so
        // `.. ` would become `..` after validation. Reject any such component
        // rather than let the kernel reinterpret it during extraction.
        let native = part.trim_end_matches(['.', ' ']);
        if native.is_empty()
            || native == "."
            || native == ".."
            || native.len() != part.len()
            || part.contains(':')
            || engine::is_reserved_name(part)
        {
            return None;
        }
        out.push(part);
    }
    if out.as_os_str().is_empty() {
        None
    } else {
        Some(out)
    }
}

fn now_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

/// Suggested file name used by the native save dialog.
pub fn suggested_name(
    platform: Option<&Platform>,
    account: Option<&str>,
    count: usize,
) -> String {
    let stem = match (platform, account) {
        (Some(platform), Some(account)) => {
            format!("Nexulon - {} - {}", platform.name, account)
        }
        (Some(platform), None) if count > 1 => {
            format!("Nexulon - {} - {count} accounts", platform.name)
        }
        (Some(platform), None) => format!("Nexulon - {}", platform.name),
        _ => "Nexulon - all sessions".to_string(),
    };
    let stem = engine::clean_name(&stem).replace(['/', '\\'], "-");
    format!("{stem}.nexulon")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join("nexulon-session-tests");
        let _ = fs::create_dir_all(&root);
        root.join(format!("{name}-{}", std::process::id()))
    }

    #[test]
    fn zip_round_trip_preserves_files_and_crc() {
        let path = temp_file("round-trip.nexulon");
        let source = temp_file("source.bin");
        fs::write(&source, b"session bytes").unwrap();
        {
            let mut writer = ZipWriter::create(&path).unwrap();
            writer.add_bytes("nexulon.json", b"hello").unwrap();
            writer.add_file("files/0/0/token.bin", &source).unwrap();
            writer.finish().unwrap();
        }
        let reader = ZipReader::open(&path).unwrap();
        let entry = reader.entries.get("foo");
        assert!(entry.is_none());
        let manifest = reader.entries.get("nexulon.json").unwrap();
        assert_eq!(reader.read(manifest, 1024).unwrap(), b"hello");
        let token = reader.entries.get("files/0/0/token.bin").unwrap();
        assert_eq!(reader.read(token, 1024).unwrap(), b"session bytes");
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(&source);
    }

    #[test]
    fn zip_verification_detects_corruption() {
        let path = temp_file("verify.nexulon");
        let source = temp_file("verify-source.bin");
        fs::write(&source, b"session bytes").unwrap();
        {
            let mut writer = ZipWriter::create(&path).unwrap();
            writer.add_bytes("nexulon.json", b"hello").unwrap();
            writer.add_file("files/0/0/token.bin", &source).unwrap();
            writer.finish().unwrap();
        }
        let reader = ZipReader::open(&path).unwrap();
        assert!(reader.verify_all().is_ok());
        drop(reader);
        let mut raw = fs::read(&path).unwrap();
        let position = raw
            .windows(b"session bytes".len())
            .position(|window| window == b"session bytes")
            .expect("payload is stored uncompressed");
        raw[position] ^= 0xff;
        fs::write(&path, raw).unwrap();
        let reader = ZipReader::open(&path).unwrap();
        assert!(reader.verify_all().is_err());
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(&source);
    }

    #[test]
    fn safe_relative_rejects_escape_paths() {
        assert_eq!(
            safe_relative("folder/file.txt"),
            Some(PathBuf::from("folder").join("file.txt"))
        );
        assert_eq!(safe_relative("folder\\file.txt"), Some(PathBuf::from("folder").join("file.txt")));
        assert_eq!(safe_relative("../escape.txt"), None);
        assert_eq!(safe_relative(".. /escape.txt"), None);
        assert_eq!(safe_relative(".../escape.txt"), None);
        assert_eq!(safe_relative("folder. /file.txt"), None);
        assert_eq!(safe_relative("C:/escape.txt"), None);
        assert_eq!(safe_relative("/escape.txt"), None);
        assert_eq!(safe_relative("\\\\server\\share\\file.txt"), None);
        assert_eq!(safe_relative("CON/token.bin"), None);
        assert_eq!(safe_relative("nul.txt"), None);
        assert_eq!(safe_relative("folder/COM1"), None);
        assert_eq!(safe_relative("folder/lpt9.log"), None);
    }

    #[test]
    fn imported_names_are_safe_and_bounded() {
        assert_eq!(imported_account_name("Alice"), Some("Alice".to_string()));
        assert_eq!(imported_account_name(".hidden"), None);
        assert_eq!(imported_account_name("order.json"), None);
        assert_eq!(imported_account_name("CON"), None);
        assert_eq!(imported_account_name("nul.txt"), None);
        assert_eq!(imported_account_name("COM10"), Some("COM10".to_string()));
        assert_eq!(imported_account_name("   "), None);
        let long = "a".repeat(150);
        assert_eq!(
            imported_account_name(&long).map(|name| name.chars().count()),
            Some(96)
        );
        assert_eq!(
            import_name_with_suffix(&long, " (imported)").chars().count(),
            96
        );
        assert!(engine::account_name_ok(&import_name_with_suffix(&long, " (imported)")));
    }
}
