//! Lets a game that only knows Xbox controllers be played with a PlayStation one. While it runs, VIIPER (viiper.exe
//! beside Vapor, needs the usbip-win2 driver) shows Windows a virtual Xbox controller, Vapor copies every input over,
//! and HidHide hides the real controller from everything but Vapor, so nothing arrives twice.
//! What is hidden stands in hidden.json until it is undone: after a crash the next start of Vapor makes it visible again.
use crate::controllers;
use crate::store::{Game, change_games, data_dir, err, find};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tauri::AppHandle;
use windows_sys::Win32::Devices::HumanInterfaceDevice::{HIDP_CAPS, HIDP_STATUS_SUCCESS, HidD_FreePreparsedData, HidD_GetPreparsedData, HidP_GetCaps};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectExtendedLimitInformation, SetInformationJobObject,
};

const NO_WINDOW: u32 = 0x0800_0000;
/// A launcher may update a game or ask something before it starts it.
const START_SECS: u64 = 180;
const CHECK_SECS: u64 = 5;

/// The running translation and its stop flag. Also guards hidden.json.
static RUNNING: Mutex<Option<(Arc<AtomicBool>, Server)>> = Mutex::new(None);
/// Two games started at once must not start two.
static STARTING: Mutex<()> = Mutex::new(());

fn running() -> MutexGuard<'static, Option<(Arc<AtomicBool>, Server)>> {
    RUNNING.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn active() -> bool {
    running().is_some()
}

fn viiper() -> Option<PathBuf> {
    std::env::current_exe().ok().map(|exe| exe.with_file_name("tools").join("viiper.exe")).filter(|p| p.is_file())
}

fn hidhide() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("ProgramFiles")?);
    Some(dir.join(r"Nefarius Software Solutions\HidHide\x64\HidHideCLI.exe")).filter(|p| p.is_file())
}

/// Both helpers are there. Whether the driver works shows only when the virtual controller is created.
#[tauri::command]
pub fn can_translate() -> bool {
    viiper().is_some() && hidhide().is_some()
}

#[tauri::command]
pub fn set_pad(app: AppHandle, id: String, on: bool) -> Result<(), String> {
    change_games(&app, |games| {
        find(games, &id)?.pad = if on { "on" } else { "off" }.into();
        Ok(())
    })
}

/// pads.js has the same rule for the switch on the game page. Steam and the emulators translate themselves.
fn wanted(game: &Game) -> bool {
    let can = |key: &str| game.labels.iter().any(|l| l == key);
    !matches!(game.source.as_str(), "steam" | "emulator")
        && match game.pad.as_str() {
            "on" => true,
            "off" => false,
            _ => can("controller") && !can("playstation"),
        }
}

// ---- hiding the real controller

#[derive(Serialize, Deserialize, Default)]
struct Hidden {
    devices: Vec<String>,
    /// HidHide was already switched on by the user or another program.
    was_on: bool,
}

fn hidden_file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(data_dir(app)?.join("hidden.json"))
}

fn cli(args: &[&str]) -> Result<String, String> {
    let mut cli = Command::new(hidhide().ok_or("HidHide ist nicht installiert")?);
    // It also takes commands from stdin and waits for them as long as that is open.
    let out = cli.args(args).stdin(Stdio::null()).creation_flags(NO_WINDOW).output().map_err(err)?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    if out.status.success() { Ok(text) } else { Err("HidHide hat den Controller nicht versteckt".into()) }
}

/// Windows' device path as the instance path HidHide wants: `\\?\HID#VID_1#2#{class}` is `HID\VID_1\2`.
fn instance(path: &str) -> Option<String> {
    let (device, _class) = path.strip_prefix(r"\\?\")?.rsplit_once('#')?;
    Some(device.replace('#', r"\"))
}

fn own_exe() -> Result<String, String> {
    Ok(std::env::current_exe().map_err(err)?.to_string_lossy().into_owned())
}

/// The caller holds RUNNING.
fn hide(app: &AppHandle, path: &str) -> Result<(), String> {
    let device = instance(path).ok_or("Controller nicht erkannt")?;
    let file = hidden_file(app)?;
    let mut hidden = match fs::read(&file) {
        Ok(old) => serde_json::from_slice(&old).unwrap_or_default(),
        Err(_) => Hidden { devices: Vec::new(), was_on: cli(&["--cloak-state"])?.contains("--cloak-on") },
    };
    if !hidden.devices.contains(&device) {
        hidden.devices.push(device.clone());
    }
    // Written first: nothing may stay hidden that Vapor does not know about.
    fs::write(&file, serde_json::to_vec(&hidden).map_err(err)?).map_err(err)?;
    cli(&["--app-reg", &own_exe()?, "--dev-hide", &device, "--cloak-on"])?;
    Ok(())
}

/// The caller holds RUNNING.
fn show(app: &AppHandle) -> Result<(), String> {
    let file = hidden_file(app)?;
    let Ok(old) = fs::read(&file) else { return Ok(()) };
    let hidden: Hidden = serde_json::from_slice(&old).unwrap_or_default();
    let exe = own_exe()?;
    let mut args: Vec<&str> = hidden.devices.iter().flat_map(|d| ["--dev-unhide", d.as_str()]).collect();
    args.extend(["--app-unreg", &exe]);
    if !hidden.was_on {
        args.push("--cloak-off");
    }
    cli(&args)?;
    fs::remove_file(file).map_err(err)
}

/// Ends the translation and makes the controller visible. Called when the game ends, when Vapor closes and when it starts.
pub fn end(app: &AppHandle) {
    let mut now = running();
    let ended = now.take();
    if let Some((stop, _)) = &ended {
        stop.store(true, Ordering::Relaxed);
    }
    // If it fails, hidden.json stays and the next start of Vapor tries again.
    let _ = show(app);
    // Unlocked before the server is dropped, which can take a moment.
    drop(now);
}

// ---- the virtual controller

/// Ends with Vapor, however Vapor ends: closing the job kills the process in it.
struct Server {
    child: Child,
    _job: OwnedHandle,
    api: SocketAddr,
    /// Command that unplugs the virtual controller.
    unplug: String,
}

impl Drop for Server {
    fn drop(&mut self) {
        // Unplugged first: if the server just disappears, the driver often refuses the next controller for some seconds.
        if !self.unplug.is_empty() {
            let _ = self.call(&self.unplug);
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn free_address(ip: IpAddr) -> Result<SocketAddr, String> {
    TcpListener::bind((ip, 0)).and_then(|l| l.local_addr()).map_err(err)
}

/// Ends every process tied to it as soon as it is closed, also when Vapor crashes.
pub fn leash() -> Result<OwnedHandle, String> {
    // SAFETY: plain creation of an unnamed job, checked below.
    let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
    if job.is_null() {
        return Err(err(std::io::Error::last_os_error()));
    }
    // SAFETY: job is a valid handle that nobody else owns.
    let job = unsafe { OwnedHandle::from_raw_handle(job) };
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    // SAFETY: the handle lives, limits is as large as stated.
    unsafe { SetInformationJobObject(job.as_raw_handle(), JobObjectExtendedLimitInformation, (&raw const limits).cast(), size_of_val(&limits) as u32) };
    Ok(job)
}

pub fn tie(job: &OwnedHandle, child: &Child) -> bool {
    // SAFETY: both handles live.
    unsafe { AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) != 0 }
}

impl Server {
    fn start() -> Result<Self, String> {
        // The driver asks for "localhost", which is ::1 first. Listening only on 127.0.0.1 costs 2 to 6 seconds, and from 5 on VIIPER gives up.
        let (usb, api) = (free_address(Ipv6Addr::LOCALHOST.into())?, free_address(Ipv4Addr::LOCALHOST.into())?);
        let job = leash()?;
        let child = Command::new(viiper().ok_or("viiper.exe fehlt neben Vapor")?)
            .arg("server")
            .args([format!("--usb.addr={usb}"), format!("--api.addr={api}")])
            .args(["--update-notify=none", "--no-tray", "--log.level=error"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(NO_WINDOW)
            .spawn()
            .map_err(err)?;
        tie(&job, &child); // without it a crash would only leave viiper.exe behind
        let server = Self { child, _job: job, api, unplug: String::new() };
        let started = Instant::now();
        while server.call("ping").is_err() {
            if started.elapsed().as_secs() >= 5 {
                return Err("VIIPER startet nicht".into());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Ok(server)
    }

    /// Commands end with a zero byte, answers are one line of JSON.
    fn call(&self, command: &str) -> Result<Value, String> {
        let mut stream = TcpStream::connect_timeout(&self.api, Duration::from_secs(1)).map_err(err)?;
        stream.set_read_timeout(Some(Duration::from_secs(8))).map_err(err)?;
        stream.write_all(format!("{command}\0").as_bytes()).map_err(err)?;
        let mut answer = String::new();
        stream.take(64 * 1024).read_to_string(&mut answer).map_err(err)?;
        let answer: Value = serde_json::from_str(answer.trim_matches(['\0', '\n', ' '])).map_err(err)?;
        if answer["status"].is_u64() { Err(format!("VIIPER: {}", answer["detail"].as_str().unwrap_or("Fehler"))) } else { Ok(answer) }
    }

    /// Plugs the virtual controller in and returns the stream that takes its inputs.
    fn plug_in(&mut self) -> Result<TcpStream, String> {
        const NOT_SEEN: &str = "Windows erkennt den virtuellen Controller nicht. Ist der Treiber usbip-win2 installiert?";
        let xbox = || controllers::found().iter().filter(|d| controllers::speaks_xbox(&d.path)).count();
        let before = xbox();
        let bus = self.call("bus/create")?["busId"].as_u64().ok_or("VIIPER antwortet anders als erwartet")?;
        let device = self.call(&format!(r#"bus/{bus}/add {{"type":"xbox360"}}"#)).map_err(|_| NOT_SEEN)?;
        let device = device["devId"].as_str().ok_or("VIIPER antwortet anders als erwartet")?;
        self.unplug = format!("bus/{bus}/remove {device}");
        let mut stream = TcpStream::connect_timeout(&self.api, Duration::from_secs(1)).map_err(err)?;
        // One small packet per input, sent at once.
        stream.set_nodelay(true).map_err(err)?;
        stream.write_all(format!("bus/{bus}/{device}\0").as_bytes()).map_err(err)?;
        let started = Instant::now();
        while xbox() <= before {
            if started.elapsed().as_secs() >= 5 {
                return Err(NOT_SEEN.into());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Ok(stream)
    }
}

// ---- reading the real one

/// One report of a PlayStation controller as VIIPER's 20 bytes for an Xbox controller. None: a report of another kind.
fn xbox(report: &[u8], dualsense: bool) -> Option<[u8; 20]> {
    // Where sticks, triggers and buttons start. Over Bluetooth both begin with a short report that looks like the DualShock's.
    let (sticks, triggers, buttons) = match report.first()? {
        0x01 if dualsense && report.len() == 64 => (1, 5, 8),
        0x01 => (1, 8, 5),
        0x11 => (3, 10, 7),
        0x31 => (2, 6, 9),
        _ => return None,
    };
    let sticks = report.get(sticks..sticks + 4)?;
    let triggers = report.get(triggers..triggers + 2)?;
    let &[face, shoulder, extra] = report.get(buttons..buttons + 3)? else { return None };
    // Clockwise from up, 8 = not pressed.
    let mut keys: u32 = [0x1, 0x9, 0x8, 0xa, 0x2, 0x6, 0x4, 0x5].get(usize::from(face & 0xf)).copied().unwrap_or(0);
    for (byte, bit, key) in [
        (face, 0x20, 0x1000),    // cross, A
        (face, 0x40, 0x2000),    // circle, B
        (face, 0x10, 0x4000),    // square, X
        (face, 0x80, 0x8000),    // triangle, Y
        (shoulder, 0x01, 0x100), // L1
        (shoulder, 0x02, 0x200), // R1
        (shoulder, 0x10, 0x20),  // share, back
        (shoulder, 0x20, 0x10),  // options, start
        (shoulder, 0x40, 0x40),  // L3
        (shoulder, 0x80, 0x80),  // R3
        (extra, 0x01, 0x400),    // PS, guide
    ] {
        if byte & bit != 0 {
            keys |= key;
        }
    }
    // 0 to 255 becomes -32768 to 32767. PlayStation counts down as positive, Xbox up.
    let axis = |v: u8| (i32::from(v) * 257 - 32768) as i16;
    let mut out = [0; 20];
    out[..4].copy_from_slice(&keys.to_le_bytes());
    out[4..6].copy_from_slice(triggers);
    for (i, v) in [axis(sticks[0]), !axis(sticks[1]), axis(sticks[2]), !axis(sticks[3])].into_iter().enumerate() {
        out[6 + 2 * i..8 + 2 * i].copy_from_slice(&v.to_le_bytes());
    }
    Some(out)
}

struct Pad {
    file: File,
    /// For rumble. A handle of its own, because a waiting read blocks everything else on the same one.
    out: File,
    dualsense: bool,
    read_len: usize,
    write_len: usize,
}

fn open(device: &controllers::Found) -> Result<Pad, String> {
    let open = || OpenOptions::new().read(true).write(true).open(&device.path).map_err(err);
    let file = open()?;
    let mut caps = HIDP_CAPS::default();
    let mut data = 0;
    // SAFETY: the handle is open, data is only used when Windows filled it, and freed once.
    let known = unsafe {
        HidD_GetPreparsedData(file.as_raw_handle(), &mut data) && {
            let status = HidP_GetCaps(data, &mut caps);
            HidD_FreePreparsedData(data);
            status == HIDP_STATUS_SUCCESS
        }
    };
    if !known || caps.InputReportByteLength == 0 {
        return Err("Controller lässt sich nicht lesen".into());
    }
    let (read_len, write_len) = (caps.InputReportByteLength.into(), caps.OutputReportByteLength.into());
    Ok(Pad { file, out: open()?, dualsense: controllers::is_dualsense(device.product), read_len, write_len })
}

/// Writes one report, which `make` builds from (DualSense, over Bluetooth).
pub fn send(device: &controllers::Found, make: impl Fn(bool, bool) -> Vec<u8>) -> Result<(), String> {
    let mut pad = open(device)?;
    let mut report = make(pad.dualsense, pad.write_len > 64);
    // Windows takes only the length of the longest report.
    report.resize(report.len().max(pad.write_len), 0);
    pad.out.write_all(&report).map_err(err)
}

/// low is the strong motor on the left, high the weak one on the right.
fn rumble(dualsense: bool, len: usize, low: u8, high: u8) -> Option<Vec<u8>> {
    // shortcut: rumble only by cable, over Bluetooth the reports are longer and need a checksum, add it when someone misses it
    if !(32..=64).contains(&len) {
        return None;
    }
    let mut report = vec![0; len];
    let start: &[u8] = if dualsense { &[0x02, 0x03, 0, high, low] } else { &[0x05, 0x01, 0, 0, high, low] };
    report[..start.len()].copy_from_slice(start);
    Some(report)
}

/// Copies inputs until the game ends. A controller that drops out is picked up again when it comes back.
fn copy(app: &AppHandle, stop: &AtomicBool, mut stream: TcpStream, ready: &Sender<Result<(), String>>) {
    let motors: Arc<Mutex<Option<(File, bool, usize)>>> = Arc::default();
    if let Ok(mut back) = stream.try_clone() {
        let motors = motors.clone();
        std::thread::spawn(move || {
            let mut force = [0; 2];
            while back.read_exact(&mut force).is_ok() {
                if let Ok(mut motors) = motors.lock()
                    && let Some((out, dualsense, len)) = motors.as_mut()
                    && let Some(report) = rumble(*dualsense, *len, force[0], force[1])
                {
                    let _ = out.write_all(&report);
                }
            }
        });
    }
    while !stop.load(Ordering::Relaxed) {
        let pad = controllers::found().into_iter().find(|d| d.vendor == controllers::SONY).ok_or("Controller nicht gefunden".to_string()).and_then(|device| {
            let pad = open(&device)?;
            let _now = running();
            // Not after end(): nobody would show it again.
            if !stop.load(Ordering::Relaxed) {
                hide(app, &device.path)?;
            }
            Ok(pad)
        });
        let _ = ready.send(pad.as_ref().map(|_| ()).map_err(Clone::clone));
        if let Ok(Pad { mut file, out, dualsense, read_len, write_len }) = pad {
            if let Ok(mut motors) = motors.lock() {
                *motors = Some((out, dualsense, write_len));
            }
            let mut report = vec![0; read_len];
            let mut last = [0; 20];
            while let Ok(len) = file.read(&mut report)
                && !stop.load(Ordering::Relaxed)
            {
                if let Some(state) = xbox(&report[..len], dualsense)
                    && state != last
                {
                    last = state;
                    if stream.write_all(&state).is_err() {
                        return;
                    }
                }
            }
            if let Ok(mut motors) = motors.lock() {
                *motors = None;
            }
            // Lets go of everything, so the character does not keep running.
            let _ = stream.write_all(&[0; 20]);
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// Call before the game starts: many games look for controllers only once. Does nothing if the game or the controller does not need it.
/// shortcut: one game at a time, a second one started meanwhile shares the virtual controller until the first one ends
pub fn start(app: &AppHandle, game: &Game) -> Result<(), String> {
    let _one = STARTING.lock().unwrap_or_else(PoisonError::into_inner);
    if !wanted(game) || !can_translate() || active() || !controllers::found().iter().any(|d| d.vendor == controllers::SONY) {
        return Ok(());
    }
    let mut server = Server::start()?;
    let stream = server.plug_in()?;
    let stop = Arc::new(AtomicBool::new(false));
    *running() = Some((stop.clone(), server));
    let (ready, first) = channel();
    let (copier, flag) = (app.clone(), stop.clone());
    std::thread::spawn(move || copy(&copier, &flag, stream, &ready));
    if let Err(e) = first.recv_timeout(Duration::from_secs(5)).unwrap_or_else(|e| Err(err(e))) {
        end(app);
        return Err(e);
    }
    let (app, game) = (app.clone(), game.clone());
    std::thread::spawn(move || {
        let games = crate::with_targets(vec![game]);
        let mut system = sysinfo::System::new();
        let started = Instant::now();
        let (mut seen, mut missed) = (false, 0);
        while !stop.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_secs(CHECK_SECS));
            if crate::processes(&mut system).iter().any(|exe| games.iter().any(|g| crate::runs(g, exe))) {
                (seen, missed) = (true, 0);
            } else {
                missed += 1;
            }
            // Twice in a row: some games restart themselves.
            if if seen { missed >= 2 } else { started.elapsed().as_secs() >= START_SECS } {
                return end(&app);
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(report: &[u8], dualsense: bool) -> (u32, [u8; 2], [i16; 4]) {
        let s = xbox(report, dualsense).unwrap();
        let axis = |i: usize| i16::from_le_bytes([s[i], s[i + 1]]);
        (u32::from_le_bytes([s[0], s[1], s[2], s[3]]), [s[4], s[5]], [axis(6), axis(8), axis(10), axis(12)])
    }

    #[test]
    fn translates_reports() {
        // Left stick up, right stick right, cross and D-pad up right, R1 and options, PS, both triggers.
        let short = [0x01, 128, 0, 255, 128, 0x21, 0x22, 0x01, 10, 255];
        let expected = (0x1000 | 0x9 | 0x200 | 0x10 | 0x400, [10, 255], [128, 32767, 32767, -129]);
        assert_eq!(state(&short, false), expected);
        assert_eq!(state(&short, true), expected); // DualSense over Bluetooth starts with the short one too
        assert_eq!(state(&[&[0x11, 0xc0, 0][..], &short[1..]].concat(), false), expected);
        let long = [&[128, 0, 255, 128, 10, 255][..], &[0, 0x21, 0x22, 0x01]].concat();
        let mut usb = [&[0x01][..], &long].concat();
        usb.resize(64, 0);
        assert_eq!(state(&usb, true), expected);
        assert_eq!(state(&[&[0x31, 0][..], &long].concat(), true), expected);
        // Nothing pressed.
        assert_eq!(state(&[0x01, 128, 128, 128, 128, 8, 0, 0, 0, 0], false), (0, [0, 0], [128, -129, 128, -129]));
        assert!(xbox(&[], false).is_none() && xbox(&[0x01, 1, 2], false).is_none() && xbox(&[0x99; 64], true).is_none());
    }

    #[test]
    fn builds_instance_paths_and_rumble() {
        assert_eq!(instance(r"\\?\HID#VID_054C&PID_05C4#7&1a&0&0000#{4d1e55b2-f16f}").as_deref(), Some(r"HID\VID_054C&PID_05C4\7&1a&0&0000"));
        assert_eq!(instance("nonsense"), None);
        assert_eq!(rumble(false, 32, 200, 9).unwrap()[..6], [5, 1, 0, 0, 9, 200]);
        assert_eq!(rumble(true, 48, 200, 9).unwrap()[..5], [2, 3, 0, 9, 200]);
        assert!(rumble(false, 547, 1, 1).is_none());
    }

    #[test]
    fn translates_only_where_nobody_else_does() {
        let game = |source: &str, labels: &[&str], pad: &str| Game {
            source: source.into(),
            labels: labels.iter().map(|l| l.to_string()).collect(),
            pad: pad.into(),
            ..Game::default()
        };
        assert!(wanted(&game("epic", &["controller"], "")) && wanted(&game("manual", &[], "on")));
        assert!(!wanted(&game("epic", &["controller"], "off")) && !wanted(&game("epic", &["controller", "playstation"], "")));
        assert!(!wanted(&game("manual", &[], "")) && !wanted(&game("steam", &["controller"], "on")) && !wanted(&game("emulator", &[], "on")));
    }
}
