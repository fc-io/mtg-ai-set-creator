//! Importing a package into a set folder: a new set (its `set.toml` from
//! the package's `set_info`) or the open one, a card file per card in
//! `card/` and its images in `card art/`, named so they match the card
//! ([`card::art_versions::version_base`]). A card whose name the set has
//! already is skipped, renamed or overwritten ([`Conflict`]).

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use anyhow::bail;
use card::{Card, SetMeta, art_match, art_versions, image_file, project};

use crate::import::{self, Converted};
use crate::package::Package;

/// What happens to a card whose name the set has already.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Conflict {
    /// Leave the set's card; don't import this one.
    #[default]
    Skip,
    /// Import it as "<name> (imported)" (its faces too).
    Rename,
    /// Replace the set's card file with it (its images become new versions).
    Overwrite,
}

impl Conflict {
    pub fn parse(text: &str) -> Option<Conflict> {
        Some(match text {
            "skip" => Conflict::Skip,
            "rename" => Conflict::Rename,
            "overwrite" => Conflict::Overwrite,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImportOptions {
    pub conflict: Conflict,
    /// Copy the cards' images into `card art/`.
    pub art: bool,
}

impl Default for ImportOptions {
    fn default() -> Self {
        Self { conflict: Conflict::Skip, art: true }
    }
}

/// A warning about one card (or the set, `card: None`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Warning {
    pub card: Option<String>,
    pub message: String,
}

impl std::fmt::Display for Warning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.card {
            Some(card) => write!(f, "{card}: {}", self.message),
            None => write!(f, "{}", self.message),
        }
    }
}

/// What an import did.
#[derive(Clone, Debug, Default)]
pub struct ImportReport {
    /// The set's name (new sets: from the package).
    pub set_name: String,
    /// Whether it made the set's `set.toml`.
    pub new_set: bool,
    /// The cards written: name and file.
    pub imported: Vec<(String, PathBuf)>,
    /// Cards not imported because the set has one of that name.
    pub skipped: Vec<String>,
    /// Cards imported under another name: (MSE's name, the new one).
    pub renamed: Vec<(String, String)>,
    /// The set's cards replaced.
    pub overwritten: Vec<String>,
    /// MSE cards without a name, not imported.
    pub unnamed: usize,
    /// The images written.
    pub images: Vec<PathBuf>,
    pub warnings: Vec<Warning>,
    /// MSE fields kept in the cards' `[mse]` tables, and on how many cards.
    pub kept: BTreeMap<String, usize>,
    /// The custom keywords added to the set's `[[keywords]]`.
    pub keywords: Vec<String>,
    /// MSE's set symbol as an SVG in the set folder (relative to it), and
    /// whether the set uses it: a new set's `symbol.svg`; into a set,
    /// `symbol (imported).svg` beside the set's own.
    pub symbol: Option<(String, bool)>,
}

impl ImportReport {
    /// One line: "Imported 41 cards and 12 images (2 skipped, 3 warnings)".
    /// What became of MSE's set symbol, for the report.
    pub fn symbol_line(&self) -> Option<String> {
        let (file, used) = self.symbol.as_ref()?;
        Some(if *used {
            format!("The set symbol is MSE's, as {file}.")
        } else {
            format!("MSE's set symbol is saved as {file}; to use it, set symbol = \"{file}\" in set.toml.")
        })
    }

    pub fn summary(&self) -> String {
        let mut extras = Vec::new();
        for (n, what) in
            [(self.skipped.len(), "skipped"), (self.renamed.len(), "renamed"), (self.overwritten.len(), "overwritten")]
        {
            if n > 0 {
                extras.push(format!("{n} {what}"));
            }
        }
        if !self.warnings.is_empty() {
            extras.push(plural(self.warnings.len(), "warning"));
        }
        let cards = plural(self.imported.len(), "card");
        let images = plural(self.images.len(), "image");
        let extras = if extras.is_empty() { String::new() } else { format!(" ({})", extras.join(", ")) };
        format!("Imported {cards} and {images}{extras}")
    }
}

pub(crate) fn plural(n: usize, what: &str) -> String {
    if n == 1 { format!("1 {what}") } else { format!("{n} {what}s") }
}

/// Imports the `.mse-set` at `file` into the set at `root`, made if it has
/// no `set.toml` yet.
pub fn import(file: &Path, root: &Path, options: ImportOptions) -> anyhow::Result<ImportReport> {
    let package = Package::read(file)?;
    let fallback = file.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    import_package(&package, &fallback, root, options)
}

/// [`import`] of a package read already; `fallback_name` names a new set
/// whose package has no title.
pub fn import_package(
    package: &Package,
    fallback_name: &str,
    root: &Path,
    options: ImportOptions,
) -> anyhow::Result<ImportReport> {
    let game = package.game();
    if !game.is_empty() && game != "magic" {
        bail!("this is a set for MSE's “{game}” game; only Magic sets can be imported");
    }
    let mut report = ImportReport::default();
    let set_file = root.join(project::SET_FILE);
    let (mut set, set_warnings) = import::convert_set(package, fallback_name);
    report.warnings.extend(set_warnings.into_iter().map(|message| Warning { card: None, message }));
    let symbol = match crate::symbol::package_svg(package) {
        Some(Ok((svg, _))) => Some(svg),
        Some(Err(message)) => {
            report.warnings.push(Warning { card: None, message });
            None
        }
        None => None,
    };
    if let Some(svg) = &symbol {
        std::fs::create_dir_all(root)?;
        let new = !set_file.exists();
        // Into a set: beside its own, which stays.
        let mut name = if new { "symbol.svg".to_string() } else { "symbol (imported).svg".to_string() };
        let mut n = 1;
        while !new && root.join(&name).exists() && std::fs::read_to_string(root.join(&name)).ok().as_ref() != Some(svg)
        {
            n += 1;
            name = format!("symbol (imported {n}).svg");
        }
        project::atomic_write(&root.join(&name), svg)?;
        if new {
            set.extra.insert("symbol".into(), toml::Value::String(name.clone()));
        }
        report.symbol = Some((name, new));
    }
    if set_file.exists() {
        // The set's own set.toml stays, but takes the keywords it lacks.
        let mut text = std::fs::read_to_string(&set_file)?;
        let have = SetMeta::from_toml(&text).map(|set| set.keywords).unwrap_or_default();
        report.set_name = project::load_set(root).map(|set| set.name).unwrap_or_default();
        let mut count = have.len();
        for keyword in &set.keywords {
            if have.iter().any(|k| k.name.eq_ignore_ascii_case(&keyword.name)) {
                continue;
            }
            match card::keywords::edit_set_toml(&text, count, Some(keyword)) {
                Ok(edited) => {
                    text = edited;
                    count += 1;
                    report.keywords.push(keyword.name.clone());
                }
                Err(err) => report.warnings.push(Warning {
                    card: None,
                    message: format!("keyword {} isn't added to set.toml: {err}", keyword.name),
                }),
            }
        }
        if !report.keywords.is_empty() {
            project::atomic_write(&set_file, &text)?;
        }
    } else {
        project::atomic_write(&set_file, &set.to_toml())?;
        report.new_set = true;
        report.set_name = set.name.clone();
        report.keywords = set.keywords.iter().map(|k| k.name.clone()).collect();
    }
    std::fs::create_dir_all(card::folders::cards_dir(root))?;

    // The set's cards by name (lower case), and the names taken so far.
    let mut existing: HashMap<String, PathBuf> = HashMap::new();
    for path in project::card_files(root) {
        if let Ok(card) =
            std::fs::read_to_string(&path).map_err(|_| ()).and_then(|t| Card::from_toml(&t).map_err(|_| ()))
        {
            existing.entry(card.name.to_lowercase()).or_insert(path);
        }
    }
    let mut imported_names: HashMap<String, usize> = HashMap::new();

    for entry in package.cards() {
        let Some(converted) = import::convert_card(entry, package) else {
            report.unnamed += 1;
            continue;
        };
        let Converted { mut card, images, warnings, kept } = converted;
        let original = card.name.clone();
        let key = original.to_lowercase();
        let duplicate = imported_names.contains_key(&key);
        let mut path = None;
        if duplicate || existing.contains_key(&key) {
            let conflict = if duplicate { Conflict::Rename } else { options.conflict };
            match conflict {
                Conflict::Skip => {
                    report.skipped.push(original);
                    continue;
                }
                Conflict::Overwrite => {
                    path = existing.get(&key).cloned();
                    report.overwritten.push(original.clone());
                }
                Conflict::Rename => {
                    let taken = |name: &str| {
                        let key = name.to_lowercase();
                        existing.contains_key(&key) || imported_names.contains_key(&key)
                    };
                    card.name = free_name(&original, taken);
                    // Its faces too, so their art keeps apart from the set's.
                    let added = card.name[original.len()..].to_string();
                    for face in &mut card.faces {
                        face.name.push_str(&added);
                    }
                    report.renamed.push((original.clone(), card.name.clone()));
                }
            }
        }
        *imported_names.entry(card.name.to_lowercase()).or_default() += 1;
        for message in warnings {
            report.warnings.push(Warning { card: Some(card.name.clone()), message });
        }
        for field in kept {
            *report.kept.entry(field).or_default() += 1;
        }
        let overwrite = path.is_some();
        if options.art {
            for (ix, file) in images {
                let bytes = &package.files[&file];
                let Some(ext) = image_file::real_extension(bytes) else {
                    report.warnings.push(Warning {
                        card: Some(card.name.clone()),
                        message: format!("{file} isn't an image this app reads"),
                    });
                    continue;
                };
                let Some(face) = card.face(ix) else { continue };
                let number = if overwrite { art_versions::next_card_version(root, &face) } else { 1 };
                let mut rel = art_versions::numbered_path(&art_versions::version_base(root, &face), number, ext);
                if !overwrite && root.join(&rel).exists() {
                    // Art of that name already (an unmatched image, or a face's).
                    let number = art_versions::next_card_version(root, &face);
                    rel = art_versions::numbered_path(&art_versions::version_base(root, &face), number, ext);
                }
                let target = root.join(&rel);
                if let Some(dir) = target.parent() {
                    std::fs::create_dir_all(dir)?;
                }
                std::fs::write(&target, bytes)?;
                // A version other than the first by name is shown by `art`.
                let matches = art_match::name_key(&face.name)
                    == art_match::name_key(&target.file_stem().unwrap_or_default().to_string_lossy());
                if number > 1 || !matches {
                    set_art(&mut card, ix, rel.clone());
                }
                report.images.push(target);
            }
        }
        let path = path.unwrap_or_else(|| project::new_card_path(root, &card.name));
        project::atomic_write(&path, &card.to_toml())?;
        report.imported.push((card.name.clone(), path));
    }
    Ok(report)
}

/// Shows `rel` on face `ix` of `card`.
fn set_art(card: &mut Card, ix: usize, rel: String) {
    if ix == 0 {
        card.art = Some(rel);
    } else if let Some(face) = card.faces.get_mut(ix - 1) {
        face.art = Some(rel);
    }
}

/// "<name> (imported)", else "(imported b)", "(imported c)", … whose
/// lower-case form isn't `taken` (letters, not digits, so the art names
/// stay apart: digits don't count in art matching).
fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let first = format!("{name} (imported)");
    if !taken(&first) {
        return first;
    }
    for letter in 'b'..='z' {
        let next = format!("{name} (imported {letter})");
        if !taken(&next) {
            return next;
        }
    }
    format!("{name} (imported again)")
}
