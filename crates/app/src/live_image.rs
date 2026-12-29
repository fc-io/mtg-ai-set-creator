//! Images of the project's files that follow the files.
//!
//! GPUI's `img(path)` loads a file once and keeps it, keyed by its path,
//! until the app quits, so an art file written over in place would keep
//! showing its old pixels. Every image of a project file is drawn through
//! [`file_img`], which remembers the path and its [`FileStamp`]; when the
//! watcher sees files change, [`refresh`] drops each image whose file has a
//! new stamp (or is gone) from GPUI's asset cache and sprite atlas, so the
//! next frame reads it again and the old one's memory is freed.
//!
//! GPUI decodes a file in the format its bytes have (`image::guess_format`),
//! not its extension's, so a JPEG named `.png` draws as the card renderer
//! draws it ([`card::image_file`]).
//!
//! What isn't a raster image GPUI draws as an SVG, with usvg's own
//! options, which read any image file it names (`/dev/zero` until memory
//! runs out, a FIFO for ever, a person's file). So a file that names one
//! is drawn by the card renderer instead ([`card_render::svg_safe`]: its
//! images only from its own folder).
//!
//! GPUI is never given the file's path: its loader would open whatever is
//! there, and a named pipe a set brings (a tar, rsync or a network share
//! keeps them) waits for a writer for ever. Each file is read here, off the
//! UI thread, only if it is a regular file, by an open that can't wait
//! ([`card::platform::open_regular`]), and drawn there ([`source`]); GPUI
//! gets the drawn image, blank until it is ready, and what isn't an image
//! stays blank. The drawing is kept until the file changes.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use card::watch::FileStamp;
use gpui_kit::*;

/// The image files drawn so far, with their stamps when first drawn.
#[derive(Default)]
struct Shown(RefCell<HashMap<PathBuf, Option<FileStamp>>>);

impl Global for Shown {}

/// Each file's drawing ([`source`]), and the number of the last one started.
#[derive(Default)]
struct Sources(RefCell<(HashMap<PathBuf, Drawn>, u64)>);

impl Global for Sources {}

/// A file's drawing.
#[derive(Clone)]
enum Drawn {
    /// Being drawn off the UI thread; the number tells a drawing started
    /// before the file changed from one started after.
    Pending(u64),
    /// The file is an image, drawn.
    Image(Arc<RenderImage>),
    /// The file isn't there, isn't a regular file, or isn't an image.
    Nothing,
}

/// A file not a raster image larger than this isn't read to look at it.
const SVG_MAX: u64 = 8 << 20;

/// The file at `path` drawn, off the UI thread: a raster image as GPUI
/// would, an SVG naming no file by GPUI's renderer, one naming a file by
/// the card renderer, its images only from its folder; nothing for what
/// isn't a regular file (never opened) or doesn't read as an image.
fn source(path: &Path, renderer: &SvgRenderer) -> Drawn {
    let Ok(head) = card::platform::read_regular_head(path, 64) else {
        return Drawn::Nothing;
    };
    let raster = image::guess_format(&head).ok();
    if raster.is_none() && std::fs::metadata(path).map_or(true, |meta| meta.len() > SVG_MAX) {
        return Drawn::Nothing;
    }
    let Ok(bytes) = card::platform::read_regular(path) else {
        return Drawn::Nothing;
    };
    let drawn = match raster {
        Some(format) => raster_image(format, bytes, renderer),
        None => match card_render::svg_safe::names_files(&bytes) {
            Some(false) => Image::from_bytes(ImageFormat::Svg, bytes).to_image_data(renderer.clone()).ok(),
            Some(true) => card_render::svg_safe::png_of(&bytes, path.parent())
                .and_then(|png| Image::from_bytes(ImageFormat::Png, png).to_image_data(renderer.clone()).ok()),
            None => None,
        },
    };
    drawn.map_or(Drawn::Nothing, Drawn::Image)
}

/// A raster image's `bytes` decoded: by GPUI for the formats it knows (a
/// GIF's animation kept), an animated WebP here as GPUI's own loader did
/// (its `Image::to_image_data` takes a WebP's first frame only), else by
/// the `image` crate.
fn raster_image(format: image::ImageFormat, bytes: Vec<u8>, renderer: &SvgRenderer) -> Option<Arc<RenderImage>> {
    if format == image::ImageFormat::WebP
        && let Some(frames) = animated_webp(&bytes)
    {
        return Some(Arc::new(RenderImage::new(frames)));
    }
    let known = match format {
        image::ImageFormat::Png => Some(ImageFormat::Png),
        image::ImageFormat::Jpeg => Some(ImageFormat::Jpeg),
        image::ImageFormat::Gif => Some(ImageFormat::Gif),
        image::ImageFormat::WebP => Some(ImageFormat::Webp),
        image::ImageFormat::Bmp => Some(ImageFormat::Bmp),
        image::ImageFormat::Tiff => Some(ImageFormat::Tiff),
        image::ImageFormat::Ico => Some(ImageFormat::Ico),
        image::ImageFormat::Pnm => Some(ImageFormat::Pnm),
        _ => None,
    };
    if let Some(known) = known {
        return Image::from_bytes(known, bytes).to_image_data(renderer.clone()).ok();
    }
    let mut pixels = image::load_from_memory_with_format(&bytes, format).ok()?.into_rgba8();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(pixels)])))
}

/// The frames of an animated WebP, as GPUI's own loader read them (BGRA,
/// on a transparent background, a frame that fails left out); `None` for a
/// still one or one that doesn't decode.
fn animated_webp(bytes: &[u8]) -> Option<Vec<image::Frame>> {
    use image::AnimationDecoder as _;
    let mut decoder = image::codecs::webp::WebPDecoder::new(std::io::Cursor::new(bytes)).ok()?;
    if !decoder.has_animation() {
        return None;
    }
    let _ = decoder.set_background_color(image::Rgba([0, 0, 0, 0]));
    let frames: Vec<image::Frame> = decoder
        .into_frames()
        .filter_map(Result::ok)
        .map(|mut frame| {
            for pixel in frame.buffer_mut().as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
            frame
        })
        .collect();
    (!frames.is_empty()).then_some(frames)
}

pub fn init(cx: &mut App) {
    cx.set_global(Shown::default());
    cx.set_global(Sources::default());
}

/// An image of a file of the project, drawn off the UI thread and drawn
/// again when the file changes ([`source`]).
pub fn file_img(path: PathBuf, cx: &App) -> Img {
    if let Some(shown) = cx.try_global::<Shown>() {
        shown.0.borrow_mut().entry(path.clone()).or_insert_with(|| FileStamp::of(&path));
    }
    img(move |_: &mut Window, cx: &mut App| drawn(&path, cx))
}

/// Loading is distinct from failure so a good image never flashes an error.
pub(crate) fn unavailable(path: &Path, cx: &App) -> bool {
    cx.try_global::<Sources>().is_some_and(|s| matches!(s.0.borrow().0.get(path), Some(Drawn::Nothing)))
}

/// The drawing of `path` for GPUI: the image, an error (drawn blank) for
/// nothing, and `None` (blank, still loading) while it is drawn off the UI
/// thread, which starts here the first time.
fn drawn(path: &Path, cx: &mut App) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
    let number = {
        let mut sources = cx.default_global::<Sources>().0.borrow_mut();
        let (drawings, started) = &mut *sources;
        match drawings.get(path) {
            Some(Drawn::Image(image)) => return Some(Ok(image.clone())),
            Some(Drawn::Nothing) => return Some(Err(ImageCacheError::Asset("not an image".into()))),
            Some(Drawn::Pending(_)) => return None,
            None => {}
        }
        *started += 1;
        drawings.insert(path.to_path_buf(), Drawn::Pending(*started));
        *started
    };
    let renderer = cx.svg_renderer();
    let task = cx.background_executor().spawn({
        let path = path.to_path_buf();
        async move { source(&path, &renderer) }
    });
    let path = path.to_path_buf();
    cx.spawn(async move |cx| {
        let drawing = task.await;
        cx.update(|cx| {
            if let Some(sources) = cx.try_global::<Sources>() {
                let mut sources = sources.0.borrow_mut();
                // A drawing started before the file changed is dropped.
                if let Some(slot) = sources.0.get_mut(&path)
                    && matches!(slot, Drawn::Pending(started) if *started == number)
                {
                    *slot = drawing;
                }
            }
            cx.refresh_windows();
        });
    })
    .detach();
    None
}

/// Drops the images of files that changed: those drawn whose stamp is new,
/// and any image among `changed` (the watcher's paths). Returns how many.
pub fn refresh(changed: &HashSet<PathBuf>, window: &mut Window, cx: &mut App) -> usize {
    // The card images' keys stamp the files too.
    crate::card_image::files_changed(cx);
    let mut paths = match cx.try_global::<Shown>() {
        Some(shown) => restamp(&mut shown.0.borrow_mut()),
        None => Vec::new(),
    };
    for path in changed {
        if card::art_versions::is_image(path) && !paths.contains(path) {
            paths.push(path.clone());
        }
    }
    // Drawn again when next shown, and the old drawing's memory freed.
    let mut old = Vec::new();
    if let Some(sources) = cx.try_global::<Sources>() {
        let mut sources = sources.0.borrow_mut();
        for path in paths.iter().chain(changed) {
            if let Some(Drawn::Image(image)) = sources.0.remove(path) {
                old.push(image);
            }
        }
    }
    let dropped = old.len();
    for image in old {
        cx.drop_image(image, Some(window));
    }
    dropped
}

/// The files whose stamp changed, with their new stamps taken; files that
/// are gone are forgotten, and remembered again when next drawn.
fn restamp(shown: &mut HashMap<PathBuf, Option<FileStamp>>) -> Vec<PathBuf> {
    let mut stale = Vec::new();
    shown.retain(|path, stamp| {
        let now = FileStamp::of(path);
        if now != *stamp {
            stale.push(path.clone());
            *stamp = now;
        }
        now.is_some()
    });
    stale
}

#[cfg(test)]
mod tests {
    use super::{Drawn, FileStamp, HashMap, restamp};

    fn renderer() -> gpui_kit::SvgRenderer {
        gpui_kit::SvgRenderer::new(std::sync::Arc::new(()))
    }

    fn drawn(path: &std::path::Path) -> Option<std::sync::Arc<gpui_kit::RenderImage>> {
        match super::source(path, &renderer()) {
            Drawn::Image(image) => Some(image),
            Drawn::Nothing => None,
            Drawn::Pending(_) => unreachable!("drawn at once"),
        }
    }

    /// A raster image and an SVG naming no file are drawn as GPUI would,
    /// an SVG naming a file by the card renderer (never GPUI, which would
    /// read the file: `/dev/zero`, a FIFO, a person's file), what isn't an
    /// image or isn't there as nothing.
    #[test]
    fn an_svg_naming_a_file_is_never_given_to_the_ui_library() {
        let dir = tempfile::tempdir().unwrap();
        let svg = |href: &str| {
            format!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" \
                 viewBox=\"0 0 4 4\"><rect width=\"4\" height=\"4\"/><image width=\"4\" height=\"4\" xlink:href=\"{href}\"/></svg>"
            )
        };
        let [png, qoi, plain, naming, broken] =
            ["a.png", "b.qoi", "plain.svg", "naming.svg", "broken.png"].map(|name| dir.path().join(name));
        image::RgbImage::new(2, 3).save(&png).unwrap();
        image::RgbaImage::new(5, 1).save_with_format(&qoi, image::ImageFormat::Qoi).unwrap();
        std::fs::write(
            &plain,
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 4 4\"><rect width=\"4\" height=\"4\"/></svg>",
        )
        .unwrap();
        std::fs::write(&naming, svg("/dev/zero")).unwrap();
        std::fs::write(&broken, "neither an image nor an SVG").unwrap();
        let size =
            |path: &std::path::Path| drawn(path).map(|image| image.size(0)).map(|size| (size.width.0, size.height.0));
        assert_eq!(size(&png), Some((2, 3)));
        assert_eq!(size(&qoi), Some((5, 1)), "a format GPUI doesn't know is decoded here");
        assert!(drawn(&plain).is_some() && drawn(&naming).is_some(), "both drawn");
        assert!(drawn(&broken).is_none() && drawn(&dir.path().join("gone.svg")).is_none());
    }

    /// A named pipe where an art file should be (a tar, rsync or a network
    /// share keeps them) is never opened: opening one to read waits for a
    /// writer, and reading it never ends. A writer shows whether a reader
    /// opened it; the test's own reader at the end lets the writer go.
    #[cfg(unix)]
    #[test]
    fn a_named_pipe_is_never_opened_to_draw_it() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("card art")).unwrap();
        let fifo = dir.path().join("card art/bear.png");
        assert!(std::process::Command::new("mkfifo").arg(&fifo).status().unwrap().success());
        let (checked, read) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let writer = std::thread::spawn({
            let (fifo, checked, read) = (fifo.clone(), checked.clone(), read.clone());
            move || {
                let opened = std::fs::OpenOptions::new().write(true).open(&fifo);
                if opened.is_ok() && !checked.load(Ordering::SeqCst) {
                    read.store(true, Ordering::SeqCst);
                }
            }
        });
        let shown = drawn(&fifo);
        checked.store(true, Ordering::SeqCst);
        use std::os::unix::fs::OpenOptionsExt as _;
        let reader = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(&fifo).unwrap();
        writer.join().unwrap();
        drop(reader);
        assert!(!read.load(Ordering::SeqCst), "the pipe was opened to draw it");
        assert!(shown.is_none(), "drawn as nothing");
    }

    /// Nothing is read on the UI thread: the first frame is blank (still
    /// loading), the file is drawn off it, and the drawing is kept, so the
    /// file is read once; what isn't an image is blank too, not retried.
    #[gpui_kit::test]
    fn a_file_is_drawn_off_the_ui_thread_once(cx: &mut gpui_kit::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("a.png");
        let fifo = dir.path().join("pipe.png");
        image::RgbImage::new(2, 2).save(&png).unwrap();
        #[cfg(unix)]
        assert!(std::process::Command::new("mkfifo").arg(&fifo).status().unwrap().success());
        cx.update(super::init);
        let first = cx.update(|cx| (super::drawn(&png, cx).is_none(), super::drawn(&fifo, cx).is_none()));
        assert_eq!(first, (true, true), "not drawn on the UI thread");
        cx.run_until_parked();
        let image = cx.update(|cx| super::drawn(&png, cx)).expect("drawn").expect("an image");
        assert_eq!((image.size(0).width.0, image.size(0).height.0), (2, 2));
        std::fs::remove_file(&png).unwrap();
        let kept = cx.update(|cx| super::drawn(&png, cx)).expect("kept").expect("an image");
        assert!(std::sync::Arc::ptr_eq(&image, &kept), "not read again");
        assert!(cx.update(|cx| super::drawn(&fifo, cx)).is_some_and(|drawn| drawn.is_err()), "blank");
    }
    /// `bytes`, a JPEG, with an EXIF orientation of 6 (turn right to show
    /// it upright), as a phone's photo has.
    fn with_orientation_6(jpeg: Vec<u8>) -> Vec<u8> {
        let mut exif = b"Exif\0\0MM\0\x2a\0\0\0\x08\0\x01".to_vec();
        exif.extend_from_slice(&[0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0, 0, 0, 0, 0]);
        let mut out = jpeg[..2].to_vec();
        out.extend_from_slice(&[0xFF, 0xE1]);
        out.extend_from_slice(&u16::try_from(exif.len() + 2).unwrap().to_be_bytes());
        out.extend_from_slice(&exif);
        out.extend_from_slice(&jpeg[2..]);
        out
    }

    /// A phone's JPEG with an EXIF turn, a PNG and a WebP are drawn as
    /// GPUI's own loader drew them before the art was drawn here (the same
    /// pixels, the JPEG upright: 4×2 turned to 2×4): both go through GPUI's
    /// decoders, which apply the orientation.
    #[gpui_kit::test]
    fn ordinary_images_are_drawn_as_the_ui_library_drew_them(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::{ImgResourceLoader, Resource};
        let dir = tempfile::tempdir().unwrap();
        let mut picture = image::RgbImage::new(4, 2);
        for (x, y, pixel) in picture.enumerate_pixels_mut() {
            *pixel = image::Rgb([x as u8 * 60, y as u8 * 120, 200]);
        }
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 100).encode_image(&picture).unwrap();
        let mut webp = Vec::new();
        picture.write_with_encoder(image::codecs::webp::WebPEncoder::new_lossless(&mut webp)).unwrap();
        let files = [("photo.jpg", with_orientation_6(jpeg)), ("a.png", Vec::new()), ("a.webp", webp)];
        for (name, bytes) in &files {
            match bytes.is_empty() {
                true => picture.save(dir.path().join(name)).unwrap(),
                false => std::fs::write(dir.path().join(name), bytes).unwrap(),
            }
        }
        for (name, _) in files {
            let path = dir.path().join(name);
            let resource = Resource::Path(path.clone().into());
            cx.update(|cx| cx.fetch_asset::<ImgResourceLoader>(&resource));
            cx.run_until_parked();
            let before = cx.update(|cx| cx.fetch_asset::<ImgResourceLoader>(&resource)).unwrap().unwrap();
            let now = drawn(&path).expect("drawn");
            let size = |image: &gpui_kit::RenderImage| (image.size(0).width.0, image.size(0).height.0);
            let upright = if name == "photo.jpg" { (2, 4) } else { (4, 2) };
            assert_eq!((size(&before), size(&now)), (upright, upright), "{name}");
            assert_eq!(before.as_bytes(0), now.as_bytes(0), "{name}: the same pixels");
        }
    }

    /// An animated WebP of `frames` (each 2×2, one color), made by hand:
    /// each frame a lossless WebP's `VP8L` chunk in an `ANMF` chunk.
    fn animated_webp(frames: &[[u8; 4]]) -> Vec<u8> {
        fn chunk(out: &mut Vec<u8>, fourcc: &[u8], data: &[u8]) {
            out.extend_from_slice(fourcc);
            out.extend_from_slice(&u32::try_from(data.len()).unwrap().to_le_bytes());
            out.extend_from_slice(data);
            if data.len() % 2 == 1 {
                out.push(0);
            }
        }
        let u24 = |n: u32| n.to_le_bytes()[..3].to_vec();
        let mut body = b"WEBP".to_vec();
        chunk(&mut body, b"VP8X", &[[0x12, 0, 0, 0].as_slice(), &u24(1), &u24(1)].concat());
        chunk(&mut body, b"ANIM", &[0, 0, 0, 0, 0, 0]);
        for color in frames {
            let mut still = Vec::new();
            image::RgbaImage::from_pixel(2, 2, image::Rgba(*color))
                .write_with_encoder(image::codecs::webp::WebPEncoder::new_lossless(&mut still))
                .unwrap();
            let vp8l = still.windows(4).position(|w| w == b"VP8L").expect("a VP8L chunk");
            let len = u32::from_le_bytes(still[vp8l + 4..vp8l + 8].try_into().unwrap()) as usize;
            let mut frame = [u24(0), u24(0), u24(1), u24(1), u24(100)].concat();
            frame.push(0x02);
            chunk(&mut frame, b"VP8L", &still[vp8l + 8..vp8l + 8 + len]);
            chunk(&mut body, b"ANMF", &frame);
        }
        let mut out = b"RIFF".to_vec();
        out.extend_from_slice(&u32::try_from(body.len()).unwrap().to_le_bytes());
        out.extend_from_slice(&body);
        out
    }

    /// An animated WebP plays as GPUI's own loader played it: every
    /// frame, not only the first (GPUI's `Image::to_image_data` decodes a
    /// WebP as one still).
    #[gpui_kit::test]
    fn an_animated_webp_keeps_its_frames(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::{ImgResourceLoader, Resource};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("flicker.webp");
        std::fs::write(&path, animated_webp(&[[255, 0, 0, 255], [0, 0, 255, 255]])).unwrap();
        let resource = Resource::Path(path.clone().into());
        cx.update(|cx| cx.fetch_asset::<ImgResourceLoader>(&resource));
        cx.run_until_parked();
        let before = cx.update(|cx| cx.fetch_asset::<ImgResourceLoader>(&resource)).unwrap().unwrap();
        let now = drawn(&path).expect("drawn");
        assert_eq!((before.frame_count(), now.frame_count()), (2, 2));
        for frame in 0..2 {
            assert_eq!(before.as_bytes(frame), now.as_bytes(frame), "frame {frame}");
        }
    }

    use std::time::Duration;

    #[test]
    fn restamp_finds_files_written_over_and_forgets_deleted_ones() {
        let dir = tempfile::tempdir().unwrap();
        let art = dir.path().join("serra_angel.png");
        let other = dir.path().join("lightning_bolt.png");
        std::fs::write(&art, b"angel").unwrap();
        std::fs::write(&other, b"bolt").unwrap();
        let mut shown: HashMap<_, _> =
            [&art, &other].into_iter().map(|path| (path.clone(), FileStamp::of(path))).collect();
        assert!(restamp(&mut shown).is_empty(), "nothing changed yet");

        std::thread::sleep(Duration::from_millis(10));
        std::fs::write(&art, b"a red square").unwrap();
        assert_eq!(restamp(&mut shown), vec![art.clone()]);
        assert!(restamp(&mut shown).is_empty(), "the new stamp is kept");

        std::fs::remove_file(&art).unwrap();
        assert_eq!(restamp(&mut shown), vec![art.clone()]);
        assert!(!shown.contains_key(&art), "a deleted file is forgotten");
        assert!(shown.contains_key(&other));
    }
}
