//! Starting programs, which games of the library run right now, and ending one.
use crate::store::{self, Game};
use std::ffi::OsStr;
use std::io;
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::process::Command;
use std::ptr::null_mut;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ELEVATION_REQUIRED, HWND, LPARAM};
use windows_sys::Win32::System::ProcessStatus::EnumProcesses;
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, QueryFullProcessImageNameW, TerminateProcess};
use windows_sys::Win32::UI::Shell::{SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, SW_HIDE, SW_SHOWNORMAL, WM_CLOSE};

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// The arguments as one line, quoted the way Windows programs take them apart again.
fn command_line<'a>(args: impl Iterator<Item = &'a OsStr>) -> String {
    let quote = |arg: &OsStr| {
        let (mut out, mut slashes) = (String::from('"'), 0);
        for c in arg.to_string_lossy().chars() {
            if c == '"' {
                // Backslashes count as such, except in front of a quotation mark.
                out.push_str(&"\\".repeat(slashes + 1));
            }
            slashes = if c == '\\' { slashes + 1 } else { 0 };
            out.push(c);
        }
        out + &"\\".repeat(slashes) + "\""
    };
    args.map(quote).collect::<Vec<_>>().join(" ")
}

/// Starts a program. For one that has to run as administrator Windows asks the user first, which `spawn` alone does not do.
pub fn spawn(cmd: &mut Command) -> io::Result<OwnedHandle> {
    match cmd.spawn() {
        Err(e) if e.raw_os_error() == Some(ERROR_ELEVATION_REQUIRED as i32) => {}
        started => return started.map(OwnedHandle::from),
    }
    let (verb, file, args) = (wide("runas"), wide(&cmd.get_program().to_string_lossy()), wide(&command_line(cmd.get_args())));
    let dir = cmd.get_current_dir().map(|dir| wide(&dir.to_string_lossy()));
    let mut order = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: verb.as_ptr(),
        lpFile: file.as_ptr(),
        lpParameters: args.as_ptr(),
        lpDirectory: dir.as_ref().map_or(std::ptr::null(), |dir| dir.as_ptr()),
        nShow: SW_SHOWNORMAL,
        ..Default::default()
    };
    // SAFETY: all texts end with a zero and outlive the call, the handle is ours from then on.
    unsafe {
        if ShellExecuteExW(&mut order) == 0 || order.hProcess.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(OwnedHandle::from_raw_handle(order.hProcess))
    }
}

/// C:\Windows\System32, from Windows itself: the variable SystemRoot could be changed by any program of the user.
pub fn system_dir() -> String {
    let mut path = [0u16; 260];
    // SAFETY: the size given is that of the array.
    let len = unsafe { GetSystemDirectoryW(path.as_mut_ptr(), path.len() as u32) } as usize;
    String::from_utf16_lossy(&path[..len.min(path.len())])
}

/// Path of a running program. Works for programs that run as administrator too.
pub fn program(pid: u32) -> Option<String> {
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    // SAFETY: the buffer and its length belong together, the handle is closed again.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len);
        CloseHandle(process);
        (ok != 0).then(|| String::from_utf16_lossy(&path[..len as usize]))
    }
}

/// All programs but this one and Windows' own: those are never a game, and never to be ended.
fn programs() -> Vec<(u32, String)> {
    let mut pids = [0u32; 4096];
    let mut bytes = 0;
    // SAFETY: the size given is that of the array.
    if unsafe { EnumProcesses(pids.as_mut_ptr(), size_of_val(&pids) as u32, &mut bytes) } == 0 {
        return Vec::new();
    }
    let system = crate::win(&std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into())) + "\\";
    pids[..bytes as usize / size_of::<u32>()]
        .iter()
        .filter(|&&pid| pid != 0 && pid != std::process::id())
        .filter_map(|&pid| Some((pid, program(pid)?)))
        .filter(|(_, exe)| !crate::win(exe).starts_with(&system))
        .collect()
}

/// Stricter than the playtime count, because this decides what gets ended: without a known install folder only the
/// game's own .exe. shortcut: a launcher .exe that was added by hand outside the game folder is not followed to its game.
pub fn belongs(game: &Game, exe: &str, emulators: &[(String, String)]) -> bool {
    if game.source == "emulator" {
        emulators.iter().any(|(id, emulator)| *id == game.id && crate::win(emulator) == crate::win(exe))
    } else if game.dir.is_empty() {
        !game.path.is_empty() && crate::win(&game.path) == crate::win(exe)
    } else {
        crate::runs(game, exe)
    }
}

/// (game id, its programs) of everything that runs.
fn look(app: &AppHandle) -> Vec<(String, Vec<u32>)> {
    let Ok(games) = store::games(app) else { return Vec::new() };
    let games: Vec<Game> = games.into_iter().filter(|g| !g.hidden && !g.missing && (!g.dir.is_empty() || !g.path.is_empty())).collect();
    let emulators = crate::emulators::playing(app);
    let programs = programs();
    let mut found: Vec<(String, Vec<u32>)> = Vec::new();
    for game in crate::with_targets(games) {
        let pids: Vec<u32> = programs.iter().filter(|(_, exe)| belongs(&game, exe, &emulators)).map(|p| p.0).collect();
        if !pids.is_empty() && !found.iter().any(|(id, _)| *id == game.id) {
            found.push((game.id, pids));
        }
    }
    found
}

/// Is it a game of the library, no matter from which shop?
pub fn is_game(app: &AppHandle, exe: &str) -> bool {
    let games = store::games(app).unwrap_or_default().into_iter().filter(|g| !g.hidden).collect();
    let emulators = crate::emulators::playing(app);
    crate::with_targets(games).iter().any(|g| belongs(g, exe, &emulators))
}

static RUNNING: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn start(app: AppHandle) {
    std::thread::spawn(move || {
        loop {
            let ids: Vec<String> = look(&app).into_iter().map(|g| g.0).collect();
            if let Ok(mut running) = RUNNING.lock()
                && *running != ids
            {
                running.clone_from(&ids);
                let _ = app.emit("running", &ids);
            }
            std::thread::sleep(Duration::from_secs(3));
        }
    });
}

#[tauri::command]
pub fn running_games() -> Vec<String> {
    RUNNING.lock().map(|r| r.clone()).unwrap_or_default()
}

fn pids_of(app: &AppHandle, id: &str) -> Vec<u32> {
    look(app).into_iter().find(|g| g.0 == id).map(|g| g.1).unwrap_or_default()
}

unsafe extern "system" fn close(window: HWND, pids: LPARAM) -> i32 {
    // SAFETY: the pointer is the list that stop_game holds while EnumWindows runs.
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(window, &mut pid);
        if IsWindowVisible(window) != 0 && (*(pids as *const Vec<u32>)).contains(&pid) {
            PostMessageW(window, WM_CLOSE, 0, 0);
        }
    }
    1
}

/// Asks the game to close, ends it after five seconds. For one that runs as administrator Windows asks the user first.
#[tauri::command(async)]
pub fn stop_game(app: AppHandle, id: String) -> Result<(), String> {
    let mut pids = pids_of(&app, &id);
    // SAFETY: `pids` outlives the call.
    unsafe { EnumWindows(Some(close), &pids as *const Vec<u32> as LPARAM) };
    for _ in 0..10 {
        if pids.is_empty() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(500));
        pids = pids_of(&app, &id);
    }
    let denied: Vec<u32> = pids
        .into_iter()
        .filter(|&pid| {
            // SAFETY: the handle is closed again.
            unsafe {
                let process = OpenProcess(PROCESS_TERMINATE, 0, pid);
                if process.is_null() {
                    return true;
                }
                let ended = TerminateProcess(process, 1) != 0;
                CloseHandle(process);
                !ended
            }
        })
        .collect();
    // Gone meanwhile is no refusal.
    let denied: Vec<u32> = denied.into_iter().filter(|&pid| program(pid).is_some()).collect();
    if denied.is_empty() {
        return Ok(());
    }
    // The name goes along: while Windows asks, the game may quit and another program get its number.
    let mut names: Vec<(String, String)> = Vec::new();
    for (pid, exe) in denied.into_iter().filter_map(|pid| Some((pid, program(pid)?))) {
        let name = exe.rsplit('\\').next().unwrap_or_default().to_string();
        match names.iter_mut().find(|(n, _)| *n == name) {
            Some((_, pids)) => *pids += &format!(" /PID {pid}"),
            None => names.push((name, format!(" /PID {pid}"))),
        }
    }
    for (name, pids) in names {
        // A file name holds no quotation mark, so it stays one argument.
        let (verb, tool, args) = (wide("runas"), wide(&format!(r"{}\taskkill.exe", system_dir())), wide(&format!("/F{pids} /FI \"IMAGENAME eq {name}\"")));
        // SAFETY: all texts end with a zero and outlive the call.
        let answer = unsafe { ShellExecuteW(null_mut(), verb.as_ptr(), tool.as_ptr(), args.as_ptr(), std::ptr::null(), SW_HIDE) };
        if answer as usize <= 32 {
            return Err("Das Spiel läuft als Administrator und wurde nicht beendet".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ends_only_what_is_the_games_own() {
        let game = |dir: &str, path: &str| Game { dir: dir.into(), path: path.into(), ..Game::default() };
        let loose = game("", r"C:\Users\a\Documents\game.exe");
        assert!(belongs(&loose, r"c:\users\a\documents\GAME.exe", &[]));
        assert!(!belongs(&loose, r"C:\Users\a\Documents\tool.exe", &[]));
        let folder = game(r"D:\Games\X", r"D:\Games\X\x.exe");
        assert!(belongs(&folder, r"D:\Games\X\bin\x64.exe", &[]));
        assert!(!belongs(&folder, r"D:\Games\Xy\x.exe", &[]));
    }

    #[test]
    fn windows_reads_the_arguments_as_they_were() {
        use windows_sys::Win32::UI::Shell::CommandLineToArgvW;
        let args = ["-w", "", r"D:\My Games\", r#"say "hi" & calc"#, r#"a\\"b"#, r"\\nas\x y\\", "%PATH%", "ü"];
        let line = wide(&format!("x.exe {}", command_line(args.iter().map(OsStr::new))));
        let mut count = 0;
        // SAFETY: Windows gives `count` texts that end with a zero. They stay until the test is over.
        let read: Vec<String> = unsafe {
            let list = CommandLineToArgvW(line.as_ptr(), &mut count);
            (1..count as usize).map(|i| *list.add(i)).map(|text| String::from_utf16_lossy(std::slice::from_raw_parts(text, (0..).take_while(|&i| *text.add(i) != 0).count()))).collect()
        };
        assert_eq!(read, args);
    }

    /// Windows asks for permission: cargo test --lib starts_as_administrator -- --ignored
    #[test]
    #[ignore]
    fn starts_as_administrator() {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
        // Not the temp folder: its path can be a short one (NAME~1), which the entry below does not match.
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).with_file_name("target").join(format!("vapor admin {}", store::now()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("whoami setup.exe");
        std::fs::copy(format!(r"{}\cmd.exe", system_dir()), &exe).unwrap();
        let key = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).create_subkey(r"Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers").unwrap().0;
        key.set_value(&exe, &"~ RUNASADMIN").unwrap();
        let plain = Command::new(&exe).arg("/c exit").spawn().map(|_| ()).map_err(|e| e.raw_os_error());
        // `fltmc` answers administrators only.
        let started = spawn(Command::new(&exe).current_dir(&dir).args(["/c", "fltmc", ">", "out.txt"]));
        key.delete_value(&exe).unwrap();
        let mut code = 99;
        // SAFETY: the handle is open until `started` goes.
        unsafe {
            let process = started.as_ref().unwrap().as_raw_handle();
            WaitForSingleObject(process, 10_000);
            GetExitCodeProcess(process, &mut code);
        }
        let written = dir.join("out.txt").is_file();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!((plain, code, written), (Err(Some(ERROR_ELEVATION_REQUIRED as i32)), 0, true));
    }

    #[test]
    fn finds_the_tools_of_windows() {
        for tool in ["taskkill.exe", r"WindowsPowerShell\v1.0\powershell.exe", r"WindowsPowerShell\v1.0\Modules\Microsoft.PowerShell.LocalAccounts"] {
            assert!(std::path::Path::new(&system_dir()).join(tool).exists(), "{tool}");
        }
    }

    #[test]
    fn sees_programs_but_not_itself() {
        let seen = programs();
        assert!(!seen.is_empty() && seen.iter().all(|(pid, _)| *pid != std::process::id()));
    }

    /// cargo test --lib what_a_look_costs -- --ignored --nocapture
    #[test]
    #[ignore]
    fn what_a_look_costs() {
        let games: Vec<Game> = (0..40).map(|i| Game { id: i.to_string(), dir: format!(r"D:\Games\{i}"), ..Game::default() }).collect();
        for _ in 0..3 {
            let start = std::time::Instant::now();
            let programs = programs();
            let listed = start.elapsed();
            let hits = games.iter().filter(|g| programs.iter().any(|(_, exe)| belongs(g, exe, &[]))).count();
            println!("{} programs in {listed:?}, with matching {:?}, {hits} running", programs.len(), start.elapsed());
        }
    }
}
