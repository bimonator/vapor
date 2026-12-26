//! The user's own game folder: whatever lies in it as a folder of its own joins the library by itself.
use crate::discover;
use crate::loader;
use crate::launchers::main_exe;
use crate::storage;
use crate::store::{self, Game, change_games, err, now};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf, Prefix};
use std::time::Duration;
use tauri::AppHandle;

/// A folder that changed just now may still be copied or unpacked.
const SETTLED: Duration = Duration::from_secs(30);
/// Many archives unpack into a folder within the folder, some engines hide the game in Binaries\Win64.
const DEPTH: usize = 3;

/// folder.json
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Own {
    path: String,
    /// Folders that were added once: a game the user removed must not come back at the next look.
    taken: HashSet<String>,
}

fn file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(store::data_dir(app)?.join("folder.json"))
}

fn read(app: &AppHandle) -> Result<Own, String> {
    match fs::read(file(app)?) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(err),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Own::default()),
        Err(e) => Err(err(e)),
    }
}

fn write(app: &AppHandle, own: &Own) -> Result<(), String> {
    store::save(&file(app)?, serde_json::to_vec(own).map_err(err)?)
}

/// A folder on a local drive that can hold nothing but games. Drives as a whole and Windows' own folders would fill the library with programs.
fn check(dir: &Path) -> Result<(), String> {
    let mut parts = dir.components();
    let local = matches!(parts.next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)));
    let top = parts.nth(1).map(|c| c.as_os_str().to_string_lossy().to_lowercase());
    let system = ["windows", "program files", "program files (x86)", "programdata"];
    let whole = top.as_deref().is_none_or(|t| system.contains(&t) && dir.components().count() < 4 || t == "windows");
    if !local || whole || crate::broad(&dir.to_string_lossy()) || dir.components().any(|c| c == Component::ParentDir) || !dir.is_dir() {
        return Err("Bitte einen Ordner wählen, in dem nur Spiele liegen".into());
    }
    Ok(())
}

/// "Elden.Ring.v1.10-ABC" and "Celeste (Windows) [1.4]" are named by whoever packed them.
fn clean_name(folder: &str) -> String {
    let mut depth = 0;
    let plain: String = folder
        .chars()
        .filter(|c| {
            depth += i32::from(matches!(c, '(' | '['));
            let keep = depth == 0;
            depth -= i32::from(matches!(c, ')' | ']') && depth > 0);
            keep
        })
        .collect();
    let spaced = plain.trim().contains([' ', '_']);
    let words: Vec<&str> = plain.split(|c: char| c == '_' || c == ' ' || (!spaced && c == '.')).filter(|w| !w.is_empty()).collect();
    let version = |w: &str| {
        let digits = w.strip_prefix(['v', 'V']);
        digits.is_some_and(|d| d.starts_with(|c: char| c.is_ascii_digit())) || (w.contains('.') && w.chars().all(|c| c.is_ascii_digit() || c == '.'))
    };
    let end = words.iter().skip(1).position(|w| version(w)).map_or(words.len(), |i| i + 1);
    let name = words[..end].join(" ");
    if name.is_empty() { folder.into() } else { name }
}

fn folders(dir: &Path) -> Vec<PathBuf> {
    // is_dir() of the entry is false for links, so a junction cannot lead out of the folder.
    fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect()
}

/// The .exe closest to the top.
fn find_exe(dir: &Path) -> Option<String> {
    let mut level = vec![dir.to_path_buf()];
    for _ in 0..DEPTH {
        let size = |p: &String| fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        if let Some(exe) = level.iter().map(|d| main_exe(d)).filter(|p| !p.is_empty()).max_by_key(size) {
            return Some(exe);
        }
        level = level.iter().flat_map(|d| folders(d)).filter(|d| !d.to_string_lossy().to_lowercase().contains("redist")).collect();
    }
    None
}

fn key(path: &str) -> String {
    path.replace('/', r"\").trim_end_matches('\\').to_lowercase()
}

fn within(path: &str, dir: &str) -> bool {
    let (path, dir) = (key(path), key(dir));
    path == dir || path.strip_prefix(&dir).is_some_and(|rest| rest.starts_with('\\'))
}

/// The folder of a game that is nothing but a folder in the user's game folder: only those may Vapor throw away.
/// Not a link (a moved game), and no other game of the library inside.
fn own_folder(own: &Own, game: &Game, games: &[Game]) -> Option<PathBuf> {
    let dir = PathBuf::from(&game.dir);
    let direct = !own.path.is_empty() && !crate::broad(&own.path) && dir.parent().is_some_and(|p| key(&p.to_string_lossy()) == key(&own.path));
    let shared = games.iter().any(|g| g.id != game.id && !g.hidden && (within(&g.path, &game.dir) || within(&g.dir, &game.dir)));
    let real = fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink());
    (game.source == "manual" && direct && !shared && real && !dir.ends_with("..")).then_some(dir)
}

pub fn own_dir(app: &AppHandle, game: &Game) -> Result<Option<PathBuf>, String> {
    Ok(own_folder(&read(app)?, game, &store::games(app)?))
}

/// New games in the folder. Those another launcher already brought along stay with it.
fn fresh(own: &Own, games: &[Game], settled: impl Fn(&Path) -> bool) -> Vec<Game> {
    folders(Path::new(&own.path))
        .into_iter()
        .filter_map(|dir| {
            let text = dir.to_string_lossy().into_owned();
            let known = own.taken.contains(&key(&text)) || games.iter().any(|g| within(&g.dir, &text) || within(&g.path, &text));
            // Vapor's own downloads belong to the shop's entry.
            if known || dir.join(loader::MARK).exists() || !settled(&dir) {
                return None;
            }
            let name = clean_name(&dir.file_name()?.to_string_lossy());
            let path = find_exe(&dir)?;
            let port = discover::port(Path::new(&path));
            let system = if port.is_some() { "port".into() } else { String::new() };
            Some(Game { source: "manual".into(), name: port.unwrap_or(name), path, dir: text, system, ..Game::default() })
        })
        .collect()
}

/// Games added by hand only know their .exe. If it lies in this folder, the game's own folder is clear and nobody has to name it.
fn adopt(own: &Own, games: &mut [Game]) -> bool {
    let mut changed = false;
    for dir in folders(Path::new(&own.path)) {
        let text = dir.to_string_lossy().into_owned();
        let mut inside = games.iter_mut().filter(|g| within(&g.path, &text) || within(&g.dir, &text));
        // Two games in one folder: that is a collection, not the folder of either.
        if let (Some(game), None) = (inside.next(), inside.next())
            && game.source == "manual"
            && game.dir.is_empty()
        {
            game.dir = text;
            changed = true;
        }
    }
    changed
}

/// A game deleted in the Explorer keeps its playtime, but it is not there any more.
fn mark_gone(own: &Own, games: &mut [Game]) -> bool {
    let mut changed = false;
    for g in games.iter_mut().filter(|g| g.source == "manual" && !g.dir.is_empty() && g.archive.is_empty() && !storage::busy(&g.id)) {
        if within(&g.dir, &own.path) {
            let gone = fs::symlink_metadata(&g.dir).is_err();
            changed |= gone != g.missing;
            g.missing = gone;
        }
    }
    changed
}

/// Looks into the folder. Returns how many games are new; their pictures come with import_games.
#[tauri::command]
pub async fn scan_folder(app: AppHandle) -> Result<usize, String> {
    let mut own = read(&app)?;
    // Not set, or on a drive that is unplugged.
    if own.path.is_empty() || !Path::new(&own.path).is_dir() {
        return Ok(0);
    }
    let settled = |dir: &Path| {
        let meta = fs::metadata(dir);
        let ages = meta.iter().flat_map(|m| [m.modified(), m.created()]).flatten().map(|t| t.elapsed().unwrap_or_default());
        ages.min().is_none_or(|age| age > SETTLED)
    };
    let games = store::games(&app)?;
    let mut copy = games.clone();
    if fresh(&own, &games, settled).is_empty() && !adopt(&own, &mut copy) && !mark_gone(&own, &mut copy) {
        return Ok(0);
    }
    // Again under the lock: two looks at once must not add a game twice.
    let added = change_games(&app, |games| {
        adopt(&own, games);
        mark_gone(&own, games);
        let new = fresh(&own, games, settled);
        let dirs: Vec<String> = new.iter().map(|g| key(&g.dir)).collect();
        for mut game in new {
            game.id = format!("game_{}_{}", now(), games.len());
            games.push(game);
        }
        Ok(dirs)
    })?;
    own.taken.retain(|dir| Path::new(dir).is_dir()); // deleted and copied there again: welcome back
    own.taken.extend(added.iter().cloned());
    write(&app, &own)?;
    Ok(added.len())
}

#[tauri::command]
pub fn game_folder(app: AppHandle) -> Result<String, String> {
    Ok(read(&app)?.path)
}

/// An empty path forgets the folder, the games in the library stay.
#[tauri::command]
pub fn set_game_folder(app: AppHandle, path: String) -> Result<(), String> {
    let path = path.replace('/', r"\").trim_end_matches('\\').to_string();
    if !path.is_empty() {
        check(Path::new(&path))?;
    }
    write(&app, &Own { path, ..Own::default() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_folders() {
        for (folder, name) in [
            ("Elden.Ring.v1.10-ABC", "Elden Ring"),
            ("Celeste (Windows) [1.4]", "Celeste"),
            ("Hollow_Knight_1.5.78", "Hollow Knight"),
            ("Portal 2", "Portal 2"),
            ("Dr. Langeskov", "Dr. Langeskov"),
            ("2064 Read Only Memories", "2064 Read Only Memories"),
            ("(x)", "(x)"),
        ] {
            assert_eq!(clean_name(folder), name);
        }
    }

    #[test]
    fn refuses_folders_that_hold_more_than_games() {
        for bad in ["", r"C:\", r"C:\Windows", r"C:\Windows\System32", r"C:\Program Files", r"\\host\share\games", r"games", r"C:\Users\..\Windows"] {
            assert!(check(Path::new(bad)).is_err(), "{bad}");
        }
        assert!(check(&std::env::temp_dir()).is_ok());
    }

    #[test]
    fn finds_each_new_game_once() {
        let root = std::env::temp_dir().join(format!("vapor-folder-{}", std::process::id()));
        for (path, size) in [(r"One\One.exe", 9), (r"One\UnityCrashHandler64.exe", 99), (r"Two\Two\Binaries\Two.exe", 5), (r"Known\k.exe", 1), (r"Removed\r.exe", 1), (r"Empty\readme.txt", 1)] {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, vec![0; size]).unwrap();
        }
        let at = |name: &str| root.join(name).to_string_lossy().into_owned();
        let mut own = Own { path: root.to_string_lossy().into_owned(), taken: [key(&at("Removed"))].into() };
        let mut games = vec![Game { source: "gog".into(), dir: at("known"), ..Game::default() }];
        let mut new = fresh(&own, &games, |_| true);
        new.sort_by(|a, b| a.name.cmp(&b.name));
        assert_eq!(new.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(), ["One", "Two"]);
        assert!(new[0].path.ends_with(r"One\One.exe") && new[1].path.ends_with(r"Binaries\Two.exe"));
        assert!(fresh(&own, &games, |_| false).is_empty());

        games.extend(new);
        assert!(fresh(&own, &games, |_| true).is_empty() && !mark_gone(&own, &mut games));
        fs::remove_dir_all(root.join("One")).unwrap();
        assert!(mark_gone(&own, &mut games));
        assert_eq!(games.iter().map(|g| g.missing).collect::<Vec<_>>(), [false, true, false]);
        let loose = |name: &str| Game { source: "manual".into(), path: at(name), ..Game::default() };
        let mut loose = [loose(r"Two\Two\Binaries\Two.exe"), loose(r"Removed\r.exe"), loose(r"Removed\s.exe"), loose("t.exe")];
        assert!(adopt(&own, &mut loose) && !adopt(&own, &mut loose));
        assert_eq!(loose.iter().map(|g| g.dir.clone()).collect::<Vec<_>>(), [at("Two"), String::new(), String::new(), String::new()]);
        own.path = at("One");
        assert!(!within(&at("One2"), &own.path) && within(&at(r"One\x"), &own.path));
        fs::remove_dir_all(&root).unwrap();
    }
}
