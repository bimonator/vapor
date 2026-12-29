//! Screenshots: F12 while a game of the library is in front (Steam keeps its own). The pictures go to Pictures\Vapor\<game>,
//! with small copies in "thumbnails", laid out like Steam's. Nothing goes into the game: the picture is taken from the screen.
use crate::running::{belongs, program};
use crate::store::{self, Game};
use image::{RgbImage, codecs::jpeg::JpegEncoder, imageops};
use serde::Serialize;
use std::fs;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::Interface;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_F12};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Text of the message in the language of the page: (saved, failed).
static WORDS: Mutex<Option<(String, String)>> = Mutex::new(None);

#[tauri::command]
pub fn shot_words(saved: String, failed: String) {
    if let Ok(mut words) = WORDS.lock() {
        *words = Some((saved, failed));
    }
}

/// A game name as a folder name: it comes from shops and from the user, so it must not lead anywhere else.
fn safe_name(name: &str) -> String {
    let kept: String = name.chars().filter(|c| !c.is_control() && !r#"<>:"/\|?*"#.contains(*c)).take(80).collect();
    let kept = kept.trim_matches(|c: char| c == '.' || c.is_whitespace());
    let stem = kept.split('.').next().unwrap_or_default().trim().to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.ends_with(|c: char| c.is_ascii_digit()));
    match kept {
        "" => "Spiel".into(),
        _ if device => format!("_{kept}"),
        _ => kept.into(),
    }
}

/// Where the pictures of a game lie. shortcut: a renamed game starts a new folder, the old one stays where it is.
fn folders(app: &AppHandle, game: &Game) -> Result<Vec<PathBuf>, String> {
    if let Some(steam_id) = game.steam_id.filter(|_| game.source == "steam") {
        let users = fs::read_dir(crate::steam::root()?.join("userdata")).map_err(|e| e.to_string())?;
        return Ok(users.flatten().map(|u| u.path().join("760").join("remote").join(steam_id.to_string()).join("screenshots")).collect());
    }
    let pictures = app.path().picture_dir().map_err(|e| e.to_string())?;
    Ok(vec![pictures.join("Vapor").join(safe_name(&game.name))])
}

#[derive(Serialize)]
pub struct Shot {
    full: String,
    thumb: String,
    /// Seconds since 1970.
    taken: u64,
}

fn list(dirs: &[PathBuf]) -> Vec<Shot> {
    let mut shots: Vec<Shot> = dirs
        .iter()
        .flat_map(|dir| {
            fs::read_dir(dir).into_iter().flatten().flatten().filter_map(move |file| {
                let path = file.path();
                let ext = path.extension()?.to_str()?.to_ascii_lowercase();
                let meta = file.metadata().ok().filter(|m| m.is_file() && ["jpg", "jpeg", "png"].contains(&ext.as_str()))?;
                let small = dir.join("thumbnails").join(file.file_name());
                let taken = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
                let full = path.to_string_lossy().into_owned();
                let thumb = if small.is_file() { small.to_string_lossy().into_owned() } else { full.clone() };
                Some(Shot { full, thumb, taken })
            })
        })
        .collect();
    shots.sort_by(|a, b| b.taken.cmp(&a.taken).then_with(|| b.full.cmp(&a.full)));
    shots.truncate(60);
    shots
}

/// Takes an id, not a path. Lets the page load pictures from these folders only.
#[tauri::command(async)]
pub fn shots(app: AppHandle, id: String) -> Result<Vec<Shot>, String> {
    let dirs = folders(&app, &store::game(&app, &id)?)?;
    let shots = list(&dirs);
    for dir in dirs.iter().filter(|d| d.is_dir()) {
        app.asset_protocol_scope().allow_directory(dir, true).map_err(|e| e.to_string())?;
    }
    Ok(shots)
}

#[tauri::command]
pub fn shots_open(app: AppHandle, id: String) -> Result<(), String> {
    let dirs = folders(&app, &store::game(&app, &id)?)?;
    let dir = dirs.iter().find(|d| d.is_dir()).ok_or("Noch keine Screenshots")?;
    crate::library::explore(dir)
}

// ---- the key

pub fn front() -> (HWND, u32) {
    let mut pid = 0;
    // SAFETY: a window that is gone gives 0.
    unsafe {
        let window = GetForegroundWindow();
        GetWindowThreadProcessId(window, &mut pid);
        (window, pid)
    }
}

/// The game the program belongs to, unless Steam takes its pictures itself.
fn game_of(app: &AppHandle, exe: &str) -> Option<String> {
    let games = store::games(app).ok()?.into_iter().filter(|g| g.source != "steam" && !g.hidden).collect();
    let emulators = crate::emulators::playing(app);
    crate::with_targets(games)
        .into_iter()
        .find(|g| if g.source == "emulator" { belongs(g, exe, &emulators) } else { crate::runs(g, exe) })
        .map(|g| g.id)
}

/// Is the key down, and was it pressed since the last look?
fn f12() -> (bool, bool) {
    // SAFETY: no pointers.
    let state = unsafe { GetAsyncKeyState(VK_F12 as i32) };
    (state < 0, state & 1 != 0)
}

/// F12 is only looked at while a game is in front. Not RegisterHotKey: Windows keeps the bare F12 for debuggers,
/// registering it fails with "already registered". Asking also leaves the key to the game.
/// shortcut: a game that runs as administrator hides its keys from Vapor, that needs a helper with the same rights.
fn listen(app: AppHandle) {
    let (mut seen, mut game, mut down) = (0, None::<String>, false);
    loop {
        std::thread::sleep(Duration::from_millis(if game.is_some() { 30 } else { 500 }));
        let (window, pid) = front();
        if pid != seen {
            seen = pid;
            game = program(pid).and_then(|exe| game_of(&app, &exe));
            down = f12().0; // also forgets a press from before the game was in front
            continue;
        }
        let Some(id) = &game else { continue };
        let (held, pressed) = f12();
        if !down && (held || pressed) {
            take(&app, id.clone(), window);
        }
        down = held;
    }
}

pub fn start(app: AppHandle) {
    std::thread::spawn(move || listen(app));
}

// ---- the picture

/// The screen under the window, cut to what the window shows. DXGI also sees games in exclusive fullscreen.
fn grab(window: HWND) -> Result<RgbImage, Box<dyn std::error::Error>> {
    let mut client = RECT::default();
    let mut corner = POINT::default();
    // SAFETY: both are written to, nothing else.
    let monitor = unsafe {
        GetClientRect(window, &mut client);
        ClientToScreen(window, &mut corner);
        MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST)
    };
    // SAFETY: COM calls of one duplication, all on this thread. The mapped memory is read before Unmap.
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
        for a in 0.. {
            let adapter = factory.EnumAdapters1(a)?; // ends with an error when no screen matched
            let mut o = 0;
            while let Ok(output) = adapter.EnumOutputs(o) {
                o += 1;
                let screen = output.GetDesc()?;
                if screen.Monitor.0 != monitor {
                    continue;
                }
                let (mut device, mut context) = (None, None);
                D3D11CreateDevice(&adapter, D3D_DRIVER_TYPE_UNKNOWN, HMODULE::default(), Default::default(), None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context))?;
                let (device, context) = (device.ok_or("kein Gerät")?, context.ok_or("kein Gerät")?);
                let duplication = output.cast::<IDXGIOutput1>()?.DuplicateOutput(&device)?;
                let mut frame = None;
                for _ in 0..10 {
                    let (mut info, mut resource) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
                    if duplication.AcquireNextFrame(100, &mut info, &mut resource).is_err() {
                        continue;
                    }
                    // Without a present time only the pointer moved, the picture is still empty.
                    if info.LastPresentTime != 0 {
                        frame = resource;
                        break;
                    }
                    duplication.ReleaseFrame()?;
                }
                let frame: ID3D11Texture2D = frame.ok_or("kein Bild")?.cast()?;
                let mut desc = D3D11_TEXTURE2D_DESC::default();
                frame.GetDesc(&mut desc);
                (desc.Usage, desc.BindFlags, desc.MiscFlags, desc.CPUAccessFlags) = (D3D11_USAGE_STAGING, 0, 0, D3D11_CPU_ACCESS_READ.0 as u32);
                let mut copy = None;
                device.CreateTexture2D(&desc, None, Some(&mut copy))?;
                let copy = copy.ok_or("keine Kopie")?;
                context.CopyResource(&copy, &frame);
                // shortcut: rotated screens come out sideways, turn by screen.Rotation when somebody has one.
                let at = screen.DesktopCoordinates;
                let left = (corner.x - at.left).clamp(0, desc.Width as i32) as u32;
                let top = (corner.y - at.top).clamp(0, desc.Height as i32) as u32;
                let width = (client.right.max(0) as u32).min(desc.Width - left);
                let height = (client.bottom.max(0) as u32).min(desc.Height - top);
                if width == 0 || height == 0 {
                    return Err("Fenster ist leer".into());
                }
                let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
                context.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
                let mut pixels = Vec::with_capacity((width * height * 3) as usize);
                for y in top..top + height {
                    let row = (mapped.pData as *const u8).add((y * mapped.RowPitch + left * 4) as usize);
                    for p in std::slice::from_raw_parts(row, (width * 4) as usize).as_chunks::<4>().0 {
                        pixels.extend_from_slice(&[p[2], p[1], p[0]]);
                    }
                }
                context.Unmap(&copy, 0);
                duplication.ReleaseFrame()?;
                return Ok(RgbImage::from_raw(width, height, pixels).ok_or("Bildgröße")?);
            }
        }
        Err("kein Bildschirm".into())
    }
}

fn jpeg(path: &Path, picture: &RgbImage, quality: u8) -> Result<(), Box<dyn std::error::Error>> {
    let mut out = BufWriter::new(fs::File::create_new(path)?);
    JpegEncoder::new_with_quality(&mut out, quality).encode_image(picture)?;
    std::io::Write::flush(&mut out)?;
    Ok(())
}

fn save(dir: &Path, name: &str, picture: &RgbImage) -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all(dir.join("thumbnails"))?;
    jpeg(&dir.join(name), picture, 94)?;
    let height = (480 * picture.height() / picture.width()).max(1);
    let _ = jpeg(&dir.join("thumbnails").join(name), &imageops::thumbnail(picture, 480, height), 85); // without it the whole one is shown
    Ok(())
}

fn take(app: &AppHandle, id: String, window: HWND) {
    let Ok(game) = store::game(app, &id) else { return };
    let picture = grab(window).map_err(|e| e.to_string());
    let mut t = windows_sys::Win32::Foundation::SYSTEMTIME::default();
    // SAFETY: only written to.
    unsafe { GetLocalTime(&mut t) };
    let name = format!("{:04}-{:02}-{:02}_{:02}-{:02}-{:02}-{:03}.jpg", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds);
    // The window is only needed for the place of the message.
    let window = window as isize;
    let app = app.clone();
    std::thread::spawn(move || {
        let done = picture.and_then(|p| {
            let dirs = folders(&app, &game)?;
            save(dirs.first().ok_or("kein Ordner")?, &name, &p).map_err(|e| e.to_string())?;
            Ok(preview(&p))
        });
        let words = WORDS.lock().ok().and_then(|w| w.clone());
        let (saved, failed) = words.unwrap_or_else(|| ("Screenshot gespeichert".into(), "Screenshot fehlgeschlagen".into()));
        let ok = done.is_ok();
        if ok {
            let _ = app.emit("shots-changed", &game.id);
        }
        toast(window as HWND, if ok { &saved } else { &failed }, &game.name, done.ok());
    });
}

// ---- the message at the bottom right

struct Toast {
    title: Vec<u16>,
    game: Vec<u16>,
    /// What was pictured, None if it failed.
    picture: Option<Preview>,
}

/// Pixels as GDI wants them: blue, green, red and one unused.
struct Preview {
    width: i32,
    height: i32,
    pixels: Vec<u8>,
}

/// Fits into 224 x 128, twice the size shown at 100 %.
fn preview(picture: &RgbImage) -> Preview {
    let scale = (224.0 / picture.width() as f32).min(128.0 / picture.height() as f32).min(1.0);
    let size = |v: u32| ((v as f32 * scale) as u32).max(1);
    let small = imageops::thumbnail(picture, size(picture.width()), size(picture.height()));
    let pixels = small.pixels().flat_map(|p| [p[2], p[1], p[0], 0]).collect();
    Preview { width: small.width() as i32, height: small.height() as i32, pixels }
}

pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    r as u32 | (g as u32) << 8 | (b as u32) << 16
}

unsafe extern "system" fn paint(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: the pointer in the window is the Toast that lives as long as the window's loop.
    unsafe {
        match message {
            WM_PAINT => {
                let toast = &*(GetWindowLongPtrW(window, GWLP_USERDATA) as *const Toast);
                let dpi = GetDpiForWindow(window) as i32;
                let px = |v: i32| v * dpi / 96;
                let mut sheet = PAINTSTRUCT::default();
                let dc = BeginPaint(window, &mut sheet);
                let mut all = RECT::default();
                GetClientRect(window, &mut all);
                let fill = |area: &RECT, color| {
                    let brush = CreateSolidBrush(color);
                    FillRect(dc, area, brush);
                    DeleteObject(brush);
                };
                fill(&all, rgb(0x1b, 0x1e, 0x25));
                fill(&RECT { right: px(4), ..all }, if toast.picture.is_some() { rgb(0x7f, 0xbf, 0x7a) } else { rgb(0xd0, 0x45, 0x4a) });
                let mut text_left = px(18);
                if let Some(p) = &toast.picture {
                    // Into a box of 112 x 64, keeping its shape.
                    let (mut width, mut height) = (px(112), px(112) * p.height / p.width);
                    if height > px(64) {
                        (width, height) = (px(64) * p.width / p.height, px(64));
                    }
                    let head = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: p.width, biHeight: -p.height, biPlanes: 1, biBitCount: 32, ..Default::default() };
                    let info = BITMAPINFO { bmiHeader: head, ..Default::default() };
                    SetStretchBltMode(dc, HALFTONE);
                    StretchDIBits(dc, px(14) + (px(112) - width) / 2, (all.bottom - height) / 2, width, height, 0, 0, p.width, p.height, p.pixels.as_ptr().cast(), &info, DIB_RGB_COLORS, SRCCOPY);
                    text_left = px(138);
                }
                SetBkMode(dc, TRANSPARENT as _);
                let face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
                for (text, top, size, weight, color) in [(&toast.title, 18, 15, FW_SEMIBOLD, rgb(0xee, 0xf1, 0xf5)), (&toast.game, 42, 13, FW_NORMAL, rgb(0x94, 0x9c, 0xa8))] {
                    let font = CreateFontW(-px(size), 0, 0, 0, weight as i32, 0, 0, 0, DEFAULT_CHARSET as _, 0, 0, CLEARTYPE_QUALITY as _, 0, face.as_ptr());
                    let before = SelectObject(dc, font);
                    SetTextColor(dc, color);
                    let mut area = RECT { left: text_left, top: px(top), right: all.right - px(12), bottom: px(top + 24) };
                    DrawTextW(dc, text.as_ptr(), text.len() as i32, &mut area, DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);
                    SelectObject(dc, before);
                    DeleteObject(font);
                }
                EndPaint(window, &sheet);
                0
            }
            WM_TIMER => {
                DestroyWindow(window);
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(window, message, w, l),
        }
    }
}

/// Never takes the focus and lets clicks through. Lives on a thread of its own for two and a half seconds.
fn toast(game_window: HWND, title: &str, game: &str, picture: Option<Preview>) {
    let toast = Toast { title: title.encode_utf16().collect(), game: game.encode_utf16().collect(), picture };
    let class: Vec<u16> = "VaporToast\0".encode_utf16().collect();
    // SAFETY: `class` and `toast` outlive the window, which is destroyed before the loop ends.
    unsafe {
        let kind = WNDCLASSW { lpfnWndProc: Some(paint), lpszClassName: class.as_ptr(), ..Default::default() };
        RegisterClassW(&kind); // fails from the second time on, the class is there then
        let mut screen = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(MonitorFromWindow(game_window, MONITOR_DEFAULTTONEAREST), &mut screen);
        let style = WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_LAYERED;
        // Created on the screen of the game, so that it gets that screen's scaling.
        let window = CreateWindowExW(style, class.as_ptr(), class.as_ptr(), WS_POPUP, screen.rcWork.left, screen.rcWork.top, 1, 1, null_mut(), null_mut(), null_mut(), null_mut());
        if window.is_null() {
            return;
        }
        SetWindowLongPtrW(window, GWLP_USERDATA, &toast as *const Toast as isize);
        SetLayeredWindowAttributes(window, 0, 242, LWA_ALPHA);
        SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE); // the next picture must not show it
        let dpi = GetDpiForWindow(window) as i32;
        let width = if toast.picture.is_some() { 400 } else { 288 };
        let (width, height, gap) = (width * dpi / 96, 80 * dpi / 96, 16 * dpi / 96);
        SetWindowPos(window, HWND_TOPMOST, screen.rcWork.right - width - gap, screen.rcWork.bottom - height - gap, width, height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        SetTimer(window, 1, 2500, None);
        let mut message = MSG::default();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            DispatchMessageW(&message);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_stay_one_folder() {
        for (name, folder) in [("Kingdom Come: Deliverance", "Kingdom Come Deliverance"), (r"..\..\Windows", "Windows"), ("..", "Spiel"), ("a/b", "ab"), ("CON", "_CON"), ("com1.txt", "_com1.txt"), ("Portal 2. ", "Portal 2"), ("", "Spiel")] {
            assert_eq!(safe_name(name), folder, "{name}");
        }
    }

    #[test]
    fn saves_and_lists_newest_first() {
        let dir = std::env::temp_dir().join(format!("vapor-shots-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let picture = RgbImage::from_pixel(960, 540, image::Rgb([9, 90, 9]));
        save(&dir, "a.jpg", &picture).unwrap();
        save(&dir, "b.jpg", &picture).unwrap();
        assert!(save(&dir, "a.jpg", &picture).is_err()); // never over an older one
        fs::write(dir.join("notes.txt"), "x").unwrap();
        let shots = list(std::slice::from_ref(&dir));
        assert_eq!(shots.len(), 2);
        assert!(shots[0].full.ends_with("b.jpg") && shots[0].thumb.contains("thumbnails"));
        assert_eq!(image::image_dimensions(&shots[0].thumb).unwrap(), (480, 270));
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Takes a real picture of the window in front: cargo test --lib grabs_the_screen -- --ignored
    #[test]
    #[ignore]
    fn grabs_the_screen() {
        let picture = grab(front().0).unwrap();
        assert!(picture.pixels().any(|p| p.0 != [0, 0, 0]), "black picture");
        println!("{}x{}", picture.width(), picture.height());
    }
}
