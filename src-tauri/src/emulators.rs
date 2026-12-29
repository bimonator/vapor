//! Emulators: emulators.json, finding game files, their covers and starting them with playtime.
use crate::art::{self, normalize};
use crate::retro;
use crate::store::{self, Game, change_games, data_dir, err, find, now, now_secs};
use crate::{TRACK_SECS, check_exe, split_args};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::os::windows::io::{AsRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter};
use windows_sys::Win32::Foundation::WAIT_TIMEOUT;
use windows_sys::Win32::System::Threading::WaitForSingleObject;

const MAX_DEPTH: u8 = 6;
const MAX_ENTRIES: usize = 20_000;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Emulator {
    pub id: String,
    pub name: String,
    pub system: String,
    pub exe: String,
    /// Command line with {rom} standing for the game file.
    pub args: String,
    /// Where its games lie.
    pub folder: String,
}

#[derive(Serialize)]
pub struct Preset {
    pub key: &'static str,
    pub name: &'static str,
    system: &'static str,
    args: &'static str,
    /// How the name of its program begins, in small letters.
    #[serde(skip)]
    pub exe: &'static str,
}

const fn preset(key: &'static str, name: &'static str, system: &'static str, exe: &'static str, args: &'static str) -> Preset {
    Preset { key, name, system, args, exe }
}

/// Start commands of the lower half as in Playnite's emulator profiles, shadPS4 as in its source (24 Dec 2026).
pub const PRESETS: [Preset; 17] = [
    preset("eden", "Eden", "switch", "eden", "-f -g {rom}"),
    preset("ryujinx", "Ryujinx", "switch", "ryujinx", "--fullscreen {rom}"),
    preset("pcsx2", "PCSX2", "ps2", "pcsx2", "-batch -nogui -fullscreen -- {rom}"),
    preset("rpcs3", "RPCS3", "ps3", "rpcs3", "--no-gui --fullscreen {rom}"),
    preset("dolphin", "Dolphin", "gamecube", "dolphin", "-b -e {rom}"),
    preset("cemu", "Cemu", "wiiu", "cemu", "-f -g {rom}"),
    preset("azahar", "Azahar", "3ds", "azahar", "{rom}"),
    preset("melonds", "melonDS", "ds", "melonds", "{rom} -f"),
    preset("mgba", "mGBA", "gba", "mgba", "{rom}"),
    preset("snes9x", "Snes9x", "snes", "snes9x", "{rom} -fullscreen"),
    preset("duckstation", "DuckStation", "ps1", "duckstation", "-batch -fullscreen {rom}"),
    preset("ppsspp", "PPSSPP", "psp", "ppssppwindows", "{rom} --pause-menu-exit --fullscreen"),
    preset("shadps4", "shadPS4", "ps4", "shadps4", "-f true -g {rom}"),
    preset("shadps4qt", "shadPS4 Launcher", "ps4", "shadps4qtlauncher", "-d -g {rom}"),
    preset("xemu", "xemu", "xbox", "xemu", "-dvd_path {rom} -full-screen"),
    preset("xenia", "Xenia", "xbox360", "xenia", "{rom}"),
    preset("flycast", "Flycast", "dreamcast", "flycast", "{rom}"),
];

#[tauri::command]
pub fn emulator_presets() -> [Preset; 17] {
    PRESETS
}

// --- emulators.json ---

static STORE: Mutex<()> = Mutex::new(());

// As for games.json: a broken file is an error and never overwritten.
fn read(file: &Path) -> Result<Vec<Emulator>, String> {
    match fs::read_to_string(file) {
        Ok(s) => serde_json::from_str(&s).map_err(|e| format!("{}: {e}", file.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(err(e)),
    }
}

fn change<T>(app: &AppHandle, f: impl FnOnce(&mut Vec<Emulator>) -> Result<T, String>) -> Result<T, String> {
    let _lock = STORE.lock().map_err(err)?;
    let file = data_dir(app)?.join("emulators.json");
    let mut list = read(&file)?;
    let out = f(&mut list)?;
    store::save(&file, serde_json::to_string_pretty(&list).map_err(err)?)?;
    Ok(out)
}

#[tauri::command]
pub fn emulators(app: AppHandle) -> Result<Vec<Emulator>, String> {
    read(&data_dir(&app)?.join("emulators.json"))
}

// --- game files ---

/// Up to `len` bytes at `offset`, None if the file cannot be read.
fn read_at(file: &mut File, offset: u64, len: usize) -> Option<Vec<u8>> {
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut out = Vec::new();
    file.take(len as u64).read_to_end(&mut out).ok()?;
    Some(out)
}

fn le32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

/// The text entries of a PARAM.SFO.
fn sfo(b: &[u8]) -> HashMap<String, String> {
    let text = |from: usize, len: usize| {
        let part = b.get(from..from.checked_add(len)?)?;
        Some(String::from_utf8_lossy(part.split(|&c| c == 0).next()?).into_owned())
    };
    let entries = || -> Option<HashMap<String, String>> {
        if !b.starts_with(b"\0PSF") {
            return None;
        }
        let (keys, data) = (le32(b, 8)? as usize, le32(b, 12)? as usize);
        let mut out = HashMap::new();
        for i in 0..le32(b, 16)?.min(256) as usize {
            let at = 20 + i * 16;
            let format = u16::from_le_bytes(b.get(at + 2..at + 4)?.try_into().ok()?);
            // 4 = the other values are numbers.
            if format == 0x0404 {
                continue;
            }
            let key = keys.checked_add(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?) as usize)?;
            let key = text(key, b.len().checked_sub(key)?.min(64))?;
            let value = text(data.checked_add(le32(b, at + 12)? as usize)?, le32(b, at + 4)?.min(4096) as usize)?;
            out.insert(key, value);
        }
        Some(out)
    };
    entries().unwrap_or_default()
}

fn param_sfo(file: &Path) -> HashMap<String, String> {
    File::open(file).ok().and_then(|mut f| read_at(&mut f, 0, 64 * 1024)).map(|b| sfo(&b)).unwrap_or_default()
}

fn extension(path: &Path) -> String {
    path.extension().map(|x| x.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

/// Game id and console from the disc header of a GameCube or Wii image.
fn disc_header(path: &Path) -> (Option<String>, &'static str) {
    let ext = extension(path);
    let fallback = if ext == "wbfs" { "wii" } else { "gamecube" };
    let start = match ext.as_str() {
        "iso" | "gcm" => 0,
        "wbfs" => 0x200,
        "rvz" | "wia" => 0x58,
        "ciso" => 0x8000,
        _ => return (None, fallback),
    };
    let Some(head) = File::open(path).ok().and_then(|mut f| read_at(&mut f, start, 0x20)) else { return (None, fallback) };
    let system = match (head.get(0x18..0x1C), head.get(0x1C..0x20)) {
        (Some([0x5D, 0x1C, 0x9E, 0xA3]), _) => "wii",
        (_, Some([0xC2, 0x33, 0x9F, 0x3D])) => "gamecube",
        _ => fallback,
    };
    let id = head.get(..6).filter(|id| id.iter().all(u8::is_ascii_alphanumeric));
    (id.map(|id| String::from_utf8_lossy(id).into_owned()), system)
}

/// SYSTEM.CNF from the root folder of an ISO9660 image.
fn system_cnf(path: &Path) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let volume = read_at(&mut file, 16 * 2048, 2048)?;
    if volume.get(..6) != Some(b"\x01CD001") {
        return None;
    }
    let (lba, size) = (le32(&volume, 158)?, le32(&volume, 166)?);
    let root = read_at(&mut file, u64::from(lba) * 2048, size.min(64 * 1024) as usize)?;
    let mut at = 0;
    while let Some(&len) = root.get(at) {
        if len == 0 {
            // Records do not cross sectors.
            at = (at / 2048 + 1) * 2048;
            continue;
        }
        let record = root.get(at..at + len as usize)?;
        let name = record.get(33..33 + *record.get(32)? as usize)?;
        if name.eq_ignore_ascii_case(b"SYSTEM.CNF;1") || name.eq_ignore_ascii_case(b"SYSTEM.CNF") {
            let (lba, size) = (le32(record, 2)?, le32(record, 10)?);
            let data = read_at(&mut file, u64::from(lba) * 2048, size.min(4096) as usize)?;
            return Some(String::from_utf8_lossy(&data).into_owned());
        }
        at += len as usize;
    }
    None
}

/// A PS2 serial like SLUS-20312, written as SLUS_203.12 or SLUS-20312.
fn serial(text: &str) -> Option<String> {
    text.as_bytes().windows(10).enumerate().find_map(|(at, w)| {
        if !(matches!(w[0], b'S' | b'P') && w[..4].iter().all(u8::is_ascii_uppercase) && matches!(w[4], b'-' | b'_')) {
            return None;
        }
        let digits: Vec<u8> = text.as_bytes()[at + 5..].iter().copied().filter(|&c| c != b'.').take(5).collect();
        (digits.len() == 5 && digits.iter().all(u8::is_ascii_digit))
            .then(|| format!("{}-{}", String::from_utf8_lossy(&w[..4]), String::from_utf8_lossy(&digits)))
    })
}

fn ps2_serial(path: &Path) -> Option<String> {
    let from_disc = (extension(path) == "iso").then(|| system_cnf(path)).flatten().and_then(|cnf| {
        serial(cnf.lines().find(|l| l.trim_start().starts_with("BOOT2"))?)
    });
    from_disc.or_else(|| serial(&path.file_stem()?.to_string_lossy()))
}

/// "Legend of Zelda, The (Europe) [v1]" -> "The Legend of Zelda"
pub(crate) fn clean_name(stem: &str) -> String {
    let mut depth = 0u32;
    let mut out = String::new();
    for c in stem.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            '_' if depth == 0 => out.push(' '),
            c if depth == 0 => out.push(c),
            _ => {}
        }
    }
    let mut name = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some(at) = name.find(", The") {
        let rest = &name[at + 5..];
        if rest.is_empty() || rest.starts_with(" -") || rest.starts_with(':') {
            name = format!("The {}{rest}", &name[..at]);
        }
    }
    if name.is_empty() { stem.into() } else { name }
}

fn switch_extra(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if ["[upd]", "[dlc]", "[update]"].iter().any(|tag| lower.contains(tag)) {
        return true;
    }
    // Title ids of base games end in 000, updates and add-ons differ.
    lower.split('[').skip(1).filter_map(|p| p.split_once(']')).any(|(id, _)| {
        id.len() == 16 && id.chars().all(|c| c.is_ascii_hexdigit()) && !id.ends_with("000")
    })
}

fn wanted(system: &str, path: &Path) -> bool {
    const SWITCH: [&str; 4] = ["nsp", "xci", "nsz", "xcz"];
    const PS2: [&str; 4] = ["iso", "chd", "cso", "zso"];
    const NINTENDO: [&str; 7] = ["iso", "gcm", "rvz", "wbfs", "wia", "gcz", "ciso"];
    const OTHER: [&str; 16] =
        ["zip", "7z", "nes", "sfc", "smc", "n64", "z64", "v64", "gb", "gbc", "gba", "nds", "3ds", "cci", "cue", "pbp"];
    let ext = extension(path);
    let ext = ext.as_str();
    let listed = match system {
        "switch" => SWITCH.contains(&ext),
        "ps2" => PS2.contains(&ext) || (ext == "bin" && path.with_extension("cue").is_file()),
        "gamecube" | "wii" => NINTENDO.contains(&ext),
        "ps3" | "xbox" => ext == "iso",
        "ps4" => false, // only folders
        "wiiu" => ["wua", "wud", "wux", "rpx"].contains(&ext),
        "3ds" => ["3ds", "3dsx", "cci", "zcci", "cxi"].contains(&ext),
        "ds" => ["nds", "zip", "7z"].contains(&ext),
        "gba" => ["gba", "gbc", "gb", "zip", "7z"].contains(&ext),
        "snes" => ["sfc", "smc", "zip", "7z"].contains(&ext),
        "ps1" => ["cue", "chd", "iso", "pbp"].contains(&ext),
        "psp" => ["iso", "cso", "pbp", "chd"].contains(&ext),
        "xbox360" => ["iso", "xex", "zar"].contains(&ext),
        "dreamcast" => ["gdi", "cdi", "chd", "cue"].contains(&ext),
        // A bin with a cue is listed through the cue.
        _ => [&SWITCH[..], &PS2[..], &NINTENDO[..], &OTHER[..]].iter().any(|list| list.contains(&ext)),
    };
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    listed && !(SWITCH.contains(&ext) && switch_extra(&name))
}

struct Found {
    path: PathBuf,
    name: String,
    system: String,
}

fn found(system: &str, path: PathBuf) -> Found {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let system = match system {
        "gamecube" | "wii" => disc_header(&path).1,
        other => other,
    };
    Found { name: clean_name(&stem), system: system.into(), path }
}

/// A PS4 game, or a PS3 game that is a folder, on disc layout or installed on RPCS3's virtual disk.
/// None if `dir` is an ordinary folder, Some(None) if it holds nothing to start and is not to be searched.
fn game_folder(system: &str, dir: &Path) -> Option<Option<Found>> {
    let title = |info: &HashMap<String, String>| {
        let title = info.get("TITLE").map(|t| t.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|t| !t.is_empty());
        title.unwrap_or_else(|| clean_name(&dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()))
    };
    let ps4 = dir.join("sce_sys").join("param.sfo");
    if ps4.is_file() {
        let (info, exe) = (param_sfo(&ps4), dir.join("eboot.bin"));
        // Updates and add-ons lie next to the games in folders of their own.
        let game = exe.is_file() && info.get("CATEGORY").is_none_or(|c| c.trim() == "gd");
        return Some(game.then(|| Found { name: title(&info), system: system.into(), path: exe }));
    }
    let named = |p: Option<&Path>, name: &str| p.and_then(Path::file_name).is_some_and(|n| n.eq_ignore_ascii_case(name));
    let parent = dir.parent();
    let on_hdd = named(parent, "game") && named(parent.and_then(Path::parent), "dev_hdd0");
    let base = if on_hdd { dir.to_path_buf() } else { dir.join("PS3_GAME") };
    if !on_hdd && !base.join("PARAM.SFO").is_file() {
        return None;
    }
    let info = param_sfo(&base.join("PARAM.SFO"));
    let exe = base.join("USRDIR").join("EBOOT.BIN");
    // Updates and data of disc games lie on the virtual disk too.
    if !exe.is_file() || (on_hdd && info.get("CATEGORY").map(String::as_str) != Some("HG")) {
        return Some(None);
    }
    Some(Some(Found { name: title(&info), system: system.into(), path: exe }))
}

/// Game files below `root`. Links and junctions are not followed.
fn scan(system: &str, root: &Path) -> Vec<Found> {
    let folders = !["switch", "ps2", "gamecube", "wii"].contains(&system);
    let (mut out, mut seen) = (Vec::new(), 0);
    let mut queue = vec![(root.to_path_buf(), 0)];
    while let Some((dir, depth)) = queue.pop() {
        if folders && let Some(game) = game_folder(system, &dir) {
            out.extend(game);
            continue;
        }
        for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
            seen += 1;
            if seen > MAX_ENTRIES {
                return out;
            }
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() && depth < MAX_DEPTH {
                queue.push((entry.path(), depth + 1));
            } else if kind.is_file() && wanted(system, &entry.path()) {
                out.push(found(system, entry.path()));
            }
        }
    }
    out
}

/// Adds the files that are not in the library yet. Games whose file is gone stay.
fn add(games: &mut Vec<Game>, emulator: &Emulator, list: Vec<Found>) -> u64 {
    let key = |path: &str| path.replace('/', r"\").to_lowercase();
    let mut known: HashSet<String> = games.iter().map(|g| key(&g.path)).collect();
    let mut added = 0;
    for f in list {
        let path = f.path.to_string_lossy().into_owned();
        if !known.insert(key(&path)) {
            continue;
        }
        games.push(Game {
            id: format!("game_{}_{}", now(), games.len()),
            name: f.name,
            source: "emulator".into(),
            path,
            system: f.system,
            emulator: emulator.id.clone(),
            ..Game::default()
        });
        added += 1;
    }
    added
}

/// Scans the folders of `list` and returns how many games are new. Covers follow in the background.
async fn scan_into_library(app: AppHandle, list: Vec<Emulator>) -> Result<u64, String> {
    let handle = app.clone();
    let added = tauri::async_runtime::spawn_blocking(move || {
        // A missing folder (unplugged disk) simply yields nothing.
        let found: Vec<(Emulator, Vec<Found>)> = list
            .into_iter()
            .map(|e| {
                let games = scan(&e.system, Path::new(&e.folder));
                (e, games)
            })
            .collect();
        change_games(&handle, |games| Ok(found.into_iter().map(|(e, list)| add(games, &e, list)).sum::<u64>()))
    })
    .await
    .map_err(err)??;
    app.emit("games-changed", ()).map_err(err)?;
    tauri::async_runtime::spawn(covers(app));
    Ok(added)
}

#[tauri::command]
pub async fn save_emulator(
    app: AppHandle,
    id: Option<String>,
    name: String,
    system: String,
    exe: String,
    args: String,
    folder: String,
) -> Result<u64, String> {
    let (name, system) = (name.trim().to_string(), system.trim().to_string());
    if name.is_empty() || system.is_empty() {
        return Err("Name oder Konsole fehlt".into());
    }
    check_exe(&exe)?;
    if !Path::new(&folder).is_absolute() || !Path::new(&folder).is_dir() {
        return Err("Spieleordner nicht gefunden".into());
    }
    if !args.contains("{rom}") {
        return Err("In den Startoptionen fehlt {rom}".into());
    }
    let emulator = change(&app, |list| {
        let emulator = Emulator { id: id.clone().unwrap_or_else(|| format!("emu_{}", now())), name, system, exe, args, folder };
        match id {
            Some(id) => *list.iter_mut().find(|e| e.id == id).ok_or("Emulator nicht gefunden")? = emulator.clone(),
            None => list.push(emulator.clone()),
        }
        Ok(emulator)
    })?;
    scan_into_library(app, vec![emulator]).await
}

#[tauri::command]
pub async fn scan_emulators(app: AppHandle) -> Result<u64, String> {
    let list = emulators(app.clone())?;
    scan_into_library(app, list).await
}

/// Takes the emulator and its games out of the library. Game files are never touched.
#[tauri::command]
pub fn remove_emulator(app: AppHandle, id: String) -> Result<(), String> {
    change(&app, |list| {
        change_games(&app, |games| {
            games.retain(|g| {
                let gone = g.source == "emulator" && g.emulator == id;
                if gone {
                    store::remove_art(g);
                }
                !gone
            });
            Ok(())
        })?;
        list.retain(|e| e.id != id);
        Ok(())
    })?;
    app.emit("games-changed", ()).map_err(err)
}

// --- covers ---

/// GameTDB's region folders, the one of the game's region first.
fn regions(region: Option<u8>, all: &[&'static str]) -> Vec<&'static str> {
    let own = match region {
        Some(b'E' | b'U') => "US",
        Some(b'J') => "JA",
        Some(b'D') => "DE",
        _ => "EN",
    };
    let mut out = all.to_vec();
    out.sort_by_key(|r| *r != own);
    out
}

/// Where a cover might be, best first. `switch` is GameTDB's list "CODE = Title".
fn cover_urls(game: &Game, switch: &str) -> Vec<String> {
    let path = Path::new(&game.path);
    match game.system.as_str() {
        "gamecube" | "wii" => {
            let Some(id) = disc_header(path).0 else { return Vec::new() };
            regions(id.as_bytes().get(3).copied(), &["EN", "US", "DE", "JA"])
                .iter()
                .map(|r| format!("https://art.gametdb.com/wii/cover/{r}/{id}.png"))
                .collect()
        }
        "ps3" => {
            let Some(base) = path.parent().and_then(Path::parent) else { return Vec::new() };
            let id = param_sfo(&base.join("PARAM.SFO")).remove("TITLE_ID");
            let Some(id) = id.filter(|i| i.len() == 9 && i.chars().all(|c| c.is_ascii_alphanumeric())) else { return Vec::new() };
            regions(id.as_bytes().get(2).copied(), &["EN", "US", "JA"])
                .iter()
                .map(|r| format!("https://art.gametdb.com/ps3/cover/{r}/{id}.jpg"))
                .collect()
        }
        "ps2" => ps2_serial(path)
            .map(|s| format!("https://raw.githubusercontent.com/xlenore/ps2-covers/main/covers/default/{s}.jpg"))
            .into_iter()
            .collect(),
        "switch" => {
            let want = normalize(&game.name);
            switch
                .lines()
                .filter_map(|l| l.split_once(" = "))
                .filter(|(code, title)| code.chars().all(|c| c.is_ascii_alphanumeric()) && normalize(title) == want)
                .take(3)
                .flat_map(|(code, _)| {
                    ["EN", "US", "DE", "JA"].map(|r| format!("https://art.gametdb.com/switch/cover/{r}/{code}.jpg"))
                })
                .collect()
        }
        _ => Vec::new(),
    }
}

async fn cover(app: AppHandle, game: Game, urls: Vec<String>) {
    for url in urls {
        let Ok(bytes) = art::download(&url, art::MAX_IMAGE).await else { continue };
        // The user may have chosen one meanwhile.
        if store::game(&app, &game.id).is_ok_and(|g| g.cover.is_none())
            && art::store_art(&app, &game.id, "cover", &bytes).is_ok()
        {
            let _ = app.emit("games-changed", ());
            return;
        }
    }
    if art::sgdb_match(&app, &game.id, &game.name).await || retro::cover(&app, &game).await {
        let _ = app.emit("games-changed", ());
    }
}

/// Fills missing covers, four at a time. Failures are silent and tried again on the next scan.
async fn covers(app: AppHandle) {
    let Ok(mut games) = store::games(&app) else { return };
    games.retain(|g| g.source == "emulator" && !g.hidden && g.cover.is_none());
    let mut switch = String::new();
    if games.iter().any(|g| g.system == "switch")
        && let Ok(list) = art::download("https://www.gametdb.com/switchtdb.txt?LANG=EN", 8 * 1024 * 1024).await
    {
        switch = String::from_utf8_lossy(&list).into_owned();
    }
    for group in games.chunks(4) {
        let tasks: Vec<_> = group
            .iter()
            .map(|g| tauri::async_runtime::spawn(cover(app.clone(), g.clone(), cover_urls(g, &switch))))
            .collect();
        for task in tasks {
            let _ = task.await;
        }
    }
}

// --- start ---

/// Split first, then fill in: a path with spaces or quotes stays one argument.
fn arguments(template: &str, rom: &str) -> Vec<String> {
    split_args(template).iter().map(|a| a.replace("{rom}", rom)).collect()
}

static RUNNING: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn finished(id: &str) {
    if let Ok(mut running) = RUNNING.lock() {
        running.retain(|r| r != id);
    }
}

/// (game id, emulator program) of the emulated games that run.
pub fn playing(app: &AppHandle) -> Vec<(String, String)> {
    let ids = RUNNING.lock().map(|r| r.clone()).unwrap_or_default();
    if ids.is_empty() {
        return Vec::new();
    }
    let (Ok(games), Ok(emulators)) = (crate::store::games(app), emulators(app.clone())) else { return Vec::new() };
    games
        .into_iter()
        .filter(|g| ids.contains(&g.id))
        .filter_map(|g| Some((g.id, emulators.iter().find(|e| e.id == g.emulator)?.exe.clone())))
        .collect()
}

/// The process search cannot tell the games of one emulator apart, so the started process itself is watched.
fn watch(app: AppHandle, id: String, process: OwnedHandle) {
    let mut seconds = 0;
    loop {
        // SAFETY: the handle is open as long as `process` lives.
        if unsafe { WaitForSingleObject(process.as_raw_handle(), 1000) } != WAIT_TIMEOUT {
            break;
        }
        seconds += 1;
        if seconds % TRACK_SECS == 0 {
            let saved = change_games(&app, |games| {
                let game = find(games, &id)?;
                game.playtime += TRACK_SECS;
                game.last_played = now_secs();
                Ok(())
            });
            if saved.is_ok() {
                let _ = app.emit("games-changed", ());
            }
        }
    }
    finished(&id);
}

pub fn launch(app: &AppHandle, game: &Game) -> Result<(), String> {
    let emulator = emulators(app.clone())?
        .into_iter()
        .find(|e| e.id == game.emulator)
        .ok_or("Der Emulator dieses Spiels ist nicht mehr eingerichtet")?;
    check_exe(&emulator.exe).map_err(|_| format!("Emulator nicht gefunden: {}", emulator.exe))?;
    if !Path::new(&game.path).is_file() {
        return Err(format!("Spieldatei nicht gefunden: {}", game.path));
    }
    let mut cmd = Command::new(&emulator.exe);
    if let Some(dir) = Path::new(&emulator.exe).parent() {
        cmd.current_dir(dir);
    }
    // Own options go first: templates may end with "-- {rom}".
    cmd.args(split_args(&game.args)).args(arguments(&emulator.args, &game.path));
    {
        let mut running = RUNNING.lock().map_err(err)?;
        if running.contains(&game.id) {
            return Err("Das Spiel läuft schon".into());
        }
        running.push(game.id.clone());
    }
    let process = crate::running::spawn(&mut cmd).map_err(|e| {
        finished(&game.id);
        format!("Start fehlgeschlagen: {e}")
    })?;
    let (app, id) = (app.clone(), game.id.clone());
    std::thread::spawn(move || watch(app, id, process));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("gl-emu-{name}-{}", now()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn put(file: &Path, bytes: &[u8]) {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, bytes).unwrap();
    }

    fn ps2_iso() -> Vec<u8> {
        let mut iso = vec![0; 19 * 2048];
        let pvd = 16 * 2048;
        iso[pvd..pvd + 6].copy_from_slice(b"\x01CD001");
        iso[pvd + 158..pvd + 162].copy_from_slice(&17u32.to_le_bytes());
        iso[pvd + 166..pvd + 170].copy_from_slice(&2048u32.to_le_bytes());
        let name = b"SYSTEM.CNF;1";
        let cnf = b"BOOT2 = cdrom0:\\SLUS_203.12;1\r\nVER = 1.00\r\n";
        let record = 17 * 2048;
        iso[record] = 46;
        iso[record + 2..record + 6].copy_from_slice(&18u32.to_le_bytes());
        iso[record + 10..record + 14].copy_from_slice(&(cnf.len() as u32).to_le_bytes());
        iso[record + 32] = name.len() as u8;
        iso[record + 33..record + 45].copy_from_slice(name);
        iso[18 * 2048..18 * 2048 + cnf.len()].copy_from_slice(cnf);
        iso
    }

    fn param(entries: &[(&str, &str)]) -> Vec<u8> {
        let (mut index, mut keys, mut data) = (Vec::new(), Vec::new(), Vec::new());
        for (key, value) in entries {
            index.extend((keys.len() as u16).to_le_bytes());
            index.extend(0x0204u16.to_le_bytes());
            let len = value.len() as u32 + 1;
            index.extend([len, len, data.len() as u32].iter().flat_map(|n| n.to_le_bytes()));
            keys.extend(key.bytes().chain([0]));
            data.extend(value.bytes().chain([0]));
        }
        let start = 20 + index.len() as u32;
        let mut out = b"\0PSF\x01\x01\0\0".to_vec();
        out.extend([start, start + keys.len() as u32, entries.len() as u32].iter().flat_map(|n| n.to_le_bytes()));
        [out, index, keys, data].concat()
    }

    fn disc(start: usize, magic_at: usize, magic: [u8; 4]) -> Vec<u8> {
        let mut b = vec![0; start + 0x20];
        b[start..start + 6].copy_from_slice(b"RMCP01");
        b[start + magic_at..start + magic_at + 4].copy_from_slice(&magic);
        b
    }

    #[test]
    fn reads_ids() {
        let dir = temp("ids");
        put(&dir.join("a.iso"), &ps2_iso());
        assert_eq!(ps2_serial(&dir.join("a.iso")).as_deref(), Some("SLUS-20312"));
        assert_eq!(serial("Game SLES_550.04 x").as_deref(), Some("SLES-55004"));
        assert_eq!(serial("Final Fantasy"), None);
        let wii = [0x5D, 0x1C, 0x9E, 0xA3];
        let cube = [0xC2, 0x33, 0x9F, 0x3D];
        let discs = [
            ("w.iso", 0, 0x18, wii, "wii"),
            ("g.iso", 0, 0x1C, cube, "gamecube"),
            ("w.wbfs", 0x200, 0x18, wii, "wii"),
            ("g.rvz", 0x58, 0x1C, cube, "gamecube"),
        ];
        for (file, start, at, magic, system) in discs {
            put(&dir.join(file), &disc(start, at, magic));
            assert_eq!(disc_header(&dir.join(file)), (Some("RMCP01".into()), system), "{file}");
        }
        let info = sfo(&param(&[("TITLE", "Spiel"), ("TITLE_ID", "BLES00001")]));
        assert_eq!((info["TITLE"].as_str(), info["TITLE_ID"].as_str()), ("Spiel", "BLES00001"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn survives_garbage() {
        let dir = temp("garbage");
        let good = param(&[("TITLE", "x")]);
        for cut in 0..good.len() {
            sfo(&good[..cut]);
        }
        let mut huge = good.clone();
        huge[8..20].fill(0xFF);
        assert!(sfo(&huge).is_empty());
        let iso = ps2_iso();
        let mut wild = iso.clone();
        wild[16 * 2048 + 158..16 * 2048 + 170].fill(0xFF);
        let mut torn = iso.clone();
        torn[17 * 2048] = 200;
        torn[17 * 2048 + 32] = 255;
        for bytes in [&iso[..10], &iso[..16 * 2048 + 20], &wild, &torn, &[0xFF; 100]] {
            put(&dir.join("x.iso"), bytes);
            ps2_serial(&dir.join("x.iso"));
            disc_header(&dir.join("x.iso"));
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn cleans_names_and_skips_updates() {
        assert_eq!(clean_name("Legend of Zelda, The (Europe) [v1]"), "The Legend of Zelda");
        assert_eq!(clean_name("Legend of Zelda, The - Wind Waker"), "The Legend of Zelda - Wind Waker");
        assert_eq!(clean_name("Mario__Kart (USA)"), "Mario Kart");
        assert_eq!(clean_name("(1)"), "(1)");
        assert!(!switch_extra("Game [0100ABCD12340000][v0].nsp"));
        for extra in ["Game [0100ABCD12340800].nsp", "Game [0100ABCD12341001].nsp", "Game [UPD].nsp", "Game [dlc].xci", "G [Update].nsp"] {
            assert!(switch_extra(extra), "{extra}");
        }
    }

    #[test]
    fn finds_games_once() {
        let dir = temp("scan");
        for file in ["sub/A.nsp", "B [0100ABCD12340800].nsp", "c.txt", "d.bin", "d.cue", "e.bin"] {
            put(&dir.join(file), b"x");
        }
        put(&dir.join("Disc/PS3_GAME/PARAM.SFO"), &param(&[("TITLE", "Disc Spiel")]));
        put(&dir.join("Disc/PS3_GAME/USRDIR/EBOOT.BIN"), b"x");
        for (id, category) in [("NPEB00001", "HG"), ("BLES00002", "GD")] {
            put(&dir.join(format!("dev_hdd0/game/{id}/PARAM.SFO")), &param(&[("TITLE", id), ("CATEGORY", category)]));
            put(&dir.join(format!("dev_hdd0/game/{id}/USRDIR/EBOOT.BIN")), b"x");
        }
        let names = |system: &str| {
            let mut out: Vec<String> = scan(system, &dir).into_iter().map(|f| f.name).collect();
            out.sort();
            out
        };
        assert_eq!(names("switch"), ["A"]);
        assert_eq!(names("ps2"), ["d"]);
        assert_eq!(names("ps3"), ["Disc Spiel", "NPEB00001"]);
        assert_eq!(names("n64"), ["A", "Disc Spiel", "NPEB00001", "d"]);
        assert!(scan("switch", &dir.join("missing")).is_empty());

        let emulator = Emulator { id: "e".into(), ..Emulator::default() };
        let mut games = Vec::new();
        assert_eq!(add(&mut games, &emulator, scan("switch", &dir)), 1);
        games[0].hidden = true;
        games[0].path = games[0].path.to_uppercase();
        assert_eq!(add(&mut games, &emulator, scan("switch", &dir)), 0);
        assert!(games.len() == 1 && games[0].source == "emulator" && games[0].system == "switch");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn finds_unpacked_ps4_games() {
        let base = temp("ps4");
        for (dir, kind) in [("CUSA1", "gd"), ("CUSA1-patch", "gp"), ("CUSA2", "gd")] {
            put(&base.join(dir).join("sce_sys").join("param.sfo"), &param(&[("CATEGORY", kind), ("TITLE", "Mein  Spiel")]));
            if dir != "CUSA2" {
                put(&base.join(dir).join("eboot.bin"), b"x");
            }
        }
        let list = scan("ps4", &base);
        assert_eq!(list.iter().map(|f| (f.name.as_str(), f.path.clone())).collect::<Vec<_>>(), [("Mein Spiel", base.join("CUSA1").join("eboot.bin"))]);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn keeps_the_rom_path_one_argument() {
        let rom = r#"D:\My Games\a "b".iso"#;
        assert_eq!(arguments("-batch -- {rom}", rom), ["-batch", "--", rom]);
        assert_eq!(arguments(r#""--file={rom}" -f"#, rom), [format!("--file={rom}"), "-f".into()]);
    }

    #[test]
    fn builds_cover_links() {
        let game = |system: &str, name: &str| Game { system: system.into(), name: name.into(), ..Game::default() };
        let list = "TITLES = https://www.gametdb.com\nAAACA = Super Game\nbad/code = Super Game";
        let urls = cover_urls(&game("switch", "Super Game!"), list);
        assert_eq!(urls.len(), 4);
        assert_eq!(urls[0], "https://art.gametdb.com/switch/cover/EN/AAACA.jpg");
        assert_eq!(regions(Some(b'E'), &["EN", "US"]), ["US", "EN"]);
    }
}
