//! games.json: the only place that reads or writes the library.
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};

// New fields are fine without migration: `default` fills them for old files.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Game {
    pub id: String,
    pub name: String,
    /// "steam", "epic", "gog", "ubisoft", "rockstar", "ea", "emulator" or "manual".
    pub source: String,
    /// Path to the .exe (emulated games: the game file), empty if the game is started through its launcher.
    pub path: String,
    /// Launcher URI (Epic, Ubisoft), empty otherwise.
    pub launch: String,
    /// The game's id in the shop: "namespace:item:app" at Epic, a number at GOG, empty otherwise.
    pub shop_id: String,
    /// Installed by Vapor itself (loader.rs), not by the shop's launcher.
    pub loader: bool,
    /// Install folder, used to see whether the game is running.
    pub dir: String,
    pub args: String,
    /// Steam app id for art, news and achievements. Only for source "steam" also the way to start.
    pub steam_id: Option<u64>,
    pub favorite: bool,
    /// Removed by the user; kept so the next import does not bring it back.
    pub hidden: bool,
    /// Seconds.
    pub playtime: u64,
    /// Unix seconds, 0 = never.
    pub last_played: u64,
    pub cover: Option<String>,
    pub hero: Option<String>,
    pub logo: Option<String>,
    pub icon: Option<String>,
    /// Kinds of pictures ("cover", "hero", "logo", "icon") the user chose. Nothing replaces them on its own.
    pub own_art: Vec<String>,
    /// Kinds that were looked up on SteamGridDB once.
    pub sgdb: Vec<String>,
    /// Steam's small pictures were swapped for the double size (or there was nothing to swap).
    pub sharp: bool,
    /// Archive holding the files of a frozen game, empty otherwise.
    pub archive: String,
    /// Bytes the game needs once unpacked.
    pub archive_size: u64,
    /// "" = normal PC game, "switch", "ps2", "ps3", "gamecube", "wii", "port" or a console named by the user.
    pub system: String,
    /// Id of the emulator that starts the game, empty otherwise.
    pub emulator: String,
    /// Genres and features, keys from library.rs.
    pub labels: Vec<String>,
    /// Where the labels are from: "" = not looked up yet, "steam" = by a version that did not know PlayStation support, "steam2" or "hand".
    pub labelled: String,
    /// Names of the user's own categories.
    pub categories: Vec<String>,
    /// Starts from Vapor.
    pub starts: u32,
    /// Achievements (Steam's internal names) the user ticked off, for copies Steam does not watch.
    pub ticked: Vec<String>,
    /// Show a PlayStation controller to the game as an Xbox one: "on", "off" or "" = decided by the labels.
    pub pad: String,
    /// Strength of the triggers of a DualSense, feel.rs.
    pub triggers: [u8; 2],
    /// Mod folder chosen by the user, empty otherwise.
    pub mods: String,
    /// Unix seconds when the game came out, 0 = not known.
    pub released: u64,
    /// Owned (Steam, Epic, GOG) but not installed on this PC.
    pub missing: bool,
}

// Serialises read-modify-write of games.json between concurrent commands.
static STORE: Mutex<()> = Mutex::new(());

pub fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

pub fn data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_data_dir().map_err(err)?;
    fs::create_dir_all(dir.join("art")).map_err(err)?;
    Ok(dir)
}

pub fn parse_games(json: &str) -> serde_json::Result<Vec<Game>> {
    let mut games: Vec<Game> = serde_json::from_str(json)?;
    // Libraries from older versions have no source.
    for g in games.iter_mut().filter(|g| g.source.is_empty()) {
        g.source = if g.steam_id.is_some() { "steam" } else { "manual" }.into();
    }
    Ok(games)
}

// A broken file is an error, not an empty library, so it is never overwritten.
pub fn read_games(file: &Path) -> Result<Vec<Game>, String> {
    match fs::read_to_string(file) {
        Ok(s) => parse_games(&s).map_err(|e| format!("{}: {e}", file.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(err(e)),
    }
}

pub fn games(app: &AppHandle) -> Result<Vec<Game>, String> {
    read_games(&data_dir(app)?.join("games.json"))
}

pub fn game(app: &AppHandle, id: &str) -> Result<Game, String> {
    games(app)?.into_iter().find(|g| g.id == id).ok_or_else(|| "Spiel nicht gefunden".into())
}

pub fn change_games<T>(app: &AppHandle, f: impl FnOnce(&mut Vec<Game>) -> Result<T, String>) -> Result<T, String> {
    let _lock = STORE.lock().map_err(err)?;
    let file = data_dir(app)?.join("games.json");
    let mut games = read_games(&file)?;
    let out = f(&mut games)?;
    let tmp = file.with_extension("tmp");
    fs::write(&tmp, serde_json::to_string_pretty(&games).map_err(err)?).map_err(err)?;
    fs::rename(&tmp, &file).map_err(err)?;
    Ok(out)
}

pub fn find<'a>(games: &'a mut [Game], id: &str) -> Result<&'a mut Game, String> {
    games.iter_mut().find(|g| g.id == id).ok_or_else(|| "Spiel nicht gefunden".into())
}

/// Deletes the launcher's own copies of a game's images.
pub fn remove_art(game: &Game) {
    for art in [&game.cover, &game.hero, &game.logo, &game.icon].into_iter().flatten() {
        let _ = fs::remove_file(art);
    }
}

/// Unix time in nanoseconds (for unique ids and file names).
pub fn now() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or_default()
}

pub fn now_secs() -> u64 {
    (now() / 1_000_000_000) as u64
}
