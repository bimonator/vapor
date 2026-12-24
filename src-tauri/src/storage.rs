//! Saves disk space: Windows compression, moving to another drive, freezing into an archive.
//! Rule for all of it: the original is deleted only after the copy was read back and compared.
use crate::store::{self, Game, change_games, err, find};
use crate::{processes, runs, win, with_targets};
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Read, Seek, SeekFrom};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::SystemTime;
use tauri::{AppHandle, Emitter};
use windows_sys::Win32::Storage::FileSystem::{GetCompressedFileSizeW, INVALID_FILE_SIZE};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const LEVEL: i32 = 19;

/// Id of the game being worked on. One job at a time.
static BUSY: Mutex<Option<String>> = Mutex::new(None);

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

pub fn any_busy() -> bool {
    BUSY.lock().is_ok_and(|b| b.is_some())
}

pub fn busy(id: &str) -> bool {
    BUSY.lock().is_ok_and(|b| b.as_deref() == Some(id))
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

/// Windows' own compression for programs: files stay readable for every program.
fn compact(dir: &Path, on: bool) -> Result<(), String> {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let mut cmd = Command::new(Path::new(&root).join(r"System32\compact.exe"));
    cmd.arg(if on { "/c" } else { "/u" }).args(["/s", "/a", "/i", "/q", "/exe:xpress16k", "*"]);
    let status = cmd.current_dir(dir).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW).status();
    match status.map_err(err)? {
        s if s.success() => Ok(()),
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
    let disk = items.iter().filter(|i| !i.is_dir).map(|i| disk_size(&dir.join(&i.path), i.len)).sum();
    if let Some(real) = real {
        return Ok(Info { state: "moved", place: real.display().to_string(), size, disk, ..Info::default() });
    }
    let ntfs = drive(&dir)?.1.eq_ignore_ascii_case("ntfs");
    let saves = if ntfs { estimate(&dir, &items).saturating_sub(size.saturating_sub(disk)) } else { 0 };
    Ok(Info { state: "normal", place: String::new(), size, disk, saves, ntfs })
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

fn work(app: &AppHandle, id: &str, action: Action, target: Option<String>) -> Result<(), String> {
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

    let last = Mutex::new((String::new(), u64::MAX));
    let tick = |what: &str, done: u64, all: u64| {
        let percent = done * 100 / all.max(1);
        if let Ok(mut last) = last.lock()
            && (last.0 != what || last.1 != percent)
        {
            *last = (what.into(), percent);
            let _ = app.emit("storage-progress", format!("{}: {what} … {percent} %", game.name));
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
            Some(real) => move_back(&dir, &real, &tick),
            None if !game.archive.is_empty() => thaw(&game, &dir, &save, &tick),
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
            return Err("Platz sparen geht nur auf NTFS-Platten.".into());
        }
        let on = action == Action::Compress;
        if !on {
            room(&dir, total(&scan(&dir)?))?;
        }
        let _ = app.emit("storage-progress", format!("{}: {} …", game.name, if on { "Mache kleiner" } else { "Stelle volle Größe her" }));
        return compact(&dir, on);
    }
    let target = PathBuf::from(target.ok_or("Kein Zielordner gewählt")?.replace('/', r"\"));
    if !target.is_absolute() || !target.is_dir() {
        return Err("Zielordner nicht gefunden".into());
    }
    if inside(&win(&target.to_string_lossy()), &win(&dir.to_string_lossy())) {
        return Err("Der Zielordner liegt im Spielordner.".into());
    }
    if action == Action::Freeze {
        return freeze(&game, &dir, &target, &save, &tick);
    }
    if drive(&target)?.0 == mount {
        return Err("Bitte einen Ordner auf einer anderen Platte wählen.".into());
    }
    move_out(&dir, &target, &tick)
}

#[tauri::command]
pub async fn storage_run(app: AppHandle, id: String, action: Action, target: Option<String>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || work(&app, &id, action, target)).await.map_err(err)?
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
        let used = || items.iter().filter(|i| !i.is_dir).map(|i| disk_size(&dir.join(&i.path), i.len)).sum::<u64>();
        let size = total(&items);
        assert_eq!(used(), size);
        compact(&dir, true).unwrap();
        let (small, guess) = (used(), estimate(&dir, &items));
        assert!(small < size / 2, "{small} of {size}");
        assert!((size - small).abs_diff(guess) < size / 5, "saved {}, guessed {guess}", size - small);
        assert_eq!(content(&dir), before);
        compact(&dir, false).unwrap();
        assert_eq!((used(), content(&dir)), (size, before));
        fs::remove_dir_all(base).unwrap();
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
