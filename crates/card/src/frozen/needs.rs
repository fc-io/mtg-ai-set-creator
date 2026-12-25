//! What drawing frozen cards reads from their set besides the cards' own
//! data ([`super`]): the set's settings and card template, each face's art
//! (its own `art`, else the lowest version matching its name, as
//! [`crate::art_versions::primary_art`] picks it), its finished image and
//! its set symbol; and, for a meld card whose back is another card's, the
//! card files.

use std::collections::BTreeSet;
use std::path::Path;

use crate::Card;
use crate::art_match::{art_key, has_art_extension, name_keys};
use crate::folders::{ART_DIR, CARDS_DIR, LEGACY_ART_DIR, LEGACY_CARDS_DIR};

/// The set's settings: `set.toml` and the files
/// [`crate::project::load_set`] reads beside it.
pub(super) const SET_FILES: [&str; 3] =
    [crate::project::SET_FILE, crate::goals::GOALS_FILE, crate::checks::CHECKS_FILE];

/// The set's folders every card is drawn with: the card template
/// (`card_render`'s `template/`), keywords, dictionaries and card types.
pub(super) const SET_DIRS: [&str; 4] =
    ["template", crate::folders::KEYWORDS_DIR, crate::lang::LOCALES_DIR, crate::card_types::DIR];

/// What a set of frozen cards needs from its set.
#[derive(Clone, Debug, Default)]
pub(super) struct Needs {
    /// Every face drawn, as its name and own `art`: each card's faces and
    /// the melded halves held by other cards.
    faces: Vec<(String, Option<String>)>,
    /// The art keys of the faces' names ([`name_keys`]).
    keys: BTreeSet<String>,
    /// Images named outright: finished card images and own set symbols.
    images: BTreeSet<String>,
    /// Meld cards whose back is another card's face: drawing them reads
    /// the card files, and the art of that face ([`Self::add_face`]).
    melds: Vec<Card>,
}

/// Where the needs resolve in one version of the set: at a commit, or in
/// the live folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Resolved {
    /// Each face's art in [`Needs`]' order; `None` without art.
    pub art: Vec<Option<String>>,
    /// The card files holding the melded halves of meld cards' backs
    /// ([`Needs::partners`]).
    pub partners: Vec<String>,
    /// `set.toml`'s set symbol.
    pub symbol: Option<String>,
    /// The art folder's name (`card art`, or `art` in an older set).
    pub art_dir: String,
    /// The card folder's name (`card`, or `cards`).
    pub cards_dir: String,
}

fn trimmed(text: Option<&str>) -> Option<String> {
    text.map(str::trim).filter(|s| !s.is_empty()).map(String::from)
}

/// A card's own set symbol, when it names an SVG file
/// (`card_render::set_symbol::symbol_path`).
fn own_symbol(card: &Card) -> Option<String> {
    trimmed(card.set_symbol.as_deref()).filter(|s| s.to_ascii_lowercase().ends_with(".svg"))
}

/// `set.toml`'s `symbol`, from its text.
pub(super) fn set_symbol(text: &str) -> Option<String> {
    let set = crate::SetMeta::from_toml(text).ok()?;
    trimmed(set.extra.get("symbol").and_then(|v| v.as_str()))
}

/// The name a content folder has in a commit whose files are `paths`: as
/// `folders::resolve` picks it, the new name unless only the legacy one
/// is there (a folder is in a commit when a file is).
pub(super) fn folder_at<'a>(paths: impl Iterator<Item = &'a str> + Clone, new: &str, legacy: &str) -> String {
    let has = |dir: &str| paths.clone().any(|path| under(path, dir));
    if !has(new) && has(legacy) { legacy.to_string() } else { new.to_string() }
}

/// Whether `path` is inside the folder `dir` (both set-relative, `/`).
pub(super) fn under(path: &str, dir: &str) -> bool {
    path.len() > dir.len() && path.starts_with(dir) && path.as_bytes()[dir.len()] == b'/'
}

impl Needs {
    pub(super) fn new<'a>(cards: impl IntoIterator<Item = &'a Card>) -> Needs {
        let mut needs = Needs::default();
        let mut seen = BTreeSet::new();
        let mut face = |needs: &mut Needs, name: &str, art: Option<String>| {
            if seen.insert((name.to_string(), art.clone())) {
                needs.keys.extend(name_keys(name));
                needs.faces.push((name.to_string(), art));
            }
        };
        for card in cards {
            for side in card.face_cards() {
                needs.images.extend(own_symbol(&side));
                face(&mut needs, &side.name, trimmed(side.art.as_deref()));
            }
            needs.images.extend(trimmed(card.card_image.as_deref()));
            if card.is_meld() && card.face_count() == 1 {
                needs.melds.push(card.clone());
                for name in [&card.melds_into, &card.meld_with].into_iter().flatten() {
                    face(&mut needs, name, None);
                }
            }
        }
        needs
    }

    /// The meld cards whose back is another card's face.
    pub(super) fn melds(&self) -> &[Card] {
        &self.melds
    }

    /// Of `files` (a version's card files, each with its path), those
    /// holding a meld card's back: a melded face, or the card it melds
    /// with.
    pub(super) fn partners<'a>(&self, files: impl IntoIterator<Item = (&'a str, &'a Card)>) -> Vec<String> {
        if self.melds.is_empty() {
            return Vec::new();
        }
        files
            .into_iter()
            .filter(|(_, other)| {
                self.melds.iter().any(|card| crate::faces::meld_result_among(card, [(*other).clone()]).is_some())
            })
            .map(|(path, _)| path.to_string())
            .collect()
    }

    /// One more face to draw: a melded card's half held by another card,
    /// with that card's `art` for it as it is in the version drawn.
    pub(super) fn add_face(&mut self, name: &str, art: Option<&str>) {
        let art = trimmed(art);
        if !self.faces.iter().any(|(n, a)| n == name && *a == art) {
            self.keys.extend(name_keys(name));
            self.faces.push((name.to_string(), art));
        }
    }

    /// Where the needs resolve at a commit whose files are `paths` and
    /// whose `set.toml` says `set_toml`.
    pub(super) fn at_commit<'a>(
        &self,
        paths: impl Iterator<Item = &'a str> + Clone,
        set_toml: Option<&str>,
    ) -> Resolved {
        let art_dir = folder_at(paths.clone(), ART_DIR, LEGACY_ART_DIR);
        let cards_dir = folder_at(paths.clone(), CARDS_DIR, LEGACY_CARDS_DIR);
        // The art folder's images by key, as `ArtIndex` reads them:
        // hidden files and folders left out.
        let mut index: Vec<(String, u32, &str)> = paths
            .clone()
            .filter(|path| under(path, &art_dir))
            .filter(|path| !path[art_dir.len() + 1..].split('/').any(|part| part.starts_with('.')))
            .filter(|path| has_art_extension(Path::new(path)))
            .filter_map(|path| {
                let stem = Path::new(path).file_stem()?.to_str()?;
                let (key, number) = art_key(stem);
                (!key.is_empty() && self.keys.contains(&key)).then_some((key, number, path))
            })
            .collect();
        index.sort();
        let art = self
            .faces
            .iter()
            .map(|(name, own)| {
                own.clone().or_else(|| {
                    let keys = name_keys(name);
                    let found = index.iter().filter(|(key, _, _)| keys.contains(key));
                    found.min_by(|a, b| (a.1, a.2).cmp(&(b.1, b.2))).map(|(_, _, path)| path.to_string())
                })
            })
            .collect();
        Resolved { art, partners: Vec::new(), symbol: set_toml.and_then(set_symbol), art_dir, cards_dir }
    }

    /// Where the needs resolve in the live folder at `root`.
    pub(super) fn live(&self, root: &Path) -> Resolved {
        let folders = crate::art_match::ArtFolders::new(root);
        let art = self
            .faces
            .iter()
            .map(|(name, art)| {
                let face = Card { art: art.clone(), ..Card::named(name.clone()) };
                crate::art_versions::primary_art_in(&folders, &face)
            })
            .collect();
        let set_toml = std::fs::read_to_string(root.join(crate::project::SET_FILE)).ok();
        let files: Vec<(String, Card)> = if self.melds.is_empty() {
            Vec::new()
        } else {
            crate::project::card_files(root)
                .into_iter()
                .filter_map(|path| {
                    let card = Card::from_toml(&std::fs::read_to_string(&path).ok()?).ok()?;
                    Some((crate::paths::rel(root, &path), card))
                })
                .collect()
        };
        Resolved {
            art,
            partners: self.partners(files.iter().map(|(path, card)| (path.as_str(), card))),
            symbol: set_toml.as_deref().and_then(set_symbol),
            art_dir: crate::folders::art_dir_name(root).to_string(),
            cards_dir: crate::folders::cards_dir_name(root).to_string(),
        }
    }

    /// Whether `path` is an image in `art_dir` whose name matches a face:
    /// a version of its art, drawn or not.
    pub(super) fn art_version(&self, art_dir: &str, path: &str) -> bool {
        under(path, art_dir)
            && has_art_extension(Path::new(path))
            && Path::new(path).file_stem().and_then(|stem| stem.to_str()).is_some_and(|stem| {
                let (key, _) = art_key(stem);
                self.keys.contains(&key)
            })
    }
}

impl Resolved {
    /// Whether `path` (set-relative, `/`) is a file drawing the cards
    /// reads in this version.
    pub(super) fn reads(&self, needs: &Needs, path: &str) -> bool {
        SET_FILES.contains(&path)
            || SET_DIRS.iter().any(|dir| under(path, dir))
            || self.art.iter().flatten().any(|art| art == path)
            || self.symbol.as_deref() == Some(path)
            || needs.images.contains(path)
            || self.partners.iter().any(|file| file == path)
    }

    /// Whether a change at `path` (a file or a folder the watcher names)
    /// may change what the cards read: one of their files, a folder
    /// holding one, or the art folder (a new image may match a name).
    pub(super) fn touches(&self, needs: &Needs, path: &str) -> bool {
        let holds = |file: &str| path.is_empty() || under(file, path) || file == path;
        self.reads(needs, path)
            || under(path, &self.art_dir)
            || SET_FILES.iter().chain(&SET_DIRS).any(|file| holds(file))
            || [&self.art_dir, &self.cards_dir].into_iter().any(|dir| holds(dir))
            || self.art.iter().flatten().chain(&needs.images).chain(&self.symbol).any(|file| holds(file))
    }
}
