//! Small copies of the pictures, made when they are first asked for: http://thumb.localhost/<width>/<file name in art>.
//! The webview keeps every picture it shows in memory, whole covers and banners would cost hundreds of MB.
use crate::art::image_ext;
use crate::store::data_dir;
use image::{DynamicImage, ImageEncoder, ImageReader, codecs::jpeg::JpegEncoder, codecs::png::PngEncoder, imageops::FilterType};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use tauri::http::{Request, Response, StatusCode, header};
use tauri::{AppHandle, UriSchemeResponder};

/// The same as WIDTHS in app.js.
const WIDTHS: [u32; 7] = [200, 300, 400, 800, 1280, 1920, 2560];

/// Width and file name of a request, None for anything that is not a plain name.
fn parse(path: &str) -> Option<(u32, &str)> {
    let (width, name) = path.trim_start_matches('/').split_once('/')?;
    let width = width.parse().ok().filter(|w| WIDTHS.contains(w))?;
    let plain = name.starts_with(|c: char| c.is_ascii_alphanumeric()) && name.chars().all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c));
    plain.then_some((width, name))
}

/// None: the picture is no wider than that, or cannot be read.
fn shrink(bytes: &[u8], width: u32) -> Option<Vec<u8>> {
    let reader = || ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok();
    if reader()?.into_dimensions().ok()?.0 <= width {
        return None;
    }
    let small = reader()?.decode().ok()?.resize(width, u32::MAX, FilterType::CatmullRom);
    let mut out = Vec::new();
    let clear = small.color().has_alpha() && small.to_rgba8().pixels().any(|p| p[3] < 255);
    if clear {
        let small = small.into_rgba8();
        PngEncoder::new(&mut out).write_image(&small, small.width(), small.height(), image::ExtendedColorType::Rgba8).ok()?;
    } else {
        DynamicImage::from(small.into_rgb8()).write_with_encoder(JpegEncoder::new_with_quality(&mut out, 86)).ok()?;
    }
    Some(out)
}

fn picture(data: &Path, width: u32, name: &str) -> Option<Vec<u8>> {
    let small = data.join("thumbs").join(format!("{width}-{name}"));
    if let Ok(bytes) = fs::read(&small) {
        return Some(bytes);
    }
    let whole = fs::read(data.join("art").join(name)).ok()?;
    let Some(bytes) = shrink(&whole, width) else { return Some(whole) };
    let _ = fs::write(&small, &bytes); // only a cache
    Some(bytes)
}

/// Copies of pictures that are gone.
fn tidy(data: &Path) {
    for file in fs::read_dir(data.join("thumbs")).into_iter().flatten().flatten() {
        let name = file.file_name().to_string_lossy().into_owned();
        if name.split_once('-').is_none_or(|(_, art)| !data.join("art").join(art).exists()) {
            let _ = fs::remove_file(file.path());
        }
    }
}

pub struct Job {
    data: PathBuf,
    width: u32,
    name: String,
    answer: UriSchemeResponder,
}

fn respond(answer: UriSchemeResponder, bytes: Option<Vec<u8>>) {
    let kind = bytes.as_deref().and_then(image_ext);
    let response = Response::builder()
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*") // stage.js reads the colours; other webviews get nothing, see ask()
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff");
    let response = match (kind, bytes) {
        (Some(kind), Some(bytes)) => response
            .header(header::CONTENT_TYPE, if kind == "jpg" { "image/jpeg".into() } else { format!("image/{kind}") })
            .header(header::CACHE_CONTROL, "max-age=31536000, immutable") // a new picture has a new name
            .body(bytes),
        _ => response.status(StatusCode::NOT_FOUND).body(Vec::new()),
    };
    if let Ok(response) = response {
        answer.respond(response);
    }
}

/// One thread for all: a whole library at once would need the memory this is here to save.
pub fn start() -> Sender<Job> {
    let (jobs, queue) = channel::<Job>();
    std::thread::spawn(move || {
        let mut tidied = false;
        for Job { data, width, name, answer } in queue {
            if !std::mem::replace(&mut tidied, true) {
                let _ = fs::create_dir_all(data.join("thumbs"));
                tidy(&data);
            }
            respond(answer, picture(&data, width, &name));
        }
    });
    jobs
}

pub fn ask(jobs: &Sender<Job>, app: &AppHandle, webview: &str, request: &Request<Vec<u8>>, answer: UriSchemeResponder) {
    // The pages of Steam and others run in a second webview.
    let wanted = parse(request.uri().path()).filter(|_| webview == "main");
    match (wanted, data_dir(app)) {
        (Some((width, name)), Ok(data)) => {
            let _ = jobs.send(Job { data, width, name: name.into(), answer });
        }
        _ => respond(answer, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, Rgba, RgbaImage};

    #[test]
    fn only_plain_names_in_known_widths() {
        assert_eq!(parse("/400/game_1_2_cover_3.jpg"), Some((400, "game_1_2_cover_3.jpg")));
        for bad in ["/400/", "/401/a.jpg", "/400/../games.json", "/400/..", "/400/.a", "/400/a/b.jpg", r"/400/a\b.jpg", "/400/%2e%2e%2fgames.json", "/400/C:a.jpg", "/a.jpg", ""] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn shrinks_and_keeps_transparency() {
        let png = |alpha| {
            let mut out = Cursor::new(Vec::new());
            RgbaImage::from_pixel(600, 900, Rgba([9, 9, 9, alpha])).write_to(&mut out, ImageFormat::Png).unwrap();
            out.into_inner()
        };
        let size = |b: &[u8]| ImageReader::new(Cursor::new(b)).with_guessed_format().unwrap().into_dimensions().unwrap();
        let (solid, clear) = (shrink(&png(255), 200).unwrap(), shrink(&png(9), 200).unwrap());
        assert_eq!((image_ext(&solid), size(&solid)), (Some("jpg"), (200, 300)));
        assert_eq!((image_ext(&clear), size(&clear)), (Some("png"), (200, 300)));
        assert!(shrink(&png(9), 800).is_none() && shrink(b"MZ", 200).is_none());
    }
}
