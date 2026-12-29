//! Go to File… (`⌘P`, as Zed's and VS Code's file finder; `⌘T` too): every
//! file the file tree can show, whatever the tree's filter or the card
//! filter hides, in the command palette's picker ([`crate::palette`]). A
//! file is found by its name and set-relative path; a card also by each
//! face's name and every translation's (`[lang.sv]`), its type line and
//! rules text; a Markdown file by its `# ` title (a lore page by its
//! `Also known as:` names too); a TOML file by its `name` and its
//! `[lang.<code>]` names (keywords, art styles, print runs, `set.toml`).
//! Case and diacritics don't count. Rows come from the tree's index
//! ([`tree_filter::Index`]), which the watcher keeps current, so opening
//! the finder reads no file. The files opened lately come first. Limited's
//! is its own (`limited/finder.rs`): its sets lie outside its folder.

use std::collections::HashMap;

use crate::palette::{Palette, PaletteItem, RowExtra};

use super::finder_rank::{FinderIndex, Target};
use super::palette::{OpenPalette, PaletteKind};
use super::tree_filter::Names;
use super::*;

/// Among equal matches, cards come before other files, and the files
/// opened lately before both.
const CARD_BOOST: i32 = 4;
const RECENT_BOOST: i32 = 8;

impl Workspace {
    pub(super) fn toggle_go_to_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.palette, Some(OpenPalette { kind: PaletteKind::Files(_), .. })) {
            self.close_palette(window, cx);
            return;
        }
        if self.limited.is_some() {
            return self.toggle_limited_finder(window, cx);
        }
        self.write_all(cx);
        let root = self.root(cx);
        let project = self.project.read(cx);
        let (paths, (items, (extras, targets))) =
            finder_items(&root, &self.search, &project.set, &project.recent_files);
        let index = FinderIndex::new(targets);
        let view = cx.new(|cx| {
            Palette::new("Go to File…", "No file matches", items, window, cx)
                .with_split()
                .with_extras(extras)
                .with_ranker(move |query| index.rank(query))
        });
        self.show_palette(view, PaletteKind::Files(paths), window, cx);
    }
}

/// What kind of file `path` is, the row's tag, and its place in the list
/// before a query.
fn kind(root: &Path, path: &Path) -> (&'static str, u8) {
    let under = |dir: PathBuf| path.starts_with(dir);
    if set_views::collection_view(root, path).is_none()
        && let Ok(rel) = path.strip_prefix(root.join(card::play::COLLECTIONS_DIR))
    {
        // Constructed's: a deck, or one of its collection's own files.
        return match rel.components().count() {
            2 if rel.ends_with(card::play::FORMAT_FILE) => ("Format", 3),
            0..=2 => ("Collection", 2),
            _ => ("Deck", 0),
        };
    }
    if set_views::Virtual::of(root, path).is_some() {
        ("Overview", 1)
    } else if path == root.join(card::project::SET_FILE) {
        ("Set", 2)
    } else if files::is_card_file(path) {
        ("Card", 0)
    } else if under(card::folders::creature_types_dir(root)) {
        ("Creature type", 4)
    } else if under(card::folders::lore_dir(root)) {
        ("Lore", 3)
    } else if under(card::folders::keywords_dir(root)) {
        ("Keyword", 5)
    } else if under(card::folders::art_styles_dir(root)) {
        ("Art style", 6)
    } else if under(root.join(card::print_run::RUNS_DIR)) {
        ("Print run", 7)
    } else if under(root.join(card::print_run::BOOSTERS_DIR)) {
        ("Boosters", 8)
    } else if under(root.join(card_render::template::DIR)) {
        ("Template", 9)
    } else if under(card::folders::art_dir(root)) {
        ("Art", 11)
    } else {
        ("File", 10)
    }
}

/// Every file of the set as Go to File lists it: the `recent` ones first
/// (newest first), then by kind ([`kind`]: cards, overviews, set.toml,
/// lore, …, art last) and name. Cards show their name
/// as the app lists cards ([`crate::card_names`]), with the other
/// language's beside it when it differs, and their mana cost. With each,
/// what [`FinderIndex`] finds it by: an art image the card it belongs to.
type Rows = (Vec<PathBuf>, (Vec<PaletteItem>, (Vec<RowExtra>, Vec<Target>)));

pub(super) fn finder_items(root: &Path, index: &tree_filter::Index, set: &card::SetMeta, recent: &[PathBuf]) -> Rows {
    let listed = crate::card_names::locale(set);
    let recency: HashMap<&Path, usize> = recent.iter().enumerate().map(|(ix, path)| (path.as_path(), ix)).collect();
    let mut rows: Vec<(usize, u8, PathBuf, (PaletteItem, RowExtra))> = index
        .files()
        .map(|(path, names)| {
            let (tag, order) = kind(root, path);
            let rel = match set_views::Virtual::of(root, path) {
                Some(_) => String::new(),
                None => card::paths::rel(root, path),
            };
            let file_name = render::file_name(path);
            let (mut item, extra) = match index.card(path) {
                Some(card) => card_item(card, listed, &set.locale),
                None => file_item(root, path, names, &set.locale.code),
            };
            item.keys = tag.into();
            item.aliases.push(file_name);
            item.detail = rel;
            let recent = recency.get(path).copied().unwrap_or(usize::MAX);
            item.boost = match (recent != usize::MAX, tag == "Card") {
                (true, _) => RECENT_BOOST,
                (false, true) => CARD_BOOST,
                (false, false) => 0,
            };
            (recent, order, path.to_path_buf(), (item, extra))
        })
        .collect();
    rows.sort_by(|a, b| {
        (a.0, a.1).cmp(&(b.0, b.1)).then_with(|| a.3.0.label.to_lowercase().cmp(&b.3.0.label.to_lowercase()))
    });
    // Each card by its name's key, for the art images named after it.
    let art_dir = card::folders::art_dir(root);
    let mut card_at: HashMap<String, usize> = HashMap::new();
    for (ix, (_, _, path, _)) in rows.iter().enumerate() {
        if let Some(card) = index.card(path) {
            card_at.entry(card::art_match::name_key(&card.name)).or_insert(ix);
        }
    }
    rows.into_iter()
        .map(|(_, _, path, (item, extra))| {
            let parent = (path.starts_with(&art_dir) && card::art_match::has_art_extension(&path))
                .then(|| path.file_stem().map(|stem| stem.to_string_lossy().into_owned()))
                .flatten()
                .and_then(|stem| card_at.get(&card::art_match::art_key(&stem).0).copied());
            let target = Target {
                label: item.label.clone(),
                aliases: item.aliases.clone(),
                path: item.detail.clone(),
                text: item.extra.clone(),
                parent,
                boost: item.boost,
            };
            (path, (item, (extra, target)))
        })
        .unzip()
}

/// A card's row: its listed name, the other one, every name it has.
fn card_item(card: &Card, listed: &card::lang::Locale, own: &card::lang::Locale) -> (PaletteItem, RowExtra) {
    let label = listed.full_name(card);
    let english = card.full_name();
    let other = if label == english { own.full_name(card) } else { english };
    let langs = std::iter::once(&card.lang).chain(card.faces.iter().map(|face| &face.lang));
    let translated = langs.flat_map(|lang| lang.values()).filter_map(|t| t.field("name")).map(str::to_string);
    let mut aliases: Vec<String> = card.face_names().iter().map(|name| name.to_string()).chain(translated).collect();
    aliases.push(other.clone());
    let extra = RowExtra {
        note: if other != label { other } else { String::new() },
        mana: card.mana_cost.clone().unwrap_or_default(),
    };
    let item = PaletteItem {
        extra: format!("{} {}", card.type_line.as_deref().unwrap_or(""), card.rules_text.as_deref().unwrap_or("")),
        aliases,
        label,
        ..Default::default()
    };
    (item, extra)
}

/// Another file's row: its title or name (in the set's language if it has
/// one), else its file name; or an overview's label.
fn file_item(root: &Path, path: &Path, names: &Names, code: &str) -> (PaletteItem, RowExtra) {
    if let Some(view) = set_views::Virtual::of(root, path) {
        let label = match set_views::collection_view(root, path) {
            Some((folder, _)) => format!("{folder} · {}", view.label()),
            None => view.label().to_string(),
        };
        return (PaletteItem { label, ..Default::default() }, RowExtra::default());
    }
    let own = names.translated.iter().find(|(lang, _)| lang == code).map(|(_, name)| name.clone());
    let (label, note) = match (own, &names.title) {
        (Some(own), Some(title)) if own != *title => (own, title.clone()),
        (Some(own), _) => (own, String::new()),
        (None, Some(title)) => (title.clone(), String::new()),
        (None, None) => (render::file_name(path), String::new()),
    };
    let aliases = names
        .title
        .iter()
        .chain(names.translated.iter().map(|(_, name)| name))
        .chain(&names.aliases)
        .cloned()
        .collect();
    (PaletteItem { label, aliases, ..Default::default() }, RowExtra { note, mana: String::new() })
}

#[cfg(test)]
#[path = "finder_tests.rs"]
mod tests;
