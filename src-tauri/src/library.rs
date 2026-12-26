//! Order in the library: genres and features from Steam or by hand, own categories, folders of a game.
use crate::art;
use crate::store::{self, Game, change_games, err, find};
use serde_json::{Value, json};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use tauri::{AppHandle, Emitter};

/// Our key and Steam's tag ids for it. The names are in the frontend (LABELS in library.js).
const GENRES: [(&str, &[u64]); 15] = [
    ("shooter", &[1774, 1663, 3814]),
    ("story", &[1742]),
    ("action", &[19]),
    ("adventure", &[21]),
    ("rpg", &[122]),
    ("openworld", &[1695]),
    ("strategy", &[9]),
    ("simulation", &[599]),
    ("racing", &[699]),
    ("sports", &[701]),
    ("fighting", &[1743]),
    ("horror", &[1667]),
    ("survival", &[1662]),
    ("puzzle", &[1664]),
    ("platformer", &[1625]),
];
/// Our key and Steam's category ids for it.
const FEATURES: [(&str, &[u64]); 5] =
    [("single", &[2]), ("multi", &[1]), ("coop", &[9]), ("controller", &[18, 28]), ("playstation", &[55, 56, 57, 58])];
/// Players vote tags, best first. Further down they get odd (Portal 2 is a "first-person shooter" on place 14).
const TOP_TAGS: usize = 10;
const MAX_NAME: usize = 40;

/// Labels of one entry of IStoreBrowseService/GetItems, None if the store knows nothing about it.
fn labels(item: &Value) -> Option<Vec<String>> {
    let ids = |v: &Value| v.as_array().into_iter().flatten().filter_map(Value::as_u64).collect::<Vec<_>>();
    let mut tags = ids(&item["tagids"]);
    tags.truncate(TOP_TAGS);
    let groups = &item["categories"];
    let features = [ids(&groups["supported_player_categoryids"]), ids(&groups["controller_categoryids"])].concat();
    let hit = |table: &[(&str, &[u64])], have: &[u64]| {
        table.iter().filter(|(_, want)| want.iter().any(|id| have.contains(id))).map(|(key, _)| key.to_string()).collect::<Vec<_>>()
    };
    (!tags.is_empty() || !features.is_empty()).then(|| [hit(&GENRES, &tags), hit(&FEATURES, &features)].concat())
}

/// "steam" is from before PlayStation support was read, those are asked once more.
fn unlabelled(game: &Game) -> bool {
    matches!(game.labelled.as_str(), "" | "steam")
}

/// Fetches genres and features for every game that has a Steam id but no labels yet.
pub async fn label_games(app: &AppHandle) -> Result<(), String> {
    let mut wanted: Vec<u64> = store::games(app)?.iter().filter(|g| unlabelled(g) && !g.hidden).filter_map(|g| g.steam_id).collect();
    wanted.sort_unstable();
    wanted.dedup();
    for ids in wanted.chunks(50) {
        let input = json!({
            "ids": ids.iter().map(|id| json!({ "appid": id })).collect::<Vec<_>>(),
            "context": { "language": "german", "country_code": "DE" },
            "data_request": { "include_tag_count": 20, "include_categories": true },
        });
        let mut url = art::url("https://api.steampowered.com", &["IStoreBrowseService", "GetItems", "v1"])?;
        url.query_pairs_mut().append_pair("input_json", &input.to_string());
        let answer = art::get_json(url, None).await?;
        change_games(app, |games| {
            for item in answer["response"]["store_items"].as_array().into_iter().flatten() {
                let (Some(id), Some(list)) = (item["appid"].as_u64(), labels(item)) else { continue };
                for game in games.iter_mut().filter(|g| g.steam_id == Some(id) && unlabelled(g)) {
                    game.labels = list.clone();
                    game.labelled = "steam2".into();
                }
            }
            Ok(())
        })?;
        app.emit("games-changed", ()).map_err(err)?;
    }
    Ok(())
}

#[tauri::command]
pub fn set_labels(app: AppHandle, id: String, labels: Vec<String>) -> Result<(), String> {
    let known = |l: &String| GENRES.iter().chain(&FEATURES).any(|(key, _)| key == l);
    if !labels.iter().all(known) {
        return Err("Unbekanntes Merkmal".into());
    }
    change_games(&app, |games| {
        let game = find(games, &id)?;
        game.labels = labels;
        game.labelled = "hand".into();
        Ok(())
    })
}

// --- own categories: they exist as long as a game is in them ---

/// Puts exactly these games into category `name`, which was called `old` before. No games = the category is gone.
/// A name that differs only in case from another category joins that one.
fn assign(games: &mut [Game], old: Option<&str>, name: &str, ids: &[String]) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME {
        return Err(format!("Der Name braucht 1 bis {MAX_NAME} Zeichen"));
    }
    let taken = games.iter().filter(|g| !g.hidden).flat_map(|g| &g.categories).find(|c| Some(c.as_str()) != old && c.to_lowercase() == name.to_lowercase());
    let name = taken.cloned().unwrap_or_else(|| name.into());
    for game in games {
        game.categories.retain(|c| Some(c.as_str()) != old);
        if ids.contains(&game.id) && !game.categories.contains(&name) {
            game.categories.push(name.clone());
        }
    }
    Ok(())
}

#[tauri::command]
pub fn save_category(app: AppHandle, old: Option<String>, name: String, ids: Vec<String>) -> Result<(), String> {
    change_games(&app, |games| assign(games, old.as_deref(), &name, &ids))
}

// --- folders ---

fn folder(game: &Game) -> PathBuf {
    if game.dir.is_empty() {
        return Path::new(&game.path).parent().map(Path::to_path_buf).unwrap_or_default();
    }
    PathBuf::from(&game.dir)
}

/// Opens the game's folder or its mod folder. Takes an id, not a path.
#[tauri::command]
pub fn open_folder(app: AppHandle, id: String, mods: bool) -> Result<(), String> {
    let game = store::game(&app, &id)?;
    let dir = if mods { PathBuf::from(&game.mods) } else { folder(&game) };
    // Only a folder: the Explorer would start a program or open a document.
    if !dir.is_absolute() || !dir.is_dir() {
        return Err(format!("Ordner nicht gefunden: {}", dir.display()));
    }
    explore(&dir)
}

/// Into the recycle bin. Windows asks itself if the folder is too big for it and would be gone for good.
pub fn recycle(dir: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::{FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_WANTNUKEWARNING, SHFILEOPSTRUCTW, SHFileOperationW};
    // The list of paths ends with two zeros.
    let from: Vec<u16> = dir.as_os_str().encode_wide().chain([0, 0]).collect();
    let mut order = SHFILEOPSTRUCTW { wFunc: FO_DELETE, pFrom: from.as_ptr(), fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING) as u16, ..Default::default() };
    // SAFETY: `from` outlives the call.
    let code = unsafe { SHFileOperationW(&mut order) };
    if code != 0 || order.fAnyOperationsAborted != 0 || dir.exists() {
        return Err("Nicht gelöscht. Läuft noch etwas aus dem Ordner?".into());
    }
    Ok(())
}

pub fn explore(dir: &Path) -> Result<(), String> {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    // Quoted by hand: the Explorer splits an unquoted path at commas. Windows allows no quotes in names.
    let quoted = format!("\"{}\"", dir.to_string_lossy().replace('/', r"\"));
    Command::new(Path::new(&root).join("explorer.exe")).raw_arg(quoted).spawn().map_err(err)?;
    Ok(())
}

#[tauri::command]
pub fn set_mods(app: AppHandle, id: String, dir: String) -> Result<(), String> {
    if !Path::new(&dir).is_absolute() || !Path::new(&dir).is_dir() {
        return Err("Ordner kann nicht festgelegt werden".into());
    }
    change_games(&app, |games| {
        find(games, &id)?.mods = dir;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_steam_labels() {
        let portal = json!({ "tagids": [4182, 1625, 1664, 3839, 5923, 1742, 5537, 4136, 7208, 5395, 1685, 4106, 19, 1663],
            "categories": { "supported_player_categoryids": [2, 1, 9, 38], "controller_categoryids": [28, 55] } });
        assert_eq!(labels(&portal).unwrap(), ["story", "puzzle", "platformer", "single", "multi", "coop", "controller", "playstation"]);
        assert_eq!(labels(&json!({ "tagids": [4182, 1663] })).unwrap(), ["shooter"]);
        assert!(labels(&json!({ "success": 2 })).is_none());
    }

    #[test]
    fn assigns_renames_and_joins_categories() {
        let mut games: Vec<Game> = ["a", "b", "c"].map(|id| Game { id: id.into(), ..Game::default() }).into();
        let ids = |list: &[&str]| list.iter().map(|i| i.to_string()).collect::<Vec<_>>();
        let state = |games: &[Game]| games.iter().map(|g| g.categories.join(",")).collect::<Vec<_>>().join("|");
        assign(&mut games, None, " Story ", &ids(&["a", "b"])).unwrap();
        assign(&mut games, None, "Koop", &ids(&["b", "c"])).unwrap();
        assert_eq!(state(&games), "Story|Story,Koop|Koop");
        assign(&mut games, Some("Story"), "STORY", &ids(&["a"])).unwrap();
        assert_eq!(state(&games), "STORY|Koop|Koop");
        assign(&mut games, Some("STORY"), "koop", &ids(&["a"])).unwrap();
        assert_eq!(state(&games), "Koop|Koop|Koop");
        assert!(assign(&mut games, Some("Koop"), "  ", &[]).is_err() && assign(&mut games, None, &"x".repeat(41), &[]).is_err());
        assign(&mut games, Some("Koop"), "Koop", &[]).unwrap();
        assert_eq!(state(&games), "||");
    }
}
