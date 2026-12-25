//! Saves disk space: Windows compression, moving to another drive, freezing into an archive.
//! Rule for all of it: the original is deleted only after the copy was read back and compared.
use crate::store::{self, Game, change_games, err, find};
use crate::{processes, runs, win, with_targets};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Read, Seek, SeekFrom};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::thread;
use std::time::{Duration, Instant, SystemTime};
use sysinfo::{DiskRefreshKind, Disks};
use tauri::{AppHandle, Emitter};
use windows_sys::Win32::Foundation::{ERROR_COMPRESSION_NOT_BENEFICIAL, ERROR_OBJECT_NOT_EXTERNALLY_BACKED};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_PROVIDER_COMPRESSION_XPRESS16K, FILE_READ_DATA, FILE_WRITE_ATTRIBUTES, GetCompressedFileSizeW, INVALID_FILE_SIZE, WOF_FILE_COMPRESSION_INFO_V1,
    WOF_PROVIDER_FILE, WofSetFileDataLocation,
};
use windows_sys::Win32::System::IO::DeviceIoControl;
use windows_sys::Win32::System::Ioctl::FSCTL_DELETE_EXTERNAL_BACKING;

const LEVEL: i32 = 19;
/// Wallpaper Engine is in the Steam library and runs all day, nobody is playing then.
const WALLPAPER: u64 = 431_960;

/// Id of the game being worked on. One job at a time.
static BUSY: Mutex<Option<String>> = Mutex::new(None);
/// Vapor is making games smaller on its own, and whether it should stop with that.
static AUTO: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);
/// The user asked for it: then it only pauses while somebody plays, until the user calls it off (CANCEL).
static PATIENT: AtomicBool = AtomicBool::new(false);
static CANCEL: AtomicBool = AtomicBool::new(false);

struct Job;

impl Job {
    fn start(id: &str) -> Result<Job, String> {
        let mut busy = BUSY.lock().map_err(err)?;
        if busy.is_some() {
            return Err("Es läuft schon ein Speicher-Vorgang. Bitte warten.".into());
        }
        *busy = Some(id.into());
        Ok(Job)
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        if let Ok(mut busy) = BUSY.lock() {
            *busy = None;
        }
    }
}

/// Something the user is waiting for. What Vapor does on its own just goes on next time.
pub fn any_busy() -> bool {
    if AUTO.load(SeqCst) { PATIENT.load(SeqCst) } else { BUSY.lock().is_ok_and(|b| b.is_some()) }
}

pub fn busy(id: &str) -> bool {
    BUSY.lock().is_ok_and(|b| b.as_deref() == Some(id))
}

/// The user comes first: ends the work Vapor does on its own and waits a moment until this game (None: any game) is free.
pub fn make_way(id: Option<&str>) {
    if !AUTO.load(SeqCst) {
        return;
    }
    STOP.store(true, SeqCst);
    for _ in 0..50 {
        if !BUSY.lock().is_ok_and(|b| b.is_some() && (id.is_none() || b.as_deref() == id)) {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
}

/// Before an update. What Vapor does on its own can wait, the rest and a running game cannot.
pub fn may_restart(app: &AppHandle) -> Result<(), String> {
    let asked = AUTO.load(SeqCst) && PATIENT.load(SeqCst);
    if !asked {
        make_way(None);
    }
    if asked || BUSY.lock().is_ok_and(|b| b.is_some()) {
        return Err("Vapor arbeitet gerade an deinen Spielen. Bitte danach aktualisieren".into());
    }
    if playing(app) { Err("Es läuft gerade ein Spiel. Bitte danach aktualisieren".into()) } else { Ok(()) }
}

pub fn frozen(game: &Game) -> bool {
    !game.archive.is_empty() && !Path::new(&game.dir).exists()
}

// --- files of a game ---

#[derive(PartialEq, Debug)]
struct Item {
    path: PathBuf,
    is_dir: bool,
    len: u64,
    modified: Option<SystemTime>,
}

/// Everything below `dir`, paths relative to it. Links are refused: following them could copy or delete foreign files.
fn scan(dir: &Path) -> Result<Vec<Item>, String> {
    fn walk(root: &Path, sub: &Path, out: &mut Vec<Item>) -> io::Result<()> {
        for entry in fs::read_dir(root.join(sub))? {
            let entry = entry?;
            let meta = entry.metadata()?;
            let path = sub.join(entry.file_name());
            if meta.file_type().is_symlink() {
                return Err(io::Error::other(format!("Verknüpfter Ordner im Spiel: {}", path.display())));
            }
            let is_dir = meta.is_dir();
            // A folder's date changes without its content changing.
            let modified = if is_dir { None } else { meta.modified().ok() };
            out.push(Item { path: path.clone(), is_dir, len: if is_dir { 0 } else { meta.len() }, modified });
            if is_dir {
                walk(root, &path, out)?;
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(dir, Path::new(""), &mut out).map_err(|e| format!("{}: {e}", dir.display()))?;
    out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(out)
}

fn total(items: &[Item]) -> u64 {
    items.iter().map(|i| i.len).sum()
}

fn disk_size(file: &Path, len: u64) -> u64 {
    let wide: Vec<u16> = r"\\?\".encode_utf16().chain(file.as_os_str().encode_wide()).chain([0]).collect();
    let mut high = 0;
    // SAFETY: `wide` is null-terminated and both pointers outlive the call.
    let low = unsafe { GetCompressedFileSizeW(wide.as_ptr(), &mut high) };
    if low == INVALID_FILE_SIZE && io::Error::last_os_error().raw_os_error() != Some(0) {
        return len;
    }
    (u64::from(high) << 32) | u64::from(low)
}

/// Bytes really used on the disk.
fn used(dir: &Path, items: &[Item]) -> u64 {
    items.iter().filter(|i| !i.is_dir).map(|i| disk_size(&dir.join(&i.path), i.len)).sum()
}

/// Bytes that Windows compression would save, from up to 400 samples spread over the game.
fn estimate(dir: &Path, items: &[Item]) -> u64 {
    const CHUNK: u64 = 16 * 1024;
    let size = total(items);
    let step = (size / 400).max(CHUNK);
    let (mut start, mut next, mut raw, mut packed) = (0, 0, 0, 0);
    for item in items {
        let end = start + item.len;
        if next < end
            && let Ok(mut file) = File::open(dir.join(&item.path))
        {
            while next < end {
                let mut buf = Vec::new();
                let read = file.seek(SeekFrom::Start(next - start)).and_then(|_| (&mut file).take(CHUNK).read_to_end(&mut buf));
                if read.is_ok() && !buf.is_empty() {
                    raw += buf.len() as u64;
                    packed += zstd::bulk::compress(&buf, 1).map_or(buf.len(), |p| p.len().min(buf.len())) as u64;
                }
                next += step;
            }
        }
        next = next.max(end);
        start = end;
    }
    if raw == 0 { 0 } else { (size as f64 * (raw - packed) as f64 / raw as f64) as u64 }
}

/// (mount point, file system, free bytes) of the drive holding `path`.
pub fn drive(path: &Path) -> Result<(String, String, u64), String> {
    let path = win(&path.to_string_lossy()) + r"\";
    sysinfo::Disks::new_with_refreshed_list()
        .iter()
        .map(|d| (d.mount_point().to_string_lossy().to_lowercase(), d.file_system().to_string_lossy().into_owned(), d.available_space()))
        .filter(|(mount, ..)| path.starts_with(mount.as_str()))
        .max_by_key(|(mount, ..)| mount.len())
        .ok_or_else(|| "Laufwerk nicht gefunden".into())
}

fn room(path: &Path, need: u64) -> Result<(), String> {
    let (mount, _, free) = drive(path)?;
    // Keep 1 GB free so that Windows and the game stay usable.
    let need = need + (1 << 30);
    if free < need {
        return Err(format!("Zu wenig Platz auf {mount}: {} GB nötig, {} GB frei", need >> 30, free >> 30));
    }
    Ok(())
}

// --- progress ---

/// Called with (what, bytes done, bytes in total).
type Tick<'a> = &'a dyn Fn(&str, u64, u64);

/// Bytes a drive has read and written since Windows started, by every program.
struct Flow {
    disks: Disks,
    mount: String,
}

impl Flow {
    fn new(mount: &str) -> Flow {
        Flow { disks: Disks::new_with_refreshed_list_specifics(DiskRefreshKind::nothing().with_io_usage()), mount: mount.into() }
    }

    fn bytes(&mut self) -> (u64, u64) {
        let Some(disk) = self.disks.list_mut().iter_mut().find(|d| d.mount_point().to_string_lossy().to_lowercase() == self.mount) else { return (0, 0) };
        disk.refresh_specifics(DiskRefreshKind::nothing().with_io_usage());
        let usage = disk.usage();
        (usage.total_read_bytes, usage.total_written_bytes)
    }
}

#[derive(Serialize, Clone)]
struct Progress<'a> {
    id: &'a str,
    name: &'a str,
    what: &'a str,
    done: u64,
    all: u64,
    /// Bytes per second on the drive of the game, reading and writing together.
    speed: u64,
    /// Seconds, None = too early to say.
    left: Option<u64>,
    /// Only while several games are made smaller one after the other.
    round: Option<Round>,
}

/// How far all games of a round are together.
#[derive(Serialize, Clone, PartialEq, Debug)]
struct Round {
    at: usize,
    of: usize,
    done: u64,
    all: u64,
    left: Option<u64>,
}

/// One game's turn in a round. `before`: bytes of the games before it, `todo`: its own, `spent`: time worked so far without pauses.
struct Turn {
    at: usize,
    of: usize,
    before: u64,
    todo: u64,
    all: u64,
    spent: Duration,
    began: Instant,
}

impl Turn {
    /// `done` of `all` is what this run says. After a pause it only counts the files that are left, the others are done already.
    fn round(&self, done: u64, all: u64) -> Round {
        let done = self.before + (self.todo + done).saturating_sub(all).min(self.todo);
        Round { at: self.at, of: self.of, done, all: self.all, left: time_left(self.spent + self.began.elapsed(), done, self.all) }
    }
}

/// Turns ticks into speed and time left. A new `what` starts from zero.
struct Meter {
    flow: Flow,
    what: String,
    began: Instant,
    seen: Instant,
    bytes: u64,
    speed: f64,
}

impl Meter {
    const PAUSE: Duration = Duration::from_millis(400);

    fn new(mount: &str) -> Meter {
        Meter { flow: Flow::new(mount), what: String::new(), began: Instant::now(), seen: Instant::now(), bytes: 0, speed: 0. }
    }

    /// (bytes per second, seconds left), None = the last answer is still fresh.
    fn read(&mut self, what: &str, done: u64, all: u64) -> Option<(u64, Option<u64>)> {
        let same = self.what == what;
        let gone = self.seen.elapsed();
        if same && gone < Self::PAUSE {
            return None;
        }
        let (read, written) = self.flow.bytes();
        let bytes = read + written;
        if same {
            let now = bytes.saturating_sub(self.bytes) as f64 / gone.as_secs_f64();
            self.speed = if self.speed == 0. { now } else { self.speed * 0.7 + now * 0.3 };
        } else {
            (self.what, self.began, self.speed) = (what.into(), Instant::now(), 0.);
        }
        (self.seen, self.bytes) = (Instant::now(), bytes);
        Some((self.speed as u64, time_left(self.began.elapsed(), done, all)))
    }
}

fn time_left(gone: Duration, done: u64, all: u64) -> Option<u64> {
    let known = done > 0 && gone >= Duration::from_secs(2);
    known.then(|| (gone.as_secs_f64() * all.saturating_sub(done) as f64 / done as f64) as u64)
}

struct Counted<'a, R> {
    inner: R,
    what: &'a str,
    done: &'a mut u64,
    all: u64,
    tick: Tick<'a>,
}

impl<R: Read> Read for Counted<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        *self.done += n as u64;
        (self.tick)(self.what, *self.done, self.all);
        Ok(n)
    }
}

fn equal(a: impl Read, b: impl Read) -> io::Result<bool> {
    const BUF: usize = 1 << 20;
    let (mut a, mut b) = (a, b);
    let (mut x, mut y) = (Vec::with_capacity(BUF), Vec::with_capacity(BUF));
    loop {
        x.clear();
        y.clear();
        a.by_ref().take(BUF as u64).read_to_end(&mut x)?;
        b.by_ref().take(BUF as u64).read_to_end(&mut y)?;
        if x != y {
            return Ok(false);
        }
        if x.is_empty() {
            return Ok(true);
        }
    }
}

// --- archive ---

fn pack(dir: &Path, items: &[Item], file: &Path, tick: Tick) -> io::Result<()> {
    let mut zstd = zstd::Encoder::new(BufWriter::new(File::create(file)?), LEVEL)?;
    zstd.include_checksum(true)?;
    zstd.multithread(std::thread::available_parallelism().map_or(1, |n| n.get() as u32))?;
    let mut tar = tar::Builder::new(zstd);
    let (mut done, all) = (0, total(items));
    for item in items {
        let path = dir.join(&item.path);
        if item.is_dir {
            tar.append_dir(&item.path, &path)?;
            continue;
        }
        let source = File::open(&path)?;
        let mut header = tar::Header::new_gnu();
        header.set_metadata(&source.metadata()?);
        tar.append_data(&mut header, &item.path, Counted { inner: source, what: "Packe", done: &mut done, all, tick })?;
    }
    let out = tar.into_inner()?.finish()?;
    out.into_inner().map_err(|e| e.into_error())?.sync_all()
}

/// Reads the whole archive back and compares every byte with the original files.
fn verify(dir: &Path, items: &[Item], file: &Path, tick: Tick) -> io::Result<()> {
    let differs = |path: &Path| io::Error::other(format!("Archiv stimmt nicht mit dem Original überein: {}", path.display()));
    let mut tar = tar::Archive::new(zstd::Decoder::new(File::open(file)?)?);
    let (mut done, all) = (0, total(items));
    let mut expected = items.iter();
    for entry in tar.entries()? {
        let entry = entry?;
        let path = entry.path()?.into_owned();
        let item = expected.next().filter(|i| i.path == path).ok_or_else(|| differs(&path))?;
        if item.is_dir != entry.header().entry_type().is_dir() {
            return Err(differs(&path));
        }
        if !item.is_dir {
            let original = File::open(dir.join(&path))?;
            if !equal(Counted { inner: entry, what: "Prüfe", done: &mut done, all, tick }, original)? {
                return Err(differs(&path));
            }
        }
    }
    if let Some(missing) = expected.next() {
        return Err(differs(&missing.path));
    }
    // The checksum sits behind the last entry, where the tar reader no longer looks.
    io::copy(&mut tar.into_inner(), &mut io::sink()).map(drop)
}

fn unpack(file: &Path, dir: &Path, tick: Tick) -> io::Result<()> {
    let source = File::open(file)?;
    let all = source.metadata()?.len();
    let mut done = 0;
    let counted = Counted { inner: source, what: "Entpacke", done: &mut done, all, tick };
    let mut tar = tar::Archive::new(zstd::Decoder::new(counted)?);
    fs::create_dir_all(dir)?;
    for entry in tar.entries()? {
        let mut entry = entry?;
        let kind = entry.header().entry_type();
        // false: the path would leave `dir`.
        if !(kind.is_file() || kind.is_dir()) || !entry.unpack_in(dir)? {
            return Err(io::Error::other("Unerwarteter Eintrag im Archiv"));
        }
    }
    io::copy(&mut tar.into_inner(), &mut io::sink()).map(drop)
}

// --- jobs ---

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    name.into()
}

fn in_use(e: io::Error) -> String {
    format!("Der Spielordner ist in Benutzung oder gesperrt: {e}")
}

fn leftover(path: &Path) -> impl Fn(io::Error) -> String {
    let path = path.display().to_string();
    move |e| format!("Fertig, aber {path} ließ sich nicht löschen: {e}. Bitte von Hand löschen.")
}

/// Steam's note that the game is installed. Without the folder it would make Steam download the game again.
fn manifest(game: &Game, dir: &Path) -> Option<PathBuf> {
    let id = game.steam_id.filter(|_| game.source == "steam")?;
    Some(dir.parent()?.parent()?.join(format!("appmanifest_{id}.acf")))
}

type Save<'a> = &'a dyn Fn(&str, u64) -> Result<(), String>;

fn freeze(game: &Game, dir: &Path, target: &Path, save: Save, tick: Tick) -> Result<(), String> {
    let name = dir.file_name().ok_or("Ungültiger Ordner")?;
    let file = with_suffix(&target.join(name), ".tar.zst");
    let kept = with_suffix(&file, ".acf");
    if file.exists() || kept.exists() {
        return Err(format!("{} gibt es schon", file.display()));
    }
    let items = scan(dir)?;
    let size = total(&items);
    room(target, size)?;

    let part = with_suffix(&file, ".gl-part");
    let packed = pack(dir, &items, &part, tick).and_then(|_| verify(dir, &items, &part, tick)).and_then(|_| fs::rename(&part, &file));
    if let Err(e) = packed {
        let _ = fs::remove_file(&part);
        return Err(err(e));
    }

    let manifest = manifest(game, dir).filter(|m| m.is_file());
    let old = with_suffix(dir, ".gl-old");
    let swap = || -> Result<(), String> {
        if let Some(m) = &manifest {
            fs::copy(m, &kept).map_err(err)?;
        }
        // Fails while any file is open, so nobody can write to the game from here on.
        fs::rename(dir, &old).map_err(in_use)?;
        if scan(&old)? != items {
            return Err("Das Spiel hat sich währenddessen geändert. Bitte noch einmal versuchen.".into());
        }
        if let Some(m) = &manifest {
            fs::remove_file(m).map_err(err)?;
        }
        save(&file.to_string_lossy(), size)
    };
    if let Err(e) = swap() {
        if old.exists() {
            fs::rename(&old, dir).map_err(|e2| format!("{e} Der Spielordner heißt jetzt {}: {e2}", old.display()))?;
        }
        if let Some(m) = manifest.filter(|m| !m.exists()) {
            fs::copy(&kept, &m).map_err(|e2| format!("{e} {} fehlt, Kopie: {}: {e2}", m.display(), kept.display()))?;
        }
        let _ = fs::remove_file(&file);
        let _ = fs::remove_file(&kept);
        return Err(e);
    }
    fs::remove_dir_all(&old).map_err(leftover(&old))
}

fn thaw(game: &Game, dir: &Path, save: Save, tick: Tick) -> Result<(), String> {
    let file = Path::new(&game.archive);
    if !file.is_file() {
        return Err(format!("{} nicht gefunden. Ist die Platte angeschlossen?", file.display()));
    }
    if dir.exists() {
        return Err(format!("{} gibt es schon", dir.display()));
    }
    let parent = dir.parent().ok_or("Ungültiger Ordner")?;
    fs::create_dir_all(parent).map_err(err)?;
    room(parent, game.archive_size)?;
    let part = with_suffix(dir, ".gl-part");
    if part.exists() {
        fs::remove_dir_all(&part).map_err(err)?;
    }
    let kept = with_suffix(file, ".acf");
    let manifest = manifest(game, dir).filter(|_| kept.is_file());
    let restore = || -> Result<(), String> {
        unpack(file, &part, tick).map_err(|e| format!("Archiv ist beschädigt oder nicht lesbar: {e}"))?;
        if total(&scan(&part)?) != game.archive_size {
            return Err("Archiv ist unvollständig".into());
        }
        if let Some(m) = &manifest {
            fs::copy(&kept, m).map_err(err)?;
        }
        fs::rename(&part, dir).map_err(err)?;
        save("", 0)
    };
    if let Err(e) = restore() {
        // The archive is still there, so what was unpacked can go.
        let _ = fs::remove_dir_all(&part);
        let _ = fs::remove_dir_all(dir);
        if let Some(m) = manifest {
            let _ = fs::remove_file(m);
        }
        return Err(e);
    }
    let _ = fs::remove_file(&kept);
    fs::remove_file(file).map_err(leftover(file))
}

/// Copies the folder and compares every file. `to` appears only when it is complete.
fn copy(from: &Path, to: &Path, tick: Tick) -> Result<Vec<Item>, String> {
    let items = scan(from)?;
    let all = total(&items);
    room(to.parent().ok_or("Ungültiger Ordner")?, all)?;
    let part = with_suffix(to, ".gl-part");
    if part.exists() {
        fs::remove_dir_all(&part).map_err(err)?;
    }
    let run = || -> io::Result<()> {
        fs::create_dir(&part)?;
        let mut done = 0;
        for item in &items {
            let target = part.join(&item.path);
            if item.is_dir {
                fs::create_dir(&target)?;
                continue;
            }
            tick("Kopiere", done, all);
            fs::copy(from.join(&item.path), &target)?;
            // Read-only files cannot be opened for writing; Windows flushes those itself.
            if let Ok(f) = OpenOptions::new().write(true).open(&target) {
                f.sync_all()?;
            }
            done += item.len;
        }
        let mut done = 0;
        for item in items.iter().filter(|i| !i.is_dir) {
            let source = Counted { inner: File::open(from.join(&item.path))?, what: "Prüfe", done: &mut done, all, tick };
            if !equal(source, File::open(part.join(&item.path))?)? {
                return Err(io::Error::other(format!("Kopie stimmt nicht: {}", item.path.display())));
            }
        }
        fs::rename(&part, to)
    };
    if let Err(e) = run() {
        let _ = fs::remove_dir_all(&part);
        return Err(err(e));
    }
    Ok(items)
}

/// Moves the folder and leaves a junction, so Steam and the other launchers still find it at the old place.
fn move_out(dir: &Path, target: &Path, tick: Tick) -> Result<(), String> {
    let to = target.join(dir.file_name().ok_or("Ungültiger Ordner")?);
    if to.exists() {
        return Err(format!("{} gibt es schon", to.display()));
    }
    let items = copy(dir, &to, tick)?;
    let old = with_suffix(dir, ".gl-old");
    let swap = || -> Result<(), String> {
        fs::rename(dir, &old).map_err(in_use)?;
        if scan(&old)? != items {
            return Err("Das Spiel hat sich währenddessen geändert. Bitte noch einmal versuchen.".into());
        }
        junction::create(&to, dir).map_err(|e| format!("Verknüpfung nicht möglich: {e}"))?;
        if scan(dir)?.len() != items.len() {
            return Err("Die Verknüpfung funktioniert nicht.".into());
        }
        Ok(())
    };
    if let Err(e) = swap() {
        if old.exists() {
            // Removes only the junction (or an empty folder), never content.
            let _ = fs::remove_dir(dir);
            fs::rename(&old, dir).map_err(|e2| format!("{e} Der Spielordner heißt jetzt {}: {e2}", old.display()))?;
        }
        let _ = fs::remove_dir_all(&to);
        return Err(e);
    }
    fs::remove_dir_all(&old).map_err(leftover(&old))
}

fn move_back(dir: &Path, real: &Path, tick: Tick) -> Result<(), String> {
    if !real.is_dir() {
        return Err(format!("{} nicht gefunden. Ist die Platte angeschlossen?", real.display()));
    }
    let home = with_suffix(dir, ".gl-new");
    if home.exists() {
        fs::remove_dir_all(&home).map_err(err)?;
    }
    let items = copy(real, &home, tick)?;
    // Same trick as above: the rename fails while a file is open.
    let old = with_suffix(real, ".gl-old");
    let swap = || -> Result<(), String> {
        fs::rename(real, &old).map_err(in_use)?;
        if scan(&old)? != items {
            return Err("Das Spiel hat sich währenddessen geändert. Bitte noch einmal versuchen.".into());
        }
        fs::remove_dir(dir).map_err(err)?;
        fs::rename(&home, dir).map_err(err)
    };
    if let Err(e) = swap() {
        if old.exists() {
            fs::rename(&old, real).map_err(|e2| format!("{e} Der Spielordner heißt jetzt {}: {e2}", old.display()))?;
        }
        if !dir.exists() {
            junction::create(real, dir).map_err(|e2| format!("{e} Das Spiel liegt in {}: {e2}", real.display()))?;
        }
        let _ = fs::remove_dir_all(&home);
        return Err(e);
    }
    fs::remove_dir_all(&old).map_err(leftover(&old))
}

/// Windows' own compression for programs (what compact.exe /exe does): the file stays readable for every program.
fn squeeze(file: &Path, on: bool) -> io::Result<()> {
    // Not for writing: read-only files can be done too, and the date stays.
    let open = OpenOptions::new().access_mode(FILE_READ_DATA | FILE_WRITE_ATTRIBUTES).open(file)?;
    let handle = open.as_raw_handle();
    if on {
        let how = WOF_FILE_COMPRESSION_INFO_V1 { Algorithm: FILE_PROVIDER_COMPRESSION_XPRESS16K, Flags: 0 };
        // SAFETY: the handle is open, `how` outlives the call and its size is given.
        let result = unsafe { WofSetFileDataLocation(handle, WOF_PROVIDER_FILE, (&raw const how).cast(), size_of_val(&how) as u32) };
        // An HRESULT carries the Windows error in its lower half.
        return match result as u32 & 0xFFFF {
            _ if result >= 0 => Ok(()),
            ERROR_COMPRESSION_NOT_BENEFICIAL => Ok(()),
            code => Err(io::Error::from_raw_os_error(code as i32)),
        };
    }
    let mut size = 0;
    // SAFETY: the handle is open, this call takes and gives no data.
    let ok = unsafe { DeviceIoControl(handle, FSCTL_DELETE_EXTERNAL_BACKING, std::ptr::null(), 0, std::ptr::null_mut(), 0, &mut size, std::ptr::null_mut()) };
    match io::Error::last_os_error() {
        e if ok == 0 && e.raw_os_error() != Some(ERROR_OBJECT_NOT_EXTERNALLY_BACKED as i32) => Err(e),
        _ => Ok(()),
    }
}

/// Bytes done within a file, guessed from what the drive has moved. Other programs use the drive too, so the end is only approached.
fn within(on: bool, (read, written): (u64, u64), len: u64) -> u64 {
    // Compressing reads the whole file, undoing it writes the whole file. The other direction only counts if Windows had the file in memory.
    let moved = if on { read.max(written / 2) } else { written.max(read / 2) };
    let share = moved as f64 / len.max(1) as f64;
    let share = if share < 0.9 { share } else { 1. - 0.1 * (-(share - 0.9) / 0.1).exp() };
    (share * len as f64) as u64
}

/// One file after the other, each is either done or untouched. Windows uses several cores for a file by itself.
fn compact(dir: &Path, on: bool, stop: &AtomicBool, tick: Tick) -> Result<(), String> {
    let mut files: Vec<(PathBuf, u64)> = scan(dir)?.into_iter().filter(|i| i.len > 0).map(|i| (dir.join(&i.path), i.len)).collect();
    // Only what is not in the wanted state yet, so a second run after an update is short.
    files.retain(|(file, len)| (disk_size(file, *len) < *len) != on);
    let all = files.iter().map(|f| f.1).sum();
    let mut flow = Flow::new(&drive(dir)?.0);
    let at = AtomicUsize::new(0);
    let what = if on { "Mache kleiner" } else { "Stelle volle Größe her" };
    let failed = thread::scope(|s| {
        let job = s.spawn(|| {
            let mut failed = 0;
            for (i, (file, _)) in files.iter().enumerate() {
                if stop.load(SeqCst) {
                    break;
                }
                at.store(i, SeqCst);
                failed += usize::from(squeeze(file, on).is_err());
            }
            failed
        });
        let (mut file, mut start) = (usize::MAX, (0, 0));
        while !job.is_finished() {
            let now = at.load(SeqCst);
            let bytes = flow.bytes();
            if now != file {
                (file, start) = (now, bytes);
            }
            // Windows does not say how far it is within a file, and one of 50 GB takes a quarter of an hour.
            let inside = within(on, (bytes.0.saturating_sub(start.0), bytes.1.saturating_sub(start.1)), files.get(now).map_or(0, |f| f.1));
            tick(what, files.iter().take(now).map(|f| f.1).sum::<u64>() + inside, all);
            thread::sleep(Duration::from_millis(100));
        }
        job.join()
    });
    match failed {
        Ok(0) => Ok(()),
        _ => Err("Windows konnte nicht alle Dateien bearbeiten (fehlende Rechte oder Dateien in Benutzung).".into()),
    }
}

// --- commands ---

fn inside(path: &str, dir: &str) -> bool {
    path == dir || path.starts_with(&format!("{dir}\\"))
}

/// Install folders come from other programs' files and the registry. A wrong one must never be moved or deleted.
fn check_dir(game: &Game, others: &[Game], dir: &Path) -> Result<(), String> {
    let path = win(&dir.to_string_lossy());
    let own = std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let protected: Vec<String> = ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)", "ProgramData", "USERPROFILE", "APPDATA", "LOCALAPPDATA"]
        .iter()
        .filter_map(|v| std::env::var(v).ok())
        .chain(crate::steam::root().map(|r| r.to_string_lossy().into_owned()))
        .chain([own])
        .map(|p| win(&p))
        .collect();
    let allowed = |path: &str| {
        let shared = others.iter().any(|g| g.id != game.id && [&g.dir, &g.path].iter().any(|p| !p.is_empty() && inside(&win(p), path)));
        // Nothing below these either: a forged manifest could name the documents folder.
        let system = ["SystemRoot", "USERPROFILE"].iter().any(|v| std::env::var(v).is_ok_and(|w| inside(path, &win(&w))));
        // Network and device paths (\\server, \\?\, \\.\) would slip past the comparisons.
        !path.starts_with(r"\\") && Path::new(path).file_name().is_some() && !protected.iter().any(|p| inside(p, path)) && !shared && !system
    };
    let plain = dir.is_absolute() && !path.split('\\').any(|p| p == "..");
    // The same folder can be written in other ways (short names, trailing dots, links), so check where it really is.
    let real = fs::canonicalize(dir).ok().map(|p| {
        let p = p.to_string_lossy();
        win(p.strip_prefix(r"\\?\").filter(|rest| !rest.starts_with(r"UNC\")).unwrap_or(&p))
    });
    if !plain || !allowed(&path) || real.is_some_and(|r| !allowed(&r)) {
        return Err("Für diesen Ordner ist das nicht möglich.".into());
    }
    Ok(())
}

fn locate(app: &AppHandle, id: &str) -> Result<(Game, PathBuf), String> {
    let games = store::games(app)?;
    let game = games.iter().find(|g| g.id == id).cloned().ok_or("Spiel nicht gefunden")?;
    if game.source == "emulator" {
        return Err("Bei emulierten Spielen ist das nicht möglich.".into());
    }
    if game.missing {
        return Err("Spiel ist nicht installiert".into());
    }
    let dir = PathBuf::from(game.dir.replace('/', r"\").trim_end_matches('\\'));
    check_dir(&game, &games, &dir)?;
    if let Ok(real) = fs::read_link(&dir) {
        check_dir(&game, &games, &real)?;
    }
    Ok((game, dir))
}

#[derive(Serialize, Default)]
pub struct Info {
    /// "normal", "moved", "frozen", "unset" (own game without a folder) or "none" (nothing can be done here).
    state: &'static str,
    /// Where the files are if not in the install folder.
    place: String,
    size: u64,
    /// Bytes really used, smaller than size if compressed.
    disk: u64,
    /// Estimate of what compressing would still save.
    saves: u64,
    ntfs: bool,
    /// Compressing it (again) frees enough to be worth the time.
    worth: bool,
    /// Uses DirectStorage, which loads compressed files more slowly. Vapor leaves such games alone unless told to.
    direct: bool,
    /// Bytes in files that are not compressed yet.
    #[serde(skip)]
    todo: u64,
}

/// `packed`: bytes it used after it was last compressed, 0 = never. Then only growth counts: some files never get smaller and would be tried forever.
fn worth(size: u64, disk: u64, saves: u64, packed: u64) -> bool {
    let enough = (1 << 30).max(size / 20);
    if packed == 0 { saves > enough } else { disk > packed + enough }
}

fn info(app: &AppHandle, id: &str) -> Result<Info, String> {
    let game = store::game(app, id)?;
    if game.source == "emulator" || game.missing {
        return Ok(Info { state: "none", ..Info::default() });
    }
    if game.dir.is_empty() {
        return Ok(Info { state: "unset", ..Info::default() });
    }
    let Ok((game, dir)) = locate(app, id) else { return Ok(Info { state: "none", ..Info::default() }) };
    if frozen(&game) {
        let disk = fs::metadata(&game.archive).map(|m| m.len()).unwrap_or_default();
        return Ok(Info { state: "frozen", place: game.archive, size: game.archive_size, disk, ..Info::default() });
    }
    let real = fs::read_link(&dir).ok();
    if let Some(real) = real.as_ref().filter(|r| !r.is_dir()) {
        return Ok(Info { state: "moved", place: real.display().to_string(), ..Info::default() });
    }
    if !dir.is_dir() {
        return Ok(Info { state: "none", ..Info::default() });
    }
    let items = scan(&dir)?;
    let size = total(&items);
    let (mut disk, mut todo) = (0, 0);
    for item in items.iter().filter(|i| !i.is_dir) {
        let bytes = disk_size(&dir.join(&item.path), item.len);
        disk += bytes;
        todo += if bytes < item.len { 0 } else { item.len };
    }
    if let Some(real) = real {
        return Ok(Info { state: "moved", place: real.display().to_string(), size, disk, ..Info::default() });
    }
    let ntfs = drive(&dir)?.1.eq_ignore_ascii_case("ntfs");
    let saves = if ntfs { estimate(&dir, &items).saturating_sub(size.saturating_sub(disk)) } else { 0 };
    let saved = size.saturating_sub(disk);
    if saved != game.saved && !busy(id) {
        change_games(app, |games| {
            find(games, id)?.saved = saved;
            Ok(())
        })?;
    }
    let direct = items.iter().any(|i| i.path.file_name().is_some_and(|n| n.eq_ignore_ascii_case("dstorage.dll")));
    Ok(Info { state: "normal", place: String::new(), size, disk, saves, ntfs, worth: ntfs && worth(size, disk, saves, game.packed), direct, todo })
}

#[derive(Serialize, Clone)]
struct Share {
    name: String,
    size: u64,
}

/// What fills a drive. The rest up to `total` is everything else.
#[derive(Serialize, Clone)]
pub struct Drive {
    mount: String,
    total: u64,
    free: u64,
    programs: u64,
    /// The installed games of the library on it, the largest first.
    games: Vec<Share>,
}

/// Bytes of the files below `dir`, as far as they may be read. Links and the folders in `not` (as from `win`) are left out.
fn weight(dir: &Path, not: &HashSet<String>) -> u64 {
    let size = |entry: fs::DirEntry| {
        let meta = entry.metadata().ok()?;
        if meta.file_type().is_symlink() {
            return None;
        }
        let path = entry.path();
        Some(if !meta.is_dir() { meta.len() } else if not.contains(&win(&path.to_string_lossy())) { 0 } else { weight(&path, not) })
    };
    fs::read_dir(dir).into_iter().flatten().flatten().filter_map(size).sum()
}

fn measure(mount: &str, total: u64, free: u64, games: &[(PathBuf, &Game)]) -> Drive {
    let dirs: HashSet<String> = games.iter().map(|(dir, _)| win(&dir.to_string_lossy())).collect();
    let mut shares: Vec<Share> = games
        .iter()
        .map(|(dir, g)| {
            // A packed game is one file, a compressed one takes less than its files say.
            let size = if dir.is_file() { fs::metadata(dir).map_or(0, |m| m.len()) } else { weight(dir, &HashSet::new()).saturating_sub(g.saved) };
            Share { name: g.name.clone(), size }
        })
        .filter(|s| s.size > 0)
        .collect();
    shares.sort_by_key(|s| std::cmp::Reverse(s.size));
    let own = std::env::var_os("LOCALAPPDATA").map(|dir| PathBuf::from(dir).join("Programs")).filter(|dir| win(&dir.to_string_lossy()).starts_with(mount));
    let programs = ["Program Files", "Program Files (x86)", "ProgramData"].iter().map(|name| Path::new(mount).join(name)).chain(own).map(|dir| weight(&dir, &dirs)).sum();
    Drive { mount: mount.to_uppercase(), total, free, programs, games: shares }
}

/// The drives that hold games. Walking through all folders takes a while, so what lies on them is counted again only after ten minutes or if `fresh`.
#[tauri::command]
pub async fn drives(app: AppHandle, fresh: bool) -> Result<Vec<Drive>, String> {
    static KNOWN: Mutex<Option<(Instant, Vec<Drive>)>> = Mutex::new(None);
    let look = move || {
        // Held all the time: a second question waits for the same answer.
        let mut known = KNOWN.lock().map_err(err)?;
        let disks: Vec<(String, u64, u64)> =
            Disks::new_with_refreshed_list().iter().map(|d| (d.mount_point().to_string_lossy().to_lowercase(), d.total_space(), d.available_space())).collect();
        if let Some((_, list)) = known.as_mut().filter(|(at, _)| !fresh && at.elapsed() < Duration::from_secs(600)) {
            for drive in list.iter_mut() {
                if let Some((_, _, free)) = disks.iter().find(|(mount, ..)| mount.eq_ignore_ascii_case(&drive.mount)) {
                    drive.free = *free;
                }
            }
            return Ok(list.clone());
        }
        let games = store::games(&app)?;
        let mut places: Vec<(PathBuf, &Game)> = Vec::new();
        for g in games.iter().filter(|g| !g.missing && !g.dir.is_empty() && g.source != "emulator") {
            let dir = if frozen(g) { PathBuf::from(&g.archive) } else { fs::read_link(&g.dir).unwrap_or_else(|_| PathBuf::from(&g.dir)) };
            let new = !places.iter().any(|(other, _)| win(&other.to_string_lossy()) == win(&dir.to_string_lossy()));
            if dir.exists() && new {
                places.push((dir, g));
            }
        }
        let list: Vec<Drive> = thread::scope(|scope| {
            let jobs: Vec<_> = disks
                .iter()
                .filter_map(|(mount, total, free)| {
                    let here: Vec<_> = places.iter().filter(|(dir, _)| win(&dir.to_string_lossy()).starts_with(mount.as_str())).cloned().collect();
                    (!here.is_empty()).then(|| scope.spawn(move || measure(mount, *total, *free, &here)))
                })
                .collect();
            jobs.into_iter().filter_map(|job| job.join().ok()).collect()
        });
        *known = Some((Instant::now(), list.clone()));
        Ok(list)
    };
    tauri::async_runtime::spawn_blocking(look).await.map_err(err)?
}

/// Own games only have an .exe; the user names the folder once instead of the launcher guessing it.
#[tauri::command]
pub fn set_dir(app: AppHandle, id: String, dir: String) -> Result<(), String> {
    change_games(&app, |games| {
        let others = games.clone();
        let game = find(games, &id)?;
        let path = PathBuf::from(dir.replace('/', r"\").trim_end_matches('\\'));
        if game.source == "emulator" || !game.dir.is_empty() || !path.is_dir() {
            return Err("Ordner kann nicht festgelegt werden".into());
        }
        if !inside(&win(&game.path), &win(&dir)) {
            return Err("Das Programm des Spiels liegt nicht in diesem Ordner.".into());
        }
        check_dir(game, &others, &path)?;
        game.dir = path.to_string_lossy().into_owned();
        Ok(())
    })
}

#[tauri::command]
pub async fn storage_info(app: AppHandle, id: String) -> Result<Info, String> {
    tauri::async_runtime::spawn_blocking(move || info(&app, &id)).await.map_err(err)?
}

#[derive(Deserialize, PartialEq, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Compress,
    Uncompress,
    Move,
    Freeze,
    Restore,
}

/// Returns the bytes that compressing has freed, 0 for everything else.
fn work(app: &AppHandle, id: &str, action: Action, target: Option<String>, stop: &AtomicBool, turn: Option<&Turn>) -> Result<u64, String> {
    let _job = Job::start(id)?;
    let (game, dir) = locate(app, id)?;
    let exes = processes(&mut sysinfo::System::new());
    if with_targets(vec![game.clone()]).iter().any(|g| exes.iter().any(|e| runs(g, e))) {
        return Err("Das Spiel läuft gerade.".into());
    }
    let compacting = matches!(action, Action::Compress | Action::Uncompress);
    // Steam keeps its list of installed games in memory and could update the game meanwhile.
    if !compacting && game.source == "steam" && exes.iter().any(|e| win(e).ends_with(r"\steam.exe")) {
        return Err("Bitte erst Steam ganz beenden (Steam, Beenden).".into());
    }

    let meter = Mutex::new(Meter::new(&drive(&dir)?.0));
    let tick = |what: &str, done: u64, all: u64| {
        if let Some((speed, left)) = meter.lock().ok().and_then(|mut m| m.read(what, done, all)) {
            let _ = app.emit("storage-progress", Progress { id, name: &game.name, what, done, all, speed, left, round: turn.map(|t| t.round(done, all)) });
        }
    };
    let save = |archive: &str, size: u64| {
        change_games(app, |games| {
            let game = find(games, id)?;
            game.archive = archive.into();
            game.archive_size = size;
            Ok(())
        })
    };

    let real = fs::read_link(&dir).ok();
    if action == Action::Restore {
        return match real {
            Some(real) => move_back(&dir, &real, &tick).map(|()| 0),
            None if !game.archive.is_empty() => thaw(&game, &dir, &save, &tick).map(|()| 0),
            None => Err("Das Spiel liegt schon an seinem Platz.".into()),
        };
    }
    if real.is_some() || !game.archive.is_empty() {
        return Err("Bitte das Spiel zuerst entpacken oder zurücklegen.".into());
    }
    if !dir.is_dir() {
        return Err(format!("{} nicht gefunden", dir.display()));
    }
    let (mount, format, _) = drive(&dir)?;
    if compacting {
        if !format.eq_ignore_ascii_case("ntfs") {
            return Err("Verkleinern geht nur auf NTFS-Platten.".into());
        }
        let on = action == Action::Compress;
        let items = scan(&dir)?;
        if !on {
            room(&dir, total(&items))?;
        }
        let before = used(&dir, &items);
        let result = compact(&dir, on, stop, &tick);
        let items = scan(&dir)?;
        let (size, disk) = (total(&items), used(&dir, &items));
        change_games(app, |games| {
            let game = find(games, id)?;
            game.saved = size.saturating_sub(disk);
            game.packed = if on && !stop.load(SeqCst) { disk } else { 0 };
            game.full = !on;
            Ok(())
        })?;
        return result.map(|()| before.saturating_sub(disk));
    }
    let target = PathBuf::from(target.ok_or("Kein Zielordner gewählt")?.replace('/', r"\"));
    if !target.is_absolute() || !target.is_dir() {
        return Err("Zielordner nicht gefunden".into());
    }
    if inside(&win(&target.to_string_lossy()), &win(&dir.to_string_lossy())) {
        return Err("Der Zielordner liegt im Spielordner.".into());
    }
    if action == Action::Freeze {
        return freeze(&game, &dir, &target, &save, &tick).map(|()| 0);
    }
    if drive(&target)?.0 == mount {
        return Err("Bitte einen Ordner auf einer anderen Platte wählen.".into());
    }
    move_out(&dir, &target, &tick).map(|()| 0)
}

fn playing(app: &AppHandle) -> bool {
    let games = store::games(app).unwrap_or_default();
    let wanted = with_targets(games.into_iter().filter(|g| !g.missing && !g.hidden && g.source != "emulator" && g.steam_id != Some(WALLPAPER)).collect());
    let exes = processes(&mut sysinfo::System::new());
    wanted.iter().any(|g| exes.iter().any(|e| runs(g, e)))
}

/// Waits until nobody plays and no other job runs. False = the user called it off.
fn wait(app: &AppHandle) -> bool {
    let _ = app.emit("storage-wait", ());
    let began = Instant::now();
    loop {
        for _ in 0..10 {
            if CANCEL.load(SeqCst) {
                return false;
            }
            thread::sleep(Duration::from_secs(1));
        }
        // A game that was just started takes a while to show up.
        if began.elapsed() >= Duration::from_secs(60) && BUSY.lock().is_ok_and(|b| b.is_none()) && !playing(app) {
            break;
        }
    }
    STOP.store(false, SeqCst);
    // Called off in this very moment: storage_stop sets CANCEL first.
    if CANCEL.load(SeqCst) {
        STOP.store(true, SeqCst);
        return false;
    }
    true
}

/// A launcher is changing the files right now.
fn updating(game: &Game) -> bool {
    let steam = || crate::steam::root().map(|root| crate::steam::downloads(&root)).unwrap_or_default();
    crate::loader::is_loading(&game.id) || (game.source == "steam" && steam().iter().any(|d| Some(d.0) == game.steam_id))
}

#[derive(Serialize, Clone, Default)]
struct Squeezed {
    freed: u64,
    count: u32,
    /// Names of the games with files that Windows could not work on.
    failed: Vec<String>,
}

/// Compresses every game that is worth it, one after the other, while nobody plays.
/// `patient`: goes on after a pause instead of giving up. While a round runs, this only makes that one patient (None).
fn squeeze_all(app: &AppHandle, patient: bool) -> Result<Option<Squeezed>, String> {
    struct Auto;
    impl Drop for Auto {
        fn drop(&mut self) {
            AUTO.store(false, SeqCst);
        }
    }
    let mut sum = Squeezed::default();
    if AUTO.swap(true, SeqCst) {
        PATIENT.fetch_or(patient, SeqCst);
        return Ok(None);
    }
    let _auto = Auto;
    PATIENT.store(patient, SeqCst);
    CANCEL.store(false, SeqCst);
    STOP.store(playing(app) || BUSY.lock().is_ok_and(|b| b.is_some()), SeqCst);
    // A game can also be started outside of Vapor.
    let watcher = app.clone();
    thread::spawn(move || {
        while AUTO.load(SeqCst) {
            thread::sleep(Duration::from_secs(10));
            if AUTO.load(SeqCst) && !STOP.load(SeqCst) && playing(&watcher) {
                STOP.store(true, SeqCst);
            }
        }
    });
    let mut list = Vec::new();
    for game in store::games(app)? {
        if CANCEL.load(SeqCst) || (STOP.load(SeqCst) && !PATIENT.load(SeqCst)) {
            return Ok(Some(sum));
        }
        if game.missing || game.hidden || game.full || game.dir.is_empty() || game.source == "emulator" || updating(&game) {
            continue;
        }
        // One game that cannot be read must not keep the others from their turn.
        if let Ok(i) = info(app, &game.id)
            && i.worth
            && !i.direct
        {
            list.push((game, i.todo));
        }
    }
    let all = list.iter().map(|g| g.1).sum();
    let saved = |id: &str| store::game(app, id).map_or(0, |g| g.saved);
    let (mut before, mut spent) = (0, Duration::ZERO);
    for (n, (game, todo)) in list.iter().enumerate() {
        let start = saved(&game.id);
        let mut failed = false;
        let go_on = loop {
            if STOP.load(SeqCst) && !(PATIENT.load(SeqCst) && wait(app)) {
                break false;
            }
            // A round can take hours: the user may have removed the game or wants it in full size by now.
            if updating(game) || store::game(app, &game.id).map_or(true, |g| g.hidden || g.full) {
                break true;
            }
            let turn = Turn { at: n + 1, of: list.len(), before, todo: *todo, all, spent, began: Instant::now() };
            failed = work(app, &game.id, Action::Compress, None, &STOP, Some(&turn)).is_err();
            spent += turn.began.elapsed();
            if failed && playing(app) {
                STOP.store(true, SeqCst);
            }
            // Interrupted: the same game again after the pause, what is done stays done.
            if !STOP.load(SeqCst) {
                break true;
            }
        };
        let freed = saved(&game.id).saturating_sub(start);
        sum.freed += freed;
        sum.count += u32::from(freed > 0);
        if !go_on {
            break;
        }
        if failed {
            sum.failed.push(game.name.clone());
        }
        before += todo;
    }
    Ok(Some(sum))
}

/// The result comes as an event: the page may have been loaded anew since the round began (another language).
#[tauri::command]
pub async fn storage_auto(app: AppHandle, patient: bool) -> Result<(), String> {
    let run = move || {
        if let Some(sum) = squeeze_all(&app, patient)? {
            app.emit("storage-done", sum).map_err(err)?;
        }
        Ok(())
    };
    tauri::async_runtime::spawn_blocking(run).await.map_err(err)?
}

/// The user switched it off. The file that is being worked on is finished first, Windows cannot be interrupted there.
#[tauri::command]
pub fn storage_stop() {
    CANCEL.store(true, SeqCst);
    STOP.store(true, SeqCst);
}

#[tauri::command]
pub async fn storage_run(app: AppHandle, id: String, action: Action, target: Option<String>) -> Result<u64, String> {
    let run = move || {
        make_way(None);
        work(&app, &id, action, target, &AtomicBool::new(false), None)
    };
    tauri::async_runtime::spawn_blocking(run).await.map_err(err)?
}

#[cfg(test)]
mod tests {
    use super::*;

    const QUIET: Tick = &|_, _, _| {};

    /// Fresh folder with a small "game": text, noise, an empty file, an empty folder, umlauts.
    fn sample(name: &str) -> (PathBuf, PathBuf, Vec<Item>) {
        let base = std::env::temp_dir().join(format!("gl-test-{name}-{}", store::now()));
        let dir = base.join(r"steamapps\common\Mein Spiel & 100%");
        fs::create_dir_all(dir.join(r"daten\leer")).unwrap();
        fs::create_dir_all(base.join("ziel")).unwrap();
        fs::write(dir.join("spiel.exe"), "text ".repeat(400_000)).unwrap();
        let mut x = 1u32;
        let noise: Vec<u8> = (0..300_000).map(|_| { x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); (x >> 24) as u8 }).collect();
        fs::write(dir.join(r"daten\Größe.pak"), noise).unwrap();
        fs::write(dir.join(r"daten\null"), "").unwrap();
        fs::write(base.join(r"steamapps\appmanifest_7.acf"), "manifest").unwrap();
        let items = scan(&dir).unwrap();
        (base, dir, items)
    }

    #[test]
    fn weighs_without_links_and_left_out_folders() {
        let (base, dir, items) = sample("weight");
        let all = total(&items);
        assert_eq!(weight(&base, &HashSet::new()), all + 8); // and the manifest
        junction::create(&dir, base.join(r"ziel\link")).unwrap();
        assert_eq!(weight(&base, &HashSet::new()), all + 8);
        assert_eq!(weight(&base, &HashSet::from([win(&dir.to_string_lossy())])), 8);
        assert_eq!(weight(&base.join("fehlt"), &HashSet::new()), 0);
        let game = Game { saved: 100, ..steam_game(&dir) };
        let drive = measure("x:\\", 1000, 10, &[(dir.clone(), &game)]);
        assert_eq!((drive.mount.as_str(), drive.programs, drive.games[0].size), ("X:\\", 0, all - 100));
        fs::remove_dir(base.join(r"ziel\link")).unwrap();
        fs::remove_dir_all(base).unwrap();
    }

    fn steam_game(dir: &Path) -> Game {
        Game { id: "a".into(), source: "steam".into(), steam_id: Some(7), dir: dir.to_string_lossy().into_owned(), ..Game::default() }
    }

    fn content(dir: &Path) -> Vec<Vec<u8>> {
        scan(dir).unwrap().iter().filter(|i| !i.is_dir).map(|i| fs::read(dir.join(&i.path)).unwrap()).collect()
    }

    #[test]
    fn freezes_and_thaws_identically() {
        let (base, dir, items) = sample("freeze");
        let (before, acf) = (content(&dir), base.join(r"steamapps\appmanifest_7.acf"));
        let saved = Mutex::new((String::new(), 0));
        let save = |a: &str, n: u64| { *saved.lock().unwrap() = (a.to_string(), n); Ok(()) };
        freeze(&steam_game(&dir), &dir, &base.join("ziel"), &save, QUIET).unwrap();
        assert!(!dir.exists() && !acf.exists());
        assert_eq!(fs::read_dir(dir.parent().unwrap()).unwrap().count(), 0);
        let (archive, archive_size) = saved.lock().unwrap().clone();
        let game = Game { archive: archive.clone(), archive_size, ..steam_game(&dir) };
        assert!(frozen(&game) && fs::metadata(&archive).unwrap().len() < total(&items) / 2);

        thaw(&game, &dir, &save, QUIET).unwrap();
        assert_eq!(content(&dir), before);
        assert_eq!(scan(&dir).unwrap().iter().map(|i| &i.path).collect::<Vec<_>>(), items.iter().map(|i| &i.path).collect::<Vec<_>>());
        assert_eq!(fs::read_to_string(acf).unwrap(), "manifest");
        assert_eq!(fs::read_dir(base.join("ziel")).unwrap().count(), 0);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn failed_freeze_leaves_the_game_alone() {
        let (base, dir, items) = sample("fail");
        let game = steam_game(&dir);
        let check = |what: &str| {
            assert_eq!(scan(&dir).unwrap(), items, "{what}");
            assert!(base.join(r"steamapps\appmanifest_7.acf").is_file(), "{what}");
            assert_eq!(fs::read_dir(base.join("ziel")).unwrap().count(), 0, "{what}");
            assert_eq!(fs::read_dir(dir.parent().unwrap()).unwrap().count(), 1, "{what}");
        };
        assert!(freeze(&game, &dir, &base.join("ziel"), &|_, _| Err("voll".into()), QUIET).is_err());
        check("library not saved");
        let open = File::open(dir.join("spiel.exe")).unwrap();
        assert!(freeze(&game, &dir, &base.join("ziel"), &|_, _| Ok(()), QUIET).is_err());
        check("file open");
        drop(open);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn damaged_archive_is_noticed_and_kept() {
        let (base, dir, items) = sample("damage");
        let file = base.join("a.tar.zst");
        pack(&dir, &items, &file, QUIET).unwrap();
        verify(&dir, &items, &file, QUIET).unwrap();
        let good = fs::read(&file).unwrap();
        fs::remove_dir_all(&dir).unwrap();
        let game = Game { archive: file.to_string_lossy().into_owned(), archive_size: total(&items), ..steam_game(&dir) };
        let mut flipped = good.clone();
        flipped[good.len() / 2] ^= 1;
        for bad in [flipped, good[..good.len() - 2].to_vec(), good[..good.len() / 2].to_vec()] {
            fs::write(&file, &bad).unwrap();
            assert!(thaw(&game, &dir, &|_, _| Ok(()), QUIET).is_err());
            assert!(file.is_file() && !dir.exists() && fs::read_dir(dir.parent().unwrap()).unwrap().count() == 0);
        }
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn verify_sees_a_changed_original() {
        let (base, dir, items) = sample("changed");
        let file = base.join("a.tar.zst");
        pack(&dir, &items, &file, QUIET).unwrap();
        fs::write(dir.join(r"daten\null"), "x").unwrap();
        assert!(verify(&dir, &items, &file, QUIET).is_err());
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn moves_out_and_back() {
        let (base, dir, items) = sample("move");
        let before = content(&dir);
        move_out(&dir, &base.join("ziel"), QUIET).unwrap();
        let real = fs::read_link(&dir).unwrap();
        assert_eq!(win(&real.to_string_lossy()), win(&base.join("ziel").join(dir.file_name().unwrap()).to_string_lossy()));
        assert_eq!(content(&dir), before);
        // A process started through the junction may report either path.
        let games = with_targets(vec![steam_game(&dir)]);
        assert!([&dir, &real].iter().all(|d| games.iter().any(|g| runs(g, &d.join("spiel.exe").to_string_lossy()))));
        // A game holding a file open must not lose its link.
        let open = File::open(real.join("spiel.exe")).unwrap();
        assert!(move_back(&dir, &real, QUIET).is_err());
        assert_eq!(content(&dir), before);
        drop(open);
        move_back(&dir, &real, QUIET).unwrap();
        assert!(fs::read_link(&dir).is_err() && !real.exists());
        assert_eq!((content(&dir), scan(&dir).unwrap().len()), (before, items.len()));
        assert_eq!(fs::read_dir(dir.parent().unwrap()).unwrap().count(), 1);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn compresses_and_estimates() {
        let (base, dir, items) = sample("compact");
        let before = content(&dir);
        let used = || used(&dir, &items);
        let size = total(&items);
        let (go, halt) = (AtomicBool::new(false), AtomicBool::new(true));
        let exe = dir.join("spiel.exe");
        let lock = |on: bool| {
            let mut rights = fs::metadata(&exe).unwrap().permissions();
            rights.set_readonly(on);
            fs::set_permissions(&exe, rights).unwrap();
        };
        assert_eq!(used(), size);
        compact(&dir, true, &halt, QUIET).unwrap();
        assert_eq!(used(), size);
        lock(true);
        compact(&dir, true, &go, QUIET).unwrap();
        let (small, guess) = (used(), estimate(&dir, &items));
        assert!(small < size / 2, "{small} of {size}");
        assert!((size - small).abs_diff(guess) < size / 5, "saved {}, guessed {guess}", size - small);
        assert_eq!(content(&dir), before);
        assert_eq!(scan(&dir).unwrap(), items); // the dates too
        compact(&dir, true, &go, QUIET).unwrap();
        assert_eq!(used(), small);
        compact(&dir, false, &go, QUIET).unwrap();
        assert_eq!((used(), content(&dir)), (size, before));
        lock(false);
        let open = OpenOptions::new().read(true).share_mode(0).open(&exe).unwrap();
        assert!(compact(&dir, true, &go, QUIET).is_err());
        drop(open);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn knows_what_is_worth_it_and_how_long_it_takes() {
        const GB: u64 = 1 << 30;
        assert!(worth(10 * GB, 10 * GB, 2 * GB, 0) && !worth(10 * GB, 10 * GB, GB / 2, 0) && !worth(100 * GB, 100 * GB, 4 * GB, 0));
        // Compressed before: an estimate that is too good does not count, an update that brought back 2 GB does.
        assert!(!worth(10 * GB, 7 * GB, 3 * GB, 7 * GB) && worth(12 * GB, 9 * GB, 0, 7 * GB));
        assert_eq!(time_left(Duration::from_secs(10), 25, 100), Some(30));
        assert_eq!((time_left(Duration::from_secs(1), 25, 100), time_left(Duration::from_secs(9), 0, 100)), (None, None));
    }

    #[test]
    fn counts_a_round_across_games_and_pauses() {
        let turn = Turn { at: 2, of: 3, before: 100, todo: 50, all: 300, spent: Duration::from_secs(10), began: Instant::now() };
        assert_eq!(turn.round(0, 50), Round { at: 2, of: 3, done: 100, all: 300, left: Some(20) });
        // After a pause 30 of its 50 are done already, and an update may have added files.
        assert_eq!((turn.round(5, 20).done, turn.round(20, 20).done, turn.round(0, 80).done), (135, 150, 100));
        // A download next to it writes a lot, the bar must not run ahead or reach the end of the file.
        assert_eq!((within(true, (40, 70), 100), within(true, (0, 50), 100), within(false, (30, 60), 100)), (40, 25, 60));
        assert!((90..1000).step_by(10).all(|read| (89..=100).contains(&within(true, (read, 0), 100))) && within(true, (5, 5), 0) == 0);
    }

    #[test]
    fn refuses_links_and_foreign_folders() {
        let (base, dir, _) = sample("guard");
        junction::create(base.join("ziel"), dir.join("link")).unwrap();
        assert!(scan(&dir).is_err());
        fs::remove_dir_all(base).unwrap();

        let game = |d: &str| Game { id: d.into(), source: "ea".into(), dir: d.into(), ..Game::default() };
        let others = [game(r"D:\Games\One"), game(r"D:\Games\Two")];
        let ok = |d: &str| check_dir(&game(d), &others, Path::new(d)).is_ok();
        assert!(ok(r"D:\Games\One") && ok(r"D:\Solo"));
        let windows = std::env::var("SystemRoot").unwrap();
        let home = std::env::var("USERPROFILE").unwrap();
        for bad in ["", r"D:\", r"D:\Games", r"Games\One", r"D:\Games\One\..", r"C:\Users", &windows, &format!(r"{windows}\System32"), &format!(r"{home}\Documents\x")] {
            assert!(!ok(bad), "{bad}");
        }
        // Network and device paths, and other spellings of protected folders.
        for bad in [r"\\server\share\Game", r"\\?\D:\Solo", r"\\.\D:\Solo", "//server/share/Game", &format!("{windows}."), &format!(r"{windows}.\System32")] {
            assert!(!ok(bad), "{bad}");
        }
    }
}
