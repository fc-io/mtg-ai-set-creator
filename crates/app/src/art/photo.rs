//! The image of Generate with Reference (`docs/art.md`), often a photo: one
//! part of a new version of the art comes from it ([`super::role`]). It lives in memory only, from
//! the file picker until its request has ended, was canceled or its dialog
//! closed, whichever drops the last [`Arc`](std::sync::Arc) of it. Nothing
//! writes it to the set, the settings, a cache or a log ([`Photo`]'s
//! `Debug` says only its size), and errors never name its file.
//!
//! `codex` and `curl` read images from files, so while one of them runs
//! the photo is also a [`PhotoFile`]: a private file in the system's
//! temporary folder, deleted as the run ends, fails or is canceled, and as
//! the app quits ([`remove_files`]). What a crash leaves, the next launch
//! deletes ([`sweep`]).

use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use anyhow::{Context as _, bail};
use image::{DynamicImage, ImageDecoder as _, ImageFormat, ImageReader};

/// The largest file read.
const MAX_BYTES: u64 = 50 * 1024 * 1024;
/// The long side it is scaled down to: enough for a face, quick to send.
const LONG_SIDE: u32 = 1536;
const JPEG_QUALITY: u8 = 92;
/// The most pixels a HEIC may have: twice an iPhone's 48 megapixels.
const MAX_PIXELS: u64 = 100_000_000;

/// A photo picked for one request, as it is sent: turned upright, scaled
/// down and encoded again as a JPEG, so without the camera's data (place,
/// time, device).
#[derive(PartialEq)]
pub struct Photo {
    jpeg: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

impl std::fmt::Debug for Photo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Photo({} × {})", self.width, self.height)
    }
}

impl Photo {
    /// The photo in the file at `path`. Errors don't name the file: they
    /// are shown in the status bar.
    pub fn read(path: &Path) -> anyhow::Result<Self> {
        let size = std::fs::metadata(path).context("The image can't be read")?.len();
        if size > MAX_BYTES {
            bail!("The image is larger than 50 MB");
        }
        Self::decode(&std::fs::read(path).context("The image can't be read")?)
    }

    /// The photo in `bytes`, a JPEG, PNG, WebP or HEIC file.
    pub fn decode(bytes: &[u8]) -> anyhow::Result<Self> {
        let mut image = if is_heif(bytes) { decode_heic(bytes)? } else { decode_other(bytes)? };
        if image.width().max(image.height()) > LONG_SIDE {
            image = image.resize(LONG_SIDE, LONG_SIDE, image::imageops::FilterType::CatmullRom);
        }
        let image = on_white(image);
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, JPEG_QUALITY).encode_image(&image)?;
        Ok(Self { jpeg, width: image.width(), height: image.height() })
    }

    /// What is sent.
    pub fn jpeg(&self) -> &[u8] {
        &self.jpeg
    }
}

/// `image` without transparency, on white: a see-through PNG of a sketch
/// would come out black on black.
fn on_white(image: DynamicImage) -> image::RgbImage {
    if !image.color().has_alpha() {
        return image.to_rgb8();
    }
    let image = image.to_rgba8();
    image::RgbImage::from_fn(image.width(), image.height(), |x, y| {
        let [r, g, b, alpha] = image.get_pixel(x, y).0.map(u32::from);
        image::Rgb([r, g, b].map(|channel| ((channel * alpha + 255 * (255 - alpha)) / 255) as u8))
    })
}

/// A JPEG, PNG or WebP, upright.
fn decode_other(bytes: &[u8]) -> anyhow::Result<DynamicImage> {
    let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    if !matches!(reader.format(), Some(ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP)) {
        bail!("Pick a JPEG, PNG, WebP or HEIC image");
    }
    let mut decoder = reader.into_decoder().context("The image can't be read")?;
    let orientation = decoder.orientation().context("The image can't be read")?;
    let mut image = DynamicImage::from_decoder(decoder).context("The image can't be read")?;
    image.apply_orientation(orientation);
    Ok(image)
}

/// An iPhone's HEIC, upright (the file's own rotation; its camera data's
/// says the same again and is left out) and with its colors in sRGB, as an
/// iPhone's are in Display P3.
fn decode_heic(bytes: &[u8]) -> anyhow::Result<DynamicImage> {
    let options = heifer::Options::new().with_max_pixels(MAX_PIXELS).with_fallback_to_coded_color(true);
    let image =
        heifer::decode_srgb_rgba8(bytes, &options).context("This HEIC image can't be read. Save it as a JPEG first")?;
    let (width, height) = (image.width, image.height);
    let pixels = image::RgbaImage::from_raw(width, height, image.data).context("The image can't be read")?;
    Ok(DynamicImage::ImageRgba8(pixels))
}

/// Whether `bytes` are HEIC or another HEIF (an ISO media file), which
/// the `image` crate can't read.
fn is_heif(bytes: &[u8]) -> bool {
    bytes.get(4..8) == Some(b"ftyp")
}

/// What the folders of [`PhotoFile`]s are called: this, the app's process
/// id, `-` and something random. Nothing in it says whose photo it is.
const FOLDER: &str = "mtg-photo-";

/// The folders there now, for [`remove_files`].
static FOLDERS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn folders() -> MutexGuard<'static, Vec<PathBuf>> {
    FOLDERS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A photo as a file, for as long as a program needs to read it: in a
/// folder only this user can open (on Unix; Windows' temporary folder is
/// the user's own), both deleted when this is dropped.
pub struct PhotoFile {
    folder: tempfile::TempDir,
    path: PathBuf,
}

impl PhotoFile {
    pub fn new(photo: &Photo) -> anyhow::Result<Self> {
        // Held until the file is written, so a quit either sees the folder
        // or stops it here.
        let mut listed = folders();
        if crate::cli_process::quitting() {
            bail!("the app is quitting");
        }
        let folder = tempfile::Builder::new()
            .prefix(&format!("{FOLDER}{}-", std::process::id()))
            .tempdir()
            .context("couldn't make a temporary folder")?;
        listed.push(folder.path().to_path_buf());
        let file = Self { path: folder.path().join("photo.jpg"), folder };
        let written = std::fs::write(&file.path, photo.jpeg());
        // Before `file` can drop: that takes the lock.
        drop(listed);
        written.context("couldn't write a temporary file")?;
        Ok(file)
    }

    /// A file for each of `images`, in order.
    pub fn all(images: &[super::role::RoleImage]) -> anyhow::Result<Vec<Self>> {
        images.iter().map(|image| Self::new(&image.image)).collect()
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for PhotoFile {
    fn drop(&mut self) {
        let folder = self.folder.path();
        std::fs::remove_dir_all(folder).ok();
        folders().retain(|listed| listed != folder);
    }
}

/// Deletes every [`PhotoFile`], as the app quits: that doesn't drop its
/// tasks. After [`crate::cli_process::quit`], so none is made afterwards.
pub fn remove_files() {
    for folder in std::mem::take(&mut *folders()) {
        std::fs::remove_dir_all(folder).ok();
    }
}

/// Deletes the photo folders in `temp`, and the empty ones Codex ran in
/// ([`super::codex::folder_of`]), left by an app that crashed or was
/// killed: those of processes that no longer run.
pub fn sweep(temp: &Path) {
    for entry in std::fs::read_dir(temp).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let photo = |name: &str| name.strip_prefix(FOLDER)?.split('-').next()?.parse().ok();
        let Some(pid) = name.to_str().and_then(|name| photo(name).or_else(|| super::codex::folder_of(name))) else {
            continue;
        };
        if left_behind(pid, &entry) {
            std::fs::remove_dir_all(entry.path()).ok();
        }
    }
}

/// Whether process `pid`, which made the folder `entry`, is gone.
#[cfg(unix)]
fn left_behind(pid: i32, _: &std::fs::DirEntry) -> bool {
    // SAFETY: a plain system call; signal 0 only asks whether it is there.
    pid > 1 && unsafe { libc::kill(pid, 0) } != 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
}

/// Whether the folder `entry` is older than any run (an hour).
#[cfg(not(unix))]
fn left_behind(pid: i32, entry: &std::fs::DirEntry) -> bool {
    pid as u32 != std::process::id()
        && entry
            .metadata()
            .and_then(|meta| meta.modified())
            .is_ok_and(|at| at.elapsed().is_ok_and(|age| age > std::time::Duration::from_secs(60 * 60)))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A photo file's bytes: a PNG no other test's is like, by `seed`.
    pub(crate) fn png(seed: u8, width: u32, height: u32) -> Vec<u8> {
        let image = image::RgbImage::from_fn(width, height, |x, y| {
            image::Rgb([seed.wrapping_add(x as u8), (y as u8).wrapping_mul(3), seed ^ (x * y) as u8])
        });
        let mut bytes = Vec::new();
        image.write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png).unwrap();
        bytes
    }

    /// Whether a photo folder in the temporary folder holds `jpeg`.
    pub(crate) fn in_temp(jpeg: &[u8]) -> bool {
        std::fs::read_dir(std::env::temp_dir())
            .unwrap()
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().starts_with(FOLDER))
            .any(|entry| std::fs::read(entry.path().join("photo.jpg")).is_ok_and(|bytes| bytes == jpeg))
    }

    #[test]
    fn a_photo_is_scaled_down_and_sent_as_a_plain_jpeg() {
        let photo = Photo::decode(&png(1, 2000, 1000)).unwrap();
        assert_eq!((photo.width, photo.height), (1536, 768));
        assert_eq!(image::guess_format(photo.jpeg()).unwrap(), ImageFormat::Jpeg);
        assert_eq!(format!("{photo:?}"), "Photo(1536 × 768)", "no bytes in a log");
        let small = Photo::decode(&png(1, 30, 40)).unwrap();
        assert_eq!((small.width, small.height), (30, 40));
    }

    /// A JPEG with an EXIF block: turned a quarter, and a marker text as a
    /// camera's would be.
    #[test]
    fn a_photo_is_turned_upright_and_loses_the_cameras_data() {
        let mut plain = Vec::new();
        image::RgbImage::new(40, 20).write_to(&mut Cursor::new(&mut plain), ImageFormat::Jpeg).unwrap();
        // TIFF, big-endian: Make (0x010f, ASCII, at 38) and Orientation
        // (0x0112) 6: turn it a quarter clockwise.
        let mut exif = b"Exif\0\0MM\0\x2a\0\0\0\x08\0\x02".to_vec();
        exif.extend(b"\x01\x0f\0\x02\0\0\0\x0a\0\0\0\x26");
        exif.extend(b"\x01\x12\0\x03\0\0\0\x01\0\x06\0\0");
        exif.extend(b"\0\0\0\0SECRETCAM\0");
        let mut bytes = plain[..2].to_vec();
        bytes.extend([0xff, 0xe1]);
        bytes.extend(((exif.len() + 2) as u16).to_be_bytes());
        bytes.extend(&exif);
        bytes.extend(&plain[2..]);
        let photo = Photo::decode(&bytes).unwrap();
        assert_eq!((photo.width, photo.height), (20, 40));
        let has = |bytes: &[u8], text: &[u8]| bytes.windows(text.len()).any(|window| window == text);
        assert!(has(&bytes, b"SECRETCAM"));
        assert!(!has(photo.jpeg(), b"SECRETCAM") && !has(photo.jpeg(), b"Exif"));
    }

    /// The colors in the middle of `photo`'s quarters, by name: top left,
    /// top right, bottom left, bottom right.
    fn quarters(photo: &Photo) -> [&'static str; 4] {
        let image = image::load_from_memory(photo.jpeg()).unwrap().to_rgb8();
        let (w, h) = image.dimensions();
        [(w / 4, h / 4), (w * 3 / 4, h / 4), (w / 4, h * 3 / 4), (w * 3 / 4, h * 3 / 4)].map(|(x, y)| {
            match image.get_pixel(x, y).0.map(|channel| channel > 120) {
                [true, false, false] => "red",
                [false, true, false] => "green",
                [false, false, true] => "blue",
                [true, true, true] => "white",
                _ => "?",
            }
        })
    }

    /// `turned.heic` is a generated pattern (red, green over blue, white;
    /// 96 × 64) that says to turn it a quarter clockwise, with a camera and
    /// a place in its EXIF; `tiled.heic` is the same pattern, not turned, at
    /// 1600 × 1200 in tiles, as an iPhone's photos are. Both made with
    /// macOS's `sips`.
    #[test]
    fn a_heic_is_turned_upright_and_loses_the_cameras_data() {
        let bytes = include_bytes!("../../tests/fixtures/turned.heic");
        let photo = Photo::decode(bytes).unwrap();
        assert_eq!((photo.width, photo.height), (64, 96));
        assert_eq!(quarters(&photo), ["blue", "red", "white", "green"]);
        let has = |bytes: &[u8], text: &[u8]| bytes.windows(text.len()).any(|window| window == text);
        assert!(has(bytes, b"SECRETCAM") && has(bytes, b"Exif"));
        assert!(!has(photo.jpeg(), b"SECRETCAM") && !has(photo.jpeg(), b"Exif"));
        let tiled = Photo::decode(include_bytes!("../../tests/fixtures/tiled.heic")).unwrap();
        assert_eq!((tiled.width, tiled.height), (1536, 1152));
        assert_eq!(quarters(&tiled), ["red", "green", "blue", "white"]);
    }

    #[test]
    fn a_see_through_drawing_is_on_white() {
        // A black line on nothing, the nothing black too.
        let drawing = image::RgbaImage::from_fn(40, 40, |x, _| image::Rgba([0, 0, 0, if x < 20 { 255 } else { 0 }]));
        let mut png = Vec::new();
        drawing.write_to(&mut Cursor::new(&mut png), ImageFormat::Png).unwrap();
        let shown = image::load_from_memory(Photo::decode(&png).unwrap().jpeg()).unwrap().to_rgb8();
        assert!(shown.get_pixel(5, 20).0[0] < 20 && shown.get_pixel(35, 20).0[0] > 235);
    }

    #[test]
    fn a_damaged_heic_is_an_error() {
        let bytes = include_bytes!("../../tests/fixtures/tiled.heic");
        for end in [12, 100, 700, bytes.len() / 2] {
            assert!(Photo::decode(&bytes[..end]).is_err(), "cut at {end}");
        }
    }

    #[test]
    fn reads_webp_and_says_what_it_cant_read() {
        let mut webp = Vec::new();
        image::RgbImage::new(8, 6).write_to(&mut Cursor::new(&mut webp), ImageFormat::WebP).unwrap();
        assert_eq!(Photo::decode(&webp).unwrap().width, 8);
        // A HEIF that isn't a readable HEIC.
        let heic = Photo::decode(b"\0\0\0\x18ftypheic\0\0\0\0mif1heic").unwrap_err().to_string();
        assert!(heic.contains("HEIC") && heic.contains("JPEG"), "{heic}");
        assert!(Photo::decode(b"GIF89a\x01\0\x01\0").unwrap_err().to_string().contains("Pick a JPEG"));
        assert!(Photo::decode(b"hello").is_err());
        let missing = Photo::read(Path::new("/nowhere/anna.jpg")).unwrap_err();
        assert!(!format!("{missing:#}").contains("anna"), "{missing:#}");
    }

    #[test]
    fn the_temporary_file_is_private_and_goes_with_its_guard() {
        let photo = Photo::decode(&png(2, 20, 20)).unwrap();
        let file = PhotoFile::new(&photo).unwrap();
        let (path, folder) = (file.path().to_path_buf(), file.path().parent().unwrap().to_path_buf());
        assert_eq!(std::fs::read(&path).unwrap(), photo.jpeg());
        assert!(folders().contains(&folder), "listed for a quit");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            assert_eq!(std::fs::metadata(&folder).unwrap().permissions().mode() & 0o777, 0o700);
        }
        drop(file);
        assert!(!folder.exists());
        assert!(!folders().contains(&folder));
    }

    #[test]
    #[cfg(unix)]
    fn a_launch_deletes_what_a_crash_left_and_nothing_else() {
        let temp = tempfile::tempdir().unwrap();
        // A process that has run and gone.
        let mut gone = std::process::Command::new("true").spawn().unwrap();
        let pid = gone.id();
        gone.wait().unwrap();
        let folder = |name: String| {
            let folder = temp.path().join(name);
            std::fs::create_dir(&folder).unwrap();
            std::fs::write(folder.join("photo.jpg"), "x").unwrap();
            folder
        };
        let left = folder(format!("{FOLDER}{pid}-abc"));
        let ours = folder(format!("{FOLDER}{}-abc", std::process::id()));
        let other = folder("mtg-photos-of-mine".into());
        // Those Codex ran in, empty.
        let run = |name: String| {
            let folder = temp.path().join(name);
            std::fs::create_dir(&folder).unwrap();
            folder
        };
        let left_run = run(format!("mtg-art-{pid}-0-codex"));
        let our_run = run(format!("mtg-art-{}-0-codex", std::process::id()));
        let others = [run(format!("mtg-art-{pid}-codex")), run(format!("mtg-art-{pid}-mine-codex"))];
        sweep(temp.path());
        assert!(!left.exists() && !left_run.exists());
        assert!(ours.exists() && other.exists() && our_run.exists());
        assert!(others.iter().all(|folder| folder.exists()));
    }
}
