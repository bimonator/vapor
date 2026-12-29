//! Installs, updates, starts and removes games from Epic and GOG with legendary.exe and gogdl.exe from the folder tools (both open source, GPL-3.0).
//! They get the sign-in only while they run: it is written to a file for them and deleted afterwards.
use crate::accounts::{self, Shop};
use crate::storage;
use crate::store::{self, Game, change_games, data_dir, err, find};
use crate::{bridge, launchers, processes, runs, with_targets};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::os::windows::io::OwnedHandle;
use std::os::windows::process::CommandExt;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_dialog::DialogExt;

const NO_WINDOW: u32 = 0x0800_0000;
/// Lies in every folder Vapor installed into and holds the game's shop id. Only such a folder is ever deleted.
pub const MARK: &str = ".vapor";

fn tool(shop: Shop) -> Result<PathBuf, String> {
    let name = if shop == Shop::Epic { "legendary.exe" } else { "gogdl.exe" };
    let file = std::env::current_exe().map_err(err)?.with_file_name("tools").join(name);
    if file.is_file() { Ok(file) } else { Err(format!("{name} fehlt neben Vapor")) }
}

/// Where both keep what they know. Nothing else writes here.
fn home(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = data_dir(app)?.join("loader");
    fs::create_dir_all(&dir).map_err(err)?;
    Ok(dir)
}

fn shop_of(game: &Game) -> Result<Shop, String> {
    match game.source.as_str() {
        "epic" if accounts::is_epic_id(&game.shop_id) => Ok(Shop::Epic),
        "gog" if game.shop_id.parse::<u64>().is_ok() => Ok(Shop::Gog),
        _ => Err("Der Shop kennt das Spiel nicht mehr".into()),
    }
}

/// legendary wants only the last part of the id.
fn app_name(game: &Game) -> &str {
    game.shop_id.rsplit(':').next().unwrap_or_default()
}

// --- what is remembered ---

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Plan {
    /// Folder the user chose last. New games get a folder in it.
    place: String,
    /// Game id -> folder of a download that was stopped.
    unfinished: HashMap<String, String>,
}

static PLAN: Mutex<()> = Mutex::new(());

fn read_plan(app: &AppHandle) -> Result<Plan, String> {
    Ok(fs::read_to_string(home(app)?.join("plan.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default())
}

fn change_plan(app: &AppHandle, f: impl FnOnce(&mut Plan)) -> Result<(), String> {
    let _lock = PLAN.lock().map_err(err)?;
    let mut plan = read_plan(app)?;
    f(&mut plan);
    store::save(&home(app)?.join("plan.json"), serde_json::to_string(&plan).map_err(err)?)
}

/// Name of the game's folder. Letters, digits, space, - _ . only: legendary starts games through cmd.exe, where & or % mean something.
fn folder_name(game: &Game) -> String {
    let plain: String = game.name.chars().map(|c| if c.is_alphanumeric() || "-_.".contains(c) { c } else { ' ' }).collect();
    let name: String = plain.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect();
    let name = name.trim_matches(|c| c == '.' || c == ' ').to_string();
    let stem = name.split('.').next().unwrap_or_default().to_ascii_lowercase();
    let device = ["con", "prn", "aux", "nul"].contains(&stem.as_str()) || (stem.len() == 4 && (stem.starts_with("com") || stem.starts_with("lpt")));
    if name.is_empty() || device { format!("Spiel {name}").trim().into() } else { name }
}

/// Free for a new game, or begun for this very one.
fn usable(dir: &Path, shop_id: &str) -> bool {
    match fs::read_dir(dir) {
        Ok(mut entries) => is_ours(dir, shop_id) || entries.next().is_none(),
        Err(_) => !dir.exists(),
    }
}

fn is_ours(dir: &Path, shop_id: &str) -> bool {
    !shop_id.is_empty() && fs::read_to_string(dir.join(MARK)).is_ok_and(|id| id == shop_id)
}

// --- sign-in for the tools ---

/// Held while a tool may still read the file, so that nobody deletes it under its hands.
static SESSION: Mutex<()> = Mutex::new(());

fn session_file(app: &AppHandle, shop: Shop) -> Result<PathBuf, String> {
    Ok(home(app)?.join(if shop == Shop::Epic { "user.json" } else { "gog.json" }))
}

/// Offline Epic still gets its file: single player games start without the internet.
fn write_session(app: &AppHandle, shop: Shop) -> Result<bool, String> {
    let (content, online) = accounts::session(app, shop)?;
    if shop == Shop::Epic {
        // No questions to legendary's own server, no notice about updates.
        fs::write(home(app)?.join("config.ini"), "[Legendary]\ndisable_update_check = true\ndisable_update_notice = true\n").map_err(err)?;
    }
    fs::write(session_file(app, shop)?, content.to_string()).map_err(err)?;
    Ok(online)
}

/// gogdl may have renewed GOG's tokens, and then only the new ones work.
fn end_session(app: &AppHandle, shop: Shop) {
    let Ok(file) = session_file(app, shop) else { return };
    if shop == Shop::Gog
        && let Some(v) = fs::read_to_string(&file).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok())
    {
        accounts::adopt_gog(app, &v);
    }
    let _ = fs::remove_file(file);
}

/// When Vapor closes, and at the start after a crash: ends a download, takes over what gogdl left and deletes both files.
pub fn tidy(app: &AppHandle) {
    if let Some(r) = RUNNING.lock().ok().as_mut().and_then(|r| r.as_mut()) {
        (r.stopped, r.leash) = (true, None);
    }
    for shop in [Shop::Epic, Shop::Gog] {
        end_session(app, shop);
    }
}

fn command(app: &AppHandle, shop: Shop) -> Result<Command, String> {
    let mut cmd = Command::new(tool(shop)?);
    let home = home(app)?;
    cmd.env("LEGENDARY_CONFIG_PATH", &home).env("GOGDL_CONFIG_PATH", &home).env("PYTHONUTF8", "1");
    cmd.current_dir(&home).stdin(Stdio::null()).creation_flags(NO_WINDOW);
    if shop == Shop::Gog {
        cmd.arg("--auth-config-path").arg(session_file(app, shop)?);
    }
    Ok(cmd)
}

// --- what they print ---

#[derive(Serialize, Clone, Default, Debug, PartialEq)]
pub struct Progress {
    id: String,
    percent: f64,
    /// MB per second.
    speed: f64,
    /// Seconds.
    left: u64,
    /// Last message, once it is over.
    done: bool,
    error: Option<String>,
}

fn number(text: &str) -> Option<f64> {
    let end = text.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(text.len());
    text[..end].parse().ok()
}

/// Reads one line into the progress. Both tools write nearly the same. True if there is something new to show.
fn read_line(line: &str, now: &mut Progress, trouble: &mut Option<String>) -> bool {
    let after = |mark: &str| line.split_once(mark).map(|(_, rest)| rest);
    if let Some(percent) = after("= Progress: ").and_then(number) {
        now.percent = percent.min(100.0);
        let time = after("ETA: ").map(|t| t.split(':').filter_map(|p| number(p.trim())).fold(0.0, |sum, p| sum * 60.0 + p));
        now.left = time.unwrap_or_default() as u64;
        return true;
    }
    if let Some(speed) = after("+ Download").and_then(|r| r.split_once("- ")).and_then(|(_, r)| number(r)) {
        now.speed = speed * 1.048_576;
        return false;
    }
    let low = line.to_lowercase();
    let said = if let Some(store) = after("installed via a third-party store: ") {
        Some(format!("Das Spiel gibt es nur über den Launcher von {}", store.trim()))
    } else if low.contains("requires installation via uplay") {
        Some("Das Spiel gibt es nur über den Launcher von Ubisoft".into())
    } else if low.contains("not enough") && low.contains("disk space") {
        Some("Auf dem Laufwerk ist zu wenig Platz".into())
    } else if low.contains("winerror 740") {
        Some("Das Spiel verlangt Administratorrechte. Bitte Vapor dafür als Administrator starten".into())
    } else if low.contains("game is out of date") {
        Some("Es gibt ein Update. Bitte erst im Menü des Spiels aktualisieren".into())
    } else if low.contains("invalid_token") || low.contains("login failed") || low.contains("no longer valid") {
        Some(accounts::EXPIRED.into())
    } else {
        None
    };
    if said.is_some() {
        *trouble = said;
    } else if trouble.is_none() && ["ERROR: ", "CRITICAL: ", "! Failure: "].iter().any(|m| line.contains(m)) {
        // Addresses can carry keys, and this text can end up in a bug report.
        let words: Vec<_> = line.split_whitespace().filter(|w| !w.contains("://")).collect();
        *trouble = Some(format!("Der Download ist abgebrochen: {}", words.join(" ").chars().take(160).collect::<String>()));
    }
    false
}

// --- one download at a time ---

struct Running {
    id: String,
    shop: Shop,
    /// Closing it ends the tool and everything it started.
    leash: Option<OwnedHandle>,
    stopped: bool,
    remove: bool,
    now: Progress,
}

static RUNNING: Mutex<Option<Running>> = Mutex::new(None);

pub fn any_loading() -> bool {
    RUNNING.lock().is_ok_and(|r| r.is_some())
}

pub fn is_loading(id: &str) -> bool {
    RUNNING.lock().is_ok_and(|r| r.as_ref().is_some_and(|r| r.id == id))
}

/// Runs the tool to its end, telling the window how far it is. Returns whether it was content, and what to say if the game is not there.
fn run(app: &AppHandle, mut cmd: Command) -> Result<(bool, String), String> {
    let leash = bridge::leash()?;
    let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(err)?;
    if !bridge::tie(&leash, &child) {
        let _ = child.kill(); // nobody could stop it later
    }
    let (out, errors) = (child.stdout.take(), child.stderr.take());
    match RUNNING.lock().map_err(err)?.as_mut().filter(|r| !r.stopped) {
        Some(r) => r.leash = Some(leash),
        None => drop(leash), // stopped while it started: ends the tool
    }
    let trouble = Arc::new(Mutex::new(None));
    let read = |pipe: Option<Box<dyn Read + Send>>| {
        let (app, trouble) = (app.clone(), trouble.clone());
        std::thread::spawn(move || {
            let mut shown = Instant::now();
            // Not lines(): one odd byte must not end the reading, the tool would then wait forever.
            for line in pipe.into_iter().flat_map(|p| BufReader::new(p).split(b'\n')).map_while(Result::ok) {
                let line = String::from_utf8_lossy(&line);
                let news = {
                    let (Ok(mut running), Ok(mut trouble)) = (RUNNING.lock(), trouble.lock()) else { return };
                    let Some(r) = running.as_mut() else { continue };
                    read_line(line.trim_end(), &mut r.now, &mut trouble).then(|| r.now.clone())
                };
                if let Some(now) = news.filter(|n| n.percent >= 100.0 || shown.elapsed().as_millis() >= 500) {
                    shown = Instant::now();
                    let _ = app.emit_to("main", "loader", now);
                }
            }
        })
    };
    let readers = [read(out.map(|p| Box::new(p) as _)), read(errors.map(|p| Box::new(p) as _))];
    let status = child.wait().map_err(err)?;
    for reader in readers {
        let _ = reader.join();
    }
    let trouble = trouble.lock().map_err(err)?.take();
    Ok((status.success(), trouble.unwrap_or_else(|| "Der Download ist nicht vollständig. Ein neuer Versuch macht dort weiter".into())))
}

/// What legendary has installed, by its own list.
fn epic_installed(app: &AppHandle) -> Result<Value, String> {
    Ok(fs::read_to_string(home(app)?.join("installed.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_else(|| json!({})))
}

/// Makes the tool forget a game whose folder is gone. Else it would take it for complete and load nothing.
fn forget(app: &AppHandle, shop: Shop, game: &Game) -> Result<(), String> {
    if shop == Shop::Epic {
        let mut list = epic_installed(app)?;
        if list.as_object_mut().is_some_and(|l| l.remove(app_name(game)).is_some()) {
            fs::write(home(app)?.join("installed.json"), list.to_string()).map_err(err)?;
        }
        let _ = fs::remove_file(home(app)?.join("tmp").join(format!("{}.resume", app_name(game))));
    } else {
        let _ = fs::remove_file(home(app)?.join("heroic_gogdl").join("manifests").join(&game.shop_id));
    }
    Ok(())
}

/// GOG's files describe how a game is started. (program, options) of the main entry, only from inside the folder.
fn gog_start(dir: &Path, info: &Value) -> Option<(PathBuf, String)> {
    let tasks = info["playTasks"].as_array()?;
    let main = tasks.iter().find(|t| t["isPrimary"] == true).or(tasks.first())?;
    let path = PathBuf::from(main["path"].as_str()?.replace('/', r"\"));
    let inside = path.components().all(|c| matches!(c, Component::Normal(_)));
    let exe = path.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe"));
    (inside && exe).then(|| (dir.join(path), main["arguments"].as_str().unwrap_or_default().to_string()))
}

/// The language of the window if GOG has the game in it, else English, else what there is.
fn gog_language(info: &Value, lang: &str) -> String {
    let list: Vec<&str> = info["languages"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let fits = |want: &str| list.iter().find(|l| l.starts_with(want)).map(|l| l.to_string());
    let safe = |l: &String| l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') && !l.starts_with('-');
    fits(if lang == "de" { "de" } else { "en" }).or_else(|| fits("en")).or_else(|| list.first().map(|l| l.to_string())).filter(safe).unwrap_or_else(|| "en-US".into())
}

/// Loads into `dir` and checks that the game is really there. Returns (program, options), both empty for Epic.
fn load(app: &AppHandle, shop: Shop, game: &Game, dir: &Path, lang: &str) -> Result<(String, String), String> {
    let mut cmd = command(app, shop)?;
    if shop == Shop::Epic {
        let (base, folder) = (dir.parent().ok_or("Ungültiger Ordner")?, dir.file_name().ok_or("Ungültiger Ordner")?);
        cmd.args(["-y", "install", app_name(game), "--platform", "Windows", "--skip-sdl", "--max-workers", "8", "--base-path"]);
        cmd.arg(base).arg("--game-folder").arg(folder);
        let (fine, trouble) = run(app, cmd)?;
        let entry = &epic_installed(app)?[app_name(game)];
        let program = entry["executable"].as_str().unwrap_or_default().trim_start_matches(['/', '\\']);
        return if fine && !program.is_empty() && dir.join(program).is_file() { Ok(Default::default()) } else { Err(trouble) };
    }
    accounts::check_gog(app, &game.shop_id)?;
    let info = command(app, shop)?.args(["info", &game.shop_id, "--platform", "windows"]).stderr(Stdio::null()).output().map_err(err)?;
    let info: Value = serde_json::from_slice(&info.stdout).map_err(|_| "GOG hat für das Spiel keinen Download")?;
    // "update" loads straight into the folder, "download" would make one of its own in it.
    cmd.args(["update", &game.shop_id, "--platform", "windows", "--with-dlcs", "--max-workers", "6", "--lang", &gog_language(&info, lang), "--path"]);
    let (fine, trouble) = run(app, { cmd.arg(dir); cmd })?;
    let about = fs::read_to_string(dir.join(format!("goggame-{}.info", game.shop_id))).unwrap_or_default();
    let about: Value = serde_json::from_str(about.trim_start_matches('\u{feff}')).unwrap_or_default();
    let (program, options) = gog_start(dir, &about).filter(|(p, _)| p.is_file()).unwrap_or_else(|| (launchers::main_exe(dir).into(), String::new()));
    if fine && !program.as_os_str().is_empty() { Ok((program.to_string_lossy().into_owned(), options)) } else { Err(trouble) }
}

fn is_running(game: &Game) -> bool {
    let exes = processes(&mut sysinfo::System::new());
    with_targets(vec![game.clone()]).iter().any(|g| exes.iter().any(|e| runs(g, e)))
}

/// Deletes what is in a folder Vapor made for this game. The mark goes last, so a second try can finish what the first could not.
fn wipe(dir: &Path, shop_id: &str) -> Result<(), String> {
    let link = fs::symlink_metadata(dir).map_err(err)?.file_type().is_symlink();
    if link {
        return Err("Das Spiel liegt auf einem anderen Laufwerk. Bitte erst zurückverschieben".into());
    }
    if !dir.is_absolute() || dir.parent().is_none() || !is_ours(dir, shop_id) {
        return Err(format!("Diesen Ordner hat nicht Vapor angelegt: {}", dir.display()));
    }
    let failed = |e| format!("Nicht alles ließ sich löschen ({e}). Rest liegt in {}", dir.display());
    for entry in fs::read_dir(dir).map_err(err)? {
        let entry = entry.map_err(err)?;
        if entry.file_name() == MARK {
            continue;
        }
        // Links are removed, not followed.
        let kind = entry.file_type().map_err(err)?;
        let gone = if kind.is_dir() { fs::remove_dir_all(entry.path()) } else { fs::remove_file(entry.path()).or_else(|_| fs::remove_dir(entry.path())) };
        gone.map_err(failed)?;
    }
    fs::remove_file(dir.join(MARK)).and_then(|()| fs::remove_dir(dir)).map_err(failed)
}

/// Processes that were just ended hold their files for a moment.
fn wipe_soon(dir: &Path, shop_id: &str) -> Result<(), String> {
    let mut result = wipe(dir, shop_id);
    for _ in 0..8 {
        if result.is_ok() || !dir.exists() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(400));
        result = wipe(dir, shop_id);
    }
    result
}

/// Installs a game, goes on with a stopped download, or updates what is installed. Returns at once, "loader" events tell the rest.
#[tauri::command]
pub async fn loader_install(app: AppHandle, id: String, lang: String) -> Result<(), String> {
    let game = store::game(&app, &id)?;
    let shop = shop_of(&game)?;
    tool(shop)?;
    let update = !game.missing;
    if update && !game.loader {
        return Err("Dieses Spiel verwaltet der Launcher des Shops".into());
    }
    if storage::busy(&id) || !game.archive.is_empty() {
        return Err("Das Spiel ist eingepackt oder wird gerade bearbeitet. Bitte erst entpacken.".into());
    }
    if update && is_running(&game) {
        return Err("Das Spiel läuft gerade.".into());
    }
    let plan = read_plan(&app)?;
    let dir = if update {
        PathBuf::from(&game.dir)
    } else if let Some(dir) = plan.unfinished.get(&id) {
        PathBuf::from(dir)
    } else if plan.place.is_empty() {
        return Err("Kein Zielordner gewählt".into());
    } else {
        Path::new(&plan.place).join(folder_name(&game))
    };
    if !usable(&dir, &game.shop_id) {
        return Err(format!("{} gibt es schon", dir.display()));
    }
    {
        let mut running = RUNNING.lock().map_err(err)?;
        if running.is_some() {
            return Err("Es lädt schon ein Spiel".into());
        }
        let now = Progress { id: id.clone(), ..Progress::default() };
        *running = Some(Running { id, shop, leash: None, stopped: false, remove: false, now });
    }
    std::thread::spawn(move || {
        let result = work(&app, shop, &game, &dir, update, &lang);
        let error = finish(&app, &game, &dir, update, result);
        let _ = app.emit("games-changed", ());
        let _ = app.emit_to("main", "loader", Progress { id: game.id, done: true, error, ..Progress::default() });
    });
    Ok(())
}

fn work(app: &AppHandle, shop: Shop, game: &Game, dir: &Path, update: bool, lang: &str) -> Result<(String, String), String> {
    if !update && !is_ours(dir, &game.shop_id) {
        forget(app, shop, game)?;
        fs::create_dir_all(dir).and_then(|()| fs::write(dir.join(MARK), &game.shop_id)).map_err(|e| format!("{}: {e}", dir.display()))?;
        change_plan(app, |p| {
            p.unfinished.insert(game.id.clone(), dir.to_string_lossy().into_owned());
        })?;
    }
    let online = {
        let _lock = SESSION.lock().map_err(err)?;
        write_session(app, shop)?
    };
    let result = if online { load(app, shop, game, dir, lang) } else { Err("Keine Verbindung zum Shop".into()) };
    let _lock = SESSION.lock().map_err(err)?;
    end_session(app, shop);
    result
}

/// Writes down how it ended. Returns what to tell the user.
fn finish(app: &AppHandle, game: &Game, dir: &Path, update: bool, result: Result<(String, String), String>) -> Option<String> {
    let over = RUNNING.lock().ok().and_then(|mut r| r.take());
    let (stopped, remove) = over.map(|r| (r.stopped, r.remove && !update)).unwrap_or_default();
    let done = match result {
        _ if remove => wipe_soon(dir, &game.shop_id).and_then(|()| {
            change_plan(app, |p| {
                p.unfinished.remove(&game.id);
            })
        }),
        Err(_) if stopped => Ok(()),
        // Refused before anything was loaded: nothing to go on with, so no empty folder stays behind.
        Err(e) if !update && fs::read_dir(dir).is_ok_and(|d| d.count() <= 1) => wipe(dir, &game.shop_id)
            .and_then(|()| {
                change_plan(app, |p| {
                    p.unfinished.remove(&game.id);
                })
            })
            .and(Err(e)),
        Err(e) => Err(e),
        Ok((path, options)) => change_games(app, |games| {
            let g = find(games, &game.id)?;
            (g.missing, g.loader, g.dir) = (false, true, dir.to_string_lossy().into_owned());
            if !update {
                g.path = path;
                g.args = if g.args.is_empty() { options } else { std::mem::take(&mut g.args) };
            }
            Ok(())
        })
        .and_then(|()| {
            change_plan(app, |p| {
                p.unfinished.remove(&game.id);
            })
        }),
    };
    done.err()
}

/// Stops the download. What is there stays for later, or goes with `remove`. Also throws away one that was stopped before.
#[tauri::command]
pub async fn loader_stop(app: AppHandle, id: String, remove: bool) -> Result<(), String> {
    {
        let mut running = RUNNING.lock().map_err(err)?;
        if let Some(r) = running.as_mut().filter(|r| r.id == id) {
            (r.stopped, r.remove) = (true, remove);
            r.leash = None;
            return Ok(());
        }
    }
    let dir = read_plan(&app)?.unfinished.get(&id).cloned();
    let Some(dir) = dir.filter(|_| remove).map(PathBuf::from) else { return Ok(()) };
    let shop_id = store::game(&app, &id)?.shop_id;
    tauri::async_runtime::spawn_blocking(move || {
        if dir.exists() {
            wipe_soon(&dir, &shop_id)?;
        }
        change_plan(&app, |p| {
            p.unfinished.remove(&id);
        })
    })
    .await
    .map_err(err)?
}

/// Deletes an installed game with its whole folder. Only games Vapor installed itself.
#[tauri::command]
pub async fn loader_remove(app: AppHandle, id: String) -> Result<(), String> {
    let game = store::game(&app, &id)?;
    let shop = shop_of(&game)?;
    if !game.loader || game.missing {
        return Err("Dieses Spiel verwaltet der Launcher des Shops".into());
    }
    if is_loading(&id) || storage::busy(&id) || !game.archive.is_empty() {
        return Err("Das Spiel ist eingepackt oder wird gerade bearbeitet. Bitte erst entpacken.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        if is_running(&game) {
            return Err("Das Spiel läuft gerade.".into());
        }
        wipe(Path::new(&game.dir), &game.shop_id)?;
        forget(&app, shop, &game)?;
        change_games(&app, |games| {
            let g = find(games, &game.id)?;
            (g.missing, g.loader) = (true, false);
            g.dir.clear();
            g.path.clear();
            Ok(())
        })?;
        app.emit("games-changed", ()).map_err(err)
    })
    .await
    .map_err(err)?
}

#[derive(Serialize)]
pub struct State {
    /// Shops whose tool is there.
    ready: Vec<Shop>,
    place: String,
    free: u64,
    unfinished: Vec<String>,
    running: Option<Progress>,
}

#[tauri::command]
pub async fn loader_state(app: AppHandle) -> Result<State, String> {
    let plan = read_plan(&app)?;
    // On a drive that is unplugged now: ask again.
    let place = Some(plan.place).filter(|p| Path::new(p).is_dir()).unwrap_or_default();
    Ok(State {
        ready: [Shop::Epic, Shop::Gog].into_iter().filter(|s| tool(*s).is_ok()).collect(),
        free: if place.is_empty() { 0 } else { storage::drive(Path::new(&place)).map(|d| d.2).unwrap_or_default() },
        place,
        unfinished: plan.unfinished.into_keys().collect(),
        running: RUNNING.lock().map_err(err)?.as_ref().map(|r| r.now.clone()),
    })
}

/// legendary starts games through cmd.exe, and a share would make Windows sign in at another computer.
fn good_place(path: &str) -> bool {
    path.as_bytes().get(1) == Some(&b':') && !path.contains(['&', '^', '%', '!', '"', ';', ',', '='])
}

/// Asks for the folder new games go into. The dialog is opened here, so the window cannot name one by itself. False = cancelled.
#[tauri::command]
pub async fn loader_place(app: AppHandle) -> Result<bool, String> {
    let mut dialog = app.dialog().file();
    if let Some(window) = app.get_window("main") {
        dialog = dialog.set_parent(&window);
    }
    let Some(dir) = dialog.blocking_pick_folder() else { return Ok(false) };
    let dir = dir.into_path().map_err(err)?;
    let text = dir.to_string_lossy().into_owned();
    if !good_place(&text) {
        return Err("Dieser Ordner geht nicht. Bitte einen auf einem eigenen Laufwerk ohne Sonderzeichen wie & oder % wählen".into());
    }
    let probe = dir.join(".vapor-test");
    fs::create_dir(&probe).and_then(|()| fs::remove_dir(&probe)).map_err(|e| format!("In diesen Ordner darf Vapor nicht schreiben: {e}"))?;
    change_plan(&app, |p| p.place = text)?;
    Ok(true)
}

/// Starts a game from Epic that Vapor installed. legendary hands the game the sign-in it asks for.
pub fn launch(app: &AppHandle, game: &Game, options: Vec<String>) -> Result<(), String> {
    let _lock = SESSION.lock().map_err(err)?;
    let online = write_session(app, Shop::Epic)?;
    let log = home(app)?.join("launch.log");
    let status = command(app, Shop::Epic).and_then(|mut cmd| {
        cmd.args(["launch", app_name(game)]).args((!online).then_some("--offline")).args(options);
        // A file, not a pipe: the game could keep a pipe open until it ends.
        cmd.stdout(Stdio::null()).stderr(fs::File::create(&log).map_err(err)?).status().map_err(err)
    });
    let loading = RUNNING.lock().map_err(err)?.as_ref().is_some_and(|r| r.shop == Shop::Epic);
    if !loading {
        end_session(app, Shop::Epic);
    }
    let said = fs::read(&log).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let _ = fs::remove_file(&log);
    if status?.success() {
        return Ok(());
    }
    let mut trouble = None;
    said.lines().for_each(|line| {
        read_line(line, &mut Progress::default(), &mut trouble);
    });
    Err(trouble.unwrap_or_else(|| "legendary konnte das Spiel nicht starten".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vapor-loader-{name}-{}", store::now()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn reads_what_the_tools_print() {
        let (mut now, mut trouble) = (Progress::default(), None);
        assert!(read_line("[DLManager] INFO: = Progress: 12.34% (12/100), Running for 00:00:10, ETA: 00:01:05", &mut now, &mut trouble));
        assert_eq!((now.percent, now.left), (12.34, 65));
        assert!(!read_line("[DLManager] INFO:  + Download\t- 10.00 MiB/s (raw) / 20.00 MiB/s (decompressed)", &mut now, &mut trouble));
        assert_eq!(now.speed.round(), 10.0);
        assert!(read_line("[PROGRESS] INFO: = Progress: 100.00 8990552/8990552, Running for: 00:00:02, ETA: 01:00:00", &mut now, &mut trouble));
        assert_eq!((now.percent, now.left), (100.0, 3600));
        assert_eq!(trouble, None);
        read_line("[cli] ERROR: Failed: https://cdn.example/x?token=geheim kaputt", &mut now, &mut trouble);
        assert!(trouble.as_ref().is_some_and(|t| t.contains("kaputt") && !t.contains("geheim")));
        // A reason that helps replaces one that does not.
        read_line("[cli] ERROR: The selected title has to be installed via a third-party store: Riot", &mut now, &mut trouble);
        assert_eq!(trouble.as_deref(), Some("Das Spiel gibt es nur über den Launcher von Riot"));
        let mut signed_out = None;
        read_line("[EPCAPI] WARNING: Login to EGS API failed with errorCode: errors.com.epicgames.common.oauth.invalid_token", &mut now, &mut signed_out);
        assert_eq!(signed_out.as_deref(), Some(accounts::EXPIRED));
        let mut admin = None;
        read_line("OSError: [WinError 740] The requested operation requires elevation", &mut now, &mut admin);
        assert!(admin.is_some_and(|t| t.contains("Administrator")));
        let mut space = None;
        read_line(" ! Failure: Not enough available disk space! 1.00 GiB < 2.00 GiB", &mut now, &mut space);
        assert_eq!(space.as_deref(), Some("Auf dem Laufwerk ist zu wenig Platz"));
    }

    #[test]
    fn names_folders_that_windows_and_cmd_take() {
        let name = |n: &str| folder_name(&Game { name: n.into(), ..Game::default() });
        assert_eq!(name("Ratchet & Clank: 100% \"Süß\"..."), "Ratchet Clank 100 Süß");
        assert_eq!(name(r"..\..\Windows"), "Windows");
        assert_eq!((name("???").as_str(), name("CON").as_str(), name("com1.x").as_str()), ("Spiel", "Spiel CON", "Spiel com1.x"));
        assert!(good_place(r"D:\Spiele") && !good_place(r"\\nas\spiele") && !good_place(r"D:\a&calc"));
    }

    #[test]
    fn deletes_only_its_own_folders() {
        let dir = temp("wipe");
        fs::create_dir_all(dir.join("bin")).unwrap();
        fs::write(dir.join("bin/a.exe"), "x").unwrap();
        assert!(wipe(&dir, "12").is_err() && !usable(&dir, "12"));
        fs::write(dir.join(MARK), "13").unwrap();
        assert!(wipe(&dir, "12").is_err() && dir.join("bin/a.exe").is_file());
        assert!(wipe(&dir, "").is_err());
        // A link inside goes away, what it leads to stays.
        let other = temp("other");
        fs::write(other.join("keep"), "x").unwrap();
        junction::create(&other, dir.join("link")).unwrap();
        assert!(usable(&dir, "13"));
        wipe(&dir, "13").unwrap();
        assert!(!dir.exists() && other.join("keep").is_file());
        // The folder itself is a link: a game that was moved.
        fs::write(other.join(MARK), "13").unwrap();
        junction::create(&other, &dir).unwrap();
        assert!(wipe(&dir, "13").is_err() && other.join("keep").is_file());
        fs::remove_dir(&dir).unwrap();
        fs::remove_dir_all(&other).unwrap();
    }

    #[test]
    fn starts_gog_games_only_inside_their_folder() {
        let dir = Path::new(r"D:\Spiele\X");
        let task = |path: &str| json!({ "playTasks": [{ "path": "tool.exe" }, { "isPrimary": true, "path": path, "arguments": "-a b" }] });
        assert_eq!(gog_start(dir, &task("bin/x.exe")), Some((PathBuf::from(r"D:\Spiele\X\bin\x.exe"), "-a b".into())));
        for bad in [r"..\x.exe", r"C:\Windows\x.exe", r"\x.exe", "readme.txt"] {
            assert_eq!(gog_start(dir, &task(bad)), None, "{bad}");
        }
        let info = |l: &[&str]| json!({ "languages": l });
        assert_eq!(gog_language(&info(&["en-US", "de-DE"]), "de"), "de-DE");
        assert_eq!(gog_language(&info(&["en-US"]), "de"), "en-US");
        assert_eq!((gog_language(&info(&["pl-PL"]), "de"), gog_language(&info(&["--x"]), "en")), ("pl-PL".into(), "en-US".into()));
    }
}
