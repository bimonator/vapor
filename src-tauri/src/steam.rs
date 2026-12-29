//! Steam's own files: installed games, cached art, playtime, unlocked achievements. Read only.
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
use winreg::RegKey;
use winreg::enums::HKEY_CURRENT_USER;

/// Steam's install folder, from the registry with the usual location as fallback.
pub fn root() -> Result<PathBuf, String> {
    let path = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Valve\Steam")
        .and_then(|k| k.get_value::<String, _>("SteamPath"))
        .unwrap_or_else(|_| r"C:\Program Files (x86)\Steam".into());
    let dir = PathBuf::from(path.replace('/', r"\"));
    if dir.join("steam.exe").is_file() { Ok(dir) } else { Err("Steam wurde nicht gefunden".into()) }
}

/// All values of one key in Steam's `"key"  "value"` text format.
fn values<'a>(text: &'a str, key: &'a str) -> impl Iterator<Item = String> + 'a {
    text.lines().filter_map(move |line| {
        let mut parts = line.split('"');
        let (k, v) = (parts.nth(1)?, parts.nth(1)?);
        (k == key).then(|| v.replace(r"\\", r"\"))
    })
}

/// A plain folder name, so a forged manifest cannot point anywhere else.
fn single_folder(name: &str) -> bool {
    let mut parts = Path::new(name).components();
    matches!((parts.next(), parts.next()), (Some(Component::Normal(_)), None))
}

/// Number and path of the library folders, numbered the way Steam's own commands count them.
fn parse_libraries(text: &str) -> Vec<(u32, PathBuf)> {
    let mut index = None;
    text.lines()
        .filter_map(|line| {
            let words: Vec<&str> = line.split('"').skip(1).step_by(2).collect();
            match words[..] {
                [number] => index = number.parse().ok().or(index),
                ["path", path] => return Some((index?, PathBuf::from(path.replace(r"\\", r"\")))),
                _ => {}
            }
            None
        })
        .collect()
}

pub fn libraries(root: &Path) -> Vec<(u32, PathBuf)> {
    parse_libraries(&fs::read_to_string(root.join("steamapps/libraryfolders.vdf")).unwrap_or_default())
}

/// Every appmanifest with its text, from all library folders.
fn manifests(root: &Path) -> Vec<(PathBuf, String)> {
    let libraries = fs::read_to_string(root.join("steamapps/libraryfolders.vdf")).unwrap_or_default();
    let mut dirs: Vec<PathBuf> = values(&libraries, "path").map(PathBuf::from).collect();
    dirs.push(root.to_path_buf());
    dirs.iter()
        .filter_map(|d| fs::read_dir(d.join("steamapps")).ok())
        .flatten()
        .flatten()
        .filter(|f| {
            let name = f.file_name().to_string_lossy().into_owned();
            name.starts_with("appmanifest_") && name.ends_with(".acf")
        })
        .filter_map(|f| Some((f.path(), fs::read_to_string(f.path()).ok()?)))
        .collect()
}

/// Bit 4 of StateFlags: everything is there. An update that is running keeps it, a first download does not have it yet.
fn complete(manifest: &str) -> bool {
    values(manifest, "StateFlags").next().and_then(|f| f.parse::<u64>().ok()).is_none_or(|flags| flags & 4 != 0)
}

/// Downloaded and total bytes of a game that Steam is installing right now.
fn progress(manifest: &str) -> Option<(u64, u64)> {
    let number = |key| values(manifest, key).next().and_then(|v| v.parse().ok()).unwrap_or(0);
    let total = number("BytesToDownload");
    (!complete(manifest)).then(|| (number("BytesDownloaded").min(total), total))
}

/// (app id, downloaded, total) of everything Steam is still installing.
pub fn downloads(root: &Path) -> Vec<(u64, u64, u64)> {
    manifests(root)
        .iter()
        .filter_map(|(_, text)| {
            let (done, total) = progress(text)?;
            Some((values(text, "appid").next()?.parse().ok()?, done, total))
        })
        .collect()
}

/// (app id, name, install folder) of every installed game.
pub fn installed(root: &Path) -> Vec<(u64, String, PathBuf)> {
    let mut found: Vec<(u64, String, PathBuf)> = manifests(root)
        .into_iter()
        .filter(|(_, text)| complete(text))
        .filter_map(|(path, text)| {
            let id = values(&text, "appid").next()?.parse().ok()?;
            let name = values(&text, "name").next()?;
            let folder = values(&text, "installdir").next().filter(|d| single_folder(d))?;
            let dir = path.parent()?.join("common").join(folder);
            Some((id, name, dir))
        })
        .filter(|(id, name, _)| !tool(*id, name))
        .collect();
    found.sort();
    found.dedup_by_key(|g| g.0);
    found
}

/// All "appids" or "depotids" in appcache/packageinfo.vdf, the packages Steam knows for the accounts on this PC.
fn parse_packages(b: &[u8], list: &str) -> Vec<u64> {
    let mut out = Vec::new();
    let version = b.first().copied().unwrap_or_default();
    if version < 0x27 {
        return out;
    }
    // Magic and universe, then one record per package: id, sha, change number, token (since 0x28), key/values.
    let head = if version >= 0x28 { 4 + 20 + 4 + 8 } else { 4 + 20 + 4 };
    let mut at = 8;
    while let Some(id) = b.get(at..at + 4) {
        if id == [0xFF; 4] {
            break;
        }
        at += head;
        let Some(package) = parse_map(b, &mut at, 0, &[]) else { break };
        for (_, entry) in package.entries() {
            for (_, app) in entry.get(list).map(Node::entries).unwrap_or_default() {
                if let Node::Int(app) = app {
                    out.push(u64::from(*app));
                }
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// Every owned app, DLC and tools included.
pub fn owned(root: &Path) -> Vec<u64> {
    fs::read(root.join("appcache/packageinfo.vdf")).map(|b| parse_packages(&b, "appids")).unwrap_or_default()
}

/// The apps in one file of appcache/appinfo/, those `wanted` only.
/// Head: magic, universe, number of the file, of how many, apps, bytes of their index, names, bytes of the names, bytes of the records, checksum.
/// Then the index (80 bytes per app: id, offset, size, ...), the names of all keys, and the records (hash, key/values).
fn parse_appinfo(b: &[u8], wanted: &HashSet<u64>) -> Vec<(u64, Node)> {
    let number = |at: usize| Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?) as usize);
    let read = || {
        let index = b.get(44..44 + number(20)?)?;
        let names_at = 44 + index.len();
        let names = b.get(names_at..names_at + number(28)?)?;
        let records = names_at + names.len();
        let ids: Vec<(u64, usize)> = index
            .as_chunks::<80>()
            .0
            .iter()
            .map(|app| (u32::from_le_bytes([app[0], app[1], app[2], app[3]]).into(), u32::from_le_bytes([app[4], app[5], app[6], app[7]]) as usize))
            .filter(|(id, _)| wanted.contains(id))
            .collect();
        if ids.is_empty() {
            return None;
        }
        let names: Vec<String> = names.split(|c| *c == 0).map(|n| String::from_utf8_lossy(n).into_owned()).collect();
        Some(ids.into_iter().filter_map(|(id, at)| Some((id, parse_map(b, &mut (records + at + 20), 0, &names)?))).collect())
    };
    if number(0) == Some(0x0756_442A) { read().unwrap_or_default() } else { Vec::new() }
}

/// Bytes on the disk after installing: every part (depot) Steam would load for Windows in this language.
fn install_size(app: &Node, language: &str, owned: &HashSet<u64>) -> u64 {
    let depots = app.get("appinfo").and_then(|a| a.get("depots")).map(Node::entries).unwrap_or_default();
    let config = |d: &Node, key: &str| match d.get("config").and_then(|c| c.get(key)) {
        Some(Node::Str(s)) => s.clone(),
        _ => String::new(),
    };
    let language = if depots.iter().any(|(_, d)| config(d, "language") == language) { language } else { "english" };
    depots
        .iter()
        // Some packages hold only one of two versions, like Resident Evil 4.
        .filter(|(id, _)| id.parse().is_ok_and(|id| owned.is_empty() || owned.contains(&id)))
        .filter(|(_, d)| !["dlcappid", "sharedinstall", "depotfromapp"].iter().any(|key| d.get(key).is_some()))
        .filter(|(_, d)| {
            let (system, spoken) = (config(d, "oslist"), config(d, "language"));
            (system.is_empty() || system.contains("windows")) && (spoken.is_empty() || spoken == language) && config(d, "osarch") != "32"
        })
        .filter_map(|(_, d)| match d.get("manifests")?.get("public")?.get("size")? {
            Node::Str(size) => size.parse::<u64>().ok(),
            Node::Int(size) => Some(u64::from(*size)),
            _ => None,
        })
        .fold(0, u64::saturating_add)
}

/// app id -> bytes, as far as Steam has it on this PC. Older clients keep one big appinfo.vdf: no sizes there.
pub fn install_sizes(root: &Path, wanted: &HashSet<u64>) -> HashMap<u64, u64> {
    let language: String = RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Software\Valve\Steam").and_then(|k| k.get_value("Language")).unwrap_or_default();
    let owned = fs::read(root.join("appcache/packageinfo.vdf")).map(|b| parse_packages(&b, "depotids")).unwrap_or_default().into_iter().collect();
    let files = fs::read_dir(root.join("appcache/appinfo")).into_iter().flatten().flatten();
    files
        .filter_map(|f| fs::read(f.path()).ok())
        .flat_map(|b| parse_appinfo(&b, wanted))
        .map(|(id, app)| (id, install_size(&app, &language, &owned)))
        .filter(|(_, size)| *size > 0)
        .collect()
}

/// Runtimes and tools show up as apps but are not games.
pub fn tool(id: u64, name: &str) -> bool {
    id == 228980 || name.starts_with("Proton") || name.starts_with("Steam Linux")
}

/// librarycache/<id>/ and the hash folders inside it.
fn cache_dirs(root: &Path, id: u64) -> Vec<PathBuf> {
    let dir = root.join("appcache/librarycache").join(id.to_string());
    let subs = fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir());
    std::iter::once(dir.clone()).chain(subs).collect()
}

pub fn cached(root: &Path, id: u64, file: &str) -> Option<PathBuf> {
    cache_dirs(root, id).into_iter().map(|d| d.join(file)).find(|p| p.is_file())
}

/// The library icon is the only file named after its 40 digit hash.
pub fn cached_icon(root: &Path, id: u64) -> Option<PathBuf> {
    fs::read_dir(root.join("appcache/librarycache").join(id.to_string())).ok()?.flatten().map(|e| e.path()).find(|p| {
        p.extension().is_some_and(|x| x == "jpg")
            && p.file_stem().is_some_and(|s| s.len() == 40 && s.to_string_lossy().chars().all(|c| c.is_ascii_hexdigit()))
    })
}

fn accounts(root: &Path) -> Vec<String> {
    fs::read_dir(root.join("userdata"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect()
}

/// app id -> (seconds played, unix time of last start), from localconfig.vdf.
fn parse_times(text: &str, out: &mut HashMap<u64, (u64, u64)>) {
    let mut path: Vec<String> = Vec::new();
    let mut key: Option<String> = None;
    for line in text.lines().map(str::trim) {
        match line {
            "{" => path.push(key.take().unwrap_or_default()),
            "}" => {
                path.pop();
            }
            _ => {
                let mut parts = line.split('"');
                let Some(name) = parts.nth(1) else { continue };
                let Some(value) = parts.nth(1) else {
                    key = Some(name.to_string());
                    continue;
                };
                let n = path.len();
                if n < 2 || !path[n - 2].eq_ignore_ascii_case("apps") {
                    continue;
                }
                let (Ok(id), Ok(value)) = (path[n - 1].parse::<u64>(), value.parse::<u64>()) else { continue };
                match name {
                    "Playtime" => out.entry(id).or_default().0 = value * 60,
                    "LastPlayed" => out.entry(id).or_default().1 = value,
                    _ => {}
                }
            }
        }
    }
}

pub fn times() -> HashMap<u64, (u64, u64)> {
    let mut out = HashMap::new();
    let Ok(root) = root() else { return out };
    for account in accounts(&root) {
        if let Ok(text) = fs::read_to_string(root.join("userdata").join(account).join("config/localconfig.vdf")) {
            parse_times(&text, &mut out);
        }
    }
    out
}

/// Steam's binary key/value format.
enum Node {
    Map(Vec<(String, Node)>),
    Str(String),
    Int(u32),
    Other,
}

impl Node {
    fn get(&self, key: &str) -> Option<&Node> {
        self.entries().iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v)
    }
    fn entries(&self) -> &[(String, Node)] {
        match self {
            Node::Map(m) => m,
            _ => &[],
        }
    }
}

fn cstr(b: &[u8], at: &mut usize) -> Option<String> {
    let rest = b.get(*at..)?;
    let end = rest.iter().position(|&c| c == 0)?;
    *at += end + 1;
    Some(String::from_utf8_lossy(&rest[..end]).into_owned())
}

/// `names`: the keys are numbers into this list. Empty: they are written out.
fn parse_map(b: &[u8], at: &mut usize, depth: u8, names: &[String]) -> Option<Node> {
    let mut out = Vec::new();
    while let Some(&kind) = b.get(*at) {
        *at += 1;
        if kind == 8 {
            break;
        }
        let key = if names.is_empty() {
            cstr(b, at)?
        } else {
            let number = u32::from_le_bytes(b.get(*at..*at + 4)?.try_into().ok()?);
            *at += 4;
            names.get(number as usize)?.clone()
        };
        let value = match kind {
            0 if depth < 16 => parse_map(b, at, depth + 1, names)?,
            1 => Node::Str(cstr(b, at)?),
            2 => {
                let n = u32::from_le_bytes(b.get(*at..*at + 4)?.try_into().ok()?);
                *at += 4;
                Node::Int(n)
            }
            3 | 4 | 6 => {
                *at += 4;
                Node::Other
            }
            7 | 10 => {
                *at += 8;
                Node::Other
            }
            _ => return None,
        };
        out.push((key, value));
    }
    Some(Node::Map(out))
}

/// Which bit of which stat stands for which achievement (schema), and which bits are set (user).
fn unlocked_in(schema: &[u8], user: &[u8]) -> HashMap<String, u64> {
    let mut out = HashMap::new();
    let (Some(schema), Some(user)) = (parse_map(schema, &mut 0, 0, &[]), parse_map(user, &mut 0, 0, &[])) else {
        return out;
    };
    let stats = schema.entries().first().and_then(|(_, app)| app.get("stats"));
    let Some((stats, cache)) = stats.zip(user.get("cache")) else { return out };
    for (stat_id, stat) in stats.entries() {
        let Some(bits) = stat.get("bits") else { continue };
        let Some(state) = cache.get(stat_id) else { continue };
        let Some(Node::Int(mask)) = state.get("data") else { continue };
        for (bit, achievement) in bits.entries() {
            let (Ok(n), Some(Node::Str(name))) = (bit.parse::<u32>(), achievement.get("name")) else { continue };
            if n < 32 && mask & (1 << n) != 0 {
                let time = match state.get("AchievementTimes").and_then(|t| t.get(bit)) {
                    Some(Node::Int(t)) => u64::from(*t),
                    _ => 0,
                };
                out.insert(name.clone(), time);
            }
        }
    }
    out
}

/// Achievement name -> unix time of unlock. None if Steam has no data for this game on this PC.
pub fn unlocked(appid: u64) -> Option<HashMap<String, u64>> {
    let root = root().ok()?;
    let stats = root.join("appcache/stats");
    let schema = fs::read(stats.join(format!("UserGameStatsSchema_{appid}.bin"))).ok()?;
    let mut out = None;
    for account in accounts(&root) {
        if let Ok(user) = fs::read(stats.join(format!("UserGameStats_{account}_{appid}.bin"))) {
            out.get_or_insert_with(HashMap::new).extend(unlocked_in(&schema, &user));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_library_folders() {
        let text = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Steam\"\n\t\t\"apps\"\n\t\t{\n\t\t\t\"228980\"\t\t\"7\"\n\t\t}\n\t}\n\t\"2\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\Games\"\n\t}\n}";
        assert_eq!(parse_libraries(text), [(0, PathBuf::from(r"C:\Steam")), (2, PathBuf::from(r"D:\Games"))]);
    }

    #[test]
    fn parses_steam_text_format() {
        let text = "\"AppState\"\n{\n\t\"appid\"\t\t\"620\"\n\t\"name\"\t\t\"Portal 2\"\n\t\"path\"\t\t\"D:\\\\Games\"\n}";
        assert_eq!(values(text, "name").next().as_deref(), Some("Portal 2"));
        assert_eq!(values(text, "path").next().as_deref(), Some(r"D:\Games"));
    }

    #[test]
    fn tells_downloads_from_installed_games() {
        let game = |flags, done| format!("\"StateFlags\"\t\t\"{flags}\"\n\"BytesToDownload\"\t\t\"200\"\n\"BytesDownloaded\"\t\t\"{done}\"");
        assert_eq!(progress(&game(1026, 50)), Some((50, 200)));
        assert_eq!(progress(&game(4, 200)), None);
        assert_eq!(progress(&game(1030, 50)), None); // installed, only updating
        assert_eq!(progress("\"StateFlags\"\t\t\"2\""), Some((0, 0))); // still in the queue
        assert!(complete("\"appid\"\t\t\"620\""));
    }

    #[test]
    fn install_folder_is_one_name() {
        assert!(single_folder("Portal 2"));
        for bad in ["", "..", r"..\..\Windows", r"C:\Windows", "C:", r"\\server\share", "/x", "a/b"] {
            assert!(!single_folder(bad), "{bad}");
        }
    }

    #[test]
    fn reads_playtime() {
        let text = "\"root\"\n{\n\"apps\"\n{\n\"620\"\n{\n\"LastPlayed\"\t\"5\"\n\"Playtime\"\t\"2\"\n\"cloud\"\n{\n\"x\"\t\"1\"\n}\n}\n}\n}";
        let mut out = HashMap::new();
        parse_times(text, &mut out);
        assert_eq!(out.get(&620), Some(&(120, 5)));
    }

    #[test]
    fn reads_unlocked_bits() {
        let schema = b"\x00620\0\x00stats\0\x001\0\x00bits\0\x000\0\x01name\0A\0\x08\x001\0\x01name\0B\0\x08\x08\x08\x08\x08\x08";
        let user = b"\x00cache\0\x001\0\x02data\0\x02\0\0\0\x00AchievementTimes\0\x021\0\x07\0\0\0\x08\x08\x08\x08";
        assert_eq!(unlocked_in(schema, user), HashMap::from([("B".to_string(), 7)]));
        assert!(unlocked_in(&schema[..20], user).is_empty());
    }

    #[test]
    fn reads_owned_apps() {
        let record = |id: u32, apps: &[u32]| {
            let mut r = id.to_le_bytes().to_vec();
            r.extend([0; 20 + 4 + 8]);
            r.extend(b"\x000\0\x00appids\0");
            for (i, app) in apps.iter().enumerate() {
                r.extend([&[2][..], i.to_string().as_bytes(), &[0], &app.to_le_bytes()].concat());
            }
            r.extend([8, 8, 8]);
            r
        };
        let head = [&0x0656_5528u32.to_le_bytes()[..], &1u32.to_le_bytes()].concat();
        let file = [head, record(0, &[620, 10]), record(7, &[620, 400]), vec![0xFF; 4]].concat();
        assert_eq!(parse_packages(&file, "appids"), [10, 400, 620]);
        for cut in 0..file.len() {
            parse_packages(&file[..cut], "appids");
        }
        parse_packages(&[0x28; 500], "appids");
        assert!(parse_packages(&[&[0x26][..], &file[1..]].concat(), "appids").is_empty());
    }

    /// A file with one app. Keys: 0 appinfo, 1 depots, 2 manifests, 3 public, 4 size, 5 config, 6 language, 7 dlcappid, 8.. depots.
    fn appinfo() -> Vec<u8> {
        let names = b"appinfo\0depots\0manifests\0public\0size\0config\0language\0dlcappid\x0010\x0011\x0012\x0013\0";
        let key = |kind: u8, name: u32| [&[kind][..], &name.to_le_bytes()].concat();
        let depot = |name: u32, size: &str, extra: Vec<u8>| {
            [key(0, name), extra, key(0, 2), key(0, 3), key(1, 4), size.as_bytes().to_vec(), vec![0, 8, 8, 8]].concat()
        };
        let language = |l: &str| [key(0, 5), key(1, 6), l.as_bytes().to_vec(), vec![0, 8]].concat();
        let depots = [depot(8, "100", vec![]), depot(9, "20", language("german")), depot(10, "30", language("english")), depot(11, "4000", [key(2, 7), vec![9; 4]].concat())].concat();
        let record = [vec![0; 20], key(0, 0), key(0, 1), depots, vec![8, 8, 8]].concat();
        let index = [620u32, 0, record.len() as u32].iter().flat_map(|n| n.to_le_bytes()).chain([0; 68]).collect::<Vec<_>>();
        let head = [0x0756_442A, 1, 0, 1, 1, index.len() as u32, 12, names.len() as u32, record.len() as u32, 0, 0];
        [head.iter().flat_map(|n: &u32| n.to_le_bytes()).collect(), index, names.to_vec(), record].concat()
    }

    #[test]
    fn adds_up_what_steam_would_install() {
        let (file, wanted) = (appinfo(), HashSet::from([620]));
        let apps = parse_appinfo(&file, &wanted);
        let size = |language, owned: &[u64]| install_size(&apps[0].1, language, &owned.iter().copied().collect());
        assert_eq!((size("german", &[]), size("french", &[]), size("german", &[10])), (120, 130, 100));
        assert!(parse_appinfo(&file, &HashSet::from([1])).is_empty());
        for cut in 0..file.len() {
            parse_appinfo(&file[..cut], &wanted);
        }
        for at in 0..file.len() {
            let mut broken = file.clone();
            broken[at] = 0xFF;
            parse_appinfo(&broken, &wanted);
        }
    }

    #[test]
    #[ignore = "needs a Steam install"]
    fn sizes_match_installed_games() {
        let root = root().unwrap();
        let wanted = installed(&root).iter().map(|g| g.0).collect();
        let sizes = install_sizes(&root, &wanted);
        for (_, text) in manifests(&root) {
            let number = |key| values(&text, key).next().and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
            let Some(size) = sizes.get(&number("appid")) else { continue };
            println!("{}: {} MB, really {}", values(&text, "name").next().unwrap(), size >> 20, number("SizeOnDisk") >> 20);
        }
        assert!(!sizes.is_empty());
    }

    #[test]
    #[ignore = "needs a Steam install"]
    fn lists_owned_apps() {
        assert!(owned(&root().unwrap()).len() > 300);
    }

    #[test]
    #[ignore = "needs a Steam install"]
    fn finds_installed_games_and_achievements() {
        let games = installed(&root().unwrap());
        assert!(!games.is_empty());
        for (id, name, _) in games {
            println!("{name}: {:?} unlocked, {:?}", unlocked(id).map(|u| u.len()), times().get(&id));
        }
    }
}
