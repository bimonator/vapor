//! Looks for a newer version on GitHub and opens the project page. Installs nothing itself.
use crate::{art, feeds, store::err};
use serde_json::Value;

pub const REPO: &str = "bimonator/vapor";

fn parts(version: &str) -> Option<Vec<u32>> {
    version.trim_start_matches('v').split('.').map(|p| p.parse().ok()).collect()
}

fn newer(tag: &str, current: &str) -> bool {
    matches!((parts(tag), parts(current)), (Some(a), Some(b)) if a > b)
}

/// The newer version, or None if this one is up to date.
#[tauri::command]
pub async fn check_update() -> Result<Option<String>, String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let answer = art::client()?.get(url).send().await.map_err(err)?;
    if answer.status() == 404 {
        return Err("Keine öffentliche Version auf GitHub gefunden".into());
    }
    let release: Value = answer.error_for_status().map_err(err)?.json().await.map_err(err)?;
    let tag = release["tag_name"].as_str().unwrap_or_default();
    Ok(newer(tag, env!("CARGO_PKG_VERSION")).then(|| tag.trim_start_matches('v').to_string()))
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
}
