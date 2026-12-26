//! Small numbers over the game: frames, graphics card, processor, memory. Nothing shows until the user presses the key.
//! Nothing goes into the game. It measures only while the numbers are in sight, once a second.
//! Frames come from PresentMon (tools folder), which needs the Windows group "Performance Log Users".
use crate::running;
use crate::shots::{front, rgb};
use std::cell::RefCell;
use std::io::{BufRead, BufReader};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::ptr::{null, null_mut};
use std::sync::{Arc, Mutex, mpsc::channel};
use std::thread::JoinHandle;
use tauri::AppHandle;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
use windows_sys::Wdk::Graphics::Direct3D::*;
use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HWND, LPARAM, LRESULT, LUID, LocalFree, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Security::Authorization::{ConvertSidToStringSidW, ConvertStringSidToSidW};
use windows_sys::Win32::Security::{CheckTokenMembership, GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows_sys::Win32::System::Performance::*;
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey, UnregisterHotKey};
use windows_sys::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Missing in windows-sys: a sum over several programs may be more than 100.
const PDH_FMT_NOCAP100: u32 = 0x8000;
const NO_WINDOW: u32 = 0x0800_0000;
const SESSION: &str = "VaporFrames";
/// Performance Log Users, under every language of Windows.
const GROUP: &str = "S-1-5-32-559";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

// ---- what is measured

fn time(t: FILETIME) -> u64 {
    (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64
}

/// (idle, all) processor time since Windows started.
fn processor() -> (u64, u64) {
    let (mut idle, mut kernel, mut user) = Default::default();
    // SAFETY: only written to. Kernel time contains the idle time.
    unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) };
    (time(idle), time(kernel) + time(user))
}

/// The card with the most memory of its own, that is the one games use.
fn card() -> Option<LUID> {
    // SAFETY: COM calls on one thread.
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let cards = (0..).map_while(|i| factory.EnumAdapters1(i).ok()).filter_map(|a| a.GetDesc1().ok());
        cards.max_by_key(|d| d.DedicatedVideoMemory).map(|d| LUID { LowPart: d.AdapterLuid.LowPart, HighPart: d.AdapterLuid.HighPart })
    }
}

/// Where Task Manager has its numbers from, so it works for every make of card.
struct Meter {
    query: PDH_HQUERY,
    load: PDH_HCOUNTER,
    memory: PDH_HCOUNTER,
    adapter: u32,
    before: (u64, u64),
}

#[derive(Default, Debug)]
struct Numbers {
    gpu: Option<f64>,
    degrees: Option<u32>,
    video: Option<f64>,
    cpu: Option<f64>,
    ram: f64,
}

impl Meter {
    fn new() -> Self {
        let mut meter = Self { query: null_mut(), load: null_mut(), memory: null_mut(), adapter: 0, before: processor() };
        let Some(luid) = card() else { return meter };
        let name = format!("luid_0x{:08X}_0x{:08X}_phys_0", luid.HighPart, luid.LowPart);
        let load = wide(&format!(r"\GPU Engine(pid_*_{name}_eng_*_engtype_3D)\Utilization Percentage"));
        let memory = wide(&format!(r"\GPU Adapter Memory({name})\Dedicated Usage"));
        let mut open = D3DKMT_OPENADAPTERFROMLUID { AdapterLuid: luid, hAdapter: 0 };
        // SAFETY: the texts end with a zero, everything else is only written to. What failed stays empty.
        unsafe {
            if PdhOpenQueryW(null(), 0, &mut meter.query) == 0 {
                PdhAddEnglishCounterW(meter.query, load.as_ptr(), 0, &mut meter.load);
                PdhAddEnglishCounterW(meter.query, memory.as_ptr(), 0, &mut meter.memory);
                PdhCollectQueryData(meter.query); // the load is the difference to this
            }
            if D3DKMTOpenAdapterFromLuid(&mut open) == 0 {
                meter.adapter = open.hAdapter;
            }
        }
        meter
    }

    /// All instances of a counter together.
    fn sum(counter: PDH_HCOUNTER) -> Option<f64> {
        if counter.is_null() {
            return None;
        }
        let (mut bytes, mut count) = (0, 0);
        let format = PDH_FMT_DOUBLE | PDH_FMT_NOCAP100;
        // SAFETY: the first call asks for the size, the second gets a buffer of that size, aligned for its items.
        unsafe {
            PdhGetFormattedCounterArrayW(counter, format, &mut bytes, &mut count, null_mut());
            let mut items = vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); bytes as usize / size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>() + 1];
            if bytes == 0 || PdhGetFormattedCounterArrayW(counter, format, &mut bytes, &mut count, items.as_mut_ptr()) != 0 {
                return None;
            }
            Some(items[..count as usize].iter().filter(|i| i.FmtValue.CStatus <= 1).map(|i| i.FmtValue.Anonymous.doubleValue).sum())
        }
    }

    fn degrees(&self) -> Option<u32> {
        let mut data = D3DKMT_ADAPTER_PERFDATA::default();
        let mut ask = D3DKMT_QUERYADAPTERINFO {
            hAdapter: self.adapter,
            Type: KMTQAITYPE_ADAPTERPERFDATA,
            pPrivateDriverData: (&raw mut data).cast(),
            PrivateDriverDataSize: size_of_val(&data) as u32,
        };
        // SAFETY: the size is that of `data`, which outlives the call.
        let ok = self.adapter != 0 && unsafe { D3DKMTQueryAdapterInfo(&mut ask) } == 0;
        (ok && data.Temperature > 0).then_some(data.Temperature / 10)
    }

    fn read(&mut self) -> Numbers {
        const GB: f64 = 1024.0 * 1024.0 * 1024.0;
        let now = processor();
        let (idle, all) = (now.0 - self.before.0, now.1 - self.before.1);
        self.before = now;
        let mut ram = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        // SAFETY: only written to; a query that did not open gives an error.
        unsafe {
            GlobalMemoryStatusEx(&mut ram);
            PdhCollectQueryData(self.query);
        }
        Numbers {
            gpu: Self::sum(self.load).map(|v| v.min(100.0)),
            degrees: self.degrees(),
            video: Self::sum(self.memory).map(|v| v / GB),
            cpu: (all > 0).then(|| 100.0 - idle as f64 * 100.0 / all as f64),
            ram: (ram.ullTotalPhys - ram.ullAvailPhys) as f64 / GB,
        }
    }
}

impl Drop for Meter {
    fn drop(&mut self) {
        // SAFETY: both are ours and not used again.
        unsafe {
            if !self.query.is_null() {
                PdhCloseQuery(self.query);
            }
            if self.adapter != 0 {
                D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: self.adapter });
            }
        }
    }
}

// ---- frames

fn tool() -> Option<PathBuf> {
    std::env::current_exe().ok().map(|exe| exe.with_file_name("tools").join("presentmon.exe")).filter(|p| p.is_file())
}

/// May this Vapor count frames? The group only counts from the next sign-in to Windows on.
fn allowed() -> bool {
    let (mut sid, mut is) = (null_mut(), 0);
    // SAFETY: the text ends with a zero, the SID is given back.
    unsafe {
        if ConvertStringSidToSidW(wide(GROUP).as_ptr(), &mut sid) != 0 {
            CheckTokenMembership(null_mut(), sid, &mut is);
            LocalFree(sid);
        }
    }
    is != 0
}

/// Milliseconds of one frame from a line of PresentMon, `column` found in its first line.
fn frame(line: &str, column: usize) -> Option<f64> {
    line.split(',').nth(column)?.trim().parse().ok().filter(|ms: &f64| ms.is_finite() && *ms > 0.0)
}

struct Frames {
    child: Child,
    /// Count and milliseconds since the last look.
    seen: Arc<Mutex<(u32, f64)>>,
}

impl Frames {
    fn start(pid: u32) -> Option<Self> {
        let mut child = Command::new(tool().filter(|_| allowed())?)
            .args(["--output_stdout", "--no_console_stats", "--v1_metrics", "--no_track_display", "--no_track_gpu", "--no_track_input"])
            .args(["--stop_existing_session", "--session_name", SESSION, "--process_id", &pid.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(NO_WINDOW)
            .spawn()
            .ok()?;
        let lines = BufReader::new(child.stdout.take()?).lines();
        let seen = Arc::new(Mutex::new((0, 0.0)));
        let count = seen.clone();
        std::thread::spawn(move || {
            let mut column = None;
            for line in lines.map_while(Result::ok) {
                let Some(at) = column else {
                    column = line.split(',').position(|c| c.trim().eq_ignore_ascii_case("msBetweenPresents"));
                    continue;
                };
                if let (Some(ms), Ok(mut seen)) = (frame(&line, at), count.lock()) {
                    *seen = (seen.0 + 1, seen.1 + ms);
                }
            }
        });
        Some(Self { child, seen })
    }

    fn read(&self) -> Option<f64> {
        let (count, ms) = self.seen.lock().map(|mut s| std::mem::take(&mut *s)).ok()?;
        (count > 0).then(|| count as f64 * 1000.0 / ms)
    }
}

/// A PresentMon that was ended leaves its recording running in Windows, this stops it.
fn stop_recording() {
    if let Some(tool) = tool().filter(|_| allowed()) {
        let _ = Command::new(tool).args(["--session_name", SESSION, "--terminate_existing_session"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(NO_WINDOW).status();
    }
}

impl Drop for Frames {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        stop_recording();
    }
}

// ---- the window

type Rows = RefCell<Vec<(&'static str, String)>>;

const ROW: i32 = 20;
const PAD: i32 = 10;
const WIDTH: i32 = 152;

unsafe extern "system" fn paint(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: the pointer in the window is the list of the Panel, which destroys the window before it goes.
    unsafe {
        if message != WM_PAINT {
            return DefWindowProcW(window, message, w, l);
        }
        let mut sheet = PAINTSTRUCT::default();
        let screen = BeginPaint(window, &mut sheet);
        let rows = GetWindowLongPtrW(window, GWLP_USERDATA) as *const Rows;
        let dpi = GetDpiForWindow(window) as i32;
        let px = |v: i32| v * dpi / 96;
        let mut all = RECT::default();
        GetClientRect(window, &mut all);
        // Painted aside and shown at once, else it flickers.
        let dc = CreateCompatibleDC(screen);
        let sheet_picture = CreateCompatibleBitmap(screen, all.right, all.bottom);
        let old_picture = SelectObject(dc, sheet_picture);
        let brush = CreateSolidBrush(rgb(0x1b, 0x1e, 0x25));
        FillRect(dc, &all, brush);
        DeleteObject(brush);
        let face = wide("Segoe UI");
        let font = CreateFontW(-px(13), 0, 0, 0, FW_SEMIBOLD as i32, 0, 0, 0, DEFAULT_CHARSET as _, 0, 0, CLEARTYPE_QUALITY as _, 0, face.as_ptr());
        let old_font = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as _);
        if let Some(rows) = rows.as_ref() {
            for (i, (name, value)) in rows.borrow().iter().enumerate() {
                let top = px(PAD + i as i32 * ROW);
                let mut area = RECT { left: px(PAD + 2), top, right: all.right - px(PAD + 2), bottom: top + px(ROW) };
                for (text, side, color) in [(*name, DT_LEFT, rgb(0x94, 0x9c, 0xa8)), (value.as_str(), DT_RIGHT, rgb(0xee, 0xf1, 0xf5))] {
                    let text: Vec<u16> = text.encode_utf16().collect();
                    SetTextColor(dc, color);
                    DrawTextW(dc, text.as_ptr(), text.len() as i32, &mut area, side | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX);
                }
            }
        }
        BitBlt(screen, 0, 0, all.right, all.bottom, dc, 0, 0, SRCCOPY);
        SelectObject(dc, old_font);
        SelectObject(dc, old_picture);
        DeleteObject(font);
        DeleteObject(sheet_picture);
        DeleteDC(dc);
        EndPaint(window, &sheet);
        0
    }
}

struct Panel {
    window: HWND,
    rows: Box<Rows>,
    meter: Meter,
    frames: Option<Frames>,
}

impl Panel {
    /// At the top right of the game's screen. Takes neither focus nor clicks.
    fn open(game: HWND, pid: u32) -> Option<Self> {
        let frames = Frames::start(pid);
        let rows: Box<Rows> = Box::default();
        let class = wide("VaporNumbers");
        // SAFETY: the texts outlive the calls, the list lives in a box of the Panel.
        let window = unsafe {
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(paint), lpszClassName: class.as_ptr(), ..Default::default() });
            let mut screen = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            GetMonitorInfoW(MonitorFromWindow(game, MONITOR_DEFAULTTONEAREST), &mut screen);
            let at = screen.rcMonitor;
            let style = WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_LAYERED;
            let window = CreateWindowExW(style, class.as_ptr(), class.as_ptr(), WS_POPUP, at.left, at.top, 1, 1, null_mut(), null_mut(), null_mut(), null_mut());
            if window.is_null() {
                return None;
            }
            SetWindowLongPtrW(window, GWLP_USERDATA, &raw const *rows as isize);
            SetLayeredWindowAttributes(window, 0, 216, LWA_ALPHA);
            SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE); // not on screenshots
            let px = |v: i32| v * GetDpiForWindow(window) as i32 / 96;
            let count = 5 + frames.is_some() as i32;
            let (width, height) = (px(WIDTH), px(2 * PAD + count * ROW));
            SetWindowPos(window, HWND_TOPMOST, at.right - width - px(16), at.top + px(16), width, height, SWP_NOACTIVATE);
            window
        };
        let mut panel = Self { window, rows, meter: Meter::new(), frames };
        panel.update();
        // SAFETY: our own window.
        unsafe { ShowWindow(window, SW_SHOWNOACTIVATE) };
        Some(panel)
    }

    fn update(&mut self) {
        let n = self.meter.read();
        let show = |v: Option<f64>, unit: &str| v.map_or("–".into(), |v| format!("{v:.0} {unit}"));
        let mut rows = Vec::new();
        if let Some(frames) = &self.frames {
            rows.push(("FPS", frames.read().map_or("–".into(), |v| format!("{v:.0}"))));
        }
        rows.push(("GPU", show(n.gpu, "%")));
        rows.push(("Temp", show(n.degrees.map(f64::from), "°C")));
        rows.push(("VRAM", n.video.map_or("–".into(), |v| format!("{v:.1} GB"))));
        rows.push(("CPU", show(n.cpu, "%")));
        rows.push(("RAM", format!("{:.1} GB", n.ram)));
        *self.rows.borrow_mut() = rows;
        // SAFETY: our own window.
        unsafe { InvalidateRect(self.window, null(), 0) };
    }
}

impl Drop for Panel {
    fn drop(&mut self) {
        // SAFETY: our own window, on the thread that made it.
        unsafe { DestroyWindow(self.window) };
    }
}

// ---- the key

/// As RegisterHotKey wants it.
#[derive(serde::Deserialize)]
pub struct Key {
    pub mods: u32,
    pub code: u32,
}

impl Key {
    /// Keys that nobody needs for typing: F keys and the number pad, everything else only with Ctrl or Alt.
    pub fn allowed(&self) -> bool {
        let alone = matches!(self.code, 0x60..=0x7b);
        let with = matches!(self.code, 0x30..=0x39 | 0x41..=0x5a) && self.mods & (MOD_ALT | MOD_CONTROL) != 0;
        let quits = self.code == 0x73 && self.mods == MOD_ALT; // Alt+F4
        self.mods & !(MOD_ALT | MOD_CONTROL | MOD_SHIFT) == 0 && (alone || with) && !quits
    }
}

/// The key is only taken from other programs while a game is in front, and the numbers go with the game.
fn listen(app: &AppHandle, key: &Key) {
    let (mut seen, mut game, mut held) = (0, false, false);
    let (mut wanted, mut tick) = (false, 0u32);
    let mut panel: Option<Panel> = None;
    let mut message = MSG::default();
    // SAFETY: a timer without a window, it posts to this thread and ends with it. `message` lives as long as the loop.
    unsafe { SetTimer(null_mut(), 0, 500, None) };
    while unsafe { GetMessageW(&mut message, null_mut(), 0, 0) } > 0 {
        if !message.hwnd.is_null() {
            // SAFETY: a message just received.
            unsafe { DispatchMessageW(&message) };
            continue;
        }
        let (window, pid) = front();
        if message.message == WM_TIMER {
            tick += 1;
            if pid != seen {
                seen = pid;
                game = running::program(pid).is_some_and(|exe| running::is_game(app, &exe));
                panel = None;
            }
            if game != held {
                // SAFETY: no pointers. This thread also hears the key and gives it back.
                held = unsafe { if held { UnregisterHotKey(null_mut(), 1) == 0 } else { RegisterHotKey(null_mut(), 1, key.mods | MOD_NOREPEAT, key.code) != 0 } };
            }
            if let Some(panel) = panel.as_mut().filter(|_| tick.is_multiple_of(2)) {
                panel.update();
            }
        } else if message.message == WM_HOTKEY {
            wanted = !wanted;
        }
        if !(wanted && game) {
            panel = None;
        } else if panel.is_none() && pid == seen {
            panel = Panel::open(window, pid);
        }
    }
    // SAFETY: no pointers.
    unsafe { UnregisterHotKey(null_mut(), 1) };
}

static LISTENER: Mutex<Option<(u32, JoinHandle<()>)>> = Mutex::new(None);

/// None switches it off, then nothing of it runs. Returns whether the key is free.
#[tauri::command(async)]
pub fn perf_set(app: AppHandle, key: Option<Key>) -> Result<bool, String> {
    let mut listener = LISTENER.lock().map_err(|e| e.to_string())?;
    if let Some((id, thread)) = listener.take() {
        // SAFETY: at worst the thread is gone and nobody gets the message.
        unsafe { PostThreadMessageW(id, WM_QUIT, 0, 0) };
        let _ = thread.join();
    }
    let Some(key) = key else { return Ok(true) };
    if !key.allowed() {
        return Err("Diese Taste geht nicht".into());
    }
    // SAFETY: no pointers, given back at once on the same thread.
    let free = unsafe { RegisterHotKey(null_mut(), 2, key.mods, key.code) != 0 && UnregisterHotKey(null_mut(), 2) != 0 };
    let (tell, told) = channel();
    let thread = std::thread::spawn(move || {
        let mut message = MSG::default();
        // SAFETY: the first call makes the queue that perf_set posts to.
        unsafe {
            PeekMessageW(&mut message, null_mut(), WM_USER, WM_USER, PM_NOREMOVE);
            let _ = tell.send(GetCurrentThreadId());
        }
        stop_recording(); // left over from a crash
        listen(&app, &key);
    });
    *listener = Some((told.recv().map_err(|e| e.to_string())?, thread));
    Ok(free)
}

// ---- the permission for frames

/// "yes", "no", or "missing" without PresentMon.
#[tauri::command]
pub fn perf_frames() -> &'static str {
    if tool().is_none() { "missing" } else if allowed() { "yes" } else { "no" }
}

/// The user as Windows writes it: S-1-5-21-... Only digits and dashes, so it can stand in a command.
fn user_sid() -> Option<String> {
    let mut buffer = [0u64; 32];
    let (mut token, mut len, mut text) = (null_mut(), 0, null_mut());
    // SAFETY: the buffer is aligned and larger than any SID, handle and text are given back.
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let ok = GetTokenInformation(token, TokenUser, buffer.as_mut_ptr().cast(), size_of_val(&buffer) as u32, &mut len) != 0;
        CloseHandle(token);
        if !ok || ConvertSidToStringSidW((*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut text) == 0 {
            return None;
        }
        let sid = String::from_utf16_lossy(std::slice::from_raw_parts(text, (0..).take_while(|&i| *text.add(i) != 0).count()));
        LocalFree(text.cast());
        Some(sid).filter(|s| s.starts_with("S-1-") && s[2..].chars().all(|c| c.is_ascii_digit() || c == '-'))
    }
}

/// Puts the user into the group. Windows asks first, and it counts from the next sign-in on.
#[tauri::command(async)]
pub fn perf_allow() -> Result<(), String> {
    let refused = || "Windows hat die Erlaubnis nicht erteilt".to_string();
    let user = user_sid().ok_or_else(refused)?;
    let system = running::system_dir();
    let (verb, file) = (wide("runas"), wide(&format!(r"{system}\WindowsPowerShell\v1.0\powershell.exe")));
    // The module by its full path, else one of the same name in the user's documents would run as administrator.
    let args = wide(&format!("-NoProfile -NonInteractive -Command \"try {{ Import-Module (Join-Path $PSHOME Modules\\Microsoft.PowerShell.LocalAccounts) -ErrorAction Stop; Add-LocalGroupMember -SID {GROUP} -Member {user} -ErrorAction Stop }} catch {{ if ($_.FullyQualifiedErrorId -notlike 'MemberExists*') {{ exit 1 }} }}\""));
    let mut order = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: verb.as_ptr(),
        lpFile: file.as_ptr(),
        lpParameters: args.as_ptr(),
        nShow: SW_HIDE,
        ..Default::default()
    };
    let mut code = 1;
    // SAFETY: the texts outlive the call, the handle is closed again.
    unsafe {
        if ShellExecuteExW(&mut order) != 0 && !order.hProcess.is_null() {
            WaitForSingleObject(order.hProcess, 60_000);
            GetExitCodeProcess(order.hProcess, &mut code);
            CloseHandle(order.hProcess);
        }
    }
    if code == 0 { Ok(()) } else { Err(refused()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_frames() {
        assert_eq!(frame("game.exe,42,8.25,x", 2), Some(8.25));
        for bad in ["game.exe,42", "game.exe,42,NA,x", "game.exe,42,0,x", "game.exe,42,inf,x"] {
            assert_eq!(frame(bad, 2), None, "{bad}");
        }
    }

    #[test]
    fn leaves_the_keys_for_typing_alone() {
        let ok = |mods, code| Key { mods, code }.allowed();
        assert!(ok(MOD_CONTROL, 0x70) && ok(0, 0x61) && ok(MOD_ALT, 0x41));
        assert!(!ok(0, 0x41) && !ok(MOD_SHIFT, 0x41) && !ok(MOD_ALT, 0x73) && !ok(MOD_CONTROL, 0x0d) && !ok(8, 0x70));
    }

    #[test]
    fn knows_the_user() {
        assert!(user_sid().is_some_and(|s| s.starts_with("S-1-")));
    }

    /// cargo test --release --lib what_it_costs -- --ignored --nocapture
    #[test]
    #[ignore]
    fn what_it_costs() {
        let start = std::time::Instant::now();
        let mut meter = Meter::new();
        println!("open {:?}", start.elapsed());
        for _ in 0..5 {
            std::thread::sleep(std::time::Duration::from_secs(1));
            let start = std::time::Instant::now();
            let numbers = meter.read();
            println!("{:?} {numbers:?}", start.elapsed());
        }
    }

    /// Shows the numbers for five seconds and writes them as a picture:
    /// VAPOR_PICTURE=file.png cargo test --lib shows_the_numbers -- --ignored --nocapture
    #[test]
    #[ignore]
    fn shows_the_numbers() {
        let used = || {
            let mut t = [FILETIME::default(); 4];
            let [a, b, kernel, user] = &mut t;
            // SAFETY: only written to.
            unsafe { GetProcessTimes(GetCurrentProcess(), a, b, kernel, user) };
            (time(t[2]) + time(t[3])) as f64 / 10_000.0
        };
        let mut panel = Panel::open(front().0, std::process::id()).unwrap();
        let before = used();
        for _ in 0..5 {
            std::thread::sleep(std::time::Duration::from_secs(1));
            panel.update();
            // SAFETY: messages of our own window.
            unsafe {
                let mut message = MSG::default();
                while PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    DispatchMessageW(&message);
                }
            }
        }
        println!("{:.2} ms of processor time per second", (used() - before) / 5.0);
        let Ok(file) = std::env::var("VAPOR_PICTURE") else { return };
        // SAFETY: the buffer has the size that is asked for.
        unsafe {
            let mut all = RECT::default();
            GetClientRect(panel.window, &mut all);
            let screen = GetDC(panel.window);
            let dc = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, all.right, all.bottom);
            let old = SelectObject(dc, bitmap);
            BitBlt(dc, 0, 0, all.right, all.bottom, screen, 0, 0, SRCCOPY);
            SelectObject(dc, old);
            let head = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: all.right, biHeight: -all.bottom, biPlanes: 1, biBitCount: 32, ..Default::default() };
            let mut info = BITMAPINFO { bmiHeader: head, ..Default::default() };
            let mut pixels = vec![0u8; (all.right * all.bottom * 4) as usize];
            GetDIBits(dc, bitmap, 0, all.bottom as u32, pixels.as_mut_ptr().cast(), &mut info, DIB_RGB_COLORS);
            let rgb = pixels.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]).collect();
            image::RgbImage::from_raw(all.right as u32, all.bottom as u32, rgb).unwrap().save(file).unwrap();
        }
    }
}
