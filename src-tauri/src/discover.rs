//! Looks for emulators and PC ports that already lie on this PC, so nobody has to point at them.
//! It only suggests, with the path: what a file is called proves nothing.
use crate::emulators::{self, PRESETS, Preset};
use crate::store::{self, err};
use crate::{folder, processes, win};
use serde::Serialize;
use serde_json::Value;
use std::collections::{HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

/// Entries looked at per place. Wide before deep, so a huge folder does not hide its neighbours.
const MAX_ENTRIES: usize = 15_000;
/// AnyPS5 turns PlayStation 5 games into Windows programs and leaves this next to them.
const RECEIPT: &str = "anyps5-conversion.json";
const PORTS: [(&str, &str); 7] = [
    ("soh", "Ship of Harkinian"),
    ("2ship", "2 Ship 2 Harkinian"),
    ("spaghettify", "SpaghettiKart"),
    ("ghostship", "Ghostship"),
    ("zelda64recompiled", "Zelda 64: Recompiled"),
    ("unleashedrecomp", "Unleashed Recompiled"),
    ("marathonrecomp", "Marathon Recompiled"),
];
/// N64Recomp.exe and the like make ports, they are none.
const TOOLS: [&str; 8] = ["n64", "rsp", "xenon", "xenos", "ps1", "psx", "ps2", "offlinemod"];

#[derive(Serialize, Debug, PartialEq)]
pub struct Found {
    /// Which of the presets, empty = a port.
    key: &'static str,
    name: String,
    exe: String,
}

fn emulator(exe: &Path) -> Option<&'static Preset> {
    let stem = exe.file_stem()?.to_string_lossy().to_lowercase();
    if ["tool", "updat", "setup", "install", "unins", "crash"].iter().any(|w| stem.contains(w)) {
        return None;
    }
    // "duckstation-qt-x64-ReleaseLTCG" and "xenia_canary", but not "edengine".
    PRESETS.iter().find(|p| stem.strip_prefix(p.exe).is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_alphabetic())))
}

fn ps5_title(dir: &Path) -> Option<String> {
    let info: Value = serde_json::from_slice(&fs::read(dir.join("app0").join("sce_sys").join("param.json")).ok()?).ok()?;
    let names = &info["localizedParameters"];
    let title = names[names["defaultLanguage"].as_str()?]["titleName"].as_str()?;
    Some(title.chars().filter(|c| !c.is_control()).take(120).collect())
}

/// The name of a console game that was rebuilt as a Windows program, None for everything else.
pub fn port(exe: &Path) -> Option<String> {
    let dir = exe.parent()?;
    let stem = exe.file_stem()?.to_string_lossy().into_owned();
    if dir.join(RECEIPT).is_file() {
        return ps5_title(dir).or_else(|| Some(dir.file_name()?.to_string_lossy().into_owned()));
    }
    let key = stem.to_lowercase();
    if let Some((_, name)) = PORTS.iter().find(|(k, _)| *k == key) {
        return Some((*name).into());
    }
    let base = key.strip_suffix("recompiled").or_else(|| key.strip_suffix("recomp"))?.trim_end_matches(['-', '_', ' ', '.']);
    if base.is_empty() || TOOLS.contains(&base) {
        return None;
    }
    // "BanjoRecompiled" -> "Banjo Recompiled"
    let mut name = String::new();
    for c in stem.chars() {
        if c.is_uppercase() && name.ends_with(|l: char| l.is_lowercase() || l.is_ascii_digit()) {
            name.push(' ');
        }
        name.push(if matches!(c, '_' | '-') { ' ' } else { c });
    }
    Some(name)
}

fn programs(root: &Path, depth: u8, out: &mut Vec<PathBuf>) {
    let mut queue = VecDeque::from([(root.to_path_buf(), 0)]);
    let mut seen = 0;
    while let Some((dir, level)) = queue.pop_front() {
        for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
            seen += 1;
            if seen > MAX_ENTRIES {
                return;
            }
            // Links are neither, so nothing leads out of the folder.
            let Ok(kind) = entry.file_type() else { continue };
            let path = entry.path();
            if kind.is_dir() && level < depth {
                queue.push_back((path, level + 1));
            } else if kind.is_file() && path.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe")) {
                out.push(path);
            }
        }
    }
}

/// Where people put programs, and how deep to look there.
fn places(app: &AppHandle) -> Vec<(PathBuf, u8)> {
    let env = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let known = app.path();
    let shallow = [env("ProgramFiles"), env("ProgramFiles(x86)")];
    let deep = [
        env("LOCALAPPDATA").map(|dir| dir.join("Programs")),
        known.download_dir().ok(),
        known.desktop_dir().ok(),
        known.document_dir().ok(),
        folder::game_folder(app.clone()).ok().filter(|p| !p.is_empty()).map(PathBuf::from),
    ];
    let mut out: Vec<_> = shallow.into_iter().flatten().map(|p| (p, 2)).chain(deep.into_iter().flatten().map(|p| (p, 3))).collect();
    // D:\Emulatoren, E:\Games and the like.
    for disk in sysinfo::Disks::new_with_refreshed_list().iter().filter(|d| !d.is_removable()) {
        for entry in fs::read_dir(disk.mount_point()).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if entry.file_type().is_ok_and(|t| t.is_dir()) && ["emu", "game", "spiel", "rom", "port", "recomp"].iter().any(|w| name.contains(w)) {
                out.push((entry.path(), 3));
            }
        }
    }
    out
}

/// `taken`: programs that are in the library or set up already. One suggestion per emulator is enough, every port is its own.
fn sort_out(exes: Vec<PathBuf>, taken: &[String]) -> Vec<Found> {
    let mut known: HashSet<String> = taken.iter().map(|p| win(p)).collect();
    known.extend(taken.iter().filter_map(|p| Some(emulator(Path::new(p))?.key.to_string())));
    exes.into_iter()
        .filter_map(|path| {
            let exe = path.to_string_lossy().into_owned();
            let found = match emulator(&path) {
                Some(p) => Found { key: p.key, name: p.name.into(), exe },
                None => Found { key: "", name: port(&path)?, exe },
            };
            let mark = if found.key.is_empty() { win(&found.exe) } else { found.key.to_string() };
            known.insert(mark).then_some(found)
        })
        .collect()
}

#[tauri::command]
pub async fn discover(app: AppHandle) -> Result<Vec<Found>, String> {
    let look = move || {
        let mut taken: Vec<String> = emulators::emulators(app.clone())?.into_iter().map(|e| e.exe).collect();
        // Hidden ones too: what the user removed is not offered again.
        taken.extend(store::games(&app)?.into_iter().map(|g| g.path));
        // What runs right now may lie anywhere.
        let mut exes: Vec<PathBuf> = processes(&mut sysinfo::System::new()).into_iter().map(PathBuf::from).collect();
        for (place, depth) in places(&app) {
            programs(&place, depth, &mut exes);
        }
        Ok(sort_out(exes, &taken))
    };
    tauri::async_runtime::spawn_blocking(look).await.map_err(err)?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_emulators_ports_and_tools_apart() {
        let key = |exe: &str| emulator(Path::new(exe)).map_or("", |p| p.key);
        assert_eq!(
            ["Eden.exe", "pcsx2-qt.exe", "duckstation-qt-x64-ReleaseLTCG.exe", "PPSSPPWindows64.exe", "xenia_canary.exe", "shadPS4.exe", "shadPS4QtLauncher.exe"].map(key),
            ["eden", "pcsx2", "duckstation", "ppsspp", "xenia", "shadps4", "shadps4qt"]
        );
        assert_eq!(["edengine.exe", "DolphinTool.exe", "pcsx2-updater.exe", "game.exe"].map(key), [""; 4]);
        let name = |exe: &str| port(Path::new(exe)).unwrap_or_default();
        assert_eq!(["soh.exe", "BanjoRecompiled.exe", "Skate3_Recomp.exe"].map(name), ["Ship of Harkinian", "Banjo Recompiled", "Skate3 Recomp"]);
        assert_eq!(["N64Recomp.exe", "XenonRecomp.exe", "Recomp.exe", "notepad.exe"].map(name), [""; 4]);
    }

    #[test]
    fn suggests_each_once_and_nothing_known() {
        let base = std::env::temp_dir().join(format!("gl-test-discover-{}", store::now()));
        let ps5 = base.join("Mein PS5-Spiel");
        fs::create_dir_all(ps5.join("app0").join("sce_sys")).unwrap();
        fs::write(ps5.join(RECEIPT), "{}").unwrap();
        fs::write(ps5.join("eboot.exe"), "").unwrap();
        fs::create_dir_all(base.join(r"a\b")).unwrap();
        for file in ["Cemu.exe", r"a\Cemu.exe", r"a\b\soh.exe", r"a\ryujinx.exe", r"a\b\UnleashedRecomp.exe"] {
            fs::write(base.join(file), "").unwrap();
        }
        let look = || {
            let mut exes = Vec::new();
            programs(&base, 3, &mut exes);
            let taken = [r"D:\x\Ryujinx.exe".to_string(), base.join(r"A\B\SOH.EXE").to_string_lossy().into_owned()];
            let mut names: Vec<_> = sort_out(exes, &taken).into_iter().map(|f| f.name).collect();
            names.sort();
            names
        };
        assert_eq!(look(), ["Cemu", "Mein PS5-Spiel", "Unleashed Recompiled"]);
        fs::write(ps5.join(r"app0\sce_sys\param.json"), r#"{"localizedParameters":{"defaultLanguage":"en-US","en-US":{"titleName":"Astro"}}}"#).unwrap();
        assert_eq!(look(), ["Astro", "Cemu", "Unleashed Recompiled"]);
        fs::remove_dir_all(base).unwrap();
    }
}
