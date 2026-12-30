//! Templates: the images, symbols, fonts and layouts a card is drawn
//! with, Magic Set Editor style. A set's own template is the folder
//! `<set>/template/`; any file it lacks, or that doesn't load, comes from
//! the default template built into the binary (`template-default/`), and
//! its `template.toml` and layout files are merged over the default's key
//! by key. So a user can replace one frame, one symbol or one color.
//! A file or value the default once had is an old copy of it, not the
//! user's, and the current default's is used ([`stock`]).
//! Folder structure: `docs/templates.md`.

mod files;
pub mod manifest;
mod place;
pub mod stock;
mod walker;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use card::{Card, CardLayout, Frame};
use resvg::tiny_skia::Pixmap;
use resvg::usvg;

use crate::layout::Layout;
pub use files::{builtin as builtin_file, builtin_files, copy_default};
use manifest::{Manifest, merge};
pub(crate) use place::Placed;
pub use walker::SHORT_MAX_ABILITIES;

/// A set's template folder, under the set's root.
pub const DIR: &str = "template";
/// The manifest, in the template folder.
pub const MANIFEST: &str = "template.toml";

/// The layouts besides the regular and planeswalker ones, by kind
/// (`planeswalker_short`: the shorter planeswalker frame).
pub const OTHER_LAYOUTS: [&str; 13] = [
    "planeswalker_short",
    "token",
    "saga",
    "adventure",
    "split",
    "battle",
    "transform",
    "modal_dfc",
    "flip",
    "class",
    "leveler",
    "aftermath",
    "aftermath_turned",
];

/// The size a layout of kind `name` must have: a battle is sideways, a
/// split card's and an aftermath's halves are parts of a card.
fn layout_size(name: &str) -> (u32, u32) {
    match name {
        "battle" => (1039, 744),
        "split" => (516, 744),
        "aftermath" => (744, 639),
        "aftermath_turned" => (448, 779),
        _ => (744, 1039),
    }
}

/// A frame's folder under `frames/`.
pub fn frame_key(frame: Frame) -> &'static str {
    match frame {
        Frame::White => "w",
        Frame::Blue => "u",
        Frame::Black => "b",
        Frame::Red => "r",
        Frame::Green => "g",
        Frame::Multicolor => "gold",
        Frame::Colorless => "colorless",
        Frame::Artifact => "artifact",
        Frame::Land => "land",
    }
}

/// A loaded template: the merged manifest and layouts, and caches of
/// what has been decoded from it. A changed file makes a new one.
pub struct Template {
    /// The set's template folder, if it has one.
    dir: Option<PathBuf>,
    pub manifest: Manifest,
    pub regular: Layout,
    pub planeswalker: Layout,
    /// The other layouts, by kind: token, saga, adventure, split, battle,
    /// transform, modal_dfc ([`Template::layout_named`]).
    pub layouts: HashMap<&'static str, Layout>,
    /// The token layout for a token with no rules text.
    pub token_textless: Option<Layout>,
    /// Hash of every file the template is made of (the user's by size and
    /// modification time), for render cache keys.
    pub fingerprint: blake3::Hash,
    images: Mutex<HashMap<String, Option<Arc<Pixmap>>>>,
    svgs: Mutex<HashMap<String, Option<Arc<usvg::Tree>>>>,
    /// MSE's internal borders excluded from the layer the renderer tints.
    pub(crate) symbol_fill: std::sync::OnceLock<Option<usvg::Tree>>,
    pub(crate) placed: place::Cache,
    pub(crate) made: place::Made,
    pub(crate) symbols: Mutex<HashMap<(String, u32, bool), Arc<Pixmap>>>,
    warned: Mutex<HashSet<String>>,
    /// Whether a planeswalker's texts fit the shorter frame, by their hash.
    walker_fits: Mutex<HashMap<blake3::Hash, bool>>,
}

static BUILTIN: LazyLock<Arc<Template>> = LazyLock::new(|| Arc::new(Template::load(None)));

/// Loaded templates by set root, and when each was last checked.
static LOADED: LazyLock<Mutex<Loaded>> = LazyLock::new(Default::default);
type Loaded = HashMap<PathBuf, (Arc<Template>, Instant)>;

/// How long a template is trusted before its files are looked at again.
const RECHECK: Duration = Duration::from_millis(500);

/// The files the template of the set at `root` names in its manifest
/// (`template.toml`) that are outside its folder (`..`, a full path), so
/// aren't read: the default's are used instead. For telling the person,
/// who may have shared files between sets so on purpose.
pub fn outside_files(root: &Path) -> Vec<String> {
    fn walk(value: &toml::Value, out: &mut Vec<String>) {
        match value {
            toml::Value::String(text) => {
                let ext = Path::new(text).extension().map(|ext| ext.to_string_lossy().to_ascii_lowercase());
                let file = ext.is_some_and(|ext| {
                    matches!(ext.as_str(), "svg" | "png" | "jpg" | "jpeg" | "webp" | "ttf" | "otf" | "toml")
                });
                if file && !card::paths::is_inside(text) && !out.contains(text) {
                    out.push(text.clone());
                }
            }
            toml::Value::Array(items) => items.iter().for_each(|item| walk(item, out)),
            toml::Value::Table(table) => table.values().for_each(|item| walk(item, out)),
            _ => {}
        }
    }
    let Ok(text) = std::fs::read_to_string(root.join(DIR).join(MANIFEST)) else { return Vec::new() };
    let Ok(table) = text.parse::<toml::Table>() else { return Vec::new() };
    let mut out = Vec::new();
    table.values().for_each(|value| walk(value, &mut out));
    out
}

/// The largest image an SVG of a set's may name ([`svg_options`]).
const SVG_IMAGE_MAX: u64 = 64 << 20;

/// usvg's options for an SVG of a set's, in the folder `dir`: an image it
/// names is read from a data URL, or from a file inside `dir` (a relative
/// path that stays there, [`card::paths::is_inside`]), never from anywhere
/// else on the disk, which would draw that file into the card's images,
/// exports and print sheets. Without `dir`, data URLs only. Only a regular
/// file of at most [`SVG_IMAGE_MAX`] is read: never a device or a FIFO a
/// link in the folder leads to (`/dev/zero`, which reads until memory
/// runs out).
pub(crate) fn svg_options(dir: Option<&Path>) -> usvg::Options<'static> {
    usvg::Options {
        resources_dir: dir.map(Path::to_path_buf),
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: usvg::ImageHrefResolver::default_data_resolver(),
            resolve_string: Box::new(|href: &str, options: &usvg::Options| {
                let dir = options.resources_dir.as_deref()?;
                card::paths::is_inside(href).then(|| svg_image(&dir.join(href))).flatten()
            }),
        },
        ..Default::default()
    }
}

/// The image at `path` for an SVG ([`svg_options`]): a regular file only,
/// opened so it can't wait ([`card::platform::read_regular`]), at most
/// [`SVG_IMAGE_MAX`]; a nested SVG with its images from data URLs only.
fn svg_image(path: &Path) -> Option<usvg::ImageKind> {
    if std::fs::metadata(path).ok()?.len() > SVG_IMAGE_MAX {
        return None;
    }
    let data = Arc::new(card::platform::read_regular(path).ok()?);
    Some(match image::guess_format(&data) {
        Ok(image::ImageFormat::Png) => usvg::ImageKind::PNG(data),
        Ok(image::ImageFormat::Jpeg) => usvg::ImageKind::JPEG(data),
        Ok(image::ImageFormat::Gif) => usvg::ImageKind::GIF(data),
        Ok(image::ImageFormat::WebP) => usvg::ImageKind::WEBP(data),
        _ => usvg::ImageKind::SVG(usvg::Tree::from_data(&data, &svg_options(None)).ok()?),
    })
}

impl Template {
    /// The default template, built in.
    pub fn builtin() -> Arc<Template> {
        BUILTIN.clone()
    }

    /// The template of the set at `root`: its `template/` folder over the
    /// default, or the default if it has none. Loaded templates are kept
    /// and looked at again after half a second (or at once after
    /// [`invalidate`]); a changed file loads the template anew.
    pub fn for_set(root: &Path) -> Arc<Template> {
        let dir = root.join(DIR);
        let mut loaded = LOADED.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((template, checked)) = loaded.get_mut(root) {
            if checked.elapsed() < RECHECK {
                return template.clone();
            }
            if files::fingerprint(Some(&dir)) == template.fingerprint {
                *checked = Instant::now();
                return template.clone();
            }
        }
        let template = if dir.is_dir() { Arc::new(Template::load(Some(dir))) } else { Template::builtin() };
        loaded.insert(root.to_path_buf(), (template.clone(), Instant::now()));
        template
    }

    /// Loads the template in `dir` over the default (or the default).
    fn load(dir: Option<PathBuf>) -> Template {
        let fingerprint = files::fingerprint(dir.as_deref());
        let mut template = Template {
            dir,
            manifest: builtin_manifest(),
            regular: Layout::m15().clone(),
            planeswalker: Layout::planeswalker().clone(),
            layouts: OTHER_LAYOUTS
                .iter()
                .map(|&name| (name, crate::layout::builtin_layout(name).expect("the default has every layout")))
                .collect(),
            token_textless: None,
            fingerprint,
            images: Default::default(),
            svgs: Default::default(),
            symbol_fill: Default::default(),
            placed: Default::default(),
            made: Default::default(),
            symbols: Default::default(),
            warned: Default::default(),
            walker_fits: Default::default(),
        };
        if template.dir.is_none() {
            template.finish();
            return template;
        }
        match template.merged::<Manifest>(MANIFEST) {
            Ok(Some(mut manifest)) => {
                let dir = template.dir.clone().expect("a set's template");
                manifest.upgrade(&builtin_manifest(), |rel| {
                    card::paths::is_inside(rel)
                        && std::fs::read(dir.join(rel)).is_ok_and(|bytes| !stock::is_stock(&bytes))
                });
                template.manifest = manifest;
            }
            Ok(None) => {}
            Err(err) => template.warn(format!("{MANIFEST}: {err:#}; using the default")),
        }
        let (regular, planeswalker) =
            (template.manifest.layouts.regular.clone(), template.manifest.layouts.planeswalker.clone());
        for (file, builtin_name, is_regular) in [(regular, "m15", true), (planeswalker, "planeswalker", false)] {
            match template.merged::<Layout>(&file) {
                Ok(Some(layout)) if layout.width == 744 && layout.height == 1039 => {
                    if is_regular {
                        template.regular = layout;
                    } else {
                        template.planeswalker = layout;
                    }
                }
                Ok(Some(_)) => template.warn(format!("{file}: layouts must be 744 × 1039; using {builtin_name}")),
                Ok(None) => {}
                Err(err) => template.warn(format!("{file}: {err:#}; using {builtin_name}")),
            }
        }
        let files: Vec<(&'static str, String)> =
            OTHER_LAYOUTS.iter().map(|&name| (name, template.manifest.layouts.file(name).to_string())).collect();
        for (name, file) in files {
            let size = layout_size(name);
            // A file of the default's the set doesn't have: another
            // kind's layout (`planeswalker_short` set to the tall one).
            let loaded = match template.merged::<Layout>(&file) {
                Ok(None) if file != format!("layouts/{name}.toml") => Ok(files::builtin(&file)
                    .and_then(|bytes| toml::from_str::<Layout>(std::str::from_utf8(bytes).ok()?).ok())),
                loaded => loaded,
            };
            match loaded {
                Ok(Some(layout)) if (layout.width, layout.height) == size => {
                    template.layouts.insert(name, layout);
                }
                Ok(Some(_)) => template.warn(format!("{file}: layouts must be {} × {}; using {name}", size.0, size.1)),
                Ok(None) => {}
                Err(err) => template.warn(format!("{file}: {err:#}; using {name}")),
            }
        }
        template.finish();
        template
    }

    /// Derives what follows from the layouts.
    fn finish(&mut self) {
        self.token_textless = self.layouts.get("token").and_then(Layout::without_text);
    }

    /// The layout of kind `name` (`token`, `battle`, …; `regular` and
    /// `planeswalker` too).
    pub fn layout_named(&self, name: &str) -> &Layout {
        match name {
            "planeswalker" => &self.planeswalker,
            name => self.layouts.get(name).unwrap_or(&self.regular),
        }
    }

    /// The user's TOML file `rel` merged over the default's (or over an
    /// empty table when the default has no such file), if the user has it,
    /// without the values the default once had ([`stock::strip`]).
    fn merged<T: serde::de::DeserializeOwned>(&self, rel: &str) -> anyhow::Result<Option<T>> {
        let Some(user) = self.user_bytes(rel) else {
            return Ok(None);
        };
        let mut user: toml::Table = toml::from_str(std::str::from_utf8(&user)?)?;
        let mut base: toml::Table = files::builtin(rel)
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .and_then(|text| toml::from_str(text).ok())
            .unwrap_or_default();
        stock::strip(rel, &mut user, &base);
        merge(&mut base, user);
        Ok(Some(base.try_into()?))
    }

    /// The layout for `card` (one face, [`card::Card::face`]): by its
    /// [`CardLayout`], planeswalkers getting a planeswalker layout (the
    /// shorter one when their text fits it: [`Template::walker_layout`])
    /// unless the layout is a token, saga, adventure, split or battle one,
    /// and tokens with no rules text their textless layout.
    pub fn layout_for(&self, card: &Card) -> &Layout {
        match card.card_layout() {
            CardLayout::Token => {
                let textless = card.rules_text.as_deref().unwrap_or("").trim().is_empty()
                    && card.flavor_text.as_deref().unwrap_or("").trim().is_empty();
                match &self.token_textless {
                    Some(layout) if textless => layout,
                    _ => self.layout_named("token"),
                }
            }
            CardLayout::Saga => self.layout_named("saga"),
            CardLayout::Adventure => self.layout_named("adventure"),
            CardLayout::Split => self.layout_named("split"),
            CardLayout::Battle => self.layout_named("battle"),
            CardLayout::Flip => self.layout_named("flip"),
            CardLayout::Class => self.layout_named("class"),
            CardLayout::Planeswalker => self.walker_layout(card),
            _ if Layout::defaults_to_planeswalker(card) => self.walker_layout(card),
            CardLayout::Transform | CardLayout::Meld => self.layout_named("transform"),
            CardLayout::ModalDfc => self.layout_named("modal_dfc"),
            CardLayout::Leveler => self.layout_named("leveler"),
            CardLayout::Normal => &self.regular,
        }
    }

    /// The canonical pixels per image pixel's inverse: how many image
    /// pixels a canonical pixel is (2 for the default).
    pub fn asset_scale(&self) -> f32 {
        (self.manifest.size[0] as f32 / self.regular.width as f32).max(0.25)
    }

    /// The set's template file `rel`. A path the manifest names that leaves
    /// the template's folder (`..`, a full path) isn't read: the default's
    /// file is used, as for a file the set doesn't have.
    fn user_bytes(&self, rel: &str) -> Option<Vec<u8>> {
        if !card::paths::is_inside(rel) {
            self.warn(format!("{rel} isn't a file in the template's folder; using the default"));
            return None;
        }
        let path = self.dir.as_ref()?.join(rel);
        std::fs::read(path).ok()
    }

    /// A set's own file, not a copy supplied by this or an older default.
    pub(crate) fn overrides(&self, rel: &str) -> bool {
        self.user_bytes(rel).is_some_and(|bytes| files::builtin(rel).is_none() || !stock::is_stock(&bytes))
    }

    /// The set's template file `rel` as [`Self::user_bytes`] reads it, else
    /// the default's.
    pub(crate) fn file_bytes(&self, rel: &str) -> Option<Vec<u8>> {
        self.user_bytes(rel).or_else(|| files::builtin(rel).map(<[u8]>::to_vec))
    }

    /// Says `message` on stderr, once per template.
    pub(crate) fn warn(&self, message: String) {
        if self.warned.lock().unwrap().insert(message.clone()) {
            let dir = self.dir.as_deref().map_or("built-in template".into(), |d| d.display().to_string());
            eprintln!("card template {dir}: {message}");
        }
    }

    /// Tries the user's file `rel` with `decode`, then the default's. A
    /// user file that doesn't decode is warned about; one the default once
    /// had (an old copy of it: `decode` is told it's the user's and says
    /// `None`) is passed over while the default has `rel`.
    fn resolve<T>(&self, rel: &str, decode: impl Fn(&[u8], bool) -> anyhow::Result<Option<T>>) -> Option<T> {
        if let Some(bytes) = self.user_bytes(rel) {
            match decode(&bytes, files::builtin(rel).is_some()) {
                Ok(Some(value)) => return Some(value),
                Ok(None) => {}
                Err(err) => self.warn(format!("{rel}: {err:#}; using the default")),
            }
        }
        let bytes = files::builtin(rel)?;
        match decode(bytes, false) {
            Ok(value) => value,
            Err(err) => {
                self.warn(format!("built-in {rel}: {err:#}"));
                None
            }
        }
    }

    /// The image `rel` as a premultiplied pixmap at its own size.
    pub(crate) fn image(&self, rel: &str) -> Option<Arc<Pixmap>> {
        if let Some(hit) = self.images.lock().unwrap().get(rel) {
            return hit.clone();
        }
        let image = self.resolve(rel, |bytes, user| {
            let image = image::load_from_memory(bytes)?.into_rgba8();
            let old_copy = user && stock::is_stock_image(&image);
            Ok((!old_copy).then(|| Arc::new(crate::art::to_pixmap(&image))))
        });
        self.images.lock().unwrap().insert(rel.to_string(), image.clone());
        image
    }

    /// The SVG `rel`, parsed: the images it names read from its folder
    /// only ([`svg_options`]).
    pub(crate) fn svg(&self, rel: &str) -> Option<Arc<usvg::Tree>> {
        if let Some(hit) = self.svgs.lock().unwrap().get(rel) {
            return hit.clone();
        }
        let folder = self.dir.as_ref().and_then(|dir| dir.join(rel).parent().map(Path::to_path_buf));
        let tree = self.resolve(rel, |bytes, user| {
            if user && stock::is_stock(bytes) {
                return Ok(None);
            }
            // The default's SVGs name no files: its own folder serves both.
            let options = svg_options(folder.as_deref());
            Ok(Some(Arc::new(usvg::Tree::from_data(bytes, &options)?)))
        });
        self.svgs.lock().unwrap().insert(rel.to_string(), tree.clone());
        tree
    }

    /// Whether either the user's template or the default has `rel`.
    pub(crate) fn has(&self, rel: &str) -> bool {
        self.dir.as_ref().is_some_and(|dir| card::paths::is_inside(rel) && dir.join(rel).is_file())
            || files::builtin(rel).is_some()
    }

    /// The font file `rel`'s bytes, if it parses as a font.
    pub(crate) fn font(&self, rel: &str) -> Option<Vec<u8>> {
        self.resolve(rel, |bytes, user| {
            if user && stock::is_stock(bytes) {
                return Ok(None);
            }
            ttf_parser::Face::parse(bytes, 0)?;
            Ok(Some(bytes.to_vec()))
        })
    }
}

fn builtin_manifest() -> Manifest {
    let text = std::str::from_utf8(files::builtin(MANIFEST).expect("the default has a manifest"))
        .expect("the default manifest is text");
    toml::from_str(text).expect("the default manifest parses")
}

/// Forgets the loaded template of the set at `root`, so the next card
/// drawn loads it anew (the app calls this when `template/` changes).
pub fn invalidate(root: &Path) {
    LOADED.lock().unwrap_or_else(|e| e.into_inner()).remove(root);
}

#[cfg(test)]
mod tests;
