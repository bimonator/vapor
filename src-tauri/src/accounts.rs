//! Signing in at Epic and GOG: their own page in its own window, encrypted tokens, the games that are owned but not installed.
//! Neither shop documents this. Addresses and client ids are those of their own launchers, as legendary and gogdl use them.
use crate::art;
use crate::store::{self, Game, change_games, data_dir, err, now, now_secs};
use crate::{open_uri, storage, web};
use reqwest::{RequestBuilder, StatusCode, Url};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::webview::{NewWindowResponse, PageLoadEvent};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData};
use winreg::RegKey;
use winreg::enums::HKEY_CLASSES_ROOT;

/// Followed by a number: a window that closes keeps its name for a moment, and the next one may already open.
const WINDOW: &str = "login";
// No secrets of Vapor: every copy of the shops' launchers carries them.
const EPIC: (&str, &str) = ("34a02cf8f4414e29b15921876da36f9a", "daafbccc737745039dffe53d94fc76cf");
const EPIC_OAUTH: &str = "https://account-public-service-prod03.ol.epicgames.com/account/api/oauth";
const GOG: (&str, &str) = ("46899977096215655", "9d85c43b1482497dbbce61f6e4aa173a433796eeae2ca8c5f6129f2dc4de46d9");
const GOG_DONE: &str = "https://embed.gog.com/on_login_success?origin=client";
pub const EXPIRED: &str = "Die Anmeldung ist abgelaufen. Bitte in den Einstellungen neu anmelden";

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Shop {
    Epic,
    Gog,
}
const SHOPS: [Shop; 2] = [Shop::Epic, Shop::Gog];

impl Shop {
    /// The same word as `Game::source`.
    fn key(self) -> &'static str {
        match self {
            Shop::Epic => "epic",
            Shop::Gog => "gog",
        }
    }
}

// --- what is kept ---

#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
#[serde(default)]
struct Account {
    name: String,
    access: String,
    /// Empty once the shop refuses it.
    refresh: String,
    /// Unix seconds, for `access`.
    expires: u64,
    /// The same as Epic writes it, for legendary.
    until: String,
    /// The account's id at the shop.
    user: String,
}

/// Encrypts or decrypts for this Windows user. Another user or PC cannot read it.
fn protect(data: &[u8], on: bool) -> Result<Vec<u8>, String> {
    let from = CRYPT_INTEGER_BLOB { cbData: u32::try_from(data.len()).map_err(err)?, pbData: data.as_ptr().cast_mut() };
    let mut to = CRYPT_INTEGER_BLOB { cbData: 0, pbData: null_mut() };
    // SAFETY: `from` is only read, and `to` is Windows' own memory, copied before it is freed.
    unsafe {
        let done = if on {
            CryptProtectData(&from, null(), null(), null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut to)
        } else {
            CryptUnprotectData(&from, null_mut(), null(), null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut to)
        };
        if done == 0 {
            return Err(err(std::io::Error::last_os_error()));
        }
        let out = std::slice::from_raw_parts(to.pbData, to.cbData as usize).to_vec();
        LocalFree(to.pbData.cast());
        Ok(out)
    }
}

fn file(app: &AppHandle, shop: Shop) -> Result<PathBuf, String> {
    Ok(data_dir(app)?.join(format!("{}.account", shop.key())))
}

/// None = not signed in. A file that cannot be read is from another PC or broken: signing in again replaces it.
fn read(app: &AppHandle, shop: Shop) -> Option<Account> {
    let plain = protect(&fs::read(file(app, shop).ok()?).ok()?, false).ok()?;
    serde_json::from_slice(&plain).ok()
}

fn write(app: &AppHandle, shop: Shop, account: &Account) -> Result<(), String> {
    let file = file(app, shop)?;
    let tmp = file.with_extension("tmp");
    fs::write(&tmp, protect(&serde_json::to_vec(account).map_err(err)?, true)?).map_err(err)?;
    fs::rename(&tmp, &file).map_err(err)
}

// --- tokens ---

/// GOG wants code and tokens in the address, and an error text can end up in a bug report.
fn quiet(e: reqwest::Error) -> String {
    err(e.without_url())
}

async fn ask(request: RequestBuilder) -> Result<(StatusCode, Value), String> {
    let answer = request.send().await.map_err(quiet)?;
    let status = answer.status();
    Ok((status, answer.json().await.map_err(quiet)?))
}

/// The account in a shop's answer to a code or a refresh token. The outer error is for "try again later", None for "refused".
fn account(status: StatusCode, v: &Value, old: &Account, now: u64) -> Result<Option<Account>, String> {
    if v["errorCode"] == "errors.com.epicgames.oauth.corrective_action_required" {
        return Err("Epic will noch etwas bestätigt haben. Bitte einmal auf epicgames.com anmelden".into());
    }
    if matches!(status.as_u16(), 400 | 401) {
        return Ok(None);
    }
    let text = |key: &str| v[key].as_str().filter(|s| !s.is_empty()).map(str::to_string);
    let (Some(access), Some(refresh)) = (text("access_token"), text("refresh_token")) else {
        return Err(format!("Unerwartete Antwort bei der Anmeldung ({})", status.as_u16()));
    };
    let name = text("displayName").map_or_else(|| old.name.clone(), |n| n.chars().take(60).collect());
    let user = text("account_id").or_else(|| text("user_id")).unwrap_or_else(|| old.user.clone());
    Ok(Some(Account { name, access, refresh, expires: now + v["expires_in"].as_u64().unwrap_or(0), until: text("expires_at").unwrap_or_default(), user }))
}

/// grant: "authorization_code" with the code, or "refresh_token" with the token.
async fn trade(shop: Shop, grant: &str, secret: &str, old: &Account) -> Result<Option<Account>, String> {
    let field = if grant == "refresh_token" { grant } else { "code" };
    let request = match shop {
        Shop::Epic => art::client()?.post(format!("{EPIC_OAUTH}/token")).basic_auth(EPIC.0, Some(EPIC.1)).form(&[
            ("grant_type", grant),
            (field, secret),
            ("token_type", "eg1"),
        ]),
        Shop::Gog => art::client()?.get("https://auth.gog.com/token").query(&[
            ("client_id", GOG.0),
            ("client_secret", GOG.1),
            ("grant_type", grant),
            (field, secret),
            ("redirect_uri", GOG_DONE),
        ]),
    };
    let (status, answer) = ask(request).await?;
    account(status, &answer, old, now_secs())
}

/// One at a time: a refresh token works only once, two refreshes would sign the user out.
static TOKENS: tauri::async_runtime::Mutex<()> = tauri::async_runtime::Mutex::const_new(());

/// A valid access token, None if nobody is signed in.
async fn token(app: &AppHandle, shop: Shop) -> Result<Option<String>, String> {
    let _lock = TOKENS.lock().await;
    let Some(known) = read(app, shop) else { return Ok(None) };
    if known.refresh.is_empty() {
        return Err(EXPIRED.into());
    }
    // Half an hour is left at least, so a download has time to begin. Accounts from before 0.1's loader have no id yet.
    if known.expires > now_secs() + 1800 && !known.user.is_empty() {
        return Ok(Some(known.access));
    }
    let Some(new) = trade(shop, "refresh_token", &known.refresh, &known).await? else {
        write(app, shop, &Account { name: known.name, ..Account::default() })?;
        return Err(EXPIRED.into());
    };
    write(app, shop, &new)?;
    Ok(Some(new.access))
}

/// What legendary and gogdl read as their own sign-in, and whether the shop answers. Not for async code, it waits.
pub fn session(app: &AppHandle, shop: Shop) -> Result<(Value, bool), String> {
    let online = match tauri::async_runtime::block_on(token(app, shop)) {
        Ok(None) => return Err("Bitte zuerst in den Einstellungen anmelden".into()),
        Ok(Some(_)) => true,
        Err(e) if e == EXPIRED || shop == Shop::Gog => return Err(e),
        Err(_) => false,
    };
    let known = read(app, shop).ok_or("Bitte zuerst in den Einstellungen anmelden")?;
    let session = match shop {
        // Without the refresh token: legendary would use it up, and Vapor renews it anyway.
        Shop::Epic => json!({ "access_token": known.access, "refresh_token": "", "expires_at": known.until, "displayName": known.name, "account_id": known.user }),
        // An hour is not always enough for a download, so gogdl has to be able to renew this one.
        Shop::Gog => json!({ GOG.0: { "access_token": known.access, "refresh_token": known.refresh, "user_id": known.user,
            "loginTime": now_secs(), "expires_in": known.expires.saturating_sub(now_secs()) } }),
    };
    Ok((session, online))
}

/// gogdl asks on and on without a word if GOG refuses, so this is found out before. Not for async code, it waits.
pub fn check_gog(app: &AppHandle, id: &str) -> Result<(), String> {
    let access = read(app, Shop::Gog).ok_or(EXPIRED)?.access;
    let url = art::url("https://embed.gog.com", &["user", "data", "games"])?;
    let answer = tauri::async_runtime::block_on(art::get_json(url, Some(&access)));
    // Without a valid sign-in GOG answers with its login page, which is no JSON.
    let owned = answer.map_err(|_| "GOG lehnt die Anmeldung ab oder ist nicht erreichbar. Bitte in den Einstellungen neu anmelden")?;
    let owns = owned["owned"].as_array().is_some_and(|list| list.iter().any(|v| v.to_string().trim_matches('"') == id));
    if owns { Ok(()) } else { Err("Das Spiel gehört nicht zu diesem GOG-Konto".into()) }
}

/// The other way round: the tokens gogdl renewed. Not those of another account, nor older ones than Vapor has by now.
fn renewed(v: &Value, known: &Account) -> Option<Account> {
    let v = &v[GOG.0];
    let text = |key: &str| v[key].as_str().filter(|s| !s.is_empty()).map(str::to_string);
    let (access, refresh) = (text("access_token")?, text("refresh_token")?);
    let expires = v["loginTime"].as_f64()? as u64 + v["expires_in"].as_u64()?;
    let ours = v["user_id"].as_str() == Some(known.user.as_str()) && expires > known.expires;
    (ours && (refresh != known.refresh || access != known.access)).then(|| Account { access, refresh, expires, ..known.clone() })
}

pub fn adopt_gog(app: &AppHandle, v: &Value) {
    let _lock = tauri::async_runtime::block_on(TOKENS.lock());
    if let Some(new) = read(app, Shop::Gog).and_then(|known| renewed(v, &known)) {
        let _ = write(app, Shop::Gog, &new);
    }
}

// --- the window ---

fn login_page(shop: Shop) -> Result<Url, String> {
    match shop {
        Shop::Epic => Url::parse_with_params("https://www.epicgames.com/id/login", [("redirectUrl", epic_done()?.as_str())]),
        Shop::Gog => Url::parse_with_params(
            "https://auth.gog.com/auth",
            [("client_id", GOG.0), ("redirect_uri", GOG_DONE), ("response_type", "code"), ("layout", "client2")],
        ),
    }
    .map_err(err)
}

/// Epic shows the code on this page, as JSON.
fn epic_done() -> Result<Url, String> {
    Url::parse_with_params("https://www.epicgames.com/id/api/redirect", [("clientId", EPIC.0), ("responseType", "code")]).map_err(err)
}

fn plain_code(code: &str) -> Option<String> {
    let fits = (8..=2048).contains(&code.len()) && code.chars().all(|c| c.is_ascii_alphanumeric() || "-_.~".contains(c));
    fits.then(|| code.to_string())
}

/// GOG sends the browser to this address with the code in it.
fn gog_code(url: &Url) -> Option<String> {
    let done = url.scheme() == "https" && url.host_str() == Some("embed.gog.com") && url.path() == "/on_login_success";
    url.query_pairs().find(|(key, _)| done && key == "code").and_then(|(_, code)| plain_code(&code))
}

fn is_epic_done(url: &Url) -> bool {
    url.scheme() == "https" && url.host_str() == Some("www.epicgames.com") && url.path() == "/id/api/redirect"
}

/// `answer` is the page's text as the webview hands it over: a JSON string that holds JSON.
fn epic_code(answer: &str) -> Option<String> {
    let page: Value = serde_json::from_str(&serde_json::from_str::<String>(answer).ok()?).ok()?;
    plain_code(page["authorizationCode"].as_str()?)
}

#[derive(Serialize, Clone)]
struct Done {
    shop: Shop,
    error: Option<String>,
}

/// Turns the code into an account, closes the window and tells the settings page.
async fn finish(app: AppHandle, shop: Shop, code: String) {
    let result = async {
        let mut new = trade(shop, "authorization_code", &code, &Account::default()).await?.ok_or("Die Anmeldung wurde abgelehnt")?;
        if shop == Shop::Gog {
            let user = art::get_json(art::url("https://embed.gog.com", &["userData.json"])?, Some(&new.access)).await;
            new.name = user.ok().and_then(|u| Some(u["username"].as_str()?.chars().take(60).collect())).unwrap_or_default();
        }
        let _lock = TOKENS.lock().await;
        write(&app, shop, &new)
    }
    .await;
    close_login(&app);
    let _ = app.emit_to("main", "account", Done { shop, error: result.err() });
}

fn close_login(app: &AppHandle) {
    for (_, window) in app.windows().iter().filter(|(label, _)| label.starts_with(WINDOW)) {
        let _ = window.destroy();
    }
}

/// Opens the shop's own login page. The page is remote content: capabilities/default.json covers only "main", so it reaches no command.
// async: creating a webview from a synchronous command deadlocks on Windows.
#[tauri::command]
pub async fn sign_in(app: AppHandle, shop: Shop) -> Result<(), String> {
    close_login(&app);
    let once = Arc::new(AtomicBool::new(false)); // a code works only once
    let (handle, first) = (app.clone(), once.clone());
    let main = app.get_window("main").ok_or("Kein Fenster")?;
    WebviewWindowBuilder::new(&app, format!("{WINDOW}{}", now()), WebviewUrl::External(login_page(shop)?))
        .title("Vapor")
        .inner_size(560.0, 780.0)
        .center()
        // Goes away with Vapor.
        .owner_raw(main.hwnd().map_err(err)?)
        // Keeps no cookies: signing out in Vapor leaves nothing behind.
        .incognito(true)
        .on_navigation(move |url| {
            if let Some(code) = gog_code(url).filter(|_| shop == Shop::Gog) {
                if !first.swap(true, Ordering::SeqCst) {
                    tauri::async_runtime::spawn(finish(handle.clone(), shop, code));
                }
                return false;
            }
            // Any https page: people sign in through Google, Steam, PlayStation and others.
            url.scheme() == "https" || url.as_str() == "about:blank"
        })
        // Those open a window of their own and report back to this one.
        .on_new_window(|url, _| if url.scheme() == "https" { NewWindowResponse::Allow } else { NewWindowResponse::Deny })
        .on_download(|_, _| false)
        .on_page_load(move |window, page| {
            // Without an address bar this is how to see whose page it is.
            let _ = window.set_title(&format!("{} · Vapor", page.url().host_str().unwrap_or_default()));
            if shop == Shop::Epic && matches!(page.event(), PageLoadEvent::Finished) && is_epic_done(page.url()) {
                read_epic(&window, once.clone());
            }
        })
        .build()
        .map_err(err)?;
    Ok(())
}

fn read_epic(window: &WebviewWindow, once: Arc<AtomicBool>) {
    let app = window.app_handle().clone();
    let _ = window.eval_with_callback("document.body.innerText", move |answer| {
        if let Some(code) = epic_code(&answer)
            && !once.swap(true, Ordering::SeqCst)
        {
            tauri::async_runtime::spawn(finish(app.clone(), Shop::Epic, code));
        }
    });
}

#[derive(Serialize)]
pub struct State {
    shop: Shop,
    /// None = not signed in.
    name: Option<String>,
    expired: bool,
}

#[tauri::command]
pub async fn accounts(app: AppHandle) -> Vec<State> {
    let state = |shop| {
        let known = read(&app, shop);
        State { shop, expired: known.as_ref().is_some_and(|a| a.refresh.is_empty()), name: known.map(|a| a.name) }
    };
    SHOPS.map(state).into()
}

/// Only here because of the account: nothing on the disk, never played, not put away by the user.
fn from_account(g: &Game, shop: Shop) -> bool {
    g.source == shop.key() && g.missing && !g.hidden && g.playtime == 0 && g.last_played == 0 && g.archive.is_empty() && !storage::busy(&g.id)
}

#[tauri::command]
pub async fn sign_out(app: AppHandle, shop: Shop) -> Result<(), String> {
    let _lock = TOKENS.lock().await;
    let known = read(&app, shop);
    match fs::remove_file(file(&app, shop)?) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(err(e)),
        _ => {}
    }
    // Epic can end the session itself. If that fails, the token runs out within hours.
    if let Some(known) = known.filter(|a| shop == Shop::Epic && !a.access.is_empty()) {
        let _ = art::client()?.delete(format!("{EPIC_OAUTH}/sessions/kill/{}", known.access)).bearer_auth(&known.access).send().await;
    }
    change_games(&app, |games| {
        games.iter().filter(|g| from_account(g, shop)).for_each(store::remove_art);
        games.retain(|g| !from_account(g, shop));
        Ok(())
    })?;
    app.emit("games-changed", ()).map_err(err)
}

// --- the library ---

/// What a shop knows about one of its games.
#[derive(Clone, Default, PartialEq, Debug)]
struct Meta {
    name: String,
    cover: Option<String>,
    steam_id: Option<u64>,
}

/// It ends up in addresses and on command lines.
fn plain(id: &str) -> bool {
    !id.is_empty() && id.len() <= 100 && !id.starts_with('-') && id.chars().all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c))
}

pub fn epic_launch(app: &str) -> String {
    format!("com.epicgames.launcher://apps/{app}?action=launch&silent=true")
}

/// "namespace:item:app", None if one of them is odd.
pub fn epic_id(namespace: &str, item: &str, app: &str) -> Option<String> {
    [namespace, item, app].iter().all(|p| plain(p)).then(|| format!("{namespace}:{item}:{app}"))
}

pub fn is_epic_id(id: &str) -> bool {
    id.split(':').count() == 3 && id.split(':').all(plain)
}

/// Everything Epic would let this account download, as ids. "ue" are Unreal Engine's plugins.
fn epic_owned(list: &Value) -> Vec<String> {
    let mut seen = HashSet::new();
    let items = list.as_array().into_iter().flatten();
    items
        .filter(|v| v["namespace"] != "ue")
        .filter_map(|v| epic_id(v["namespace"].as_str()?, v["catalogItemId"].as_str()?, v["appName"].as_str()?))
        .filter(|id| seen.insert(id.clone()))
        .collect()
}

/// None for DLC, mods and tools.
fn epic_meta(item: &Value) -> Option<Meta> {
    let is_game = item["categories"].as_array()?.iter().any(|c| c["path"] == "games");
    if !is_game || !item["mainGameItem"].is_null() {
        return None;
    }
    let images = item["keyImages"].as_array();
    let cover = ["DieselGameBoxTall", "OfferImageTall"].iter().find_map(|kind| images?.iter().find(|i| i["type"] == *kind)?["url"].as_str());
    Some(Meta { name: title(&item["title"])?, cover: cover.map(|c| format!("{c}?w=600&h=800&resize=1")), steam_id: None })
}

fn title(v: &Value) -> Option<String> {
    v.as_str().map(|n| n.trim().chars().take(200).collect()).filter(|n: &String| !n.is_empty())
}

/// (id, name) of the Windows games on one page of GOG's list.
fn gog_owned(page: &Value) -> Vec<(String, String)> {
    let items = page["products"].as_array().into_iter().flatten();
    items
        .filter(|p| p["isGame"] != false && p["worksOn"]["Windows"] != false)
        .filter_map(|p| Some((p["id"].as_u64()?.to_string(), title(&p["title"])?)))
        .collect()
}

fn gog_meta(v: &Value) -> Meta {
    let game = &v["game"];
    let cover = game["vertical_cover"]["url_format"].as_str().map(|f| f.replace("{formatter}", "").replace("{ext}", "jpg"));
    let releases = game["releases"].as_array().into_iter().flatten();
    let steam_id = releases.filter(|r| r["platform_id"] == "steam").find_map(|r| r["external_id"].as_str()?.parse().ok());
    Meta { name: String::new(), cover, steam_id }
}

/// Ok(None) = not a game.
async fn meta(shop: Shop, id: &str, token: &str) -> Result<Option<Meta>, String> {
    match shop {
        Shop::Epic => {
            let [namespace, item, _] = id.split(':').collect::<Vec<_>>()[..] else { return Ok(None) };
            let mut url = art::url("https://catalog-public-service-prod06.ol.epicgames.com", &["catalog", "api", "shared", "namespace", namespace, "bulk", "items"])?;
            url.query_pairs_mut().extend_pairs([("id", item), ("includeMainGameDetails", "true"), ("country", "DE"), ("locale", "de")]);
            Ok(epic_meta(&art::get_json(url, Some(token)).await?[item]))
        }
        Shop::Gog => {
            let url = art::url("https://gamesdb.gog.com", &["platforms", "gog", "external_releases", id])?;
            Ok(Some(gog_meta(&art::get_json(url, None).await?)))
        }
    }
}

/// Epic's entries that are no games, so they are not asked about at every start.
fn no_games(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(data_dir(app)?.join("epic_other.json"))
}

/// Asks about several games side by side, eight at a time. What was not answered is left out.
async fn metas(shop: Shop, ids: &[String], token: &str) -> HashMap<String, Option<Meta>> {
    let mut found = HashMap::new();
    for group in ids.chunks(8) {
        let tasks: Vec<_> = group
            .iter()
            .map(|id| {
                let (id, token) = (id.clone(), token.to_string());
                tauri::async_runtime::spawn(async move { (meta(shop, &id, &token).await, id) })
            })
            .collect();
        for task in tasks {
            if let Ok((Ok(meta), id)) = task.await {
                found.insert(id, meta);
            }
        }
    }
    found
}

fn owned_game(shop: Shop, id: &str, name: &str) -> Game {
    let launch = id.rsplit(':').next().filter(|_| shop == Shop::Epic).map(epic_launch).unwrap_or_default();
    Game { source: shop.key().into(), name: name.into(), shop_id: id.into(), launch, missing: true, ..Game::default() }
}

fn is_known(games: &[Game], new: &Game) -> bool {
    games.iter().any(|g| g.source == new.source && (g.shop_id == new.shop_id || (!new.launch.is_empty() && g.launch == new.launch)))
}

/// Adds what the account owns and is not in the library, then gives it covers. Returns how many are new.
async fn sync(app: &AppHandle, shop: Shop) -> Result<usize, String> {
    let Some(token) = token(app, shop).await? else { return Ok(0) };
    let library = store::games(app)?;
    let mut fresh: HashMap<String, Option<Meta>> = HashMap::new();
    let owned: Vec<(String, String)> = match shop {
        Shop::Epic => {
            let mut url = art::url("https://launcher-public-service-prod06.ol.epicgames.com", &["launcher", "api", "public", "assets", "Windows"])?;
            url.query_pairs_mut().append_pair("label", "Live");
            let mut ids = epic_owned(&art::get_json(url, Some(&token)).await?);
            let file = no_games(app)?;
            // Only a cache: a broken file is simply rebuilt.
            let mut other: HashSet<String> = fs::read_to_string(&file).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
            ids.retain(|id| !other.contains(id) && !is_known(&library, &owned_game(shop, id, "")));
            fresh = metas(shop, &ids, &token).await;
            other.extend(fresh.iter().filter(|(_, m)| m.is_none()).map(|(id, _)| id.clone()));
            fs::write(&file, serde_json::to_string(&other).map_err(err)?).map_err(err)?;
            ids.into_iter().filter_map(|id| Some((id.clone(), fresh.get(&id)?.as_ref()?.name.clone()))).collect()
        }
        Shop::Gog => {
            let mut all = Vec::new();
            for page in 1..=100 {
                let mut url = art::url("https://embed.gog.com", &["account", "getFilteredProducts"])?;
                url.query_pairs_mut().append_pair("mediaType", "1").append_pair("page", &page.to_string());
                let answer = art::get_json(url, Some(&token)).await?;
                all.extend(gog_owned(&answer));
                if page >= answer["totalPages"].as_u64().ok_or("Unerwartete Antwort von GOG")? {
                    break;
                }
            }
            all
        }
    };
    let added = change_games(app, |games| {
        let before = games.len();
        for (id, name) in &owned {
            let mut game = owned_game(shop, id, name);
            if !is_known(games, &game) {
                game.id = format!("game_{}_{}", now(), games.len());
                games.push(game);
            }
        }
        Ok(games.len() - before)
    })?;
    if added > 0 {
        app.emit("games-changed", ()).map_err(err)?;
    }
    covers(app, shop, &token, &fresh).await?;
    Ok(added)
}

/// Cover from the shop, and the game's number at Steam for icon, genres and news.
async fn covers(app: &AppHandle, shop: Shop, token: &str, fresh: &HashMap<String, Option<Meta>>) -> Result<(), String> {
    let mut bare = store::games(app)?;
    bare.retain(|g| g.source == shop.key() && g.missing && !g.hidden && g.cover.is_none() && !g.shop_id.is_empty());
    for group in bare.chunks(8) {
        let tasks: Vec<_> = group
            .iter()
            .map(|g| {
                let (app, g, token, known) = (app.clone(), g.clone(), token.to_string(), fresh.get(&g.shop_id).cloned().flatten());
                tauri::async_runtime::spawn(async move {
                    let meta = match known {
                        Some(meta) => meta,
                        None => meta(shop, &g.shop_id, &token).await?.unwrap_or_default(),
                    };
                    if g.steam_id.is_none()
                        && let Some(steam_id) = if meta.steam_id.is_some() { meta.steam_id } else { art::find_appid(&g.name).await }
                    {
                        change_games(&app, |games| {
                            store::find(games, &g.id)?.steam_id = Some(steam_id);
                            Ok(())
                        })?;
                    }
                    if let Some(link) = meta.cover {
                        art::store_art(&app, &g.id, "cover", &art::download(&link, art::MAX_IMAGE).await?)?;
                    }
                    Ok::<(), String>(())
                })
            })
            .collect();
        for task in tasks {
            let _ = task.await; // without a cover the game shows its name, next start tries again
        }
        app.emit("games-changed", ()).map_err(err)?;
    }
    Ok(())
}

/// Right after signing in, so the settings page can say what came of it.
#[tauri::command]
pub async fn sync_account(app: AppHandle, shop: Shop) -> Result<usize, String> {
    sync(&app, shop).await
}

/// Part of the import. A shop that does not answer keeps what is there.
pub async fn sync_all(app: &AppHandle) -> usize {
    let mut added = 0;
    for shop in SHOPS {
        added += sync(app, shop).await.unwrap_or(0);
    }
    added
}

/// Address that starts the installation in the shop's own launcher.
fn install_uri(game: &Game) -> Option<(&'static str, String)> {
    match game.source.as_str() {
        "epic" if is_epic_id(&game.shop_id) => {
            Some(("com.epicgames.launcher", format!("com.epicgames.launcher://apps/{}?action=install", game.shop_id.replace(':', "%3A"))))
        }
        "gog" if game.shop_id.parse::<u64>().is_ok() => Some(("goggalaxy", format!("goggalaxy://openGameView/{}", game.shop_id))),
        _ => None,
    }
}

/// Hands the installation to Epic's launcher or GOG Galaxy. Without Galaxy, GOG's page has the installer.
pub fn install(game: &Game) -> Result<(), String> {
    let (scheme, uri) = install_uri(game).ok_or("Der Shop kennt das Spiel nicht mehr")?;
    let there = RegKey::predef(HKEY_CLASSES_ROOT).open_subkey(format!(r"{scheme}\shell\open\command")).is_ok();
    if there {
        return open_uri(&uri).spawn().map(|_| ()).map_err(err);
    }
    if scheme == "goggalaxy" {
        web::browser(&Url::parse("https://www.gog.com/account").map_err(err)?);
        return Ok(());
    }
    Err("Zum Installieren fehlt der Epic Games Launcher. Es gibt ihn auf epicgames.com".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_tokens_encrypted() {
        let secret = b"refresh-token".to_vec();
        let kept = protect(&secret, true).unwrap();
        assert!(!kept.windows(secret.len()).any(|w| w == secret));
        assert_eq!(protect(&kept, false).unwrap(), secret);
        assert!(protect(b"garbage", false).is_err());
    }

    #[test]
    fn reads_codes_only_from_the_real_pages() {
        let gog = |u: &str| gog_code(&Url::parse(u).unwrap());
        assert_eq!(gog("https://embed.gog.com/on_login_success?origin=client&code=abcDEF_123-x").unwrap(), "abcDEF_123-x");
        for bad in [
            "https://embed.gog.com.evil.example/on_login_success?code=abcDEF_123",
            "http://embed.gog.com/on_login_success?code=abcDEF_123",
            "https://embed.gog.com/other?code=abcDEF_123",
            "https://embed.gog.com/on_login_success?code=abc%26x%3D1234",
        ] {
            assert!(gog(bad).is_none(), "{bad}");
        }
        assert!(is_epic_done(&epic_done().unwrap()) && !is_epic_done(&Url::parse("https://evil.example/id/api/redirect").unwrap()));
        let page = |v: Value| serde_json::to_string(&v.to_string()).unwrap();
        assert_eq!(epic_code(&page(json!({ "authorizationCode": "0123456789abcdef" }))).unwrap(), "0123456789abcdef");
        assert!(epic_code(&page(json!({ "authorizationCode": null }))).is_none() && epic_code("null").is_none());
    }

    #[test]
    fn tells_refused_from_broken() {
        let old = Account { name: "Maria".into(), ..Account::default() };
        let good = json!({ "access_token": "a", "refresh_token": "r", "expires_in": 100, "account_id": "u" });
        let new = account(StatusCode::OK, &good, &old, 1000).unwrap().unwrap();
        assert_eq!(new, Account { name: "Maria".into(), access: "a".into(), refresh: "r".into(), expires: 1100, user: "u".into(), ..Account::default() });
        // Only what gogdl really renewed is taken over.
        let left = |access: &str| json!({ GOG.0: { "access_token": access, "refresh_token": "r", "user_id": "u", "loginTime": 2000.5, "expires_in": 60 } });
        assert_eq!(renewed(&left("a"), &new), None);
        assert_eq!(renewed(&left("b"), &new), Some(Account { access: "b".into(), expires: 2060, ..new.clone() }));
        assert_eq!(renewed(&left("b"), &Account { user: "other".into(), ..new.clone() }), None);
        assert_eq!(renewed(&left("b"), &Account { expires: 9000, ..new }), None);
        assert_eq!(renewed(&json!({}), &old), None);
        assert_eq!(account(StatusCode::BAD_REQUEST, &json!({ "error": "invalid_grant" }), &old, 0), Ok(None));
        assert!(account(StatusCode::BAD_GATEWAY, &json!({}), &old, 0).is_err() && account(StatusCode::OK, &json!({}), &old, 0).is_err());
    }

    #[test]
    fn reads_epics_library() {
        let asset = |ns: &str, app: &str| json!({ "namespace": ns, "catalogItemId": "c1", "appName": app });
        assert_eq!(epic_owned(&json!([asset("n", "Sugar"), asset("n", "Sugar"), asset("ue", "Plugin"), asset("n", "a&calc")])), ["n:c1:Sugar"]);
        let mut item = json!({ "title": " Rocket League ", "categories": [{ "path": "public" }, { "path": "games" }],
            "keyImages": [{ "type": "DieselGameBox", "url": "https://x/wide" }, { "type": "DieselGameBoxTall", "url": "https://x/tall" }] });
        let meta = epic_meta(&item).unwrap();
        assert_eq!((meta.name.as_str(), meta.cover.as_deref()), ("Rocket League", Some("https://x/tall?w=600&h=800&resize=1")));
        item["mainGameItem"] = json!({ "id": "base" });
        assert!(epic_meta(&item).is_none() && epic_meta(&Value::Null).is_none());
    }

    #[test]
    fn reads_gogs_library() {
        let page = json!({ "totalPages": 1, "products": [{ "id": 1207658930u64, "title": "The Witcher 2", "isGame": true, "worksOn": { "Windows": true } },
            { "id": 2, "title": "Film", "isGame": false }, { "id": 3, "title": "Nur Mac", "worksOn": { "Windows": false } }] });
        assert_eq!(gog_owned(&page), [("1207658930".to_string(), "The Witcher 2".to_string())]);
    }

    #[test]
    fn hands_only_clean_ids_to_a_launcher() {
        let epic = owned_game(Shop::Epic, "n:c1:Sugar", "Rocket League");
        assert_eq!(epic.launch, epic_launch("Sugar"));
        assert_eq!(install_uri(&epic).unwrap().1, "com.epicgames.launcher://apps/n%3Ac1%3ASugar?action=install");
        assert_eq!(install_uri(&owned_game(Shop::Gog, "12", "x")).unwrap().1, "goggalaxy://openGameView/12");
        for (shop, id) in [(Shop::Epic, "n:c1:a b"), (Shop::Epic, "Sugar"), (Shop::Gog, "1/../2"), (Shop::Gog, "")] {
            assert!(install_uri(&owned_game(shop, id, "x")).is_none(), "{id}");
        }
        // Installed by Epic's launcher before anyone signed in: only the start address is known.
        assert!(is_known(&[Game { shop_id: String::new(), ..epic.clone() }], &epic));
    }

    #[test]
    fn signing_out_keeps_what_was_played() {
        let game = owned_game(Shop::Gog, "12", "x");
        assert!(from_account(&game, Shop::Gog) && !from_account(&game, Shop::Epic));
        for kept in [Game { playtime: 5, ..game.clone() }, Game { missing: false, ..game.clone() }, Game { hidden: true, ..game }] {
            assert!(!from_account(&kept, Shop::Gog));
        }
    }

    #[test]
    #[ignore = "needs network"]
    fn shops_know_the_client_and_refuse_a_made_up_code() {
        tauri::async_runtime::block_on(async {
            for shop in SHOPS {
                assert_eq!(trade(shop, "authorization_code", "0000000000000000", &Account::default()).await, Ok(None), "{shop:?}");
                assert_eq!(trade(shop, "refresh_token", "0000000000000000", &Account::default()).await, Ok(None), "{shop:?}");
            }
            let witcher = meta(Shop::Gog, "1207658930", "").await.unwrap().unwrap();
            assert_eq!(witcher.steam_id, Some(20920));
            assert!(art::image_ext(&art::download(&witcher.cover.unwrap(), art::MAX_IMAGE).await.unwrap()).is_some());
        });
    }
}
