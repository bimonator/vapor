//! Looks for a newer version on GitHub and lets its installer (scripts/setup.iss) put it in the place of this one.
//! Library, keys and settings lie in the data folder of the Windows user, nothing here touches them.
use crate::{art, feeds, loader, storage, store::err};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use windows_sys::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};

pub const REPO: &str = "bimonator/vapor";
const MAX: usize = 200 << 20;
/// The same name in every release, so the README can link to the newest one.
const SETUP: &str = "Vapor-Setup.exe";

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

/// Address and SHA-256 of the installer. GitHub works out the checksum itself.
fn package(release: &Value) -> Option<(&str, &str)> {
    let asset = release["assets"].as_array()?.iter().find(|a| a["name"] == SETUP)?;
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

/// Holds the installer during an update and until the next start.
fn workshop() -> PathBuf {
    std::env::temp_dir().join("vapor-update")
}

/// The installer waits until this Vapor has closed, puts the new one into the same folder and starts it. If it fails, it starts the old one.
fn hand_over(setup: &[u8], sum: &str, shop: &Path, exe: &Path) -> Result<(), String> {
    if !sha256(setup)?.eq_ignore_ascii_case(sum) {
        return Err("Der Download ist beschädigt. Bitte noch einmal versuchen".into());
    }
    if shop.exists() {
        fs::remove_dir_all(shop).map_err(err)?;
    }
    // A fresh folder, so nothing foreign lies next to the installer when it starts.
    fs::create_dir(shop).map_err(err)?;
    let file = shop.join(SETUP);
    fs::write(&file, setup).map_err(err)?;
    let dir = exe.parent().ok_or("Kein Ordner")?;
    Command::new(file).arg("/SILENT").arg(format!("/DIR={}", dir.display())).spawn().map_err(err)?;
    Ok(())
}

/// Loads the installer of the latest version, checks it, starts it and makes room for it.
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
    let (setup, sum) = (fetch(&app, url).await?, sum.to_string());
    let handle = app.clone();
    let work = move || {
        // The download takes a while, a game may be running by now.
        free(&handle)?;
        hand_over(&setup, &sum, &workshop(), &std::env::current_exe().map_err(err)?)
    };
    tauri::async_runtime::spawn_blocking(work).await.map_err(err)??;
    app.exit(0);
    Ok(())
}

/// Removes the installer after an update. It may still be closing.
pub fn tidy() {
    let shop = workshop();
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
    fn finds_the_installer_and_checks_it() {
        let release = serde_json::json!({ "tag_name": "v1.2.3", "assets": [
            { "name": "README.md", "browser_download_url": "https://x/readme", "digest": "sha256:00" },
            { "name": "Vapor-Setup.exe", "browser_download_url": "https://x/setup", "digest": "sha256:ab" },
        ] });
        assert_eq!(package(&release), Some(("https://x/setup", "ab")));
        assert_eq!(package(&serde_json::json!({ "tag_name": "v1.2.3", "assets": [{ "name": "Vapor-Setup.exe", "digest": null }] })), None);
        assert_eq!(sha256(b"abc").unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let shop = std::env::temp_dir().join("gl-test-nowhere");
        assert!(hand_over(b"abc", "00", &shop, Path::new(r"C:\x\Vapor.exe")).unwrap_err().contains("beschädigt") && !shop.exists());
    }
}
