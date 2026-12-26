//! Art styles: one TOML file per style in the set's `art styles/` folder
//! ([`crate::folders::ART_STYLES_DIR`]), the file's name its id (its
//! path there in a subfolder: `ukiyo/night`). The
//! built-in styles (`crates/card/art-styles-default/`) are part of the
//! app, as the default card template is: a new set gets a copy of each,
//! a set's file overrides the built-in of the same id, and a style the
//! set has no file for falls back to the built-in. `set.toml`'s
//! `art_style` names the set's default style; a card's or face's own
//! `art_style` overrides it. Text that isn't a style id is the style
//! itself, as in sets made before styles were files ([`resolve`]).
//! `docs/art-styles.md` has the format.

use std::path::{Path, PathBuf};

use include_dir::{Dir, include_dir};
use serde::{Deserialize, Serialize};

use crate::folders::{ART_STYLES_DIR, art_styles_dir};

static DEFAULT: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/art-styles-default");

/// The style a set uses when its `art_style` is empty.
pub const DEFAULT_ID: &str = "classic-painterly";

/// The folder's README, copied in with the styles.
pub const README: &str = "README.md";

/// The folder of reference images inside `art styles/`.
pub const REFERENCES_DIR: &str = "references";

/// The built-ins in the order menus list them: the general styles, then
/// those after Magic's planes.
const ORDER: &[&str] = &[
    "classic-painterly",
    "watercolor",
    "ukiyo-e",
    "retro-90s",
    "comic",
    "anime",
    "pixel-art",
    "stained-glass",
    "noir",
    "storybook",
    "stasis-era",
    "tempest",
    "mirrodin",
    "time-spiral",
    "lorwyn",
    "shadowmoor",
    "kamigawa",
    "innistrad",
    "zendikar",
    "ravnica",
    "theros",
    "amonkhet",
    "new-phyrexia",
    "bloomburrow",
];

/// One style file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ArtStyle {
    #[serde(default)]
    pub name: String,
    /// One line, for menus and the agent.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// The style itself: medium, technique, lighting, era.
    #[serde(default)]
    pub prompt: String,
    /// What the picture must not have.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub avoid: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub palette: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub mood: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub composition: String,
    /// Images that show the look, relative to `art styles/`
    /// (`references/x.jpg`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub references: Vec<String>,
    #[serde(flatten)]
    pub extra: toml::Table,
}

impl ArtStyle {
    pub fn from_toml(text: &str) -> Result<ArtStyle, toml::de::Error> {
        toml::from_str(text)
    }

    pub fn to_toml(&self) -> String {
        toml::to_string_pretty(self).expect("an art style always serializes")
    }
}

/// Where a style comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// The app's, with no file in the set or a file just like it.
    BuiltIn,
    /// A set file of a built-in's id that differs from it.
    Edited,
    /// A set file with no built-in of its id.
    Own,
}

/// A style the set can use.
#[derive(Clone, Debug, PartialEq)]
pub struct StyleEntry {
    pub id: String,
    pub style: ArtStyle,
    pub origin: Origin,
    /// The set's file, if it has one.
    pub path: Option<PathBuf>,
    /// Why the set's file didn't load (the built-in, if any, is used).
    pub error: Option<String>,
}

impl StyleEntry {
    /// The name, else the id.
    pub fn label(&self) -> &str {
        if self.style.name.trim().is_empty() { &self.id } else { self.style.name.trim() }
    }

    /// The reference images that exist, as absolute paths.
    pub fn reference_paths(&self, root: &Path) -> Vec<PathBuf> {
        let dir = art_styles_dir(root);
        self.style
            .references
            .iter()
            .filter(|rel| crate::paths::is_inside(rel))
            .map(|rel| dir.join(rel))
            // Only an image goes with a request, never another file a link
            // or a misnamed file holds.
            // Nor one behind a link out of the set nobody allowed here.
            .filter(|path| {
                path.is_file() && crate::links::may_take(path) && crate::image_file::real_file_extension(path).is_some()
            })
            .collect()
    }
}

/// The text of the built-in style `id`'s file.
pub fn builtin_text(id: &str) -> Option<&'static str> {
    DEFAULT.get_file(format!("{id}.toml")).and_then(|file| file.contents_utf8())
}

/// The built-in styles, in menu order.
pub fn builtins() -> Vec<StyleEntry> {
    ORDER
        .iter()
        .filter_map(|id| {
            let style = ArtStyle::from_toml(builtin_text(id)?).expect("built-in art styles parse");
            Some(StyleEntry { id: id.to_string(), style, origin: Origin::BuiltIn, path: None, error: None })
        })
        .collect()
}

/// Whether `id` is a built-in style.
pub fn is_builtin(id: &str) -> bool {
    ORDER.contains(&id)
}

/// The `.toml` files in the set's `art styles/` and its subfolders, by
/// id, sorted. A file's id is its path there without `.toml`:
/// `ink.toml` is `ink`, `ukiyo/night.toml` is `ukiyo/night`.
fn set_files(root: &Path) -> Vec<(String, PathBuf)> {
    let dir = art_styles_dir(root);
    let mut files: Vec<(String, PathBuf)> = crate::folders::files_under(&dir)
        .into_iter()
        .filter(|path| is_style_file(path))
        .filter_map(|path| Some((crate::folders::rel_id(&dir, &path)?, path)))
        .collect();
    files.sort();
    files
}

/// Whether `path` is a style file: a `.toml` in a set's `art styles/` (or
/// a subfolder of it, but not [`REFERENCES_DIR`]) whose name doesn't start
/// with a dot, as [`list`] reads.
pub fn is_style_file(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "toml")
        && path.file_stem().and_then(|stem| stem.to_str()).is_some_and(|stem| !stem.starts_with('.'))
        && crate::folders::content_ancestor(path, |dir| dir == ART_STYLES_DIR)
            .is_some_and(|dir| !path.starts_with(dir.join(REFERENCES_DIR)))
}

/// The id of the style file at `path` ([`set_files`]).
pub fn id_of(path: &Path) -> String {
    crate::folders::content_ancestor(path, |dir| dir == ART_STYLES_DIR)
        .and_then(|dir| crate::folders::rel_id(dir, path))
        .unwrap_or_else(|| path.file_stem().unwrap_or_default().to_string_lossy().into_owned())
}

/// The style the file at `path` has with `text` in it, as [`list`] would
/// show it (the editor's text, before it is written); the error if it
/// doesn't parse.
pub fn entry_from_text(path: &Path, text: &str) -> Result<StyleEntry, toml::de::Error> {
    let style = ArtStyle::from_toml(text)?;
    let id = id_of(path);
    let origin = match builtin_text(&id) {
        Some(builtin) if builtin == text => Origin::BuiltIn,
        Some(_) => Origin::Edited,
        None => Origin::Own,
    };
    Ok(StyleEntry { id, style, origin, path: Some(path.to_path_buf()), error: None })
}

/// Every style the set can use: the built-ins (each overridden by the
/// set's file of its id), then the set's own, by id.
pub fn list(root: &Path) -> Vec<StyleEntry> {
    list_taking(root, &|_| true)
}

/// [`list`] of only the set's files `take` takes: one it doesn't is as if
/// it weren't there (a built-in of its id is the built-in). For a request
/// that leaves the computer ([`crate::links::may_take`]).
pub fn list_taking(root: &Path, take: &dyn Fn(&Path) -> bool) -> Vec<StyleEntry> {
    let mut styles = builtins();
    let mut own = Vec::new();
    for (id, path) in set_files(root).into_iter().filter(|(_, path)| take(path)) {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let parsed = ArtStyle::from_toml(&text).map_err(|err| err.message().to_string());
        match styles.iter_mut().find(|entry| entry.id == id) {
            Some(entry) => {
                entry.path = Some(path);
                match parsed {
                    Ok(style) if builtin_text(&id) != Some(text.as_str()) => {
                        entry.style = style;
                        entry.origin = Origin::Edited;
                    }
                    Ok(_) => {}
                    Err(err) => entry.error = Some(err),
                }
            }
            None => {
                let (style, error) = match parsed {
                    Ok(style) => (style, None),
                    Err(err) => (ArtStyle::default(), Some(err)),
                };
                own.push(StyleEntry { id, style, origin: Origin::Own, path: Some(path), error });
            }
        }
    }
    styles.extend(own);
    styles
}

/// The style `id`, if the set has it.
pub fn find(root: &Path, id: &str) -> Option<StyleEntry> {
    list(root).into_iter().find(|entry| entry.id == id.trim())
}

/// What a card's art is drawn in.
#[derive(Clone, Debug, PartialEq)]
pub enum Resolved {
    Style(Box<StyleEntry>),
    /// `art_style` text that isn't a style id, used as the style itself.
    Inline(String),
}

impl Resolved {
    /// The style's id, or `None` for inline text.
    pub fn id(&self) -> Option<&str> {
        match self {
            Resolved::Style(entry) => Some(&entry.id),
            Resolved::Inline(_) => None,
        }
    }
}

/// The style for art drawn with `wanted` (a one-off choice, a face's or
/// card's `art_style`, the first non-empty wins) in the set whose
/// `set.toml` says `set_style`: a style id names that style; other text
/// is the style itself; nothing at all is [`DEFAULT_ID`].
pub fn resolve(root: &Path, set_style: &str, wanted: &[Option<&str>]) -> Resolved {
    resolve_in(&list(root), set_style, wanted)
}

/// [`resolve`] among [`list_taking`]'s styles, for a request that leaves
/// the computer: a style file behind a link out of the set nobody allowed
/// gives it nothing ([`crate::links::may_take`]).
pub fn resolve_for_request(root: &Path, set_style: &str, wanted: &[Option<&str>]) -> Resolved {
    resolve_in(&list_taking(root, &crate::links::may_take), set_style, wanted)
}

/// [`resolve`] among `styles` (the set's, [`list`]).
pub fn resolve_in(styles: &[StyleEntry], set_style: &str, wanted: &[Option<&str>]) -> Resolved {
    let pick = wanted
        .iter()
        .flatten()
        .map(|style| style.trim())
        .find(|style| !style.is_empty())
        .unwrap_or_else(|| set_style.trim());
    let by_id = |id: &str| styles.iter().find(|entry| entry.id == id).cloned();
    if pick.is_empty() {
        return Resolved::Style(Box::new(by_id(DEFAULT_ID).expect("the default style is built in")));
    }
    match by_id(pick) {
        Some(entry) => Resolved::Style(Box::new(entry)),
        None => Resolved::Inline(pick.to_string()),
    }
}

/// A card whose art is drawn in a style by default ([`cards_in_style`]).
#[derive(Clone, Debug, PartialEq)]
pub struct StyleCard<'a> {
    pub path: &'a Path,
    pub card: &'a crate::Card,
    /// The faces drawn in the style (0 the front) when only some of the
    /// card's faces with art of their own are; empty when all are.
    pub faces: Vec<usize>,
    /// Whether those faces get the style from `set.toml` (no `art_style`
    /// of their own or the card's).
    pub by_set: bool,
}

/// The `cards` whose art is drawn in style `id` without a one-off choice,
/// as generating resolves it ([`resolve_in`] with each art face's
/// `art_style`, the card's when the face has none, else `set_style`).
pub fn cards_in_style<'a>(
    styles: &[StyleEntry],
    set_style: &str,
    id: &str,
    cards: &'a [(PathBuf, crate::Card)],
) -> Vec<StyleCard<'a>> {
    let mut found = Vec::new();
    for (path, card) in cards {
        let art_faces: Vec<usize> = (0..card.face_count()).filter(|&ix| card.face_wants_art(ix)).collect();
        let mut faces = Vec::new();
        let mut by_set = true;
        for &ix in &art_faces {
            let Some(face) = card.face(ix) else { continue };
            let own = face.art_style.as_deref().filter(|style| !style.trim().is_empty());
            if resolve_in(styles, set_style, &[own]).id() == Some(id) {
                faces.push(ix);
                by_set &= own.is_none();
            }
        }
        if faces.is_empty() {
            continue;
        }
        if faces.len() == art_faces.len() {
            faces.clear();
        }
        found.push(StyleCard { path, card, faces, by_set });
    }
    found
}

/// Copies the built-in styles and the README into the set's `art styles/`,
/// leaving every file already there as it is. Returns the files written.
pub fn copy_default(root: &Path) -> std::io::Result<Vec<PathBuf>> {
    let dir = art_styles_dir(root);
    let mut written = Vec::new();
    for file in DEFAULT.files() {
        let path = dir.join(file.path());
        // Anything there, a link too (even one to nothing), is left as it is.
        if path.symlink_metadata().is_ok() {
            continue;
        }
        crate::project::atomic_write_bytes(&path, file.contents())?;
        written.push(path);
    }
    written.sort();
    Ok(written)
}

/// The fields a style file's text has that a person or the agent edits,
/// in the order a new file writes them.
pub const FIELDS: [&str; 7] = ["name", "description", "prompt", "avoid", "palette", "mood", "composition"];

/// `text` (a style file) with each of `fields` set, `""` removing one (a
/// name is never removed); comments, the order and other fields kept.
pub fn with_fields(text: &str, fields: &[(&str, &str)]) -> anyhow::Result<String> {
    let mut doc: toml_edit::DocumentMut = text.parse()?;
    for (key, value) in fields {
        let value = value.trim();
        if value.is_empty() {
            if *key != "name" {
                doc.remove(key);
            }
        } else if doc.get(key).and_then(|item| item.as_str()) != Some(value) {
            crate::face_edit::set_value(doc.as_table_mut(), key, value);
        }
    }
    Ok(doc.to_string())
}

/// Style `id`'s file to edit: its path and text, the set's file or, when
/// the set has none, the built-in's text at `art styles/<id>.toml` (and
/// `true`: writing it copies the built-in into the set).
pub fn editable(root: &Path, id: &str) -> Option<(PathBuf, String, bool)> {
    let entry = find(root, id)?;
    match entry.path {
        Some(path) => Some((path.clone(), std::fs::read_to_string(&path).ok()?, false)),
        None => Some((art_styles_dir(root).join(format!("{}.toml", entry.id)), builtin_text(&entry.id)?.into(), true)),
    }
}

/// Where a copy of the style file at `path` goes: `<id>-2.toml` beside it
/// (`-3`… when taken; a `-N` the id ends with is dropped first), never a
/// built-in's id in `art styles/` itself.
pub fn copy_path(root: &Path, path: &Path) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let base = match stem.rsplit_once('-') {
        Some((base, n)) if !base.is_empty() && !n.is_empty() && n.chars().all(|ch| ch.is_ascii_digit()) => base,
        _ => stem.as_str(),
    };
    let top = path.parent() == Some(art_styles_dir(root).as_path());
    (2..)
        .map(|n| path.with_file_name(format!("{base}-{n}.toml")))
        .find(|copy| !copy.exists() && !(top && is_builtin(&id_of(copy))))
        .expect("some number is free")
}

/// The name of a copy of a style named `name`: "<name> copy", or
/// "<name> copy 2", "… copy 3" when a style already has that name (any
/// case). A " copy" or " copy N" `name` ends with is dropped first, so a
/// copy of "Ink copy" is "Ink copy 2", not "Ink copy copy".
pub fn copy_name(root: &Path, name: &str) -> String {
    let name = name.trim();
    let base = name
        .strip_suffix(" copy")
        .or_else(|| {
            let (base, n) = name.rsplit_once(" copy ")?;
            (!n.is_empty() && n.chars().all(|ch| ch.is_ascii_digit())).then_some(base)
        })
        .filter(|base| !base.trim().is_empty())
        .unwrap_or(name);
    let names: Vec<String> = list(root).iter().map(|entry| entry.label().to_lowercase()).collect();
    std::iter::once(format!("{base} copy"))
        .chain((2..).map(|n| format!("{base} copy {n}")))
        .find(|copy| !names.contains(&copy.to_lowercase()))
        .expect("some number is free")
}

/// Copies style `id` (the set's file, comments and all, else the built-in)
/// as "<Name> copy" ([`copy_name`]) beside it ([`copy_path`]). Returns the
/// new file.
pub fn duplicate(root: &Path, id: &str) -> anyhow::Result<PathBuf> {
    let entry = find(root, id).ok_or_else(|| anyhow::anyhow!("no art style {id}"))?;
    let (path, text, _) = editable(root, &entry.id).ok_or_else(|| anyhow::anyhow!("couldn't read {id}"))?;
    // A copy of it lands in the set: never from behind a link nobody allowed.
    crate::links::check_take(&path)?;
    let name = copy_name(root, entry.label());
    let text = with_fields(&text, &[("name", &name)])?;
    let copy = copy_path(root, &path);
    crate::project::atomic_write(&copy, &text)?;
    Ok(copy)
}

/// A new style file's text: every field, each under a comment saying what
/// it is for (`docs/art-styles.md`), `name` filled in and the rest empty.
pub fn blank_text(name: &str) -> String {
    let name = toml::Value::String(name.trim().to_string());
    BLANK.replacen("name = \"\"", &format!("name = {name}"), 1)
}

const BLANK: &str = r#"# An art style (docs/art-styles.md). Fill in prompt; the rest is optional.

# Shown in menus and on the card sidebar's style menus.
name = ""
# One line about the look, for menus and the agent.
description = ""
# The style itself: medium, technique, lighting, era (required).
prompt = ""
# What the picture must not have; ends the prompt as "Avoid: …".
avoid = ""
# The colors, added after the prompt as "Palette: …".
palette = ""
# The feeling, added as "Mood: …".
mood = ""
# How pictures are framed, added as "Composition: …".
composition = ""
# Images that show the look, relative to art styles/ ("references/x.jpg").
references = []
"#;

/// Writes a blank style named `name` ([`blank_text`]) as
/// `art styles/<id>.toml`, the id [`free_id`]. Returns the new file.
pub fn create_blank(root: &Path, name: &str) -> anyhow::Result<PathBuf> {
    anyhow::ensure!(!name.trim().is_empty(), "a new style needs a name");
    let path = art_styles_dir(root).join(format!("{}.toml", free_id(root, name)));
    crate::project::atomic_write(&path, &blank_text(name))?;
    Ok(path)
}

/// Writes the built-in back over the set's file of style `id`.
pub fn reset_to_builtin(root: &Path, id: &str) -> anyhow::Result<PathBuf> {
    let text = builtin_text(id).ok_or_else(|| anyhow::anyhow!("{id} isn't a built-in style"))?;
    let path = art_styles_dir(root).join(format!("{id}.toml"));
    crate::project::atomic_write(&path, text)?;
    Ok(path)
}

/// An id from a name: lowercase letters, digits and dashes, accented
/// letters as their plain ones ([`crate::fold`]: `Träsnitt` → `trasnitt`).
pub fn slug(name: &str) -> String {
    crate::fold::slug(name, '-', "style")
}

/// Whether `id` is a valid style id: lowercase letters, digits and dashes.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.chars().all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
        && !id.starts_with('-')
}

/// A free id for a new style named `name`: its [`slug`], with `-2`, `-3`…
/// when a style (set file or built-in) has it.
pub fn free_id(root: &Path, name: &str) -> String {
    let base = slug(name);
    let taken = |id: &str| is_builtin(id) || art_styles_dir(root).join(format!("{id}.toml")).exists();
    if !taken(&base) {
        return base;
    }
    (2..).map(|n| format!("{base}-{n}")).find(|id| !taken(id)).expect("some number is free")
}

/// Checks a path a new style file is written at (the agent's
/// `create_art_style`): `art styles/<id>.toml` with a valid id, nothing
/// else. Returns the id.
pub fn validate_style_path(rel: &str) -> anyhow::Result<String> {
    let rel = rel.trim().replace('\\', "/");
    let file = rel
        .strip_prefix(&format!("{ART_STYLES_DIR}/"))
        .ok_or_else(|| anyhow::anyhow!("an art style goes in {ART_STYLES_DIR}/, not {rel}"))?;
    let id = file.strip_suffix(".toml").ok_or_else(|| anyhow::anyhow!("an art style is a .toml file: {rel}"))?;
    anyhow::ensure!(
        is_valid_id(id),
        "{id} isn't a style id (lowercase letters, digits and dashes, in {ART_STYLES_DIR}/ itself)"
    );
    Ok(id.to_string())
}

/// `text` (a card file) with face `face`'s `art_style` set to `id`, or
/// removed for `None` (the face then uses the card's, the card the
/// set's). Only that line changes.
pub fn set_card_style(text: &str, face: usize, id: Option<&str>) -> anyhow::Result<String> {
    let mut doc: toml_edit::DocumentMut = text.parse()?;
    let table = crate::face_edit::table_mut(&mut doc, face)?;
    match id.map(str::trim).filter(|id| !id.is_empty()) {
        Some(id) => crate::face_edit::set_value(table, "art_style", id),
        None => {
            table.remove("art_style");
        }
    }
    Ok(doc.to_string())
}

/// For the agent: one line per style, `id: Name — description`.
pub fn summary(root: &Path) -> String {
    summary_of(&list(root))
}

/// [`summary`] of `styles` ([`list`] or [`list_taking`]).
pub fn summary_of(styles: &[StyleEntry]) -> String {
    styles
        .iter()
        .filter(|entry| entry.error.is_none() || entry.origin == Origin::BuiltIn)
        .map(|entry| {
            let description = entry.style.description.trim();
            if description.is_empty() {
                format!("- {}: {}", entry.id, entry.label())
            } else {
                format!("- {}: {} — {description}", entry.id, entry.label())
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
#[path = "art_styles_tests.rs"]
mod tests;
