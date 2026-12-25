//! Players and prices of a game. Free sources only know today, so Vapor writes its own history while it runs.
use crate::art;
use crate::feeds::{cheapshark, cheapshark_stores, country_code, deal_link, money};
use crate::info;
use crate::store::{self, data_dir, err, now_secs};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::AppHandle;

const HOUR: u64 = 3600;
const DAY: u64 = 24 * HOUR;
/// Every measurement is kept this long, after that only the highest of each day.
const FINE: u64 = 7 * DAY;
const MAX_SHOPS: usize = 4;

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
struct History {
    /// [unix seconds, players]
    players: Vec<(u64, u64)>,
    /// [unix seconds, cents], one entry per change.
    prices: Vec<(u64, u64)>,
    currency: String,
}

impl History {
    fn add_players(&mut self, now: u64, count: u64) {
        self.players.push((now, count));
        let mut peaks = BTreeMap::<u64, (u64, u64)>::new();
        let (old, fine): (Vec<_>, Vec<_>) = self.players.drain(..).partition(|(at, _)| at + FINE < now);
        for point in old {
            let peak = peaks.entry(point.0 / DAY).or_insert(point);
            if point.1 > peak.1 {
                *peak = point;
            }
        }
        self.players = peaks.into_values().chain(fine).collect();
    }

    fn add_price(&mut self, now: u64, cents: u64, currency: &str) {
        if self.currency != currency {
            self.prices.clear();
            self.currency = currency.into();
        }
        if self.prices.last().is_none_or(|(_, last)| *last != cents) {
            self.prices.push((now, cents));
        }
    }

    fn peak(&self, since: u64) -> Option<u64> {
        self.players.iter().filter(|(at, _)| *at >= since).map(|(_, count)| *count).max()
    }

    /// Asked less than an hour ago (with some slack for the timer).
    fn fresh(&self, now: u64) -> bool {
        self.players.last().is_some_and(|(at, _)| at + HOUR * 9 / 10 > now)
    }
}

type Histories = BTreeMap<u64, History>;
static HISTORY: Mutex<()> = Mutex::new(());

fn read(file: &Path) -> Result<Histories, String> {
    match std::fs::read(file) {
        // A broken file is an error, so it is never overwritten.
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", file.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Histories::new()),
        Err(e) => Err(err(e)),
    }
}

fn change<T>(app: &AppHandle, f: impl FnOnce(&mut Histories) -> T) -> Result<T, String> {
    let _lock = HISTORY.lock().map_err(err)?;
    let file = data_dir(app)?.join("history.json");
    let mut all = read(&file)?;
    let out = f(&mut all);
    store::save(&file, serde_json::to_vec(&all).map_err(err)?)?;
    Ok(out)
}

struct Price {
    cents: u64,
    base: u64,
    percent: u64,
    currency: String,
}

fn price(entry: &Value) -> Option<Price> {
    let p = &entry["data"]["price_overview"];
    let currency = p["currency"].as_str().filter(|c| c.len() == 3 && c.chars().all(|c| c.is_ascii_uppercase()))?;
    Some(Price {
        cents: p["final"].as_u64()?,
        base: p["initial"].as_u64()?,
        percent: p["discount_percent"].as_u64().unwrap_or(0),
        currency: currency.into(),
    })
}

async fn players(appid: u64) -> Result<u64, String> {
    let mut url = art::url("https://api.steampowered.com", &["ISteamUserStats", "GetNumberOfCurrentPlayers", "v1"])?;
    url.query_pairs_mut().append_pair("appid", &appid.to_string());
    art::get_json(url, None).await?["response"]["player_count"].as_u64().ok_or_else(|| "Unerwartete Antwort von Steam".into())
}

async fn prices(ids: &[u64], country: &str) -> Result<HashMap<u64, Price>, String> {
    let mut url = art::url("https://store.steampowered.com", &["api", "appdetails"])?;
    let list = ids.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
    url.query_pairs_mut().append_pair("appids", &list).append_pair("cc", country).append_pair("filters", "price_overview");
    let data = art::get_json(url, None).await?;
    Ok(ids.iter().filter_map(|id| Some((*id, price(&data[id.to_string()])?))).collect())
}

/// Measures all installed games that were not measured in the last hour. Called once an hour.
#[tauri::command]
pub async fn collect(app: AppHandle, country: String) -> Result<(), String> {
    let known = change(&app, |all| all.clone())?;
    let now = now_secs();
    let mut ids: Vec<u64> = store::games(&app)?.iter().filter(|g| !g.hidden && !g.missing && g.source != "emulator").filter_map(|g| g.steam_id).collect();
    ids.sort_unstable();
    ids.dedup();
    ids.retain(|id| !known.get(id).is_some_and(|h| h.fresh(now)));
    let mut counts = Vec::new();
    for id in &ids {
        // One after the other: it is not urgent, and Steam should not notice.
        if let Ok(count) = players(*id).await {
            counts.push((*id, count));
        }
    }
    let mut costs = HashMap::new();
    for part in ids.chunks(50) {
        costs.extend(prices(part, &country_code(&country)).await.unwrap_or_default());
    }
    change(&app, |all| {
        for (id, count) in counts {
            all.entry(id).or_default().add_players(now, count);
        }
        for (id, price) in costs {
            all.entry(id).or_default().add_price(now, price.cents, &price.currency);
        }
    })
}

#[derive(Serialize, Clone)]
struct Shop {
    name: String,
    price: String,
    url: String,
}

#[derive(Serialize)]
pub struct Sale {
    id: u64,
    price: String,
    base: String,
    percent: u64,
}

/// What the games cost at Steam today that the user keeps an eye on.
#[tauri::command]
pub async fn sales(mut ids: Vec<u64>, lang: String, country: String) -> Result<Vec<Sale>, String> {
    ids.truncate(50);
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let show = |cents, p: &Price| money(cents, &p.currency, lang == "de");
    let found = prices(&ids, &country_code(&country)).await?;
    Ok(found.into_iter().map(|(id, p)| Sale { id, price: show(p.cents, &p), base: show(p.base, &p), percent: p.percent }).collect())
}

/// The installed game with the most players on Steam in the last 24 hours, and how many.
#[tauri::command]
pub fn daily(app: AppHandle) -> Result<Option<(String, u64)>, String> {
    let all = {
        let _lock = HISTORY.lock().map_err(err)?;
        read(&data_dir(&app)?.join("history.json"))?
    };
    let since = now_secs().saturating_sub(DAY);
    let games = store::games(&app)?;
    let here = games.iter().filter(|g| !g.hidden && !g.missing && g.source != "emulator");
    Ok(here.filter_map(|g| Some((g.id.clone(), all.get(&g.steam_id?)?.peak(since)?))).max_by_key(|(_, count)| *count))
}

#[derive(Serialize, Default)]
pub struct Market {
    history: History,
    online: Option<u64>,
    price: String,
    base: String,
    percent: u64,
    /// Lowest price CheapShark has ever seen and when.
    lowest: Option<(String, u64)>,
    /// Other shops, cheapest first.
    shops: Vec<Shop>,
}

/// The lowest price ever with its date, and today's shops.
type Elsewhere = (Option<(String, u64)>, Vec<Shop>);

/// Lowest price and today's shops from CheapShark's answer about one game. All prices are US dollars.
fn compare(game: &Value, stores: &Value) -> Elsewhere {
    let dollars = |v: &Value| v.as_str()?.parse::<f64>().ok();
    let ever = &game["cheapestPriceEver"];
    let mut shops: Vec<(f64, Shop)> = game["deals"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|deal| {
            let store = deal["storeID"].as_str().filter(|s| *s != "1")?; // Steam is asked directly
            let name = stores.as_array()?.iter().find(|s| s["storeID"].as_str() == Some(store))?["storeName"].as_str()?;
            let price = dollars(&deal["price"])?;
            Some((price, Shop { name: name.chars().take(40).collect(), price: format!("${price:.2}"), url: deal_link(deal["dealID"].as_str()?)? }))
        })
        .collect();
    shops.sort_by(|a, b| a.0.total_cmp(&b.0));
    // Their record lags behind: a shop that is cheaper right now makes it wrong.
    let lowest = dollars(&ever["price"])
        .filter(|p| shops.first().is_none_or(|(now, _)| p < now))
        .zip(ever["date"].as_u64())
        .map(|(p, date)| (format!("${p:.2}"), date));
    (lowest, shops.into_iter().take(MAX_SHOPS).map(|(_, shop)| shop).collect())
}

/// Asked at most once an hour per game: CheapShark blocks who asks too often.
async fn elsewhere(appid: u64) -> Result<Elsewhere, String> {
    static KNOWN: Mutex<BTreeMap<u64, (Instant, Elsewhere)>> = Mutex::new(BTreeMap::new());
    if let Some((_, known)) = KNOWN.lock().map_err(err)?.get(&appid).filter(|(at, _)| at.elapsed() < Duration::from_secs(HOUR)) {
        return Ok(known.clone());
    }
    let found = cheapshark("games", &[("steamAppID", &appid.to_string())]).await?;
    let answer = match found[0]["gameID"].as_str() {
        Some(id) => compare(&cheapshark("games", &[("id", id)]).await?, &cheapshark_stores().await?),
        None => Elsewhere::default(),
    };
    KNOWN.lock().map_err(err)?.insert(appid, (Instant::now(), answer.clone()));
    Ok(answer)
}

#[tauri::command]
pub async fn market(app: AppHandle, id: String, lang: String, country: String) -> Result<Option<Market>, String> {
    let Some(appid) = info::appid(&app, &id).await? else { return Ok(None) };
    // Side by side, and one that does not answer leaves the others alone.
    let others = tauri::async_runtime::spawn(elsewhere(appid));
    let code = country_code(&country);
    let cost = tauri::async_runtime::spawn(async move { prices(&[appid], &code).await });
    let online = players(appid).await.ok();
    let cost = cost.await.map_err(err)?.unwrap_or_default().remove(&appid);
    let (lowest, shops) = others.await.map_err(err)?.unwrap_or_default();
    let now = now_secs();
    let history = change(&app, |all| {
        let entry = all.entry(appid).or_default();
        // Opening the page again and again must not pile up points.
        if let Some(count) = online.filter(|_| !entry.fresh(now)) {
            entry.add_players(now, count);
        }
        if let Some(p) = &cost {
            entry.add_price(now, p.cents, &p.currency);
        }
        entry.clone()
    })?;
    let show = |cents, p: &Price| money(cents, &p.currency, lang == "de");
    let (price, base, percent) = cost.map_or_else(Default::default, |p| (show(p.cents, &p), show(p.base, &p), p.percent));
    Ok(Some(Market { history, online, price, base, percent, lowest, shops }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keeps_every_hour_then_the_peak_of_a_day() {
        let mut h = History::default();
        let start = 20_000 * DAY;
        for hour in 0..24 * 10 {
            h.add_players(start + hour * HOUR, hour % 24);
        }
        // The last seven days in full, the days before with their highest value.
        assert_eq!(h.players.iter().filter(|(_, n)| *n == 23).count(), 10);
        assert_eq!(h.players.len(), 24 * 7 + 1 + 3);
        assert!(h.players.is_sorted() && h.fresh(start + 24 * 10 * HOUR - HOUR) && !h.fresh(start + 24 * 11 * HOUR));
    }

    #[test]
    fn peak_of_the_last_day_only() {
        let h = History { players: vec![(10, 900), (100, 5), (110, 7), (120, 6)], ..Default::default() };
        assert_eq!((h.peak(100), h.peak(500)), (Some(7), None));
    }

    #[test]
    fn notes_price_changes_only() {
        let mut h = History::default();
        for (at, cents, currency) in [(1, 5999, "EUR"), (2, 5999, "EUR"), (3, 1799, "EUR")] {
            h.add_price(at, cents, currency);
        }
        assert_eq!(h.prices, [(1, 5999), (3, 1799)]);
        h.add_price(4, 1999, "USD");
        assert_eq!(h.prices, [(4, 1999)]);
    }

    #[test]
    fn compares_shops() {
        let stores = json!([{ "storeID": "7", "storeName": "GOG" }, { "storeID": "1", "storeName": "Steam" }, { "storeID": "3", "storeName": "GreenManGaming" }]);
        let game = json!({ "cheapestPriceEver": { "price": "9.5", "date": 5 }, "deals": [
            { "storeID": "3", "dealID": "a%3D", "price": "20.00" }, { "storeID": "7", "dealID": "b", "price": "17.99" },
            { "storeID": "1", "dealID": "c", "price": "1.00" }, { "storeID": "7", "dealID": "x&y=/", "price": "0.10" }] });
        let (lowest, shops) = compare(&game, &stores);
        assert_eq!(lowest, Some(("$9.50".into(), 5)));
        assert_eq!(shops.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["GOG", "GreenManGaming"]);
        assert_eq!(shops[1].url, "https://www.cheapshark.com/redirect?dealID=a%3D");
        let old = json!({ "cheapestPriceEver": { "price": "18.00", "date": 5 }, "deals": game["deals"] });
        assert_eq!(compare(&old, &stores).0, None);
        assert!(price(&json!({ "success": true, "data": [] })).is_none());
    }

    #[test]
    #[ignore = "needs network"]
    fn asks_the_real_services() {
        tauri::async_runtime::block_on(async {
            assert!(players(1091500).await.unwrap() > 0);
            assert!(prices(&[1091500, 570], "DE").await.unwrap()[&1091500].cents > 0);
            assert!(!elsewhere(1091500).await.unwrap().1.is_empty());
        });
    }
}
