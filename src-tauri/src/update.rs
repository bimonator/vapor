//! Looks for a newer version on GitHub and puts it in the place of this one.
//! Library, keys and settings lie in the data folder of the Windows user, nothing here touches them.
use crate::{art, feeds, loader, storage, store::err};
use serde_json::Value;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use windows_sys::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};

pub const REPO: &str = "bimonator/vapor";
const MAX: usize = 200 << 20;
const NO_WINDOW: u32 = 0x0800_0000;

fn parts(version: &str) -> Option<Vec<u32>> {
    version.trim_start_matches('v').split('.').map(|p| p.parse().ok()).collect()
}

fn newer(tag: &str, current: &str) -> bool {
    matches!((parts(tag), parts(current)), (Some(a), Some(b)) if a > b)
}

/// The latest release, None if this version is up to date.
async fn latest(app: &AppHandle) -> Result<Option<Value>, String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let answer = art::client()?.get(url).send().await.map_err(err)?;
    if answer.status() == 404 {
        return Err("Keine öffentliche Version auf GitHub gefunden".into());
    }
    let release: Value = answer.error_for_status().map_err(err)?.json().await.map_err(err)?;
    let new = newer(release["tag_name"].as_str().unwrap_or_default(), &app.package_info().version.to_string());
    Ok(new.then_some(release))
}

/// The newer version, or None if this one is up to date.
#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<Option<String>, String> {
    Ok(latest(&app).await?.and_then(|r| Some(r["tag_name"].as_str()?.trim_start_matches('v').to_string())))
}

/// Address and SHA-256 of the zip. GitHub works out the checksum itself.
fn package(release: &Value) -> Option<(&str, &str)> {
    let name = format!("Vapor-{}-windows-x64.zip", release["tag_name"].as_str()?.trim_start_matches('v'));
    let asset = release["assets"].as_array()?.iter().find(|a| a["name"] == name.as_str())?;
    Some((asset["browser_download_url"].as_str()?, asset["digest"].as_str()?.strip_prefix("sha256:")?))
}

async fn fetch(app: &AppHandle, url: &str) -> Result<Vec<u8>, String> {
    let mut res = art::client()?.get(url).timeout(Duration::from_secs(1800)).send().await.map_err(err)?.error_for_status().map_err(err)?;
    let all = res.content_length().unwrap_or_default().max(1);
    let (mut out, mut last) = (Vec::new(), None);
    while let Some(chunk) = res.chunk().await.map_err(err)? {
        out.extend_from_slice(&chunk);
        if out.len() > MAX {
            return Err("Antwort zu groß".into());
        }
        let share = (out.len() as u64 * 100 / all).min(100);
        if last.replace(share) != Some(share) {
            let _ = app.emit("update-progress", share);
        }
    }
    Ok(out)
}

fn sha256(data: &[u8]) -> Result<String, String> {
    let mut out = [0u8; 32];
    let len = u32::try_from(data.len()).map_err(err)?;
    // SAFETY: both buffers live and have the given sizes, SHA-256 fills 32 bytes and needs no secret.
    let status = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, std::ptr::null(), 0, data.as_ptr(), len, out.as_mut_ptr(), 32) };
    if status != 0 {
        return Err(format!("SHA-256: {status:#x}"));
    }
    Ok(out.iter().map(|b| format!("{b:02x}")).collect())
}

/// Next to Vapor.exe, so files change places by renaming. Exists only during an update and until the next start.
fn workshop(exe: &Path) -> PathBuf {
    exe.with_file_name(".vapor-update")
}

/// Every file below `dir`, relative to it.
fn files(dir: &Path, sub: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in fs::read_dir(dir.join(sub))? {
        let entry = entry?;
        let path = sub.join(entry.file_name());
        if entry.file_type()?.is_dir() { files(dir, &path, out)? } else { out.push(path) }
    }
    Ok(())
}

/// Puts the files of `new` next to `exe`, what was there goes to `old`. Windows lets a running program be renamed, only not overwritten.
/// All or nothing: if one file does not work, the others go back.
fn exchange(exe: &Path, new: &Path, old: &Path) -> Result<(), String> {
    let mut list = Vec::new();
    files(new, Path::new(""), &mut list).map_err(err)?;
    let program = Path::new("Vapor.exe");
    if !list.iter().any(|f| f == program) {
        return Err("Im Download fehlt Vapor.exe".into());
    }
    // The program last: until then the old one still starts.
    list.sort_by_key(|f| f == program);
    // It keeps the name it has here, so shortcuts and the autostart still find it.
    let place = |file: &Path| if file == program { exe.to_path_buf() } else { exe.with_file_name(file) };
    let mut done: Vec<(&PathBuf, bool)> = Vec::new();
    let mut swap = || -> std::io::Result<()> {
        for file in &list {
            let (to, aside) = (place(file), old.join(file));
            for path in [&to, &aside] {
                fs::create_dir_all(path.parent().unwrap_or(path))?;
            }
            let had = to.exists();
            if had {
                fs::rename(&to, &aside)?;
            }
            done.push((file, had));
            fs::rename(new.join(file), &to)?;
        }
        Ok(())
    };
    swap().map_err(|e| {
        for (file, had) in done.iter().rev() {
            let _ = fs::rename(place(file), new.join(file));
            if *had {
                let _ = fs::rename(old.join(file), place(file));
            }
        }
        format!("Vapor ließ sich nicht austauschen: {e}")
    })
}

fn unpack_and_exchange(zip: &[u8], sum: &str, exe: &Path) -> Result<(), String> {
    if !sha256(zip)?.eq_ignore_ascii_case(sum) {
        return Err("Der Download ist beschädigt. Bitte noch einmal versuchen".into());
    }
    let shop = workshop(exe);
    if shop.exists() {
        fs::remove_dir_all(&shop).map_err(err)?;
    }
    let run = || {
        fs::create_dir(&shop).and_then(|()| fs::write(shop.join("new.zip"), zip)).map_err(|e| format!("Vapor darf in seinen Ordner nicht schreiben: {e}"))?;
        // Part of Windows since 10. Relative names, it takes "C:" for a computer in some places.
        let tar = PathBuf::from(std::env::var_os("SystemRoot").ok_or("SystemRoot")?).join(r"System32\tar.exe");
        let out = Command::new(tar).args(["-xf", "new.zip"]).current_dir(&shop).creation_flags(NO_WINDOW).output().map_err(err)?;
        if !out.status.success() {
            return Err(format!("Das Update ließ sich nicht entpacken: {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
        exchange(exe, &shop.join("Vapor"), &shop.join("old"))
    };
    run().inspect_err(|_| {
        let _ = fs::remove_dir_all(&shop);
    })
}

/// Loads the latest version, checks it, puts it in place and starts it.
#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<(), String> {
    static RUNNING: AtomicBool = AtomicBool::new(false);
    struct Running;
    impl Drop for Running {
        fn drop(&mut self) {
            RUNNING.store(false, SeqCst);
        }
    }
    if RUNNING.swap(true, SeqCst) {
        return Err("Das Update läuft schon".into());
    }
    let _running = Running;
    let free = |app: &AppHandle| if loader::any_loading() { Err("Vapor lädt noch ein Spiel. Bitte danach aktualisieren".into()) } else { storage::may_restart(app) };
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || free(&handle)).await.map_err(err)??;
    let release = latest(&app).await?.ok_or("Vapor ist aktuell")?;
    let (url, sum) = package(&release).ok_or("Diese Version lässt sich nur von Hand laden")?;
    let (zip, sum) = (fetch(&app, url).await?, sum.to_string());
    let handle = app.clone();
    let work = move || {
        // The download takes a while, a game may be running by now.
        free(&handle)?;
        unpack_and_exchange(&zip, &sum, &std::env::current_exe().map_err(err)?)
    };
    tauri::async_runtime::spawn_blocking(work).await.map_err(err)??;
    app.request_restart();
    Ok(())
}

/// This is the first start after an update.
pub fn just_updated() -> bool {
    std::env::current_exe().is_ok_and(|exe| workshop(&exe).exists())
}

/// Removes the old version. It may still be closing.
pub fn tidy() {
    let Ok(shop) = std::env::current_exe().map(|exe| workshop(&exe)) else { return };
    for _ in 0..20 {
        if !shop.exists() || fs::remove_dir_all(&shop).is_ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

#[tauri::command]
pub fn open_repo(releases: bool) -> Result<(), String> {
    feeds::open_article(format!("https://github.com/{REPO}{}", if releases { "/releases/latest" } else { "" }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions() {
        assert!(newer("v0.10.0", "0.9.1") && newer("1.0", "0.9.1"));
        assert!(!newer("v0.1.0", "0.1.0") && !newer("v0.1.0", "0.2.0") && !newer("beta", "0.1.0"));
    }

    #[test]
    fn finds_the_zip_and_checks_it() {
        let release = serde_json::json!({ "tag_name": "v1.2.3", "assets": [
            { "name": "Vapor-1.2.3-windows-x64.zip.sha256", "browser_download_url": "https://x/sum", "digest": "sha256:00" },
            { "name": "Vapor-1.2.3-windows-x64.zip", "browser_download_url": "https://x/zip", "digest": "sha256:ab" },
        ] });
        assert_eq!(package(&release), Some(("https://x/zip", "ab")));
        assert_eq!(package(&serde_json::json!({ "tag_name": "v1.2.3", "assets": [{ "name": "Vapor-1.2.3-windows-x64.zip", "digest": null }] })), None);
        assert_eq!(sha256(b"abc").unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let exe = std::env::temp_dir().join("gl-test-nowhere").join("Vapor.exe");
        assert!(unpack_and_exchange(b"abc", "00", &exe).unwrap_err().contains("beschädigt") && !workshop(&exe).exists());
    }

    #[test]
    fn exchanges_all_files_or_none() {
        let base = std::env::temp_dir().join(format!("gl-test-update-{}", crate::store::now()));
        let (exe, new, old) = (base.join("app").join("Mein Vapor.exe"), base.join("new"), base.join("old"));
        let fill = |tag: &str| {
            for (file, text) in [("Vapor.exe", "exe"), ("tool.exe", "tool"), (r"licenses\a.txt", "text")] {
                let path = new.join(file);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, format!("{text} {tag}")).unwrap();
            }
        };
        let read = |file: &str| fs::read_to_string(exe.with_file_name(file)).unwrap_or_default();
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        for (file, text) in [("Mein Vapor.exe", "exe 1"), ("tool.exe", "tool 1"), ("mine.txt", "mine")] {
            fs::write(exe.with_file_name(file), text).unwrap();
        }
        fill("2");
        exchange(&exe, &new, &old).unwrap();
        assert_eq!([read("Mein Vapor.exe"), read("tool.exe"), read(r"licenses\a.txt"), read("mine.txt"), read("Vapor.exe")], ["exe 2", "tool 2", "text 2", "mine", ""]);

        // The program is held open so that it cannot be renamed: everything goes back.
        fill("3");
        fs::remove_dir_all(&old).unwrap();
        let held = { use std::os::windows::fs::OpenOptionsExt; fs::OpenOptions::new().read(true).share_mode(1).open(&exe).unwrap() };
        assert!(exchange(&exe, &new, &old).is_err());
        drop(held);
        assert_eq!([read("Mein Vapor.exe"), read("tool.exe"), read(r"licenses\a.txt")], ["exe 2", "tool 2", "text 2"]);
        fs::remove_dir_all(base).unwrap();
    }
}
