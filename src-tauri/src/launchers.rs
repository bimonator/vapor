//! Finds installed games of every launcher and adds the new ones to the library.
use crate::accounts;
use crate::art;
use crate::library;
use crate::retro;
use crate::steam;
use crate::storage;
use crate::store::{self, Game, change_games, err, now};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter};
use winreg::RegKey;
use winreg::enums::HKEY_LOCAL_MACHINE;

fn found(source: &str, name: String, path: String, launch: String, dir: String) -> Game {
    Game { source: source.into(), name, path, launch, dir, ..Game::default() }
}

type Installed = [(u64, String, PathBuf)];

fn steam_games(installed: &Installed) -> Vec<Game> {
    installed
        .iter()
        .map(|(id, name, dir)| Game {
            steam_id: Some(*id),
            ..found("steam", name.clone(), String::new(), String::new(), dir.to_string_lossy().into_owned())
        })
        .collect()
}

/// Is the drive of this folder there? Unplugged is not the same as uninstalled.
fn drive_there(dir: &str) -> bool {
    Path::new(dir).ancestors().last().is_some_and(Path::is_dir)
}

/// Sets `missing` on Steam games from what is installed now. True if something changed.
fn mark_missing(games: &mut [Game], installed: &Installed, there: impl Fn(&str) -> bool) -> bool {
    let mut changed = false;
    // Packed games have no appmanifest on purpose, and neither has one that is being packed right now.
    for game in games.iter_mut().filter(|g| g.source == "steam" && g.archive.is_empty() && !storage::busy(&g.id)) {
        if let Some((_, _, dir)) = installed.iter().find(|(id, ..)| Some(*id) == game.steam_id) {
            let dir = dir.to_string_lossy();
            if game.missing || game.dir != dir {
                game.missing = false;
                game.dir = dir.into_owned();
                changed = true;
            }
        } else if game.steam_id.is_some() && !game.missing && (game.dir.is_empty() || there(&game.dir)) {
            game.missing = true;
            changed = true;
        }
    }
    changed
}

/// The same for Epic and GOG: `installed` is what their launchers list now. Only games with a shop id can be installed again.
fn mark_shops(games: &mut [Game], installed: &[Game], gone: impl Fn(&str) -> bool) -> bool {
    let mut changed = false;
    for game in games.iter_mut().filter(|g| ["epic", "gog"].contains(&g.source.as_str()) && g.archive.is_empty() && !storage::busy(&g.id)) {
        if let Some(here) = installed.iter().find(|i| same(game, i)) {
            if game.shop_id.is_empty() && !here.shop_id.is_empty() {
                game.shop_id = here.shop_id.clone();
                changed = true;
            }
            if game.missing {
                game.missing = false;
                game.dir = here.dir.clone();
                game.path = here.path.clone();
                changed = true;
            }
        } else if !game.missing && !game.shop_id.is_empty() && gone(&game.dir) {
            game.missing = true;
            changed = true;
        }
    }
    changed
}

fn is_gone(dir: &str) -> bool {
    !dir.is_empty() && drive_there(dir) && !Path::new(dir).is_dir()
}

/// The local pass only, cheap enough for every time the window gets the focus.
#[tauri::command]
pub async fn sync_installed(app: AppHandle) -> Result<bool, String> {
    let steam = steam::root().ok().map(|root| steam::installed(&root));
    let shops = [epic_games(), gog_games()].concat();
    let mark = |games: &mut [Game]| {
        let changed = steam.as_ref().is_some_and(|installed| mark_missing(games, installed, drive_there));
        mark_shops(games, &shops, is_gone) || changed
    };
    // Writes only if something changed.
    if !mark(&mut store::games(&app)?) {
        return Ok(false);
    }
    let changed = change_games(&app, |games| Ok(mark(games)))?;
    if changed {
        app.emit("games-changed", ()).map_err(err)?;
    }
    Ok(changed)
}

/// (app id, downloaded, total) of what Steam is installing.
#[tauri::command]
pub async fn downloads() -> Vec<(u64, u64, u64)> {
    steam::root().map(|root| steam::downloads(&root)).unwrap_or_default()
}

#[derive(Serialize)]
pub struct Library {
    index: u32,
    path: PathBuf,
    free: u64,
}

/// Where Steam can put a game. Folders on a drive that is unplugged are left out.
#[tauri::command]
pub async fn steam_libraries() -> Result<Vec<Library>, String> {
    let free = |path: &Path| path.is_dir().then(|| crate::storage::drive(path).ok()).flatten().map(|d| d.2);
    Ok(steam::libraries(&steam::root()?).into_iter().filter_map(|(index, path)| Some(Library { free: free(&path)?, index, path })).collect())
}

/// app id -> bytes that installing would take, for the games that are not here.
#[tauri::command]
pub async fn install_sizes(app: AppHandle) -> Result<HashMap<u64, u64>, String> {
    let wanted = store::games(&app)?.iter().filter(|g| g.missing && g.source == "steam").filter_map(|g| g.steam_id).collect();
    Ok(steam::install_sizes(&steam::root()?, &wanted))
}

/// Fills banner and logo of a game that is not installed, when it is looked at.
#[tauri::command]
pub async fn complete_art(app: AppHandle, id: String) -> Result<(), String> {
    let mut game = store::game(&app, &id)?;
    if game.missing && art::sgdb_prefer(&app, &id, &art::SGDB_KINDS).await? {
        app.emit("games-changed", ()).map_err(err)?;
        game = store::game(&app, &id)?;
    }
    if let Some(appid) = game.steam_id.filter(|_| game.missing && game.system.is_empty())
        && art::fetch_steam_art(&app, &id, appid, false).await?
    {
        app.emit("games-changed", ()).map_err(err)?;
    }
    Ok(())
}

/// steam_other.json: what need not be asked again at the next start.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Other {
    /// Owned apps that are no games (DLC, tools, soundtracks, gone from the store).
    not_games: HashSet<u64>,
    /// Games without any cover or icon to be had.
    no_art: HashSet<u64>,
}

fn other_file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(store::data_dir(app)?.join("steam_other.json"))
}

fn read_other(app: &AppHandle) -> Result<Other, String> {
    // Only a cache: a broken file is simply rebuilt.
    Ok(fs::read_to_string(other_file(app)?).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default())
}

fn write_other(app: &AppHandle, other: &Other) -> Result<(), String> {
    fs::write(other_file(app)?, serde_json::to_string(other).map_err(err)?).map_err(err)
}

/// A game from one entry of the store, None for everything else.
fn owned_game(item: &Value) -> Option<Game> {
    let id = item["id"].as_u64()?;
    let name = item["name"].as_str().filter(|n| !n.is_empty() && !steam::tool(id, n))?;
    (item["type"].as_u64() == Some(0)).then(|| Game {
        steam_id: Some(id),
        missing: true,
        ..found("steam", name.into(), String::new(), String::new(), String::new())
    })
}

/// Adds the owned games that are not installed. Returns how many are new.
async fn add_owned(app: &AppHandle) -> Result<usize, String> {
    let root = steam::root()?;
    let mut other = read_other(app)?;
    let known: HashSet<u64> = store::games(app)?.iter().filter(|g| g.source == "steam").filter_map(|g| g.steam_id).collect();
    let ids: Vec<u64> = steam::owned(&root)
        .into_iter()
        .filter(|id| !known.contains(id) && !other.not_games.contains(id))
        .collect();
    let mut new = Vec::new();
    for chunk in ids.chunks(50) {
        // Offline: what was not answered is asked again next time.
        let Ok(items) = art::store_items(chunk).await else { break };
        for item in items {
            let Some(id) = item["id"].as_u64().filter(|id| chunk.contains(id)) else { continue };
            match owned_game(&item) {
                Some(game) => new.push(game),
                None => {
                    other.not_games.insert(id);
                }
            }
        }
    }
    write_other(app, &other)?;
    if new.is_empty() {
        return Ok(0);
    }
    change_games(app, |games| {
        let mut added = 0;
        for mut game in new {
            if !games.iter().any(|g| same(g, &game)) {
                game.id = format!("game_{}_{}", now(), games.len());
                games.push(game);
                added += 1;
            }
        }
        Ok(added)
    })
}

/// Cover and icon for games that are not installed, 15 at a time so the list is not redrawn per game.
async fn missing_art(app: &AppHandle) -> Result<(), String> {
    let mut other = read_other(app)?;
    let lacks = |g: &Game| g.cover.is_none() || g.icon.is_none();
    let mut wanted = store::games(app)?;
    wanted.retain(|g| g.missing && !g.hidden && lacks(g) && g.steam_id.is_some_and(|id| !other.no_art.contains(&id)));
    for group in wanted.chunks(15) {
        let ids: Vec<u64> = group.iter().filter_map(|g| g.steam_id).collect();
        let Ok(items) = art::store_items(&ids).await else { break };
        let tasks: Vec<_> = group
            .iter()
            .filter_map(|g| {
                let (app, id, appid) = (app.clone(), g.id.clone(), g.steam_id?);
                let assets = items.iter().find(|i| i["id"].as_u64() == Some(appid)).map(|i| i["assets"].clone()).unwrap_or_default();
                Some(tauri::async_runtime::spawn(async move { art::fetch_small_art(&app, &id, appid, &assets).await }))
            })
            .collect();
        for task in tasks {
            let _ = task.await;
        }
        let now = store::games(app)?;
        other.no_art.extend(now.iter().filter(|g| lacks(g) && group.iter().any(|w| w.id == g.id)).filter_map(|g| g.steam_id));
        write_other(app, &other)?;
        app.emit("games-changed", ()).map_err(err)?;
    }
    Ok(())
}

/// One Epic manifest (.item file, JSON). None for DLC and tools.
fn epic_game(json: &str) -> Option<Game> {
    let v: Value = serde_json::from_str(json).ok()?;
    let app = v["AppName"].as_str()?;
    // It ends up in a URI.
    if !app.chars().all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c)) {
        return None;
    }
    let is_game = v["AppCategories"].as_array()?.iter().any(|c| c == "games");
    if !is_game || v["MainGameAppName"].as_str().is_some_and(|main| !main.is_empty() && main != app) {
        return None;
    }
    // Any local user can write manifests. A network path would make Windows sign in at a foreign computer.
    let dir = v["InstallLocation"].as_str().filter(|d| d.as_bytes().get(1) == Some(&b':'))?;
    let text = |key: &str| v[key].as_str().unwrap_or_default();
    let shop_id = accounts::epic_id(text("CatalogNamespace"), text("CatalogItemId"), app).unwrap_or_default();
    Some(Game { shop_id, ..found("epic", v["DisplayName"].as_str()?.into(), String::new(), accounts::epic_launch(app), dir.into()) })
}

fn epic_games() -> Vec<Game> {
    let data = std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".into());
    fs::read_dir(Path::new(&data).join(r"Epic\EpicGamesLauncher\Data\Manifests"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|f| f.path().extension().is_some_and(|x| x == "item"))
        .filter_map(|f| epic_game(&fs::read_to_string(f.path()).ok()?))
        .collect()
}

/// Subkeys of HKLM\SOFTWARE\WOW6432Node\<path> (where 32 bit launchers register).
fn registry(path: &str) -> Vec<(String, RegKey)> {
    let Ok(key) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(format!(r"SOFTWARE\WOW6432Node\{path}")) else {
        return Vec::new();
    };
    key.enum_keys().flatten().filter_map(|name| Some((name.clone(), key.open_subkey(&name).ok()?))).collect()
}

fn value(key: &RegKey, name: &str) -> String {
    key.get_value(name).unwrap_or_default()
}

/// Folder of the game, or None if missing or a Steam folder (Steam already lists those).
fn install_dir(path: String) -> Option<PathBuf> {
    let dir = PathBuf::from(path.replace('/', r"\").trim_end_matches('\\'));
    let in_steam = dir.to_string_lossy().to_lowercase().contains(r"\steamapps\");
    (dir.is_dir() && !in_steam).then_some(dir)
}

/// shortcut: without a documented start file the biggest .exe is taken; fix per game under Eigenschaften.
pub(crate) fn main_exe(dir: &Path) -> String {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|f| {
            let name = f.file_name().to_string_lossy().to_lowercase();
            let helper = ["unins", "setup", "crash", "redist", "install", "cleanup", "activation"];
            name.ends_with(".exe") && !helper.iter().any(|h| name.contains(h))
        })
        .max_by_key(|f| f.metadata().map(|m| m.len()).unwrap_or(0))
        .map(|f| f.path().to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn folder_name(dir: &Path) -> String {
    dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn gog_games() -> Vec<Game> {
    registry(r"GOG.com\Games")
        .into_iter()
        // DLC entries point at their base game.
        .filter(|(_, k)| value(k, "dependsOn").is_empty())
        .filter_map(|(id, k)| {
            let dir = install_dir(value(&k, "path"))?;
            let exe = Some(value(&k, "exe")).filter(|e| Path::new(e).is_file()).unwrap_or_else(|| main_exe(&dir));
            let name = Some(value(&k, "gameName")).filter(|n| !n.is_empty()).unwrap_or_else(|| folder_name(&dir));
            let shop_id = if id.parse::<u64>().is_ok() { id } else { String::new() };
            (!exe.is_empty()).then(|| Game { shop_id, ..found("gog", name, exe, String::new(), dir.to_string_lossy().into_owned()) })
        })
        .collect()
}

fn ubisoft_games() -> Vec<Game> {
    registry(r"Ubisoft\Launcher\Installs")
        .into_iter()
        .filter(|(id, _)| id.chars().all(|c| c.is_ascii_digit()))
        .filter_map(|(id, k)| {
            let dir = install_dir(value(&k, "InstallDir"))?;
            let uri = format!("uplay://launch/{id}/0");
            Some(found("ubisoft", folder_name(&dir), String::new(), uri, dir.to_string_lossy().into_owned()))
        })
        .collect()
}

fn rockstar_games() -> Vec<Game> {
    registry("Rockstar Games")
        .into_iter()
        .filter(|(name, _)| !name.contains("Launcher") && !name.contains("Social Club") && name != "Steam")
        .filter_map(|(name, k)| {
            let dir = install_dir(value(&k, "InstallFolder"))?;
            let start = ["PlayGTAV.exe", "PlayRDR2.exe", "PlayGTAIV.exe"].iter().map(|f| dir.join(f)).find(|p| p.is_file());
            let exe = start.map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| main_exe(&dir));
            (!exe.is_empty()).then(|| found("rockstar", name, exe, String::new(), dir.to_string_lossy().into_owned()))
        })
        .collect()
}

fn ea_games() -> Vec<Game> {
    ["EA Games", "Origin Games"]
        .iter()
        .flat_map(|p| registry(p))
        .filter_map(|(key, k)| {
            let dir = install_dir(value(&k, "Install Dir"))?;
            let exe = main_exe(&dir);
            let name = Some(value(&k, "DisplayName")).filter(|n| !n.is_empty()).unwrap_or(key);
            (!exe.is_empty()).then(|| found("ea", name, exe, String::new(), dir.to_string_lossy().into_owned()))
        })
        .collect()
}

fn same(a: &Game, b: &Game) -> bool {
    if a.source == "steam" && b.source == "steam" {
        return a.steam_id == b.steam_id;
    }
    let equal = |x: &str, y: &str| !x.is_empty() && x.replace('/', r"\").eq_ignore_ascii_case(&y.replace('/', r"\"));
    (a.source == b.source && equal(&a.shop_id, &b.shop_id)) || equal(&a.launch, &b.launch) || equal(&a.path, &b.path) || equal(&a.dir, &b.dir)
}

/// Adds what is new, then fetches missing art (also for games added earlier). Returns how many are new.
#[tauri::command]
pub async fn import_games(app: AppHandle) -> Result<usize, String> {
    let steam = steam::root().ok().map(|root| steam::installed(&root));
    let steam_list = steam_games(steam.as_deref().unwrap_or_default());
    let shops = [epic_games(), gog_games()].concat();
    let installed = [steam_list, shops.clone(), ubisoft_games(), rockstar_games(), ea_games()].concat();
    let mut added = change_games(&app, |games| {
        let mut added = 0;
        for mut game in installed {
            if let Some(known) = games.iter_mut().find(|g| same(g, &game)) {
                // Older versions did not store the folder.
                if known.dir.is_empty() {
                    known.dir = game.dir;
                }
                continue;
            }
            game.id = format!("game_{}_{}", now(), games.len());
            games.push(game);
            added += 1;
        }
        if let Some(steam) = &steam {
            mark_missing(games, steam, drive_there);
        }
        mark_shops(games, &shops, is_gone);
        Ok(added)
    })?;
    app.emit("games-changed", ()).map_err(err)?;
    // Without Steam or network the rest of the import still runs.
    if let Ok(owned @ 1..) = add_owned(&app).await {
        added += owned;
        app.emit("games-changed", ()).map_err(err)?;
    }
    added += accounts::sync_all(&app).await;

    for game in store::games(&app)? {
        if game.hidden || game.missing || game.source == "emulator" || (game.cover.is_some() && game.hero.is_some() && game.icon.is_some()) {
            continue;
        }
        let appid = match game.steam_id {
            Some(id) => Some(id),
            None => art::find_appid(&game.name).await,
        };
        let Some(appid) = appid else { continue };
        change_games(&app, |games| {
            store::find(games, &game.id)?.steam_id = Some(appid);
            Ok(())
        })?;
        if art::fetch_steam_art(&app, &game.id, appid, false).await? {
            app.emit("games-changed", ()).map_err(err)?;
        }
    }
    for game in store::games(&app)?.into_iter().filter(|g| !g.sharp && !g.hidden && !g.missing && g.source != "emulator") {
        let Some(appid) = game.steam_id else { continue };
        if art::sharpen(&app, &game, appid).await? {
            app.emit("games-changed", ()).map_err(err)?;
        }
    }
    retro::auto(&app).await;
    let _ = library::label_games(&app).await; // offline: tried again at the next start
    missing_art(&app).await?;
    let _ = sgdb_refresh(app).await; // no key or offline: the pictures from Steam stay
    Ok(added)
}

/// Swaps the pictures of the whole library for the favourites on SteamGridDB, once per game. What the user chose stays.
#[tauri::command]
pub async fn sgdb_refresh(app: AppHandle) -> Result<(), String> {
    static RUNNING: AtomicBool = AtomicBool::new(false);
    if !art::has_sgdb_key(app.clone()) || RUNNING.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    let result = prefer_sgdb(&app).await;
    RUNNING.store(false, Ordering::SeqCst);
    let _ = app.emit("sgdb-progress", (0, 0));
    result
}

async fn prefer_sgdb(app: &AppHandle) -> Result<(), String> {
    // Banners are big: a game that is not installed gets its own when it is looked at.
    let kinds = |g: &Game| if g.missing { &art::SGDB_KINDS[..1] } else { &art::SGDB_KINDS[..] };
    let mut wanted = store::games(app)?;
    wanted.retain(|g| !g.hidden && !art::sgdb_open(g, kinds(g)).is_empty());
    wanted.sort_by_key(|g| g.missing);
    let mut done = 0;
    for group in wanted.chunks(8) {
        let _ = app.emit("sgdb-progress", (done, wanted.len()));
        let tasks: Vec<_> = group
            .iter()
            .map(|g| {
                let (app, id, kinds) = (app.clone(), g.id.clone(), kinds(g));
                tauri::async_runtime::spawn(async move { art::sgdb_prefer(&app, &id, kinds).await })
            })
            .collect();
        let mut failed = None;
        for task in tasks {
            failed = task.await.map_err(err)?.err().or(failed);
        }
        app.emit("games-changed", ()).map_err(err)?;
        // Offline, key withdrawn or too many questions: the rest waits for the next start.
        if let Some(e) = failed {
            return Err(e);
        }
        done += group.len();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_epic_manifest() {
        let item = r#"{"AppName":"Sugar","DisplayName":"Rocket League","InstallLocation":"D:\\Epic\\rocketleague",
            "AppCategories":["public","games"],"MainGameAppName":"Sugar"}"#;
        let game = epic_game(item).unwrap();
        assert_eq!(game.name, "Rocket League");
        assert_eq!(game.launch, "com.epicgames.launcher://apps/Sugar?action=launch&silent=true");
        assert!(epic_game(&item.replace("\"MainGameAppName\":\"Sugar\"", "\"MainGameAppName\":\"Base\"")).is_none());
        assert!(epic_game(&item.replace("\"AppName\":\"Sugar\"", "\"AppName\":\"a&calc\"")).is_none());
        assert!(epic_game(r#"{"AppName":"a","DisplayName":"A","AppCategories":["games"],"InstallLocation":"\\\\host\\share"}"#).is_none());
        assert!(epic_game(r#"{"AppName":"a","DisplayName":"A","AppCategories":["games"],"InstallLocation":"D:\\A"}"#).is_some());
    }

    #[test]
    fn marks_games_that_are_not_installed() {
        let game = |id: u64, dir: &str, archive: &str| Game {
            id: id.to_string(),
            source: "steam".into(),
            steam_id: Some(id),
            dir: dir.into(),
            archive: archive.into(),
            ..Game::default()
        };
        let mut games = [game(1, r"C:\old", ""), game(2, r"C:\gone", ""), game(3, r"C:\packed", "x.tar.zst"), game(4, r"X:\usb", ""), game(5, "", "")];
        games[0].missing = true;
        let installed = [(1, "a".to_string(), PathBuf::from(r"C:\new"))];
        let there = |dir: &str| !dir.starts_with('X');
        assert!(mark_missing(&mut games, &installed, there));
        assert_eq!(games.each_ref().map(|g| g.missing), [false, true, false, false, true]);
        assert_eq!(games[0].dir, r"C:\new");
        assert!(!mark_missing(&mut games, &installed, there));
    }

    #[test]
    fn follows_what_epic_and_gog_install() {
        let game = |source: &str, id: &str, dir: &str, missing: bool| Game { source: source.into(), shop_id: id.into(), dir: dir.into(), missing, ..Game::default() };
        let mut games = [game("gog", "1", "", true), game("gog", "2", r"C:\gone", false), game("gog", "", r"C:\gone", false), game("epic", "1", "", true)];
        let installed = [Game { path: r"C:\a\a.exe".into(), ..game("gog", "1", r"C:\a", false) }];
        assert!(mark_shops(&mut games, &installed, |dir| dir == r"C:\gone"));
        assert_eq!(games.each_ref().map(|g| g.missing), [false, true, false, true]);
        assert_eq!((games[0].dir.as_str(), games[0].path.as_str()), (r"C:\a", r"C:\a\a.exe"));
        assert!(!mark_shops(&mut games, &installed, |dir| dir == r"C:\gone"));
    }

    #[test]
    fn takes_only_games_from_the_store() {
        let item = serde_json::json!({ "id": 620, "type": 0, "name": "Portal 2" });
        assert!(owned_game(&item).is_some_and(|g| g.missing && g.source == "steam" && g.steam_id == Some(620)));
        for other in [r#"{"id":1,"type":11,"name":"OST"}"#, r#"{"id":228980,"type":0,"name":"Redist"}"#, r#"{"id":2,"success":15,"name":""}"#] {
            assert!(owned_game(&serde_json::from_str(other).unwrap()).is_none(), "{other}");
        }
    }

    #[test]
    #[ignore = "needs a Steam install and network"]
    fn counts_owned_games() {
        tauri::async_runtime::block_on(async {
            let ids = steam::owned(&steam::root().unwrap());
            let mut games = 0;
            for chunk in ids.chunks(50) {
                games += art::store_items(chunk).await.unwrap().iter().filter(|i| owned_game(i).is_some()).count();
            }
            println!("owned: {} apps, {games} games", ids.len());
            assert!(ids.len() > 300 && games > 0);
        });
    }

    #[test]
    #[ignore = "reads this PC"]
    fn lists_installed_games() {
        for g in [epic_games(), gog_games(), ubisoft_games(), rockstar_games(), ea_games()].concat() {
            println!("{} {} {} {}", g.source, g.name, g.path, g.launch);
        }
    }
}
