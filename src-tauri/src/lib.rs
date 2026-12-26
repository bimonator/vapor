//! Library commands. art.rs images, bridge.rs PlayStation controllers as Xbox ones, controllers.rs connected controllers, discover.rs emulators and ports on this PC, emulators.rs emulated games, feeds.rs gaming news and offers, folder.rs the user's own game folder, feel.rs light and triggers of the controller, steam.rs Steam files, launchers.rs import, info.rs news and achievements, library.rs genres, categories and folders, market.rs players and prices, perf.rs numbers over the game, retro.rs console covers, running.rs running games and ending them, settings.rs autostart and bug report, shots.rs screenshots with F12, storage.rs disk space, thumbs.rs small copies of the pictures, update.rs new versions, web.rs pages shown inside the launcher.
mod accounts;
mod art;
mod bridge;
mod controllers;
mod discover;
mod emulators;
mod feel;
mod feeds;
mod folder;
mod info;
mod launchers;
mod library;
mod loader;
mod market;
mod perf;
mod retro;
mod running;
mod settings;
mod shots;
mod steam;
mod storage;
mod store;
mod thumbs;
mod update;
mod web;

use std::path::Path;
use std::process::Command;
use std::time::Duration;
use store::{Game, change_games, find, now, now_secs};
use tauri::{AppHandle, Emitter, Manager};
use windows_sys::Win32::UI::WindowsAndMessaging::{IDOK, MB_ICONINFORMATION, MB_OKCANCEL, MessageBoxW};

const TRACK_SECS: u64 = 15;

fn check_exe(path: &str) -> Result<(), String> {
    if path.to_ascii_lowercase().ends_with(".exe") && Path::new(path).is_file() {
        Ok(())
    } else {
        Err("Bitte eine vorhandene .exe wählen".into())
    }
}

/// Splits launch options at spaces, "quoted parts" stay together.
fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    for c in s.chars() {
        match c {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn win(path: &str) -> String {
    path.replace('/', r"\").to_lowercase().trim_end_matches('\\').to_string()
}

/// A whole drive, the user's own folder, Program Files and what lies above them: never the folder of one game.
/// A broken launcher entry could name them, and then every program would count as the game.
fn broad(dir: &str) -> bool {
    let dir = win(dir);
    let homes = ["USERPROFILE", "APPDATA", "LOCALAPPDATA", "ProgramFiles", "ProgramFiles(x86)", "ProgramData", "SystemRoot", "OneDrive"];
    !dir.contains('\\') || homes.iter().filter_map(|h| std::env::var(h).ok()).any(|h| format!("{}\\", win(&h)).starts_with(&format!("{dir}\\")))
}

/// Does this process belong to the game? Install folder if known, else the exe's folder,
/// unless that is a collection folder like Downloads, then only the exe itself.
fn runs(game: &Game, exe: &str) -> bool {
    let exe = win(exe);
    let mut dir = win(&game.dir);
    if dir.is_empty() {
        let parent = Path::new(&game.path).parent().map(|p| win(&p.to_string_lossy())).unwrap_or_default();
        let generic = ["downloads", "desktop", "games", "spiele", "program files", "program files (x86)"];
        let last = parent.rsplit('\\').next().unwrap_or_default();
        if !generic.contains(&last) && parent.contains('\\') {
            dir = parent;
        }
    }
    (!game.path.is_empty() && exe == win(&game.path)) || (!broad(&dir) && exe.starts_with(&format!("{dir}\\")))
}

/// A moved game is listed twice: Windows may report its processes under the link or the real folder.
fn with_targets(games: Vec<Game>) -> Vec<Game> {
    let moved = |g: &Game| Some(Game { dir: std::fs::read_link(&g.dir).ok()?.to_string_lossy().into_owned(), ..g.clone() });
    games.into_iter().flat_map(|g| [moved(&g), Some(g)]).flatten().collect()
}

/// Paths of all running programs.
fn processes(system: &mut sysinfo::System) -> Vec<String> {
    system.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    system.processes().values().filter_map(|p| Some(p.exe()?.to_string_lossy().into_owned())).collect()
}

/// Counts playtime by looking for running processes, so it also works for games started elsewhere.
/// Steam games are left out: Steam counts those itself.
fn track(app: AppHandle) {
    let mut system = sysinfo::System::new();
    loop {
        std::thread::sleep(Duration::from_secs(TRACK_SECS));
        let Ok(games) = store::games(&app) else { continue };
        let wanted = with_targets(games.into_iter().filter(|g| g.source != "steam" && g.source != "emulator" && !g.hidden).collect());
        if wanted.is_empty() {
            continue;
        }
        let exes = processes(&mut system);
        let running: Vec<String> = wanted
            .iter()
            .filter(|g| exes.iter().any(|e| runs(g, e)))
            .map(|g| g.id.clone())
            .collect();
        if running.is_empty() {
            continue;
        }
        let saved = change_games(&app, |games| {
            for g in games.iter_mut().filter(|g| running.contains(&g.id)) {
                g.playtime += TRACK_SECS;
                g.last_played = now_secs();
            }
            Ok(())
        });
        if saved.is_ok() {
            let _ = app.emit("games-changed", ());
        }
    }
}

#[tauri::command]
fn load_games(app: AppHandle) -> Result<Vec<Game>, String> {
    let mut games = store::games(&app)?;
    games.retain(|g| !g.hidden);
    let times = steam::times();
    for g in games.iter_mut().filter(|g| g.source == "steam") {
        if let Some((playtime, last)) = g.steam_id.and_then(|id| times.get(&id)) {
            g.playtime = *playtime;
            g.last_played = g.last_played.max(*last);
        }
    }
    Ok(games)
}

#[tauri::command]
fn add_game(app: AppHandle, name: String, path: String, system: Option<String>) -> Result<Game, String> {
    check_exe(&path)?;
    if system.as_deref().is_some_and(|s| s != "port") {
        return Err("Unbekannte Art von Spiel".into());
    }
    let system = system.unwrap_or_default();
    change_games(&app, |games| {
        if let Some(g) = games.iter_mut().find(|g| g.path.eq_ignore_ascii_case(&path)) {
            if !g.hidden {
                return Err("Dieses Programm ist schon in der Bibliothek".into());
            }
            g.hidden = false;
            if g.source == "manual" {
                g.system = system;
            }
            return Ok(g.clone());
        }
        let game = Game { id: format!("game_{}", now()), name, path, source: "manual".into(), system, ..Game::default() };
        games.push(game.clone());
        Ok(game)
    })
}

#[tauri::command]
fn update_game(app: AppHandle, id: String, name: String, path: String, args: String, favorite: bool) -> Result<(), String> {
    change_games(&app, |games| {
        let game = find(games, &id)?;
        if name.trim().is_empty() {
            return Err("Name fehlt".into());
        }
        if game.source == "emulator" && path != game.path {
            if !Path::new(&path).is_file() {
                return Err("Spieldatei nicht gefunden".into());
            }
            game.path = path;
        } else if game.source != "steam" && !path.is_empty() && path != game.path {
            check_exe(&path)?;
            if !win(&path).starts_with(&(win(&game.dir) + "\\")) && game.source == "manual" {
                game.dir.clear();
            }
            game.path = path;
        }
        game.name = name.trim().into();
        game.args = args;
        game.favorite = favorite;
        Ok(())
    })
}

/// Only hides it: bring_back() undoes a slip, with play time and pictures.
#[tauri::command]
fn remove_game(app: AppHandle, id: String) -> Result<(), String> {
    change_games(&app, |games| {
        let game = find(games, &id)?;
        if storage::busy(&id) || !game.archive.is_empty() {
            return Err("Das Spiel ist eingepackt oder wird gerade bearbeitet. Bitte erst entpacken.".into());
        }
        game.hidden = true;
        Ok(())
    })
}

/// Out of sight, but still in the library: the sidebar keeps them in a group of their own.
#[tauri::command]
fn shelve(app: AppHandle, id: String, on: bool) -> Result<(), String> {
    change_games(&app, |games| {
        find(games, &id)?.shelved = on;
        Ok(())
    })
}

/// (id, name) of the games the user took out of the library.
#[tauri::command]
fn removed_games(app: AppHandle) -> Result<Vec<(String, String)>, String> {
    Ok(store::games(&app)?.into_iter().filter(|g| g.hidden).map(|g| (g.id, g.name)).collect())
}

#[tauri::command]
fn bring_back(app: AppHandle, id: String) -> Result<(), String> {
    change_games(&app, |games| {
        find(games, &id)?.hidden = false;
        Ok(())
    })
}

// Takes an id, not a path: the webview can only start games that are in the library.
/// Returns why the controller is not translated, if it should be: the game starts anyway.
#[tauri::command(async)]
fn launch_game(app: AppHandle, id: String) -> Result<Option<String>, String> {
    storage::make_way(Some(&id));
    let game = store::game(&app, &id)?;
    if storage::busy(&id) || storage::frozen(&game) {
        return Err("Das Spiel ist eingepackt oder wird gerade bearbeitet. Bitte erst entpacken.".into());
    }
    if game.missing {
        return Err("Spiel ist nicht installiert".into());
    }
    if loader::is_loading(&id) {
        return Err("Das Spiel wird gerade aktualisiert".into());
    }
    let played = |app: &AppHandle| {
        change_games(app, |games| {
            let game = find(games, &id)?;
            game.last_played = now_secs();
            game.starts += 1;
            Ok(())
        })
    };
    if game.source == "emulator" {
        emulators::launch(&app, &game)?;
        return played(&app).map(|()| None);
    }
    if game.loader && game.source == "epic" {
        let pad = bridge::start(&app, &game).err();
        // On a thread of its own: it has to wait for the shop, which the pool of the commands may not.
        let (handle, epic) = (app.clone(), game.clone());
        let started = std::thread::spawn(move || loader::launch(&handle, &epic, split_args(&epic.args))).join();
        started.unwrap_or_else(|_| Err("legendary konnte das Spiel nicht starten".into())).inspect_err(|_| bridge::end(&app))?;
        played(&app)?;
        return Ok(pad);
    }
    let mut cmd = match game.steam_id {
        Some(steam_id) if game.source == "steam" => {
            let mut cmd = Command::new(steam::root()?.join("steam.exe"));
            cmd.arg("-applaunch").arg(steam_id.to_string()).args(split_args(&game.args));
            cmd
        }
        _ if !game.launch.is_empty() => open_uri(&game.launch),
        _ => {
            check_exe(&game.path)?;
            let mut cmd = Command::new(&game.path);
            // Many games load their files relative to the working directory.
            if let Some(dir) = Path::new(&game.path).parent() {
                cmd.current_dir(dir);
            }
            cmd.args(split_args(&game.args));
            cmd
        }
    };
    let pad = bridge::start(&app, &game).err();
    cmd.spawn().map_err(|e| {
        bridge::end(&app);
        format!("Start fehlgeschlagen: {e}")
    })?;
    played(&app)?;
    Ok(pad)
}

/// Takes a game off the PC the way it came. Returns who does it: "steam", "gog", "epic" and "windows" were opened,
/// "folder" is a game in the own game folder, which goes to the recycle bin when called again with `trash`.
/// Games that Vapor installed itself go through loader_remove.
#[tauri::command(async)]
fn uninstall_game(app: AppHandle, id: String, trash: bool) -> Result<&'static str, String> {
    let game = store::game(&app, &id)?;
    let failed = |e| format!("Ließ sich nicht öffnen: {e}");
    if let (true, Some(steam_id)) = (game.source == "steam", game.steam_id) {
        open_uri(&format!("steam://uninstall/{steam_id}")).spawn().map_err(failed)?;
        return Ok("steam");
    }
    if let Some(dir) = folder::own_dir(&app, &game)? {
        if !trash {
            return Ok("folder");
        }
        if running::running_games().contains(&id) {
            return Err("Das Spiel läuft gerade.".into());
        }
        if storage::busy(&id) || !game.archive.is_empty() {
            return Err("Das Spiel ist eingepackt oder wird gerade bearbeitet. Bitte erst entpacken.".into());
        }
        library::recycle(&dir)?;
        change_games(&app, |games| {
            find(games, &id)?.missing = true;
            Ok(())
        })?;
        return Ok("folder");
    }
    let (who, uri) = match game.source.as_str() {
        "epic" => ("epic", "com.epicgames.launcher://library".to_string()),
        "gog" if game.shop_id.chars().all(|c| c.is_ascii_digit()) => ("gog", format!("goggalaxy://openGameView/{}", game.shop_id)),
        _ => ("windows", "ms-settings:appsfeatures".to_string()),
    };
    open_uri(&uri).spawn().map_err(failed)?;
    Ok(who)
}

/// Steam loads the game by itself: into the given library folder, or into its default one. With `ask` it opens its own window instead.
#[tauri::command]
fn install_game(app: AppHandle, id: String, library: Option<u32>, ask: bool) -> Result<(), String> {
    let game = store::game(&app, &id)?;
    if game.source == "manual" {
        return Err(format!("Ordner fehlt: {}", game.dir));
    }
    if ["epic", "gog"].contains(&game.source.as_str()) {
        return accounts::install(&game);
    }
    let steam_id = game.steam_id.filter(|_| game.source == "steam").ok_or("Nur Steam-Spiele lassen sich so installieren")?;
    let failed = |e| format!("Steam ließ sich nicht öffnen: {e}");
    if ask {
        open_uri(&format!("steam://install/{steam_id}")).spawn().map_err(failed)?;
        return Ok(());
    }
    let root = steam::root()?;
    if library.is_some_and(|index| !steam::libraries(&root).iter().any(|l| l.0 == index)) {
        return Err("Laufwerk nicht gefunden".into());
    }
    // Command of Steam's own console: app_install <appId> [volumeindex]
    let mut steam = Command::new(root.join("steam.exe"));
    steam.arg("+app_install").arg(steam_id.to_string()).args(library.map(|index| index.to_string()));
    steam.spawn().map_err(failed)?;
    Ok(())
}

// rundll32 hands the URI to the registered handler without a shell in between.
fn open_uri(uri: &str) -> Command {
    // Full path: a rundll32.exe beside the launcher must not win.
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let mut cmd = Command::new(Path::new(&root).join(r"System32\rundll32.exe"));
    cmd.arg("url.dll,FileProtocolHandler").arg(uri);
    cmd
}

/// Without WebView2 there is no window that could say so, Vapor would just not appear.
fn ask_for_webview2() {
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let text = wide("Vapor braucht WebView2 von Microsoft, das auf diesem PC fehlt. OK öffnet die Seite zum Herunterladen.\n\nVapor needs WebView2 from Microsoft, which is missing on this PC. OK opens the download page.");
    // SAFETY: both texts end with a zero and outlive the call.
    let answer = unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), wide("Vapor").as_ptr(), MB_OKCANCEL | MB_ICONINFORMATION) };
    if answer == IDOK {
        let _ = feeds::open_article("https://developer.microsoft.com/microsoft-edge/webview2/".into());
    }
}

pub fn run() {
    if tauri::webview_version().is_err() {
        return ask_for_webview2();
    }
    let pictures = thumbs::start();
    tauri::Builder::default()
        // First plugin: a second start only brings the running window up, two would count playtime twice.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_window("main") {
                let _ = window.unminimize().and_then(|_| window.show()).and_then(|_| window.set_focus());
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .register_asynchronous_uri_scheme_protocol("thumb", move |ctx, request, answer| {
            thumbs::ask(&pictures, ctx.app_handle(), ctx.webview_label(), &request, answer);
        })
        // Closing in the middle of moving a game or loading one is asked about by the page (app.js).
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event
                && window.label() == "main"
                && (storage::any_busy() || loader::any_loading())
            {
                api.prevent_close();
                let _ = window.app_handle().emit_to("main", "closing", ());
            }
        })
        .setup(|app| {
            // Created hidden (tauri.conf.json), so a minimized start does not flash.
            let window = app.get_window("main").ok_or("Kein Fenster")?;
            if std::env::args().any(|a| a == settings::MINIMIZED) { window.minimize()? } else { window.show()? }
            let handle = app.handle().clone();
            let feeling = handle.clone();
            std::thread::spawn(move || feel::keep(&feeling));
            shots::start(handle.clone());
            running::start(handle.clone());
            std::thread::spawn(move || {
                bridge::end(&handle); // left over from a crash
                loader::tidy(&handle);
                update::tidy();
                track(handle)
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            load_games,
            add_game,
            update_game,
            remove_game,
            removed_games,
            bring_back,
            launch_game,
            install_game,
            perf::perf_set,
            perf::perf_frames,
            perf::perf_allow,
            running::running_games,
            running::stop_game,
            shelve,
            uninstall_game,
            shots::shots,
            shots::shots_open,
            shots::shot_words,
            web::thrifty,
            web::web_open,
            web::web_bounds,
            web::web_visible,
            web::web_close,
            web::web_back,
            web::web_forward,
            art::search_meta,
            art::apply_meta,
            art::set_art,
            art::art_choices,
            art::set_art_url,
            art::has_sgdb_key,
            art::sgdb_state,
            art::open_key_page,
            art::set_sgdb_key,
            accounts::accounts,
            accounts::sign_in,
            accounts::sign_out,
            accounts::sync_account,
            loader::loader_install,
            loader::loader_stop,
            loader::loader_remove,
            loader::loader_state,
            loader::loader_place,
            launchers::import_games,
            launchers::sync_installed,
            launchers::downloads,
            launchers::steam_libraries,
            launchers::install_sizes,
            launchers::sgdb_refresh,
            launchers::complete_art,
            info::news,
            info::achievements,
            info::released,
            info::tick,
            bridge::can_translate,
            bridge::set_pad,
            feel::set_light,
            feel::set_triggers,
            controllers::controllers,
            market::collect,
            market::daily,
            market::sales,
            info::trailer,
            folder::scan_folder,
            folder::game_folder,
            folder::set_game_folder,
            market::market,
            storage::set_dir,
            storage::storage_info,
            storage::drives,
            storage::storage_run,
            storage::storage_auto,
            storage::storage_stop,
            discover::discover,
            emulators::emulator_presets,
            emulators::emulators,
            emulators::save_emulator,
            emulators::scan_emulators,
            emulators::remove_emulator,
            feeds::feed,
            feeds::open_article,
            update::check_update,
            update::install_update,
            update::open_repo,
            library::set_labels,
            library::save_category,
            library::open_folder,
            library::set_mods,
            settings::autostart,
            settings::set_autostart,
            settings::report_bug,
        ])
        .build(tauri::generate_context!())
        .expect("error while running tauri")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                bridge::end(app);
                loader::tidy(app);
                feel::release();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_quoted_args() {
        assert_eq!(split_args(r#"-w  "-path=C:\My Games""#), ["-w", r"-path=C:\My Games"]);
    }

    #[test]
    fn old_library_format_still_loads() {
        let old = store::parse_games(r#"[{"id":"a","name":"b","path":"c"},{"id":"d","steam_id":620}]"#).unwrap();
        assert!(old[0].cover.is_none() && old[0].source == "manual" && old[1].source == "steam");
    }

    #[test]
    fn matches_running_processes() {
        let dir = Game { dir: "D:/Epic/Game".into(), ..Game::default() };
        for wide in [r"C:\\", "C:", r"C:\Users", &std::env::var("USERPROFILE").unwrap(), &std::env::var("ProgramFiles").unwrap()] {
            let game = Game { dir: wide.into(), ..Game::default() };
            assert!(!runs(&game, &format!(r"{}\a\b.exe", win(wide))), "{wide}");
        }
        assert!(runs(&dir, r"d:\epic\game\bin\x.exe") && !runs(&dir, r"D:\Epic\GameTwo\x.exe"));
        let loose = Game { path: r"C:\Users\a\Downloads\g.exe".into(), ..Game::default() };
        assert!(runs(&loose, r"C:\Users\a\Downloads\g.exe") && !runs(&loose, r"C:\Users\a\Downloads\other.exe"));
    }
}
