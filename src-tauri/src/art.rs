//! Cover, banner, logo and icon: search, download, own files.
use crate::library;
use crate::retro;
use crate::steam;
use crate::store::{self, Game, change_games, data_dir, err, find, now};
use reqwest::{Client, Url};
use serde::Serialize;
use serde_json::{Value, json};
use std::fs;
use std::sync::OnceLock;
use std::time::Duration;
use tauri::{AppHandle, Manager};

const SGDB: &str = "https://www.steamgriddb.com/api/v2";
const CDN: &str = "https://shared.steamstatic.com";
pub const MAX_IMAGE: usize = 20 * 1024 * 1024;

/// kind, file names in Steam's cache (old and new naming), key in the store API.
const STEAM_ART: [(&str, &[&str], &str); 3] = [
    ("cover", &["library_600x900.jpg", "library_capsule.jpg"], "library_capsule"),
    ("hero", &["library_hero.jpg"], "library_hero"),
    ("logo", &["logo.png"], ""),
];

#[derive(Serialize)]
pub struct Hit {
    pub source: &'static str,
    pub id: u64,
    pub name: String,
}

pub fn image_ext(b: &[u8]) -> Option<&'static str> {
    match b {
        [0x89, b'P', b'N', b'G', ..] => Some("png"),
        [0xFF, 0xD8, 0xFF, ..] => Some("jpg"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("webp"),
        _ => None,
    }
}

pub fn store_art(app: &AppHandle, id: &str, kind: &str, bytes: &[u8]) -> Result<Game, String> {
    if !["cover", "hero", "logo", "icon"].contains(&kind) {
        return Err("Unbekannte Bildart".into());
    }
    let ext = image_ext(bytes).ok_or("Nur PNG, JPG oder WebP")?;
    let art = data_dir(app)?.join("art");
    change_games(app, |games| {
        let game = find(games, id)?;
        // Timestamp in the name so the webview does not show a cached old image.
        let file = art.join(format!("{}_{kind}_{}.{ext}", game.id, now()));
        fs::write(&file, bytes).map_err(err)?;
        // On the very first start the folder did not exist yet, so the configured scope misses it.
        app.asset_protocol_scope().allow_file(&file).map_err(err)?;
        let slot = match kind {
            "cover" => &mut game.cover,
            "hero" => &mut game.hero,
            "logo" => &mut game.logo,
            _ => &mut game.icon,
        };
        if let Some(old) = slot.replace(file.to_string_lossy().into_owned()) {
            let _ = fs::remove_file(old);
        }
        Ok(game.clone())
    })
}

/// One for all requests, so a connection that is open is used again.
pub fn client() -> Result<Client, String> {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    if let Some(client) = CLIENT.get() {
        return Ok(client.clone());
    }
    let client = Client::builder()
        .https_only(true) // redirects included
        .user_agent(concat!("vapor-launcher/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(err)?;
    Ok(CLIENT.get_or_init(|| client).clone())
}

pub fn url(base: &str, segments: &[&str]) -> Result<Url, String> {
    let mut u = Url::parse(base).map_err(err)?;
    u.path_segments_mut().map_err(|_| "URL")?.extend(segments);
    Ok(u)
}

pub async fn get_json(url: Url, key: Option<&str>) -> Result<Value, String> {
    let mut req = client()?.get(url);
    if let Some(k) = key {
        req = req.bearer_auth(k);
    }
    req.send().await.map_err(err)?.error_for_status().map_err(err)?.json().await.map_err(err)
}

pub async fn download(url: &str, max: usize) -> Result<Vec<u8>, String> {
    if !url.starts_with("https://") {
        return Err("Nur https".into());
    }
    // Only the big file lists of retro.rs ask for more than a picture, and they need longer.
    let time = Duration::from_secs(if max > MAX_IMAGE { 90 } else { 15 });
    let mut res = client()?.get(url).timeout(time).send().await.map_err(err)?.error_for_status().map_err(err)?;
    let mut out = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(err)? {
        out.extend_from_slice(&chunk);
        if out.len() > max {
            return Err("Antwort zu groß".into());
        }
    }
    Ok(out)
}

/// The store's entries (name, type, assets, release) of up to 50 apps.
pub async fn store_items(ids: &[u64]) -> Result<Vec<Value>, String> {
    let input = json!({
        "ids": ids.iter().map(|id| json!({ "appid": id })).collect::<Vec<_>>(),
        "context": { "language": "german", "country_code": "DE" },
        "data_request": { "include_assets": true, "include_release": true },
    });
    let mut u = url("https://api.steampowered.com", &["IStoreBrowseService", "GetItems", "v1"])?;
    u.query_pairs_mut().append_pair("input_json", &input.to_string());
    match get_json(u, None).await?["response"]["store_items"].take() {
        Value::Array(items) => Ok(items),
        _ => Err("Unerwartete Antwort von Steam".into()),
    }
}

/// The store knows the current file names of an app (newer games use hashed folders).
async fn assets(appid: u64) -> Value {
    store_items(&[appid]).await.ok().and_then(|mut v| v.first_mut().map(|i| i["assets"].take())).unwrap_or_default()
}

fn safe_file(name: &str) -> bool {
    !name.contains("..") && name.chars().all(|c| c.is_ascii_alphanumeric() || "_./-".contains(c))
}

/// Addresses of the store's own image files `keys`, as far as the store knows them.
fn store_links(assets: &Value, keys: &[&str]) -> Vec<String> {
    let Some(format) = assets["asset_url_format"].as_str() else { return Vec::new() };
    keys.iter()
        .filter_map(|k| assets[*k].as_str().filter(|f| safe_file(f)))
        .map(|f| format.replace("${FILENAME}", f))
        .filter(|path| path.starts_with("steam/apps/"))
        .map(|path| format!("{CDN}/store_item_assets/{path}"))
        .collect()
}

/// Fixed address from before the store used hashed folders.
fn legacy_link(appid: u64, file: &str) -> String {
    format!("{CDN}/store_item_assets/steam/apps/{appid}/{file}")
}

fn icon_link(assets: &Value, appid: u64) -> Option<String> {
    let hash = assets["community_icon"].as_str().filter(|h| safe_file(h))?;
    Some(format!("{CDN}/community_assets/images/apps/{appid}/{hash}.jpg"))
}

async fn first_image(links: &[String]) -> Option<Vec<u8>> {
    for link in links {
        if let Ok(bytes) = download(link, MAX_IMAGE).await {
            return Some(bytes);
        }
    }
    None
}

/// Swaps Steam's small cover and banner from older versions for the double size, once per game.
/// Only touches a file that is exactly Steam's small one, so own pictures stay.
pub async fn sharpen(app: &AppHandle, game: &Game, appid: u64) -> Result<bool, String> {
    let a = assets(appid).await;
    if a.is_null() {
        return Ok(false); // offline, try again next time
    }
    let root = steam::root().ok();
    let mut changed = false;
    for ((kind, files, key), have) in STEAM_ART.into_iter().zip([&game.cover, &game.hero]) {
        let big = store_links(&a, &[&format!("{key}_2x")]);
        let Some(old) = have.as_ref().filter(|_| !big.is_empty()).and_then(|f| fs::read(f).ok()) else { continue };
        let local = root.as_deref().and_then(|r| files.iter().find_map(|f| steam::cached(r, appid, f)));
        let mut small = local.and_then(|p| fs::read(p).ok()).is_some_and(|b| b == old);
        let mut links = store_links(&a, &[key]);
        links.push(legacy_link(appid, files[0])); // may still be an older picture than the store's
        for link in links {
            small = small || download(&link, MAX_IMAGE).await.is_ok_and(|b| b == old);
        }
        if !small {
            continue;
        }
        // Not marked as done, so a failed download is tried again.
        let Some(bytes) = first_image(&big).await else { return Ok(changed) };
        let now = store::game(app, &game.id)?;
        if (if kind == "cover" { &now.cover } else { &now.hero }) == have {
            changed |= store_art(app, &game.id, kind, &bytes).is_ok();
        }
    }
    change_games(app, |games| {
        find(games, &game.id)?.sharp = true;
        Ok(changed)
    })
}

/// Puts Steam's art for `appid` on the game: the store's double size, then Steam's own cache, then the small one.
/// Only fills empty slots, so own files stay. A missing image is normal.
pub async fn fetch_steam_art(app: &AppHandle, id: &str, appid: u64, replace: bool) -> Result<bool, String> {
    let game = store::game(app, id)?;
    let root = steam::root().ok();
    let mut remote: Option<Value> = None;
    let mut found = false;
    for (kind, files, key) in STEAM_ART {
        let have = match kind {
            "cover" => &game.cover,
            "hero" => &game.hero,
            _ => &game.logo,
        };
        if !replace && have.is_some() {
            continue;
        }
        if remote.is_none() {
            remote = Some(assets(appid).await);
        }
        let a = remote.as_ref().unwrap_or(&Value::Null);
        let mut bytes = first_image(&store_links(a, &[&format!("{key}_2x")])).await;
        if bytes.is_none() {
            let local = root.as_deref().and_then(|r| files.iter().find_map(|f| steam::cached(r, appid, f)));
            bytes = local.and_then(|p| fs::read(p).ok());
        }
        if bytes.is_none() {
            let mut links = store_links(a, &[key]);
            links.push(legacy_link(appid, files[0]));
            bytes = first_image(&links).await;
        }
        if let Some(b) = bytes {
            found |= store_art(app, id, kind, &b).is_ok();
        }
    }
    if replace || game.icon.is_none() {
        let mut bytes = root.as_deref().and_then(|r| steam::cached_icon(r, appid)).and_then(|p| fs::read(p).ok());
        if bytes.is_none() {
            if remote.is_none() {
                remote = Some(assets(appid).await);
            }
            if let Some(link) = remote.as_ref().and_then(|a| icon_link(a, appid)) {
                bytes = download(&link, MAX_IMAGE).await.ok();
            }
        }
        if let Some(b) = bytes {
            found |= store_art(app, id, "icon", &b).is_ok();
        }
    }
    Ok(found)
}

/// Only cover and icon, in normal size: there can be hundreds of games that are not installed.
pub async fn fetch_small_art(app: &AppHandle, id: &str, appid: u64, assets: &Value) {
    let Ok(game) = store::game(app, id) else { return };
    let root = steam::root().ok();
    let read = |p: Option<std::path::PathBuf>| p.and_then(|p| fs::read(p).ok());
    if game.cover.is_none() {
        let (_, files, key) = STEAM_ART[0];
        let mut bytes = read(root.as_deref().and_then(|r| files.iter().find_map(|f| steam::cached(r, appid, f))));
        if bytes.is_none() {
            let mut links = store_links(assets, &[key]);
            links.push(legacy_link(appid, files[0]));
            bytes = first_image(&links).await;
        }
        if let Some(b) = bytes {
            let _ = store_art(app, id, "cover", &b);
        }
    }
    if game.icon.is_none() {
        let mut bytes = read(root.as_deref().and_then(|r| steam::cached_icon(r, appid)));
        if bytes.is_none()
            && let Some(link) = icon_link(assets, appid)
        {
            bytes = download(&link, MAX_IMAGE).await.ok();
        }
        if let Some(b) = bytes {
            let _ = store_art(app, id, "icon", &b);
        }
    }
}

fn sgdb_key(app: &AppHandle) -> Option<String> {
    let key = fs::read_to_string(data_dir(app).ok()?.join("sgdb.key")).ok()?;
    Some(key.trim().to_string()).filter(|k| !k.is_empty())
}

fn hits(source: &'static str, list: &Value) -> Vec<Hit> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| Some(Hit { source, id: v["id"].as_u64()?, name: v["name"].as_str()?.into() }))
        .take(12)
        .collect()
}

async fn search_steam(query: &str) -> Result<Vec<Hit>, String> {
    let mut u = url("https://store.steampowered.com", &["api", "storesearch"])?;
    u.query_pairs_mut().append_pair("term", query).append_pair("l", "german").append_pair("cc", "de");
    Ok(hits("steam", &get_json(u, None).await?["items"]))
}

pub fn normalize(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Steam app id with exactly this name, so games from other launchers get the same art and news.
pub async fn find_appid(name: &str) -> Option<u64> {
    let want = normalize(name);
    search_steam(name).await.ok()?.into_iter().find(|h| normalize(&h.name) == want).map(|h| h.id)
}

#[tauri::command]
pub async fn search_meta(app: AppHandle, query: String) -> Result<Vec<Hit>, String> {
    let mut steam = search_steam(&query).await;
    if let Some(key) = sgdb_key(&app) {
        let u = url(SGDB, &["search", "autocomplete", &query])?;
        let sgdb = get_json(u, Some(&key)).await.map_err(|e| format!("SteamGridDB: {e}"))?;
        let mut out = hits("sgdb", &sgdb["data"]);
        out.extend(steam.unwrap_or_default());
        steam = Ok(out);
    }
    let retro = retro::hits(&app, &query).await;
    match steam {
        Err(e) if retro.is_empty() => Err(e),
        steam => Ok(steam.unwrap_or_default().into_iter().chain(retro).collect()),
    }
}

fn sgdb_host(link: &str) -> bool {
    let host = Url::parse(link).ok().and_then(|u| u.host_str().map(str::to_string));
    host.is_some_and(|h| h == "steamgriddb.com" || h.ends_with(".steamgriddb.com"))
}

/// What SteamGridDB has and the launcher shows: kind, endpoint, size.
const SGDB_ART: [(&str, &str, &str); 3] = [("cover", "grids", "600x900"), ("hero", "heroes", "1920x620"), ("logo", "logos", "")];
pub const SGDB_KINDS: [&str; 3] = ["cover", "hero", "logo"];
const BAD_KEY: &str = "SteamGridDB kennt diesen Key nicht";

/// An answer of SteamGridDB. None if it does not know the game.
async fn sgdb_get(url: Url, key: &str) -> Result<Option<Value>, String> {
    let res = client()?.get(url).bearer_auth(key).send().await.map_err(err)?;
    match res.status().as_u16() {
        401 | 403 => Err(BAD_KEY.into()),
        404 => Ok(None),
        _ => res.error_for_status().map_err(err)?.json().await.map(Some).map_err(err),
    }
}

/// Puts the best rated image of every kind on the game. `who` is "game" with SteamGridDB's own id or "steam" with an app id.
async fn sgdb_art(app: &AppHandle, id: &str, who: (&str, u64), key: &str, kinds: &[&str]) -> Result<bool, String> {
    let mut found = false;
    for (kind, endpoint, size) in SGDB_ART.into_iter().filter(|(kind, ..)| kinds.contains(kind)) {
        let mut u = url(SGDB, &[endpoint, who.0, &who.1.to_string()])?;
        u.query_pairs_mut().append_pair("types", "static").append_pair("nsfw", "false").append_pair("humor", "false");
        if !size.is_empty() {
            u.query_pairs_mut().append_pair("dimensions", size);
        }
        let answer = sgdb_get(u, key).await?.unwrap_or_default();
        let Some(link) = answer["data"][0]["url"].as_str().filter(|l| sgdb_host(l)) else { continue };
        // A missing image must not drop the others.
        if let Ok(bytes) = download(link, MAX_IMAGE).await {
            found |= store_art(app, id, kind, &bytes).is_ok();
        }
    }
    Ok(found)
}

/// SteamGridDB's id of the entry with exactly this name.
async fn sgdb_id(name: &str, key: &str) -> Result<Option<u64>, String> {
    let found = sgdb_get(url(SGDB, &["search", "autocomplete", name])?, key).await?.unwrap_or_default();
    let want = normalize(name);
    Ok(hits("sgdb", &found["data"]).into_iter().find(|h| normalize(&h.name) == want).map(|h| h.id))
}

/// The kinds that may still be swapped for SteamGridDB's: not chosen by the user, not looked up before.
pub fn sgdb_open<'a>(game: &Game, kinds: &[&'a str]) -> Vec<&'a str> {
    kinds.iter().copied().filter(|k| !game.own_art.iter().chain(&game.sgdb).any(|have| have == k)).collect()
}

/// SteamGridDB first: replaces the pictures that came on their own. True if something changed.
pub async fn sgdb_prefer(app: &AppHandle, id: &str, kinds: &[&str]) -> Result<bool, String> {
    let game = store::game(app, id)?;
    let kinds = sgdb_open(&game, kinds);
    let Some(key) = sgdb_key(app).filter(|_| !kinds.is_empty()) else { return Ok(false) };
    // The Steam id of a console game is that of its PC version, so those go by name.
    let who = match game.steam_id.filter(|_| game.system.is_empty()) {
        Some(appid) => Some(("steam", appid)),
        None => sgdb_id(&game.name, &key).await?.map(|id| ("game", id)),
    };
    let found = match who {
        Some(who) => sgdb_art(app, id, who, &key, &kinds).await?,
        None => false,
    };
    change_games(app, |games| {
        find(games, id)?.sgdb.extend(kinds.iter().map(|k| k.to_string()));
        Ok(found)
    })
}

/// Images for the SteamGridDB entry with exactly this name, if there is a key. Only fills empty slots.
pub async fn sgdb_match(app: &AppHandle, id: &str, name: &str) -> bool {
    let (Some(key), Ok(game)) = (sgdb_key(app), store::game(app, id)) else { return false };
    let empty = [("cover", &game.cover), ("hero", &game.hero), ("logo", &game.logo)];
    let kinds: Vec<&str> = empty.into_iter().filter(|(_, have)| have.is_none()).map(|(kind, _)| kind).collect();
    let Ok(Some(meta)) = sgdb_id(name, &key).await else { return false };
    sgdb_art(app, id, ("game", meta), &key, &kinds).await.unwrap_or(false)
}

/// Remembers that the user chose these pictures.
pub fn chosen(app: &AppHandle, id: &str, kinds: &[&str]) -> Result<Game, String> {
    change_games(app, |games| {
        let game = find(games, id)?;
        for kind in kinds.iter().filter(|k| !game.own_art.iter().any(|own| own == *k)).collect::<Vec<_>>() {
            game.own_art.push(kind.to_string());
        }
        Ok(game.clone())
    })
}

#[tauri::command]
pub async fn apply_meta(app: AppHandle, id: String, source: String, meta_id: u64, name: String) -> Result<Game, String> {
    if source == "retro" {
        return retro::choose(&app, &id, meta_id).await;
    }
    let found = if source == "sgdb" {
        let key = sgdb_key(&app).ok_or("Kein SteamGridDB-Key")?;
        sgdb_art(&app, &id, ("game", meta_id), &key, &SGDB_KINDS).await?
    } else {
        fetch_steam_art(&app, &id, meta_id, true).await?
    };
    if !found {
        return Err("Keine Bilder gefunden, bitte eigene Datei wählen".into());
    }
    chosen(&app, &id, &SGDB_KINDS)?;
    let game = change_games(&app, |games| {
        let game = find(games, &id)?;
        let before = game.steam_id;
        // A Steam game keeps its app id: it is what starts the game.
        if game.source != "steam" {
            let renamed = normalize(&game.name) != normalize(&name);
            game.name = name;
            if source != "sgdb" {
                game.steam_id = Some(meta_id);
            } else if renamed {
                game.steam_id = None; // belonged to the wrong match, news would be from another game
            }
        }
        if game.steam_id != before && game.labelled != "hand" {
            game.labels.clear();
            game.labelled.clear();
        }
        Ok(game.clone())
    })?;
    let _ = library::label_games(&app).await; // offline: tried again at the next start
    Ok(game)
}

/// One picture to choose from.
#[derive(Serialize)]
pub struct Choice {
    thumb: String,
    url: String,
}

fn sgdb_choices(answer: &Value) -> Vec<Choice> {
    let link = |v: &Value| v.as_str().filter(|l| sgdb_host(l)).map(str::to_string);
    let list = answer["data"].as_array().into_iter().flatten();
    list.filter_map(|v| Some(Choice { thumb: link(&v["thumb"])?, url: link(&v["url"])? })).collect()
}

/// All pictures of one kind that Steam or SteamGridDB has for a search hit.
#[tauri::command]
pub async fn art_choices(app: AppHandle, source: String, meta_id: u64, kind: String) -> Result<Vec<Choice>, String> {
    if source == "retro" {
        let links = if kind == "cover" { retro::covers(&app, meta_id).await } else { Vec::new() };
        return Ok(links.into_iter().map(|url| Choice { thumb: url.clone(), url }).collect());
    }
    if source != "sgdb" {
        let a = assets(meta_id).await;
        let links = match kind.as_str() {
            "cover" => store_links(&a, &["library_capsule_2x", "library_capsule"]),
            "hero" => store_links(&a, &["library_hero_2x", "library_hero"]),
            "logo" => vec![legacy_link(meta_id, "logo.png")],
            _ => icon_link(&a, meta_id).into_iter().collect(),
        };
        // Best size to take, smallest one to look at.
        return Ok(links.first().zip(links.last()).map(|(url, thumb)| Choice { url: url.clone(), thumb: thumb.clone() }).into_iter().collect());
    }
    let key = sgdb_key(&app).ok_or("Kein SteamGridDB-Key")?;
    let (endpoint, filter) = match kind.as_str() {
        "cover" => ("grids", ("dimensions", "600x900,660x930,342x482")),
        "hero" => ("heroes", ("mimes", "image/png,image/jpeg,image/webp")),
        "logo" => ("logos", ("mimes", "image/png,image/webp")),
        "icon" => ("icons", ("mimes", "image/png")),
        _ => return Err("Unbekannte Bildart".into()),
    };
    let mut u = url(SGDB, &[endpoint, "game", &meta_id.to_string()])?;
    u.query_pairs_mut().append_pair(filter.0, filter.1).append_pair("types", "static").append_pair("nsfw", "false");
    get_json(u, Some(&key)).await.map(|v| sgdb_choices(&v)).map_err(|e| format!("SteamGridDB: {e}"))
}

/// Checked after parsing too, so `..` cannot leave the organisation.
fn retro_link(link: &str) -> bool {
    link.starts_with(retro::RAW)
        && Url::parse(link).is_ok_and(|u| u.as_str().starts_with(retro::RAW))
        && !["%2f", "%5c"].iter().any(|s| link.to_ascii_lowercase().contains(s))
}

/// Takes one picture from `art_choices`. The address comes from the webview, so only the known image sources are allowed.
#[tauri::command]
pub async fn set_art_url(app: AppHandle, id: String, kind: String, url: String) -> Result<Game, String> {
    if !sgdb_host(&url) && !url.starts_with(&format!("{CDN}/")) && !retro_link(&url) {
        return Err("Unbekannte Bildquelle".into());
    }
    let bytes = download(&url, MAX_IMAGE).await?;
    store_art(&app, &id, &kind, &bytes)?;
    chosen(&app, &id, &[&kind])
}

#[tauri::command]
pub fn set_art(app: AppHandle, id: String, kind: String, file: String) -> Result<Game, String> {
    if fs::metadata(&file).map_err(err)?.len() > MAX_IMAGE as u64 {
        return Err("Bild zu groß".into());
    }
    store_art(&app, &id, &kind, &fs::read(&file).map_err(err)?)?;
    chosen(&app, &id, &[&kind])
}

#[tauri::command]
pub fn has_sgdb_key(app: AppHandle) -> bool {
    sgdb_key(&app).is_some()
}

// shortcut: key in a plain file in the user's app data, use the Windows credential store if others share the PC.
/// The page of SteamGridDB that hands out keys, in the browser.
#[tauri::command]
pub fn open_key_page() -> Result<(), String> {
    crate::open_uri("https://www.steamgriddb.com/profile/preferences/api").spawn().map(|_| ()).map_err(err)
}

/// Only a key that SteamGridDB accepts is stored. An empty one deletes it.
#[tauri::command]
pub async fn set_sgdb_key(app: AppHandle, key: String) -> Result<(), String> {
    let key = key.trim();
    if !key.is_empty() {
        check_key(key).await?;
    }
    fs::write(data_dir(&app)?.join("sgdb.key"), key).map_err(err)
}

/// Asks for something harmless.
async fn check_key(key: &str) -> Result<(), String> {
    if !key_shape(key) {
        return Err(BAD_KEY.into());
    }
    match sgdb_get(url(SGDB, &["search", "autocomplete", "portal"])?, key).await {
        Err(e) if e != BAD_KEY => Err("SteamGridDB ist gerade nicht erreichbar".into()),
        other => other.map(|_| ()),
    }
}

fn key_shape(key: &str) -> bool {
    (16..=128).contains(&key.len()) && key.chars().all(|c| c.is_ascii_alphanumeric())
}

/// "none", "ok", or what is wrong with the stored key.
#[tauri::command]
pub async fn sgdb_state(app: AppHandle) -> String {
    match sgdb_key(&app) {
        None => "none".into(),
        Some(key) => check_key(&key).await.err().unwrap_or("ok".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_images_and_bad_names() {
        assert_eq!(image_ext(b"\x89PNG\r\n"), Some("png"));
        assert_eq!(image_ext(b"MZ exe"), None);
        assert!(safe_file("ab12/library_capsule.jpg") && !safe_file("../x") && !safe_file("a?b"));
        assert_eq!(normalize("Grand Theft Auto V™"), "grandtheftautov");
    }

    #[test]
    fn own_pictures_are_not_replaced() {
        let mut game = Game { own_art: vec!["cover".into()], ..Game::default() };
        assert_eq!(sgdb_open(&game, &SGDB_KINDS), ["hero", "logo"]);
        game.sgdb = vec!["hero".into()];
        assert_eq!(sgdb_open(&game, &SGDB_KINDS), ["logo"]);
    }

    #[test]
    fn knows_the_shape_of_a_key() {
        assert!(key_shape(&"0a1b2c3d".repeat(4)));
        for bad in ["", "kurz", "0123456789abcdef 0123", "0123456789abcdef\r\nX-Evil: 1", "https://www.steamgriddb.com/profile"] {
            assert!(!key_shape(bad), "{bad}");
        }
    }

    #[test]
    #[ignore = "needs network"]
    fn a_made_up_key_is_refused() {
        let answer = tauri::async_runtime::block_on(check_key(&"0a1b2c3d".repeat(4)));
        assert_eq!(answer, Err(BAD_KEY.into()));
    }

    #[test]
    fn takes_sgdb_images_only_from_sgdb() {
        assert!(sgdb_host("https://cdn2.steamgriddb.com/grid/a.png") && sgdb_host("https://steamgriddb.com/a.png"));
        for bad in ["https://evilsteamgriddb.com/a", "https://steamgriddb.com.evil.example/a", "https://steamgriddb.com@evil.example/a", "x"] {
            assert!(!sgdb_host(bad), "{bad}");
        }
    }

    #[test]
    fn takes_retro_images_only_from_libretro() {
        assert!(retro_link("https://raw.githubusercontent.com/libretro-thumbnails/Nintendo_-_Nintendo_64/master/Named_Boxarts/A%20(USA).png"));
        for bad in [
            "https://raw.githubusercontent.com/libretro-thumbnails/../evil/x.png",
            "https://raw.githubusercontent.com/libretro-thumbnails/%2e%2e/evil/x.png",
            "https://raw.githubusercontent.com/libretro-thumbnails/a%2F..%2F..%2Fevil.png",
            "https://raw.githubusercontent.com/libretro-thumbnails/..\\evil\\x.png",
            "https://raw.githubusercontent.com@evil.example/libretro-thumbnails/x.png",
            "https://raw.githubusercontent.com.evil.example/libretro-thumbnails/x.png",
            "https://raw.githubusercontent.com/libretro-thumbnails-evil/x.png",
            "http://raw.githubusercontent.com/libretro-thumbnails/x.png",
        ] {
            assert!(!retro_link(bad), "{bad}");
        }
    }

    #[test]
    fn lists_choices_and_store_links() {
        let answer = json!({ "data": [
            { "url": "https://cdn2.steamgriddb.com/grid/a.png", "thumb": "https://cdn2.steamgriddb.com/thumb/a.jpg" },
            { "url": "https://evil.example/a.png", "thumb": "https://cdn2.steamgriddb.com/thumb/b.jpg" },
        ] });
        assert_eq!(sgdb_choices(&answer).len(), 1);
        assert!(sgdb_choices(&Value::Null).is_empty());
        let a = json!({ "asset_url_format": "steam/apps/1/${FILENAME}?t=2", "small": "x.jpg", "bad": "../x.jpg" });
        assert_eq!(store_links(&a, &["big", "bad", "small"]), [format!("{CDN}/store_item_assets/steam/apps/1/x.jpg?t=2")]);
    }

    #[test]
    #[ignore = "needs network"]
    fn steam_search_and_new_assets() {
        tauri::async_runtime::block_on(async {
            assert_eq!(find_appid("Portal 2").await, Some(620));
            // Dub Together only has the new hashed file names.
            let a = assets(5020310).await;
            assert!(a["library_capsule"].as_str().is_some());
            for key in ["library_capsule_2x", "library_hero_2x"] {
                assert!(first_image(&store_links(&a, &[key])).await.is_some_and(|b| image_ext(&b).is_some()), "{key}");
            }
        });
    }
}
