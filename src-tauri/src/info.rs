//! News and achievements of a game from Steam's public API (no key).
use crate::art;
use crate::steam;
use crate::store::{self, change_games, err};
use serde::Serialize;
use serde_json::Value;
use tauri::AppHandle;

/// App id of the game, looked up by name once if it is not from Steam.
pub(crate) async fn appid(app: &AppHandle, id: &str) -> Result<Option<u64>, String> {
    let game = store::game(app, id)?;
    // Console games have no Steam page; a namesake's news would mislead.
    if game.source == "emulator" {
        return Ok(None);
    }
    if game.steam_id.is_some() {
        return Ok(game.steam_id);
    }
    let found = art::find_appid(&game.name).await;
    if let Some(appid) = found {
        change_games(app, |games| {
            store::find(games, id)?.steam_id = Some(appid);
            Ok(())
        })?;
    }
    Ok(found)
}

#[derive(Serialize)]
pub struct News {
    title: String,
    url: String,
    date: u64,
    text: String,
    image: Option<String>,
    patch: bool,
}

/// BBCode and HTML to plain text. The frontend only ever shows it as text.
pub(crate) fn plain(source: &str) -> String {
    // Only the start is shown, and a hostile feed could make a long one very slow.
    let source = source.char_indices().nth(32_000).map_or(source, |(end, _)| &source[..end]);
    const TAGS: [&str; 25] = [
        "b", "i", "u", "h1", "h2", "h3", "h4", "h5", "list", "olist", "p", "url", "strike", "spoiler", "quote", "code",
        "noparse", "expand", "hr", "table", "tr", "td", "th", "c", "dynamiclink",
    ];
    const DROP: [&str; 4] = ["img", "previewyoutube", "video", "carousel"];
    let mut out = String::new();
    let mut rest = source;
    while let Some(c) = rest.chars().next() {
        if let Some(r) = rest.strip_prefix(r"\[") {
            out.push('[');
            rest = r;
            continue;
        }
        let close = match c {
            '[' => ']',
            '<' => '>',
            _ => {
                out.push(c);
                rest = &rest[c.len_utf8()..];
                continue;
            }
        };
        let Some(end) = rest.find(close) else {
            out.push_str(rest);
            break;
        };
        let inner = &rest[1..end];
        let closing = inner.starts_with('/');
        let name = inner.trim_start_matches('/').split([' ', '=']).next().unwrap_or_default().to_ascii_lowercase();
        let after = &rest[end + 1..];
        if c == '[' && !closing && DROP.contains(&name.as_str()) {
            let tail = format!("[/{name}]");
            rest = after.find(&tail).map_or(after, |i| &after[i + tail.len()..]);
            continue;
        }
        if name == "*" {
            if !closing {
                out.push_str("\n• ");
            }
        } else if (c == '[' && (TAGS.contains(&name.as_str()) || DROP.contains(&name.as_str())))
            || (c == '<' && name.starts_with(|c: char| c.is_ascii_alphabetic()))
        {
            if name == "br" || (closing && (name == "p" || name.starts_with('h') || name.ends_with("list"))) {
                out.push('\n');
            }
        } else {
            // Just a bracket in the text, like "[PC]".
            out.push(c);
            rest = &rest[1..];
            continue;
        }
        rest = after;
    }
    out = numeric_entities(&out);
    for (from, to) in [("&nbsp;", " "), ("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&apos;", "'"), ("&amp;", "&")] {
        out = out.replace(from, to);
    }
    let mut lines: Vec<&str> = out.lines().map(str::trim).collect();
    lines.dedup_by(|a, b| a.is_empty() && b.is_empty());
    lines.join("\n").trim().chars().take(8000).collect()
}

/// "&#8230;" and "&#x2026;" as used by blog feeds.
fn numeric_entities(text: &str) -> String {
    let mut parts = text.split("&#");
    let mut out = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let decoded = part.split_once(';').and_then(|(code, rest)| {
            let n = match code.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => code.parse().ok()?,
            };
            Some((char::from_u32(n)?, rest))
        });
        match decoded {
            Some((c, rest)) => {
                out.push(c);
                out.push_str(rest);
            }
            None => {
                out.push_str("&#");
                out.push_str(part);
            }
        }
    }
    out
}

fn image(source: &str) -> Option<String> {
    let (_, after) = source.split_once("{STEAM_CLAN_IMAGE}")?;
    let path: String = after.chars().take_while(|c| c.is_ascii_alphanumeric() || "_./-".contains(*c)).collect();
    (path.starts_with('/') && !path.contains("..")).then(|| format!("https://clan.akamai.steamstatic.com/images{path}"))
}

/// Picture of an event: its capsule or title image (German if there is one), else one from the text.
fn event_image(event: &Value) -> Option<String> {
    const CLAN_BASE: u64 = 103_582_791_429_521_408;
    let body = event["announcement_body"]["body"].as_str().unwrap_or_default();
    let meta: Value = serde_json::from_str(event["jsondata"].as_str().unwrap_or_default()).unwrap_or_default();
    let clan = event["clan_steamid"].as_str().and_then(|c| c.parse::<u64>().ok()?.checked_sub(CLAN_BASE));
    let file = ["localized_capsule_image", "localized_title_image"]
        .iter()
        .find_map(|key| meta[*key][1].as_str().or_else(|| meta[*key][0].as_str()))
        .filter(|f| f.chars().all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c)) && !f.contains(".."));
    match (clan, file) {
        (Some(clan), Some(file)) => Some(format!("https://clan.akamai.steamstatic.com/images/{clan}/{file}")),
        _ => image(body),
    }
}

fn news_item(appid: u64, event: &Value) -> News {
    let body = &event["announcement_body"];
    let gid = event["gid"].as_str().and_then(|g| g.parse::<u64>().ok()).unwrap_or(0);
    News {
        title: body["headline"].as_str().unwrap_or_default().into(),
        url: format!("https://store.steampowered.com/news/app/{appid}/view/{gid}"),
        date: body["posttime"].as_u64().unwrap_or(0),
        text: plain(body["body"].as_str().unwrap_or_default()),
        image: event_image(event),
        // Steam's event types for small updates, patches and major updates.
        patch: matches!(event["event_type"].as_u64(), Some(12..=14)),
    }
}

fn steam_lang(lang: &str) -> &'static str {
    if lang == "de" { "german" } else { "english" }
}

/// The feed the Steam client itself reads: localised text and a picture per event.
#[tauri::command]
pub async fn news(app: AppHandle, id: String, lang: String) -> Result<Vec<News>, String> {
    let Some(appid) = appid(&app, &id).await? else { return Ok(Vec::new()) };
    let mut u = art::url("https://store.steampowered.com", &["events", "ajaxgetpartnereventspageable", ""])?;
    u.query_pairs_mut()
        .append_pair("clan_accountid", "0")
        .append_pair("appid", &appid.to_string())
        .append_pair("offset", "0")
        .append_pair("count", "12")
        .append_pair("l", steam_lang(&lang));
    let data = art::get_json(u, None).await.map_err(err)?;
    Ok(data["events"].as_array().into_iter().flatten().map(|e| news_item(appid, e)).collect())
}

/// The first release anywhere: Steam often got a game years later.
fn release_date(item: &Value) -> u64 {
    let date = |key: &str| item["release"][key].as_u64().filter(|at| *at > 0);
    date("original_release_date").into_iter().chain(date("steam_release_date")).min().unwrap_or(0)
}

/// Unix seconds when the game came out, 0 if nobody knows. Asked once per game.
#[tauri::command]
pub async fn released(app: AppHandle, id: String) -> Result<u64, String> {
    let known = store::game(&app, &id)?.released;
    let Some(appid) = appid(&app, &id).await?.filter(|_| known == 0) else { return Ok(known) };
    let at = art::store_items(&[appid]).await?.first().map(release_date).unwrap_or(0);
    if at > 0 {
        change_games(&app, |games| {
            store::find(games, &id)?.released = at;
            Ok(())
        })?;
    }
    Ok(at)
}

#[derive(Serialize)]
pub struct Achievement {
    id: String,
    name: String,
    desc: String,
    icon: String,
    icon_gray: String,
    percent: f64,
    hidden: bool,
    /// Unix time, 0 = unlocked at unknown time, None = locked or unknown.
    unlocked: Option<u64>,
}

#[derive(Serialize, Default)]
pub struct Achievements {
    /// True if Steam on this PC knows which ones the user has.
    tracked: bool,
    list: Vec<Achievement>,
}

fn percent(v: &Value) -> f64 {
    v.as_f64().or_else(|| v.as_str()?.parse().ok()).unwrap_or(0.0)
}

#[tauri::command]
pub async fn achievements(app: AppHandle, id: String, lang: String) -> Result<Achievements, String> {
    let Some(appid) = appid(&app, &id).await? else { return Ok(Achievements::default()) };
    let mut u = art::url("https://api.steampowered.com", &["IPlayerService", "GetGameAchievements", "v1"])?;
    u.query_pairs_mut().append_pair("appid", &appid.to_string()).append_pair("language", steam_lang(&lang));
    let data = art::get_json(u, None).await?;
    // Only a Steam copy can unlock Steam achievements.
    let unlocked = if store::game(&app, &id)?.source == "steam" { steam::unlocked(appid) } else { None };
    let icon = |v: &Value| {
        let file = v.as_str().filter(|f| f.chars().all(|c| c.is_ascii_alphanumeric() || c == '.'));
        file.map(|f| format!("https://shared.steamstatic.com/community_assets/images/apps/{appid}/{f}"))
            .unwrap_or_default()
    };
    let list = data["response"]["achievements"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|a| Achievement {
            id: a["internal_name"].as_str().unwrap_or_default().into(),
            name: a["localized_name"].as_str().unwrap_or_default().into(),
            desc: a["localized_desc"].as_str().unwrap_or_default().into(),
            icon: icon(&a["icon"]),
            icon_gray: icon(&a["icon_gray"]),
            percent: percent(&a["player_percent_unlocked"]),
            hidden: a["hidden"].as_bool().unwrap_or(false),
            unlocked: unlocked.as_ref().and_then(|u| u.get(a["internal_name"].as_str()?).copied()),
        })
        .collect();
    Ok(Achievements { tracked: unlocked.is_some(), list })
}

/// Ticks an achievement on or off. Only for copies that Steam does not watch, and only noted here.
#[tauri::command]
pub fn tick(app: AppHandle, id: String, achievement: String, on: bool) -> Result<(), String> {
    if achievement.is_empty() || achievement.len() > 200 {
        return Err("Unbekannte Errungenschaft".into());
    }
    change_games(&app, |games| {
        let game = store::find(games, &id)?;
        game.ticked.retain(|t| *t != achievement);
        if on {
            game.ticked.push(achievement);
        }
        Ok(())
    })
}

/// The silent six-second clip that Steam keeps next to every trailer. Anything but a Steam media address is dropped.
fn clip(answer: &Value) -> Option<String> {
    let mut url = reqwest::Url::parse(answer["data"]["movies"][0]["dash_h264"].as_str()?).ok()?;
    if url.scheme() != "https" || !url.host_str()?.ends_with(".steamstatic.com") {
        return None;
    }
    url.path_segments_mut().ok()?.pop().push("microtrailer.webm");
    url.set_query(None);
    Some(url.into())
}

/// Address of the clip shown while the pointer rests on news and offers.
#[tauri::command]
pub async fn trailer(appid: u64) -> Result<Option<String>, String> {
    let mut url = art::url("https://store.steampowered.com", &["api", "appdetails"])?;
    url.query_pairs_mut().append_pair("appids", &appid.to_string()).append_pair("filters", "movies");
    Ok(clip(&art::get_json(url, None).await?[appid.to_string()]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_first_release() {
        let item = |release: Value| release_date(&serde_json::json!({ "release": release }));
        assert_eq!(item(serde_json::json!({ "steam_release_date": 20, "original_release_date": 10 })), 10);
        assert_eq!(item(serde_json::json!({ "steam_release_date": 20 })), 20);
        assert_eq!(item(serde_json::json!({ "is_coming_soon": true })), 0);
    }

    #[test]
    fn finds_the_clip_next_to_the_trailer() {
        let movie = |link: &str| serde_json::json!({ "data": { "movies": [{ "dash_h264": link }] } });
        assert_eq!(clip(&movie("https://video.akamai.steamstatic.com/a/b/dash_h264.mpd?t=1")).as_deref(), Some("https://video.akamai.steamstatic.com/a/b/microtrailer.webm"));
        for bad in ["http://video.akamai.steamstatic.com/a.mpd", "https://evil.test/a.mpd", "https://steamstatic.com.evil.test/a.mpd", "x"] {
            assert_eq!(clip(&movie(bad)), None);
        }
        assert_eq!(clip(&serde_json::json!({ "success": false })), None);
    }

    #[test]
    fn turns_bbcode_into_text() {
        let text = r#"[h1]Patch[/h1][p]Fixed [b]crash[/b] on [PC] &amp; more[/p][img src="{STEAM_CLAN_IMAGE}/1/a.png"][/img][list][*]One[/*][/list]<br><a href="x">y</a>"#;
        let out = plain(text);
        assert!(out.contains("Patch") && out.contains("Fixed crash on [PC] & more") && out.contains("• One"));
        assert!(!out.contains("STEAM") && !out.contains("href") && out.ends_with('y'));
        assert_eq!(image(text).as_deref(), Some("https://clan.akamai.steamstatic.com/images/1/a.png"));
        assert_eq!(plain("a < b [ c"), "a < b [ c");
    }

    #[test]
    fn reads_an_event() {
        let event = serde_json::json!({
            "gid": "77", "event_type": 13, "clan_steamid": "103582791466524086",
            "jsondata": r#"{"localized_capsule_image":["en.png","de.png"]}"#,
            "announcement_body": { "headline": "Patch", "posttime": 5, "body": "[p]Hallo[/p]" },
        });
        let n = news_item(1, &event);
        assert_eq!(n.image.as_deref(), Some("https://clan.akamai.steamstatic.com/images/37002678/de.png"));
        assert_eq!((n.title.as_str(), n.text.as_str(), n.patch, n.date), ("Patch", "Hallo", true, 5));
        let bad = serde_json::json!({ "clan_steamid": "103582791466524086", "jsondata": r#"{"localized_capsule_image":["../x"]}"# });
        assert_eq!(news_item(1, &bad).image, None);
    }
}
