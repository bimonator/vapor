//! Box art for console games, ports and recomps from the libretro-thumbnails project on GitHub, no key needed.
use crate::art::{self, Hit};
use crate::emulators::clean_name;
use crate::library;
use crate::store::{self, Game, change_games, data_dir, err, find};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};
use tauri::async_runtime::Mutex;
use tauri::{AppHandle, Emitter};

pub const RAW: &str = "https://raw.githubusercontent.com/libretro-thumbnails/";

/// (repository, name shown, values of `Game::system` that mean this console).
const CONSOLES: [(&str, &str, &[&str]); 17] = [
    ("Nintendo_-_Nintendo_64", "Nintendo 64", &["n64"]),
    ("Nintendo_-_GameCube", "GameCube", &["gamecube", "gc"]),
    ("Nintendo_-_Wii", "Wii", &["wii"]),
    ("Nintendo_-_Wii_U", "Wii U", &["wiiu"]),
    ("Nintendo_-_Super_Nintendo_Entertainment_System", "SNES", &["snes"]),
    ("Nintendo_-_Nintendo_Entertainment_System", "NES", &["nes"]),
    ("Nintendo_-_Game_Boy", "Game Boy", &["gb", "gameboy"]),
    ("Nintendo_-_Game_Boy_Color", "Game Boy Color", &["gbc"]),
    ("Nintendo_-_Game_Boy_Advance", "Game Boy Advance", &["gba"]),
    ("Nintendo_-_Nintendo_DS", "Nintendo DS", &["ds", "nds"]),
    ("Nintendo_-_Nintendo_3DS", "Nintendo 3DS", &["3ds"]),
    ("Sony_-_PlayStation", "PlayStation", &["ps1", "psx"]),
    ("Sony_-_PlayStation_2", "PlayStation 2", &["ps2"]),
    ("Sony_-_PlayStation_Portable", "PSP", &["psp"]),
    ("Sega_-_Dreamcast", "Dreamcast", &["dreamcast"]),
    ("Sega_-_Mega_Drive_-_Genesis", "Mega Drive", &["megadrive", "genesis"]),
    ("Microsoft_-_Xbox_360", "Xbox 360", &["xbox360"]),
];
const WII: usize = 2;
/// Hit.id = console * STRIDE + position in its list.
const STRIDE: u64 = 1_000_000;
const MAX_LIST: usize = 40 * 1024 * 1024;
const KEEP: Duration = Duration::from_secs(30 * 24 * 3600);
const RETRY: Duration = Duration::from_secs(600);
const MAX_HITS: usize = 8;
const PROBE: usize = 6;

type Files = Arc<Vec<String>>;
/// Lists in memory, with the time until they are good.
static LISTS: LazyLock<Mutex<HashMap<usize, (Instant, Files)>>> = LazyLock::new(Default::default);

/// File names (without .png) of the box art in a GitHub tree answer. Symlinks are only other names.
fn boxarts(tree: &Value) -> Vec<String> {
    tree["tree"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| e["mode"].as_str() != Some("120000"))
        .filter_map(|e| e["path"].as_str()?.strip_prefix("Named_Boxarts/")?.strip_suffix(".png"))
        .filter(|name| !name.contains(['/', '\\']))
        .map(String::from)
        .collect()
}

async fn load(dir: std::path::PathBuf, console: usize) -> Option<Vec<String>> {
    let repo = CONSOLES[console].0;
    let file = dir.join(format!("{repo}.json"));
    let cached = || fs::read_to_string(&file).ok().and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok());
    let fresh = |f: &Path| fs::metadata(f).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|age| age < KEEP));
    if fresh(&file)
        && let Some(list) = cached()
    {
        return Some(list);
    }
    let link = format!("https://api.github.com/repos/libretro-thumbnails/{repo}/git/trees/master?recursive=1");
    let answer = art::download(&link, MAX_LIST).await.ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    let list = answer.map(|v| boxarts(&v)).filter(|l| !l.is_empty());
    match list {
        Some(list) => {
            let _ = serde_json::to_string(&list).map(|s| fs::write(&file, s));
            Some(list)
        }
        // Offline or GitHub's hourly limit: an old list beats none.
        None => cached(),
    }
}

/// All lists that can be had, six loading at a time.
async fn lists(app: &AppHandle) -> Vec<(usize, Files)> {
    let Ok(dir) = data_dir(app).map(|d| d.join("retro")) else { return Vec::new() };
    let _ = fs::create_dir_all(&dir);
    let mut known = LISTS.lock().await;
    let wanted: Vec<usize> = (0..CONSOLES.len()).filter(|i| known.get(i).is_none_or(|(until, _)| *until < Instant::now())).collect();
    for group in wanted.chunks(6) {
        let tasks: Vec<_> = group.iter().map(|&i| (i, tauri::async_runtime::spawn(load(dir.clone(), i)))).collect();
        for (i, task) in tasks {
            let entry = match task.await.ok().flatten() {
                Some(list) => (Instant::now() + KEEP, Arc::new(list)),
                None => (Instant::now() + RETRY, Files::default()),
            };
            known.insert(i, entry);
        }
    }
    let mut out: Vec<(usize, Files)> = known.iter().map(|(i, (_, list))| (*i, list.clone())).collect();
    out.sort_by_key(|l| l.0);
    out
}

/// Words that count: lowercase, nothing in brackets, no filler words.
fn words(name: &str) -> HashSet<String> {
    let mut depth = 0u32;
    let mut text = String::new();
    for c in name.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            '\'' | '’' => {}
            c if depth == 0 => text.push(if c.is_alphanumeric() { c } else { ' ' }),
            _ => {}
        }
    }
    let filler = ["the", "of", "a", "and"];
    text.to_lowercase().split_whitespace().filter(|w| !filler.contains(w)).map(String::from).collect()
}

/// Not the normal release, unless the query asks for it.
fn variant(file: &str, query: &str) -> bool {
    let (file, query) = (file.to_lowercase(), query.to_lowercase());
    let has = |text: &str, mark: &str| text.split(|c: char| !c.is_alphanumeric()).any(|w| w == mark);
    ["beta", "proto", "debug", "demo", "hack", "overdump", "redux", "sample", "kiosk", "aftermarket", "pirate", "unl"]
        .iter()
        .any(|m| has(&file, m) && !has(&query, m))
        || (file.contains("master quest") && !query.contains("master quest"))
}

fn region(file: &str) -> usize {
    ["(USA", "(World", "(Europe"].iter().position(|r| file.contains(r)).unwrap_or(3)
}

/// One game on one console with all its regional covers, best first.
struct Title {
    console: usize,
    name: String,
    files: Vec<String>,
    /// Position of the first file in the console's list.
    index: usize,
    extra: usize,
    variant: bool,
}

/// Titles holding all words of the query, fewest other words first.
fn search(lists: &[(usize, Files)], query: &str, system: &str) -> Vec<Title> {
    let want = words(query);
    if want.is_empty() {
        return Vec::new();
    }
    let mut found: HashMap<(usize, String), Vec<(bool, usize, usize, &String, usize, usize)>> = HashMap::new();
    for (console, files) in lists {
        for (index, file) in files.iter().enumerate() {
            let have = words(file);
            if want.is_subset(&have) {
                let key = (*console, clean_name(file));
                let entry = (variant(file, query), region(file), file.len(), file, index, have.len() - want.len());
                found.entry(key).or_default().push(entry);
            }
        }
    }
    let mut out: Vec<Title> = found
        .into_iter()
        .map(|((console, name), mut files)| {
            files.sort();
            let (variant, _, _, _, index, extra) = files[0];
            Title { console, name, index, extra, variant, files: files.into_iter().map(|f| f.3.clone()).collect() }
        })
        .collect();
    let system = art::normalize(system);
    let other = |t: &Title| !CONSOLES[t.console].2.contains(&system.as_str());
    out.sort_by(|a, b| (a.variant, a.extra, other(a), a.console, &a.name).cmp(&(b.variant, b.extra, other(b), b.console, &b.name)));
    out
}

/// The title to take without asking. Strict: a wrong picture is worse than none.
fn best(lists: &[(usize, Files)], name: &str, system: &str) -> Option<Title> {
    let count = words(name).len();
    // The console of the game beats a closer name elsewhere.
    let system_key = art::normalize(system);
    let mut list = search(lists, name, system);
    list.retain(|t| !t.variant && (t.extra == 0 || (count >= 2 && t.extra <= 2)));
    let own = list.iter().position(|t| CONSOLES[t.console].2.contains(&system_key.as_str()));
    (!list.is_empty()).then(|| list.swap_remove(own.unwrap_or(0)))
}

/// Every cover of the title behind a Hit.id.
fn title(lists: &[(usize, Files)], meta: u64) -> Option<Title> {
    let (console, index) = ((meta / STRIDE) as usize, (meta % STRIDE) as usize);
    let file = lists.iter().find(|l| l.0 == console)?.1.get(index)?;
    let name = clean_name(file);
    search(lists, &name, "").into_iter().find(|t| t.console == console && t.name == name)
}

fn link(console: usize, file: &str) -> Option<String> {
    let repo = CONSOLES.get(console)?.0;
    let file = format!("{file}.png");
    art::url(RAW.trim_end_matches('/'), &[repo, "master", "Named_Boxarts", &file]).ok().map(String::from)
}

/// Higher than wide, from the PNG header.
fn portrait(png: &[u8]) -> bool {
    let number = |at: usize| png.get(at..at + 4).and_then(|b| b.try_into().ok()).map(u32::from_be_bytes);
    png.starts_with(b"\x89PNG") && number(16).zip(number(20)).is_some_and(|(w, h)| h > w)
}

/// Links to the title's covers, best first. Wii's Virtual Console re-releases are the same games,
/// and have upright boxes where the old console's lie flat (N64).
fn candidates(lists: &[(usize, Files)], title: &Title) -> Vec<String> {
    let wii = lists.iter().filter(|l| l.0 == WII).flat_map(|l| l.1.iter());
    let again = wii.filter(|f| f.contains("(Virtual Console)") && clean_name(f) == title.name && !title.files.contains(f));
    let mut again: Vec<&String> = again.collect();
    again.sort_by_key(|f| (region(f), f.len()));
    let mut out: Vec<String> = title.files.iter().filter_map(|f| link(title.console, f)).collect();
    let at = out.len().min(PROBE - 2);
    out.splice(at..at, again.iter().filter_map(|f| link(WII, f)));
    out
}

/// The card is portrait: the first such cover of the title, else the first at all.
async fn picture(lists: &[(usize, Files)], title: &Title) -> Option<Vec<u8>> {
    let mut first = None;
    for link in candidates(lists, title).iter().take(PROBE) {
        let Ok(bytes) = art::download(link, art::MAX_IMAGE).await else { continue };
        if portrait(&bytes) {
            return Some(bytes);
        }
        first.get_or_insert(bytes);
    }
    first
}

pub async fn hits(app: &AppHandle, query: &str) -> Vec<Hit> {
    search(&lists(app).await, query, "")
        .into_iter()
        .take(MAX_HITS)
        .map(|t| Hit {
            source: "retro",
            id: t.console as u64 * STRIDE + t.index as u64,
            name: format!("{} ({})", t.name, CONSOLES[t.console].1),
        })
        .collect()
}

pub async fn covers(app: &AppHandle, meta: u64) -> Vec<String> {
    let lists = lists(app).await;
    title(&lists, meta).map(|t| candidates(&lists, &t)).unwrap_or_default()
}

/// Throws out what belongs to another Steam game. Steam games keep theirs: the id is what starts them.
fn unmatch(app: &AppHandle, id: &str, name: Option<String>) -> Result<Game, String> {
    change_games(app, |games| {
        let game = find(games, id)?;
        if game.source == "steam" {
            return Ok(game.clone());
        }
        if game.steam_id.take().is_some() {
            for art in [&mut game.hero, &mut game.logo, &mut game.icon] {
                if let Some(old) = art.take() {
                    let _ = fs::remove_file(old);
                }
            }
            if game.labelled != "hand" {
                game.labels.clear();
                game.labelled.clear();
            }
        }
        if let Some(name) = name {
            game.name = name;
        }
        Ok(game.clone())
    })
}

/// apply_meta for a retro hit.
pub async fn choose(app: &AppHandle, id: &str, meta: u64) -> Result<Game, String> {
    let lists = lists(app).await;
    let title = title(&lists, meta).ok_or("Treffer nicht gefunden, bitte neu suchen")?;
    let bytes = picture(&lists, &title).await.ok_or("Keine Bilder gefunden, bitte eigene Datei wählen")?;
    art::store_art(app, id, "cover", &bytes)?;
    art::chosen(app, id, &["cover"])?;
    let game = unmatch(app, id, Some(title.name))?;
    let _ = library::label_games(app).await; // offline: tried again at the next start
    Ok(game)
}

/// A cover for a game that has none. True if one was found.
pub async fn cover(app: &AppHandle, game: &Game) -> bool {
    let lists = lists(app).await;
    let Some(title) = best(&lists, &game.name, &game.system) else { return false };
    let Some(bytes) = picture(&lists, &title).await else { return false };
    // The user may have chosen one meanwhile.
    store::game(app, &game.id).is_ok_and(|g| g.cover.is_none()) && art::store_art(app, &game.id, "cover", &bytes).is_ok()
}

/// Games whose Steam match has not a single word in common with their name, like a port whose .exe is called Hookshot.
async fn wrong_matches(games: &[Game]) -> Result<Vec<&Game>, String> {
    let matched: Vec<&Game> = games.iter().filter(|g| g.steam_id.is_some()).collect();
    let mut out = Vec::new();
    for group in matched.chunks(50) {
        let ids: Vec<u64> = group.iter().filter_map(|g| g.steam_id).collect();
        let items = art::store_items(&ids).await?;
        out.extend(group.iter().filter(|g| {
            let steam = items.iter().find(|i| i["id"].as_u64() == g.steam_id).and_then(|i| i["name"].as_str());
            steam.is_some_and(|n| !n.is_empty() && words(n).is_disjoint(&words(&g.name)))
        }));
    }
    Ok(out)
}

/// Fills in what the other sources could not. Failures are silent and tried again at the next start.
pub async fn auto(app: &AppHandle) {
    let _ = fill(app).await;
}

async fn fill(app: &AppHandle) -> Result<(), String> {
    let mut games = store::games(app)?;
    games.retain(|g| !g.hidden && (g.source == "manual" || g.source == "emulator"));
    let wrong = wrong_matches(&games).await.unwrap_or_default();
    for game in &wrong {
        let lists = lists(app).await;
        let Some(title) = best(&lists, &game.name, &game.system) else { continue };
        let Some(bytes) = picture(&lists, &title).await else { continue };
        art::store_art(app, &game.id, "cover", &bytes)?;
        // The user's name stays.
        unmatch(app, &game.id, None)?;
        app.emit("games-changed", ()).map_err(err)?;
    }
    for game in games.iter().filter(|g| g.cover.is_none() && !wrong.iter().any(|w| w.id == g.id)) {
        if cover(app, game).await {
            app.emit("games-changed", ()).map_err(err)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lists_of(n64: &[&str]) -> Vec<(usize, Files)> {
        vec![(0, Arc::new(n64.iter().map(|s| s.to_string()).collect()))]
    }

    #[test]
    fn matches_titles_by_words() {
        let lists = lists_of(&[
            "Legend of Zelda, The - Ocarina of Time (USA) (Beta)",
            "Legend of Zelda, The - Ocarina of Time - Master Quest (USA) (GameCube)",
            "Legend of Zelda, The - Ocarina of Time (USA)",
            "Legend of Zelda, The - Ocarina of Time (USA) (GameCube)",
            "Legend of Zelda, The - Majora's Mask (USA)",
            "Hookshot Heroes Deluxe (USA)",
            "Red Dead Redemption 2 (USA)",
        ]);
        let found = search(&lists, "Zelda Ocarina of Time", "");
        assert_eq!(found[0].name, "The Legend of Zelda - Ocarina of Time");
        assert_eq!(found[0].files[0], "Legend of Zelda, The - Ocarina of Time (USA)");
        assert!(found[0].files.last().unwrap().contains("(Beta)"));
        assert!(found.last().unwrap().name.ends_with("Master Quest"));
        assert_eq!(best(&lists, "Zelda Ocarina of Time", "port").unwrap().index, 2);
        assert_eq!(best(&lists, "Zelda Majoras Mask", "").unwrap().index, 4);
        assert!(best(&lists, "Hookshot", "").is_none() && best(&lists, "RDR2", "").is_none() && best(&lists, "Zelda", "").is_none());
        assert!(search(&lists, "the of", "").is_empty());
        assert_eq!(title(&lists, found[0].index as u64).unwrap().files, found[0].files);
        assert!(title(&lists, 999).is_none() && title(&lists, u64::MAX).is_none());
    }

    #[test]
    fn adds_virtual_console_covers() {
        let mut lists = lists_of(&["Zelda (USA)", "Zelda (Europe)"]);
        lists.push((WII, Arc::new(vec!["Zelda (USA) (Virtual Console)".into(), "Zelda (USA)".into()])));
        let title = best(&lists, "Zelda", "n64").unwrap();
        let links = candidates(&lists, &title);
        assert_eq!(links.len(), 3);
        assert!(links[2].ends_with("Zelda%20(USA)%20(Virtual%20Console).png") && links[2].contains("Nintendo_-_Wii/"));
    }

    #[test]
    fn reads_trees_and_png_shape() {
        let tree = serde_json::json!({ "tree": [
            { "path": "Named_Boxarts/A (USA).png", "mode": "100644" },
            { "path": "Named_Boxarts/B.png", "mode": "120000" },
            { "path": "Named_Titles/C.png", "mode": "100644" },
        ] });
        assert_eq!(boxarts(&tree), ["A (USA)"]);
        let png = |w: u32, h: u32| [&b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR"[..], &w.to_be_bytes(), &h.to_be_bytes()].concat();
        assert!(portrait(&png(357, 512)) && !portrait(&png(512, 357)) && !portrait(&png(357, 512)[..20]) && !portrait(b"x"));
        assert!(link(0, "A & B (USA)").unwrap().ends_with("/Named_Boxarts/A%20&%20B%20(USA).png"));
    }

    #[test]
    #[ignore = "needs network"]
    fn finds_a_portrait_zelda_cover() {
        tauri::async_runtime::block_on(async {
            let dir = std::env::temp_dir().join(format!("gl-retro-{}", store::now()));
            fs::create_dir_all(&dir).unwrap();
            let mut lists = Vec::new();
            for i in 0..CONSOLES.len() {
                // GitHub allows 60 lists an hour without a key.
                match load(dir.clone(), i).await {
                    Some(list) => lists.push((i, Arc::new(list))),
                    None => println!("no list: {}", CONSOLES[i].1),
                }
            }
            let title = best(&lists, "Zelda Ocarina of Time", "").unwrap();
            println!("{} lists, {} ({}): {:?}", lists.len(), title.name, CONSOLES[title.console].1, title.files);
            assert!(portrait(&picture(&lists, &title).await.unwrap()));
            fs::remove_dir_all(dir).unwrap();
        });
    }
}
