//! Start with Windows and the bug report. The registry entry is the setting, so nothing can disagree with it.
use crate::store::err;
use crate::{feeds, update};
use reqwest::Url;
use serde::Serialize;
use std::io::ErrorKind;
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// The Task Manager notes here what the user switched off; an odd first byte means off.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const NAME: &str = "Vapor";
pub const MINIMIZED: &str = "--minimized";

#[derive(Serialize, PartialEq, Debug)]
pub struct Autostart {
    on: bool,
    minimized: bool,
}

fn command(exe: &str, minimized: bool) -> String {
    if minimized { format!("\"{exe}\" {MINIMIZED}") } else { format!("\"{exe}\"") }
}

/// An entry for another copy of Vapor counts as off, switching it on then repairs it.
fn state(entry: &str, exe: &str, blocked: bool) -> Autostart {
    let is = |minimized| entry.eq_ignore_ascii_case(&command(exe, minimized));
    Autostart { on: !blocked && (is(true) || is(false)), minimized: is(true) }
}

fn own_exe() -> Result<String, String> {
    Ok(std::env::current_exe().map_err(err)?.to_string_lossy().into_owned())
}

#[tauri::command]
pub fn autostart() -> Result<Autostart, String> {
    let user = RegKey::predef(HKEY_CURRENT_USER);
    let entry: String = user.open_subkey(RUN).and_then(|k| k.get_value(NAME)).unwrap_or_default();
    let blocked = user.open_subkey(APPROVED).and_then(|k| k.get_raw_value(NAME)).is_ok_and(|v| v.bytes.first().is_some_and(|b| b % 2 == 1));
    Ok(state(&entry, &own_exe()?, blocked))
}

fn forget(path: &str) -> Result<(), String> {
    let gone = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(path, KEY_READ | KEY_WRITE).and_then(|k| k.delete_value(NAME));
    match gone {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(err(e)),
        _ => Ok(()),
    }
}

#[tauri::command]
pub fn set_autostart(on: bool, minimized: bool) -> Result<(), String> {
    if !on {
        return forget(RUN);
    }
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(RUN).map_err(err)?;
    key.set_value(NAME, &command(&own_exe()?, minimized)).map_err(err)?;
    forget(APPROVED)
}

// --- bug report ---

/// Replaces everything that looks like a path, up to the next quote or line end, and the user's name.
fn anonymous(text: &str, user: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let slash = |i: usize| matches!(chars.get(i), Some('\\' | '/'));
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let fresh = i == 0 || !chars[i - 1].is_alphanumeric();
        let drive = fresh && chars[i].is_ascii_alphabetic() && chars.get(i + 1) == Some(&':') && slash(i + 2);
        let share = chars[i] == '\\' && chars.get(i + 1) == Some(&'\\');
        if drive || share {
            out.push_str("<Pfad>");
            while i < chars.len() && !matches!(chars[i], '"' | '\n' | '“' | '”' | '«' | '»') {
                i += 1;
            }
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    if user.chars().count() < 3 { out } else { out.replace(user, "<Name>") }
}

fn issue(title: &str, text: &str, error: &str, system: &str, user: &str) -> Result<Url, String> {
    if title.trim().is_empty() {
        return Err("Bitte kurz sagen, was nicht geht".into());
    }
    let error = if error.is_empty() { String::new() } else { format!("\n\nLetzte Meldung: {error}") };
    let body = format!("{}{error}\n\nVapor {}, {system}", text.trim(), env!("CARGO_PKG_VERSION"));
    let mut url = Url::parse(&format!("https://github.com/{}/issues/new", update::REPO)).map_err(err)?;
    url.query_pairs_mut().append_pair("title", &anonymous(title.trim(), user)).append_pair("body", &anonymous(&body, user));
    // Windows cuts longer addresses off.
    if url.as_str().len() > 2000 {
        return Err("Der Text ist zu lang, bitte kürzen. Mehr passt danach auf der Seite von GitHub hinein.".into());
    }
    Ok(url)
}

/// Opens a filled in issue in the browser. Nothing is sent before the user does so there.
#[tauri::command]
pub fn report_bug(title: String, text: String, error: String) -> Result<(), String> {
    let system = sysinfo::System::long_os_version().unwrap_or_else(|| "Windows".into());
    let user = std::env::var("USERNAME").unwrap_or_default();
    feeds::open_article(issue(&title, &text, &error, &system, &user)?.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_its_own_entry() {
        let exe = r"D:\My Apps\Vapor.exe";
        for minimized in [true, false] {
            assert_eq!(state(&command(exe, minimized), exe, false), Autostart { on: true, minimized });
        }
        assert!(!state(&command(exe, true), exe, true).on);
        assert!(!state(&command(r"C:\old\Vapor.exe", false), exe, false).on && !state("", exe, false).on);
    }

    #[test]
    fn report_has_no_paths_or_names() {
        let text = "Ordner nicht gefunden: C:\\Users\\Maria Muster\\Spiele\nbei Maria, siehe https://x.example/a und \\\\nas\\privat und \"d:/geheim/a b\" Ende";
        let clean = anonymous(text, "Maria");
        assert_eq!(clean, "Ordner nicht gefunden: <Pfad>\nbei <Name>, siehe https://x.example/a und <Pfad>\"<Pfad>\" Ende");
        let url = issue("A&b=c #1", "x", "", "Windows 11", "Maria").unwrap();
        assert_eq!(url.query_pairs().count(), 2);
        assert_eq!(url.query_pairs().next().unwrap().1, "A&b=c #1");
        assert!(issue("a", &"ä".repeat(1000), "", "", "").is_err() && issue(" ", "x", "", "", "").is_err());
    }
}
