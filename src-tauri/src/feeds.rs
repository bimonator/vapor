//! Gaming news and offers from public feeds and shop APIs. Everything fetched is untrusted and leaves as plain text and https links.
use crate::art;
use crate::info::plain;
use crate::store::{err, now_secs};
use crate::web;
use reqwest::Url;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashSet;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const MAX_BODY: usize = 8 * 1024 * 1024;
const CACHE_TIME: Duration = Duration::from_secs(15 * 60);
const PER_SOURCE: usize = 25;
const PER_TOPIC: usize = 8;
const MAX_ARTICLES: usize = 200;
const MAX_OFFERS: usize = 60;
const EPIC: &str = "https://store.epicgames.com";

#[derive(Serialize, Clone, Default)]
pub struct Feed {
    articles: Vec<Article>,
    offers: Vec<Offer>,
    free: Vec<Offer>,
    failed: Vec<String>,
}

#[derive(Serialize, Clone)]
struct Article {
    source: &'static str,
    title: String,
    url: String,
    date: u64,
    text: String,
    image: Option<String>,
}

#[derive(Serialize, Clone)]
struct Offer {
    shop: String,
    title: String,
    url: String,
    image: Option<String>,
    price: String,
    base: String,
    percent: u64,
    /// Unix seconds, 0 = unknown.
    until: u64,
}

#[derive(Clone, Copy)]
enum Source {
    Rss(&'static str),
    /// A feed about one subject: few articles, so it does not push the others aside.
    Topic(&'static str),
    EpicBlog,
    Steam,
    Gog,
    CheapShark,
    EpicFree,
    GamerPower,
}

enum Part {
    Articles(Vec<Article>),
    Offers(Vec<Offer>),
    Free(Vec<Offer>),
}

/// Makers' own feeds, plus magazines only if they publicly rule out AI-written articles.
/// PC Gamer: Future's AI guidance forbids them. No such rule found on 22 Dec 2026 for GameStar, GamePro, PC Games, Eurogamer and Rock Paper Shotgun.
fn sources(de: bool) -> Vec<(&'static str, Source)> {
    use Source::*;
    let mut out = vec![
        ("Epic Games", EpicBlog),
        ("GOG", Rss("https://www.gog.com/frontpage/rss")),
        ("Steam", Steam),
        ("GOG", Gog),
        ("CheapShark", CheapShark),
        ("Epic Games", EpicFree),
        ("GamerPower", GamerPower),
        // Rockstar has no feed. Both magazines belong to Future, English only.
        ("GTA 6 (GamesRadar)", Topic("https://www.gamesradar.com/feeds/tag/grand-theft-auto-6")),
        ("GTA 6 (PC Gamer)", Topic("https://www.pcgamer.com/feeds/tag/grand-theft-auto")),
        ("GTA 6 (PlayStation)", Topic("https://blog.playstation.com/tag/grand-theft-auto-vi/feed/")),
        ("PlayStation (GamesRadar)", Topic("https://www.gamesradar.com/feeds/tag/ps5")),
    ];
    out.extend(if de {
        vec![
            ("Steam", Rss("https://store.steampowered.com/feeds/news/?l=german")),
            ("PlayStation", Rss("https://blog.de.playstation.com/feed/")),
            ("Nintendo", Rss("https://www.nintendo.com/de-de/news.xml")),
        ]
    } else {
        vec![
            ("Steam", Rss("https://store.steampowered.com/feeds/news/?l=english")),
            ("PlayStation", Rss("https://blog.playstation.com/feed/")),
            ("Nintendo", Rss("https://www.nintendo.com/en-gb/news.xml")),
            ("Xbox", Rss("https://news.xbox.com/en-us/feed/")),
            ("PC Gamer", Rss("https://www.pcgamer.com/rss/")),
        ]
    });
    out
}

/// The link as https, or None if it is anything but a web address.
fn https(link: &str) -> Option<String> {
    let mut url = Url::parse(link.trim()).ok()?;
    if url.scheme() == "http" {
        url.set_scheme("https").ok()?;
    }
    (url.scheme() == "https" && url.host_str().is_some()).then(|| url.into())
}

/// Unix time of "2026-12-23T16:00:00.000Z" or "2026-12-23 23:59:00", read as UTC.
fn unix(text: &str) -> Option<u64> {
    let mut parts = text.split(|c: char| !c.is_ascii_digit()).map(|p| p.parse::<u64>().ok());
    let mut next = || parts.next().flatten();
    let (y, m, d, h, min, s) = (next()?, next()?, next()?, next()?, next()?, next()?);
    if !(1970..=9999).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) || h > 23 || min > 59 || s > 60 {
        return None;
    }
    // Days since 1970, counting years from March so that the leap day comes last.
    let y = if m <= 2 { y - 1 } else { y };
    let days = y * 365 + y / 4 - y / 100 + y / 400 + (153 * ((m + 9) % 12) + 2) / 5 + d - 1 - 719_468;
    Some(days * 86_400 + h * 3600 + min * 60 + s)
}

fn teaser(source: &str) -> String {
    plain(source).split_whitespace().collect::<Vec<_>>().join(" ").chars().take(300).collect()
}

fn first_img(html: &str) -> Option<String> {
    html.split("<img").skip(1).find_map(|rest| {
        let tag = &rest[..rest.find('>')?];
        let value = tag.split_once(" src=")?.1;
        let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        https(&value[1..].split(quote).next()?.replace("&amp;", "&"))
    })
}

fn rss(source: &'static str, bytes: &[u8]) -> Result<Vec<Article>, String> {
    // GOG dates carry "EET", which the parser would silently read as UTC.
    let xml = String::from_utf8_lossy(bytes).replace(" EET</", " +0200</").replace(" EEST</", " +0300</");
    let feed = feed_rs::parser::parse(xml.as_bytes()).map_err(err)?;
    Ok(feed
        .entries
        .into_iter()
        .filter_map(|e| {
            let summary = e.summary.map(|t| t.content).unwrap_or_default();
            let content = e.content.and_then(|c| c.body).unwrap_or_default();
            let media = e.media.iter().flat_map(|m| {
                let files = m.content.iter().filter_map(|c| {
                    let kind = c.content_type.as_ref().map(|t| t.ty().as_str().to_string());
                    c.url.as_ref().filter(|_| kind.is_none_or(|k| k == "image")).map(|u| u.to_string())
                });
                files.chain(m.thumbnails.iter().map(|t| t.image.uri.clone()))
            });
            let image = media.filter_map(|u| https(&u)).next().or_else(|| first_img(&content)).or_else(|| first_img(&summary));
            Some(Article {
                source,
                title: teaser(&e.title?.content),
                url: https(&e.links.first()?.href)?,
                date: u64::try_from(e.published.or(e.updated)?.timestamp().as_second()).ok()?,
                text: teaser(if summary.trim().is_empty() { &content } else { &summary }),
                image,
            })
        })
        .collect())
}

fn epic_blog(list: &Value) -> Vec<Article> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| {
            let path = v["urlPattern"].as_str().filter(|p| p.starts_with('/'))?;
            Some(Article {
                source: "Epic Games",
                title: teaser(v["title"].as_str()?),
                url: https(&format!("{EPIC}{path}"))?,
                date: unix(v["date"].as_str()?)?,
                text: teaser(v["short"].as_str().or_else(|| v["content"].as_str()).unwrap_or_default()),
                image: v["_images_"][0].as_str().or_else(|| v["trendingImage"].as_str()).and_then(https),
            })
        })
        .collect()
}

/// Newest first, without duplicates and without entries dated in the future.
fn arrange(mut articles: Vec<Article>, now: u64) -> Vec<Article> {
    articles.retain(|a| !a.title.is_empty() && a.date > 0 && a.date <= now + 86_400);
    articles.sort_by_key(|a| std::cmp::Reverse(a.date));
    let (mut urls, mut titles) = (HashSet::new(), HashSet::new());
    articles.retain(|a| urls.insert(a.url.clone()) && titles.insert(art::normalize(&a.title)));
    articles
}

pub(crate) fn money(cents: u64, currency: &str, de: bool) -> String {
    let (whole, part) = (cents / 100, cents % 100);
    match currency {
        "EUR" if de => format!("{whole},{part:02} €"),
        "EUR" => format!("€{whole}.{part:02}"),
        _ => format!("{whole}.{part:02} {currency}"),
    }
}

fn steam_offers(data: &Value, de: bool) -> Vec<Offer> {
    let mut seen = HashSet::new();
    data["specials"]["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|v| v["discounted"].as_bool() == Some(true))
        .filter_map(|v| {
            let id = v["id"].as_u64().filter(|id| seen.insert(*id))?;
            let currency = v["currency"].as_str().filter(|c| c.len() == 3 && c.chars().all(|c| c.is_ascii_uppercase()))?;
            Some(Offer {
                shop: "Steam".into(),
                title: teaser(v["name"].as_str()?),
                url: format!("https://store.steampowered.com/app/{id}/"),
                image: v["large_capsule_image"].as_str().or_else(|| v["header_image"].as_str()).and_then(https),
                price: money(v["final_price"].as_u64()?, currency, de),
                base: v["original_price"].as_u64().map(|c| money(c, currency, de)).unwrap_or_default(),
                percent: v["discount_percent"].as_u64().unwrap_or(0),
                until: v["discount_expiration"].as_u64().unwrap_or(0),
            })
        })
        .collect()
}

fn gog_offers(data: &Value) -> Vec<Offer> {
    data["products"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| {
            let price = &v["price"];
            Some(Offer {
                shop: "GOG".into(),
                title: teaser(v["title"].as_str()?),
                url: https(v["storeLink"].as_str()?)?,
                image: v["coverHorizontal"].as_str().and_then(https),
                price: teaser(price["final"].as_str()?),
                base: teaser(price["base"].as_str().unwrap_or_default()),
                percent: price["discount"].as_str().and_then(|d| d.trim_matches(['-', '%']).parse().ok()).unwrap_or(0),
                until: 0,
            })
        })
        .collect()
}

/// CheapShark's link to an offer. The id is already percent encoded, so it must not be encoded again.
pub(crate) fn deal_link(id: &str) -> Option<String> {
    (!id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '%')).then(|| format!("https://www.cheapshark.com/redirect?dealID={id}"))
}

fn cheapshark_offers(deals: &Value, stores: &Value) -> Vec<Offer> {
    let dollars = |v: &Value| v.as_str().and_then(|p| p.parse::<f64>().ok()).map(|p| format!("${p:.2}"));
    deals
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| {
            // Steam, GOG and Epic are asked directly.
            let store = v["storeID"].as_str().filter(|s| !["1", "7", "25"].contains(s))?;
            let shop = stores.as_array()?.iter().find(|s| s["storeID"].as_str() == Some(store))?["storeName"].as_str()?;
            Some(Offer {
                shop: teaser(shop),
                title: teaser(v["title"].as_str()?),
                url: deal_link(v["dealID"].as_str()?)?,
                image: v["thumb"].as_str().and_then(https),
                price: dollars(&v["salePrice"])?,
                base: dollars(&v["normalPrice"]).unwrap_or_default(),
                percent: v["savings"].as_str().and_then(|s| s.parse::<f64>().ok()).map_or(0, |s| s.round() as u64),
                until: 0,
            })
        })
        .collect()
}

fn free_label(de: bool) -> String {
    if de { "Gratis" } else { "Free" }.into()
}

fn epic_free(data: &Value, de: bool, now: u64) -> Vec<Offer> {
    let locale = if de { "de" } else { "en-US" };
    data["data"]["Catalog"]["searchStore"]["elements"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| {
            let until = v["promotions"]["promotionalOffers"]
                .as_array()?
                .iter()
                .flat_map(|group| group["promotionalOffers"].as_array().into_iter().flatten())
                .filter(|o| o["discountSetting"]["discountPercentage"].as_u64() == Some(0))
                .find_map(|o| {
                    let start = unix(o["startDate"].as_str()?)?;
                    let end = unix(o["endDate"].as_str()?)?;
                    (start <= now && now < end).then_some(end)
                })?;
            let slug = [&v["catalogNs"]["mappings"][0]["pageSlug"], &v["offerMappings"][0]["pageSlug"], &v["productSlug"]]
                .into_iter()
                .filter_map(Value::as_str)
                .find(|s| !s.is_empty() && !s.contains("..") && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_/".contains(c)));
            let images = v["keyImages"].as_array();
            let image = images.and_then(|i| i.iter().find(|i| i["type"] == "OfferImageWide").or_else(|| i.first()));
            Some(Offer {
                shop: "Epic Games".into(),
                title: teaser(v["title"].as_str()?),
                url: slug.map_or_else(|| format!("{EPIC}/{locale}/free-games"), |s| format!("{EPIC}/{locale}/p/{s}")),
                image: image.and_then(|i| i["url"].as_str()).and_then(https),
                price: free_label(de),
                base: teaser(v["price"]["totalPrice"]["fmtPrice"]["originalPrice"].as_str().unwrap_or_default()),
                percent: 100,
                until,
            })
        })
        .collect()
}

/// (offer, runs on Epic)
fn gamerpower(data: &Value, de: bool) -> Vec<(Offer, bool)> {
    data.as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| {
            let title = v["title"].as_str()?;
            let offer = Offer {
                shop: "GamerPower".into(),
                title: teaser(title.strip_suffix(" Giveaway").unwrap_or(title)),
                url: https(v["open_giveaway_url"].as_str()?)?,
                image: v["image"].as_str().and_then(https),
                price: free_label(de),
                base: v["worth"].as_str().filter(|w| *w != "N/A").map(teaser).unwrap_or_default(),
                percent: 100,
                until: v["end_date"].as_str().and_then(unix).unwrap_or(0),
            };
            Some((offer, v["platforms"].as_str().is_some_and(|p| p.contains("Epic"))))
        })
        .collect()
}

/// One offer of every shop in turn.
fn interleave(offers: Vec<Offer>) -> Vec<Offer> {
    let mut shops: Vec<(String, std::collections::VecDeque<Offer>)> = Vec::new();
    for offer in offers {
        match shops.iter_mut().find(|(name, _)| *name == offer.shop) {
            Some((_, list)) => list.push_back(offer),
            None => shops.push((offer.shop.clone(), [offer].into())),
        }
    }
    let mut out = Vec::new();
    while out.len() < MAX_OFFERS && shops.iter().any(|(_, list)| !list.is_empty()) {
        out.extend(shops.iter_mut().filter_map(|(_, list)| list.pop_front()));
    }
    out.truncate(MAX_OFFERS);
    out
}

async fn get(url: &str) -> Result<Vec<u8>, String> {
    art::download(url, MAX_BODY).await
}

async fn json(url: Url) -> Result<Value, String> {
    serde_json::from_slice(&get(url.as_str()).await?).map_err(err)
}

/// CheapShark blocks an address that asks too often, and asking on prolongs it. So Vapor then leaves it alone for a while.
static BLOCKED: Mutex<Option<Instant>> = Mutex::new(None);
const PAUSE: Duration = Duration::from_secs(15 * 60);

pub(crate) async fn cheapshark(path: &str, query: &[(&str, &str)]) -> Result<Value, String> {
    if BLOCKED.lock().map_err(err)?.is_some_and(|at| at.elapsed() < PAUSE) {
        return Err("CheapShark macht gerade Pause".into());
    }
    let mut url = art::url("https://www.cheapshark.com", &["api", "1.0", path])?;
    if !query.is_empty() {
        url.query_pairs_mut().extend_pairs(query);
    }
    let answer = json(url).await;
    if answer.as_ref().is_err_and(|e| e.contains("429")) {
        *BLOCKED.lock().map_err(err)? = Some(Instant::now());
    }
    answer
}

/// The names of the shops. They hardly ever change, so once per start is enough.
pub(crate) async fn cheapshark_stores() -> Result<Value, String> {
    static STORES: Mutex<Option<Value>> = Mutex::new(None);
    if let Some(known) = STORES.lock().map_err(err)?.clone() {
        return Ok(known);
    }
    let stores = cheapshark("stores", &[]).await?;
    *STORES.lock().map_err(err)? = Some(stores.clone());
    Ok(stores)
}

/// Gamerpower's entries come back as `Free`, the Epic duplicates are marked by their platform.
async fn fetch(source: Source, de: bool, country: String) -> Result<(Part, Vec<Offer>), String> {
    let locale = if de { "de" } else { "en-US" };
    let part = match source {
        Source::Rss(url) | Source::Topic(url) => Part::Articles(rss("", &get(url).await?)?),
        Source::EpicBlog => {
            let url = art::url("https://store-content.ak.epicgames.com", &["api", locale, "content", "blog"])?;
            Part::Articles(epic_blog(&json(url).await?))
        }
        Source::Steam => {
            let mut url = art::url("https://store.steampowered.com", &["api", "featuredcategories"])?;
            url.query_pairs_mut().append_pair("cc", &country).append_pair("l", if de { "german" } else { "english" });
            Part::Offers(steam_offers(&json(url).await?, de))
        }
        Source::Gog => {
            let mut url = art::url("https://catalog.gog.com", &["v1", "catalog"])?;
            let currency = match country.as_str() {
                "US" => "USD",
                "GB" => "GBP",
                _ => "EUR",
            };
            url.query_pairs_mut()
                .append_pair("limit", "20")
                .append_pair("order", "desc:trending")
                .append_pair("discounted", "eq:true")
                .append_pair("countryCode", &country)
                .append_pair("locale", if de { "de-DE" } else { "en-US" })
                .append_pair("currencyCode", currency);
            Part::Offers(gog_offers(&json(url).await?))
        }
        Source::CheapShark => {
            let deals = cheapshark("deals", &[("pageSize", "30"), ("onSale", "1")]).await?;
            Part::Offers(cheapshark_offers(&deals, &cheapshark_stores().await?))
        }
        Source::EpicFree => {
            let mut url = art::url("https://store-site-backend-static.ak.epicgames.com", &["freeGamesPromotions"])?;
            url.query_pairs_mut().append_pair("locale", locale).append_pair("country", &country).append_pair("allowCountries", &country);
            Part::Free(epic_free(&json(url).await?, de, now_secs()))
        }
        Source::GamerPower => {
            let mut url = art::url("https://www.gamerpower.com", &["api", "giveaways"])?;
            url.query_pairs_mut().append_pair("platform", "pc").append_pair("type", "game");
            let (epic, rest): (Vec<_>, Vec<_>) = gamerpower(&json(url).await?, de).into_iter().partition(|(_, epic)| *epic);
            let bare = |list: Vec<(Offer, bool)>| list.into_iter().map(|(o, _)| o).collect();
            return Ok((Part::Free(bare(rest)), bare(epic)));
        }
    };
    Ok((part, Vec::new()))
}

async fn load(de: bool, country: &str) -> Result<Feed, String> {
    let tasks: Vec<_> = sources(de)
        .into_iter()
        .map(|(name, source)| (name, source, tauri::async_runtime::spawn(fetch(source, de, country.to_string()))))
        .collect();
    let (mut feed, mut on_epic, mut epic_answered, mut answered) = (Feed::default(), Vec::new(), false, false);
    let mut articles = Vec::new();
    for (name, source, task) in tasks {
        let Ok((part, epic)) = task.await.map_err(err).and_then(|r| r) else {
            if !feed.failed.iter().any(|f| f == name) {
                feed.failed.push(name.into());
            }
            continue;
        };
        answered = true;
        epic_answered |= matches!(source, Source::EpicFree);
        on_epic.extend(epic);
        match part {
            Part::Articles(mut list) => {
                list.iter_mut().for_each(|a| a.source = name);
                let mut list = arrange(list, now_secs());
                list.truncate(if matches!(source, Source::Topic(_)) { PER_TOPIC } else { PER_SOURCE });
                articles.extend(list);
            }
            Part::Offers(list) => feed.offers.extend(list),
            Part::Free(list) => feed.free.extend(list),
        }
    }
    if !answered {
        return Err("Keine Verbindung zu den Nachrichtenquellen".into());
    }
    if !epic_answered {
        feed.free.extend(on_epic);
    }
    feed.articles = arrange(articles, now_secs());
    feed.articles.truncate(MAX_ARTICLES);
    feed.offers = interleave(feed.offers);
    Ok(feed)
}

pub(crate) fn country_code(country: &str) -> String {
    let valid = country.len() == 2 && country.chars().all(|c| c.is_ascii_alphabetic());
    if valid { country.to_ascii_uppercase() } else { "DE".into() }
}

/// Key (German, country), when it was fetched, the result.
static CACHE: Mutex<Vec<((bool, String), Instant, Feed)>> = Mutex::new(Vec::new());

#[tauri::command]
pub async fn feed(lang: String, country: String, fresh: bool) -> Result<Feed, String> {
    let key = (lang == "de", country_code(&country));
    if !fresh
        && let Some((_, _, feed)) = CACHE.lock().map_err(err)?.iter().find(|(k, at, _)| *k == key && at.elapsed() < CACHE_TIME)
    {
        return Ok(feed.clone());
    }
    let feed = load(key.0, &key.1).await?;
    let mut cache = CACHE.lock().map_err(err)?;
    cache.retain(|(k, at, _)| *k != key && at.elapsed() < CACHE_TIME);
    cache.push((key, Instant::now(), feed.clone()));
    Ok(feed)
}

#[tauri::command]
pub fn open_article(url: String) -> Result<(), String> {
    let url = Url::parse(&url).map_err(err)?;
    if url.scheme() != "https" {
        return Err("Link nicht erlaubt".into());
    }
    web::browser(&url);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_rss() {
        let xml = r#"<?xml version="1.0"?><rss version="2.0" xmlns:media="http://search.yahoo.com/mrss/"><channel><title>t</title>
            <item><title><![CDATA[Eins &amp; zwei]]></title><link>http://www.gog.com/news/a</link>
              <pubDate>Mon, 21 Dec 2026 04:45:11 EET</pubDate>
              <description><![CDATA[<p>Hallo <b>Welt</b>&#8230;</p><img align="left" src="https://x.example/i.jpg?a=1&amp;b=2"/>]]></description></item>
            <item><title>Zwei</title><link>https://x.example/b</link><pubDate>Tue, 22 Dec 2026 10:00:00 GMT</pubDate>
              <enclosure url="http://x.example/e.jpg" type="image/jpeg" length="0"/></item>
            <item><title>Video</title><link>https://x.example/c</link><pubDate>Tue, 22 Dec 2026 10:00:00 +0100</pubDate>
              <media:content url="https://x.example/v.mp4" type="video/mp4"/></item>
            <item><title>Böse</title><link>javascript:alert(1)</link><pubDate>Tue, 22 Dec 2026 10:00:00 GMT</pubDate></item>
            </channel></rss>"#;
        let list = rss("x", xml.as_bytes()).unwrap();
        assert_eq!(list.len(), 3);
        assert_eq!((list[0].title.as_str(), list[0].url.as_str()), ("Eins & zwei", "https://www.gog.com/news/a"));
        assert_eq!((list[0].text.as_str(), list[0].date), ("Hallo Welt…", unix("2026-12-21T02:45:11Z").unwrap()));
        assert_eq!(list[0].image.as_deref(), Some("https://x.example/i.jpg?a=1&b=2"));
        assert_eq!(list[1].image.as_deref(), Some("https://x.example/e.jpg"));
        assert_eq!(list[2].image, None);
        // Future entries go.
        assert!(arrange(list, unix("2026-12-01T00:00:00Z").unwrap()).is_empty());
    }

    #[test]
    fn formats_prices_dates_and_countries() {
        assert_eq!(money(3899, "EUR", true), "38,99 €");
        assert_eq!(money(3805, "EUR", false), "€38.05");
        assert_eq!(money(3899, "USD", true), "38.99 USD");
        assert_eq!(unix("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(unix("2026-12-23 23:59:00"), Some(1_798_070_340));
        assert_eq!(unix("N/A"), None);
        assert_eq!(country_code("at"), "AT");
        for bad in ["", "D", "DEU", "1a", "d&"] {
            assert_eq!(country_code(bad), "DE");
        }
    }

    #[test]
    fn shows_only_active_free_games() {
        let offer = |start: &str, end: &str, percent: u64| serde_json::json!([{ "promotionalOffers": [
            { "startDate": start, "endDate": end, "discountSetting": { "discountPercentage": percent } }] }]);
        let (from, to) = ("2026-12-22T16:00:00.000Z", "2026-12-23T16:00:00.000Z");
        let data = serde_json::json!({ "data": { "Catalog": { "searchStore": { "elements": [
            { "title": "Jetzt", "productSlug": "jetzt", "offerMappings": [], "promotions": { "promotionalOffers": offer(from, to, 0) } },
            { "title": "Ohne Slug", "productSlug": "[]", "promotions": { "promotionalOffers": offer(from, to, 0) } },
            { "title": "Rabatt", "promotions": { "promotionalOffers": offer(from, to, 50) } },
            { "title": "Bald", "promotions": { "promotionalOffers": [], "upcomingPromotionalOffers": offer(to, to, 0) } },
            { "title": "Nie", "promotions": null },
        ] } } } });
        let free = epic_free(&data, true, unix("2026-12-22T20:00:00Z").unwrap());
        assert_eq!(free.len(), 2);
        assert_eq!(free[0].url, "https://store.epicgames.com/de/p/jetzt");
        assert_eq!(free[1].url, "https://store.epicgames.com/de/free-games");
        assert_eq!(free[0].until, unix(to).unwrap());
    }

    fn live(lang: &str) {
        let feed = tauri::async_runtime::block_on(feed(lang.into(), "DE".into(), true)).unwrap();
        let mut per = std::collections::BTreeMap::<&str, (usize, usize)>::new();
        for a in &feed.articles {
            let n = per.entry(a.source).or_default();
            n.0 += 1;
            n.1 += usize::from(a.image.is_some());
        }
        let mut shops = std::collections::BTreeMap::<&str, usize>::new();
        feed.offers.iter().chain(&feed.free).for_each(|o| *shops.entry(&o.shop).or_default() += 1);
        println!("{lang}: {} articles, {} offers, {} free, failed {:?}", feed.articles.len(), feed.offers.len(), feed.free.len(), feed.failed);
        println!("articles (all, with image) {per:?}\nshops {shops:?}");
        assert!(!feed.articles.is_empty() && !feed.offers.is_empty() && feed.failed.is_empty());
    }

    #[test]
    #[ignore = "needs network"]
    fn loads_german_feed() {
        live("de");
    }

    #[test]
    #[ignore = "needs network"]
    fn loads_english_feed() {
        live("en");
    }
}
