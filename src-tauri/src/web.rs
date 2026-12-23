//! Steam's pages, PCGamingWiki and Reddit in a second webview below the navigation bar.
//! The pages are remote content: capabilities/default.json covers only "main", so they reach no command.
use crate::open_uri;
use crate::store::err;
use std::sync::Mutex;
use std::time::Instant;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL, ICoreWebView2_19,
};
use windows_core::Interface;
use tauri::webview::{NewWindowResponse, PageLoadEvent, WebviewBuilder};
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, Url, Webview, WebviewUrl};

const WEB: &str = "web";
/// Where the opened address ended up after redirects. Going back from there leaves the webview.
static LANDED: Mutex<Option<Url>> = Mutex::new(None);

/// While nobody uses the window, the webview gives back all memory it can do without.
#[tauri::command]
pub fn thrifty(app: AppHandle, on: bool) {
    let level = if on { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL };
    let Some(view) = app.get_webview("main") else { return };
    // Older WebView2 versions cannot do this, then everything stays as it is.
    let _ = view.with_webview(move |view| unsafe {
        let _ = view.controller().CoreWebView2().and_then(|v| v.cast::<ICoreWebView2_19>()).and_then(|v| v.SetMemoryUsageTargetLevel(level));
    });
}

/// Pages that stay inside the launcher. Everything else (checkout included) goes to the browser.
fn inside(url: &Url) -> bool {
    url.scheme() == "https"
        && matches!(
            url.host_str(),
            Some(
                "store.steampowered.com" | "steamcommunity.com" | "help.steampowered.com" | "login.steampowered.com"
                    | "www.pcgamingwiki.com" | "www.reddit.com"
            )
        )
}

pub fn browser(url: &Url) {
    // Only https ever leaves: a page must not start steam:, file: or other protocol handlers.
    if url.scheme() == "https" {
        let _ = open_uri(url.as_str()).spawn();
    }
}

fn web(app: &AppHandle) -> Result<Webview, String> {
    app.get_webview(WEB).ok_or_else(|| "Keine Seite offen".into())
}

/// A link of the page that leads out. At most one per second, so a page cannot flood the browser with tabs.
fn outside(url: &Url) {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    if let Ok(mut last) = LAST.lock()
        && last.is_none_or(|at| at.elapsed().as_secs() >= 1)
    {
        *last = Some(Instant::now());
        browser(url);
    }
}

/// rect is [x, y, width, height] of the page area in CSS pixels.
fn place(view: &Webview, [x, y, w, h]: [f64; 4]) -> Result<(), String> {
    view.set_position(LogicalPosition::new(x, y)).map_err(err)?;
    view.set_size(LogicalSize::new(w, h)).map_err(err)
}

// async: creating a webview from a synchronous command deadlocks on Windows.
#[tauri::command]
pub async fn web_open(app: AppHandle, url: String, rect: [f64; 4]) -> Result<(), String> {
    let url = Url::parse(&url).map_err(err)?;
    if !inside(&url) {
        return Err("Link nicht erlaubt".into());
    }
    *LANDED.lock().map_err(err)? = None;
    if let Ok(view) = web(&app) {
        view.navigate(url).map_err(err)?;
        place(&view, rect)?;
        return view.show().map_err(err);
    }
    let handle = app.clone();
    let builder = WebviewBuilder::new(WEB, WebviewUrl::External(url))
        .on_navigation(|url| {
            let stay = inside(url) || url.as_str() == "about:blank";
            if !stay {
                outside(url);
            }
            stay
        })
        .on_new_window(move |url, _| {
            if inside(&url) {
                let handle = handle.clone();
                tauri::async_runtime::spawn(async move { web(&handle).map(|v| v.navigate(url)) });
            } else {
                outside(&url);
            }
            NewWindowResponse::Deny
        })
        .on_download(|_, _| false)
        .on_page_load(|_, page| {
            if let (PageLoadEvent::Finished, Ok(mut landed)) = (page.event(), LANDED.lock()) {
                landed.get_or_insert_with(|| page.url().clone());
            }
        });
    let window = app.get_window("main").ok_or("Kein Fenster")?;
    let [x, y, w, h] = rect;
    window.add_child(builder, LogicalPosition::new(x, y), LogicalSize::new(w, h)).map_err(err)?;
    Ok(())
}

#[tauri::command]
pub fn web_bounds(app: AppHandle, rect: [f64; 4]) -> Result<(), String> {
    place(&web(&app)?, rect)
}

/// The webview lies above the launcher, so it steps aside while a menu is open.
#[tauri::command]
pub fn web_visible(app: AppHandle, on: bool) -> Result<(), String> {
    let view = web(&app)?;
    if on { view.show() } else { view.hide() }.map_err(err)
}

/// Closing also stops videos and sound of the page. The Steam login stays in the profile.
#[tauri::command]
pub fn web_close(app: AppHandle) -> Result<(), String> {
    web(&app).map_or(Ok(()), |view| view.close().map_err(err))
}

/// false on the first page: then the launcher goes back itself.
#[tauri::command]
pub fn web_back(app: AppHandle) -> Result<bool, String> {
    let view = web(&app)?;
    let here = view.url().map_err(err)?;
    if LANDED.lock().map_err(err)?.as_ref().is_none_or(|landed| *landed == here) {
        return Ok(false);
    }
    view.eval("history.back()").map_err(err)?;
    Ok(true)
}

#[tauri::command]
pub fn web_forward(app: AppHandle) -> Result<(), String> {
    web(&app)?.eval("history.forward()").map_err(err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_pages_stay_inside() {
        let inside = |u: &str| inside(&Url::parse(u).unwrap());
        assert!(inside("https://steamcommunity.com/app/620/guides/"));
        assert!(inside("https://www.pcgamingwiki.com/api/appid.php?appid=620"));
        assert!(!inside("https://store.steampowered.com.evil.example/x"));
        assert!(!inside("https://steamcommunity.com@evil.example/"));
        assert!(!inside("http://store.steampowered.com/"));
        assert!(!inside("file:///C:/Windows/System32/calc.exe"));
    }
}
