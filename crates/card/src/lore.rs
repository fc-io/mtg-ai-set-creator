//! A set's lore: free-form Markdown pages in `lore/` (`docs/lore.md`)
//! about its world, factions, characters, places and story. A page's id
//! is its path inside `lore/` without `.md` (`characters/keiga`); cards
//! link to pages with `lore = ["characters/keiga"]`, and a page is also
//! referenced by a card that mentions one of its names ([`Page::names`])
//! in its name, rules or flavor text.
//!
//! Here: the pages on disk ([`pages`]), paths the agent may write
//! ([`checked_path`]), the starter README and the New Lore Page templates
//! ([`Template`]), references both ways ([`references`], [`linked`]), the
//! lint about a quoted character without a page ([`lints`]), the
//! compact digest the agent's prompt carries ([`digest`]) and
//! creature-type pages (`Creature type: Dragon`, [`types`]).

use std::path::{Path, PathBuf};

use anyhow::bail;

use crate::Card;
use crate::folders::{LORE_DIR, lore_dir};
use crate::lang::Dictionary;
use crate::lint::{Lint, Severity};

#[path = "lore_types.rs"]
mod types;
pub use types::*;

/// The starter `lore/README.md` a new set gets: the layout, and what the
/// app picks up from a page (titles, `Also known as:`, `Agent: always`,
/// creature types).
pub const README: &str = include_str!("lore_readme.md");

/// The New Lore Page… templates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Template {
    Character,
    Faction,
    Place,
    Event,
    Blank,
}

impl Template {
    pub const ALL: [Template; 5] =
        [Template::Character, Template::Faction, Template::Place, Template::Event, Template::Blank];

    pub fn label(self) -> &'static str {
        match self {
            Template::Character => "Character",
            Template::Faction => "Faction",
            Template::Place => "Place",
            Template::Event => "Event",
            Template::Blank => "Blank",
        }
    }

    /// The folder in `lore/` its pages go in.
    pub fn folder(self) -> &'static str {
        match self {
            Template::Character => "characters",
            Template::Faction => "factions",
            Template::Place => "places",
            Template::Event => "events",
            Template::Blank => "",
        }
    }

    /// A new page's text, titled `title`.
    pub fn text(self, title: &str) -> String {
        let body = match self {
            Template::Character => {
                "Also known as: \n\n**Role:** \n**Faction:** \n**Home:** \n\n## Who they are\n\n\n## What they want\n\n\n## \
                 Voice\n\nHow they speak, for flavor text quotes.\n\n## In the set\n\nThe cards they appear on or \
                 are quoted in.\n"
            }
            Template::Faction => {
                "**Colors:** \n**Leader:** \n**Seat:** \n\n## Ideals\n\n\n## Members\n\n- \n\n## Rivals and \
                 allies\n\n\n## Mechanics\n\nWhat the faction does on the cards (its draft archetype).\n"
            }
            Template::Place => {
                "**Region:** \n**Who lives here:** \n\n## What it looks like\n\nFor art prompts: light, colors, \
                 architecture, weather.\n\n## History\n\n\n## In the set\n\n\n"
            }
            Template::Event => {
                "**When:** \n**Where:** \n**Who:** \n\n## What happened\n\n\n## Why it matters\n\n\n## Cards \
                 that show it\n\n\n"
            }
            Template::Blank => "\n",
        };
        format!("# {title}\n\n{body}")
    }

    /// Where a new page from this template goes: `lore/<folder>/new-<kind>.md`,
    /// numbered past any file already there.
    pub fn new_path(self, root: &Path) -> PathBuf {
        let dir = lore_dir(root).join(self.folder());
        let stem = match self {
            Template::Blank => "new-page".to_string(),
            other => format!("new-{}", other.label().to_lowercase()),
        };
        let mut path = dir.join(format!("{stem}.md"));
        let mut n = 2;
        while path.exists() {
            path = dir.join(format!("{stem}-{n}.md"));
            n += 1;
        }
        path
    }

    /// A new page's title.
    pub fn title(self) -> String {
        match self {
            Template::Blank => "New Page".into(),
            other => format!("New {}", other.label()),
        }
    }

    /// The template whose folder `dir` is (`lore/characters` → Character),
    /// else Blank: the one New Lore Page… in that folder offers first.
    pub fn for_folder(root: &Path, dir: &Path) -> Template {
        let rel = dir.strip_prefix(lore_dir(root)).ok().and_then(|rel| rel.to_str()).unwrap_or_default();
        Template::ALL.into_iter().find(|template| template.folder() == rel).unwrap_or(Template::Blank)
    }

    /// New Lore Page… in the folder `dir`: `<dir>/<slug>.md` (numbered
    /// past a page already there) titled `# <name>`, or the template's
    /// own title when `name` is blank.
    pub fn page_in(self, dir: &Path, name: &str) -> (PathBuf, String) {
        let title = match name.trim() {
            "" => self.title(),
            name => name.to_string(),
        };
        (free_page_path(dir, &page_slug(&title)), self.text(&title))
    }
}

/// A lore page's file name for `title`: lowercase words joined by `-`
/// (`Gisela and Bruna` → `gisela-and-bruna`), as the sample set's pages.
pub fn page_slug(title: &str) -> String {
    crate::fold::slug(title, '-', "page")
}

/// `<dir>/<stem>.md`, or `<stem>-2.md`, … past the files already there.
fn free_page_path(dir: &Path, stem: &str) -> PathBuf {
    let mut path = dir.join(format!("{stem}.md"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{stem}-{n}.md"));
        n += 1;
    }
    path
}

/// Duplicate on a lore page, as a card's: the copy's path beside it,
/// `<stem>-copy.md` (numbered past one already there), and its text with
/// the title `# <Title> Copy` (one added at the top if the page has
/// none, from its file name). Every other line stays, `Creature type:`
/// and `Agent: always` included.
pub fn duplicate_page(path: &Path, text: &str) -> (PathBuf, String) {
    let stem = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    let dir = path.parent().unwrap_or(Path::new(""));
    let copy = free_page_path(dir, &format!("{stem}-copy"));
    let mut done = false;
    let mut lines: Vec<String> = text
        .split_inclusive('\n')
        .map(|line| match line.strip_prefix("# ") {
            Some(title) if !done => {
                done = true;
                let end = &title[title.trim_end().len()..];
                format!("# {} Copy{end}", title.trim_end())
            }
            _ => line.to_string(),
        })
        .collect();
    if !done {
        lines.insert(0, format!("# {stem} Copy\n\n"));
    }
    (copy, lines.concat())
}

/// Writes `lore/README.md` and makes `lore/creature types/` if the set
/// has no `lore/` folder yet; the files and folders made.
pub fn init(root: &Path) -> std::io::Result<Vec<PathBuf>> {
    let dir = lore_dir(root);
    if dir.exists() {
        return Ok(Vec::new());
    }
    let readme = dir.join("README.md");
    crate::project::atomic_write(&readme, README)?;
    // The README links it.
    let types = crate::folders::creature_types_dir(root);
    crate::links::create_dir_all(&types)?;
    Ok(vec![dir, readme, types])
}

/// One page of lore, as read from disk.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub path: PathBuf,
    /// The path inside `lore/` without `.md`: `characters/keiga`.
    pub id: String,
    /// The first `# ` heading, else the file's name.
    pub title: String,
    pub text: String,
    /// Whether its head has the line `Agent: always` ([`is_always_line`]):
    /// the agent gets it in full with every request ([`always`]).
    pub always_for_agent: bool,
    /// The creature types its head names (`Creature type: Dragon`, as
    /// written: [`creature_type_line`]); the page is about them.
    pub creature_types: Vec<String>,
}

impl Page {
    pub fn new(path: PathBuf, id: String, text: String) -> Page {
        let title = text
            .lines()
            .find_map(|line| line.trim().strip_prefix("# ").map(|t| t.trim().to_string()))
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| humanize(id.rsplit('/').next().unwrap_or(&id)));
        let always_for_agent = is_always(&text);
        let creature_types = types::creature_types(&text);
        Page { path, id, title, text, always_for_agent, creature_types }
    }

    /// The names cards mention it by: its title, the title before a comma
    /// ("Keiga, the Tide Star" → "Keiga"), its file name as words and the
    /// names after `Also known as:`. Names under three letters are left out.
    pub fn names(&self) -> Vec<String> {
        let mut names = vec![self.title.clone()];
        if let Some((first, _)) = self.title.split_once(',') {
            names.push(first.trim().to_string());
        }
        names.push(humanize(self.id.rsplit('/').next().unwrap_or(&self.id)));
        for line in self.text.lines() {
            let line = line.trim().trim_start_matches(['*', '_']);
            let lower = line.to_lowercase();
            if let Some(rest) = lower.strip_prefix("also known as") {
                let rest = &line[line.len() - rest.len()..];
                let rest = rest.trim_start_matches(['*', '_', ':', ' ']);
                names.extend(rest.split([',', ';']).map(|name| name.trim().trim_matches(['*', '_']).to_string()));
            }
        }
        let mut out: Vec<String> = Vec::new();
        for name in names {
            if name.chars().count() >= 3 && !out.iter().any(|seen| seen.eq_ignore_ascii_case(&name)) {
                out.push(name);
            }
        }
        out
    }

    /// The first line of text after the title, for the digest.
    pub fn summary(&self) -> String {
        self.text
            .lines()
            .map(str::trim)
            .find(|line| {
                !line.is_empty()
                    && !line.starts_with('#')
                    && !line.to_lowercase().starts_with("also known as")
                    && !is_always_line(line)
                    && creature_type_line(line).is_none()
            })
            .unwrap_or_default()
            .to_string()
    }

    /// Whether it is the folder's `README.md`.
    pub fn is_readme(&self) -> bool {
        self.id.eq_ignore_ascii_case("readme")
    }
}

/// The marker line: `Agent: always` (or Swedish `Agenten: alltid`), any
/// case, with `*`/`_` emphasis allowed (`**Agent:** always`).
pub const ALWAYS_LINE: &str = "Agent: always";

/// Whether `line` is the marker that has the agent always read the page.
pub fn is_always_line(line: &str) -> bool {
    let marks = ['*', '_'];
    let lower = line.trim().trim_start_matches(marks).to_lowercase();
    let Some(rest) = lower.strip_prefix("agenten").or_else(|| lower.strip_prefix("agent")) else { return false };
    let Some(rest) = rest.trim_start_matches(marks).strip_prefix(':') else { return false };
    let value = rest.trim().trim_matches(|c: char| marks.contains(&c) || c == '.' || c.is_whitespace());
    value == "always" || value == "alltid"
}

/// The page's head: its lines before the first `## ` section (the title,
/// `Also known as:` and the marker go there).
fn head(text: &str) -> impl Iterator<Item = &str> {
    text.lines().take_while(|line| !line.trim_start().starts_with("##"))
}

fn is_always(text: &str) -> bool {
    head(text).any(is_always_line)
}

/// `text` without its marker lines, for the Preview (which shows a badge
/// instead).
pub fn without_always_line(text: &str) -> String {
    let mut in_head = true;
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        in_head &= !line.trim_start().starts_with("##");
        if !(in_head && is_always_line(line)) {
            out.push_str(line);
        }
    }
    out
}

/// `text` with the marker ([`ALWAYS_LINE`]) as the line under its first
/// `# ` heading (at the top without one), or without it; everything else
/// stays as it was.
pub fn set_always(text: &str, on: bool) -> String {
    if is_always(text) == on {
        return text.to_string();
    }
    if !on {
        return without_always_line(text);
    }
    let mut out = String::with_capacity(text.len() + ALWAYS_LINE.len() + 1);
    let mut added = false;
    for line in text.split_inclusive('\n') {
        out.push_str(line);
        if !added && line.trim().starts_with("# ") {
            if !line.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(ALWAYS_LINE);
            out.push('\n');
            added = true;
        }
    }
    match added {
        true => out,
        false => format!("{ALWAYS_LINE}\n{text}"),
    }
}

/// `keiga_tide-star` → `Keiga Tide Star`.
fn humanize(stem: &str) -> String {
    stem.split(['-', '_', ' '])
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            chars.next().map(|c| c.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether `path` is a lore page: a `.md` file under the set's `lore/`.
pub fn is_page(root: &Path, path: &Path) -> bool {
    path.starts_with(lore_dir(root)) && has_md_extension(path)
}

fn has_md_extension(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("md") || ext.eq_ignore_ascii_case("markdown"))
}

/// The page id of the file at `path`: its path inside `lore/` without the
/// extension, `/`-separated.
pub fn page_id(root: &Path, path: &Path) -> Option<String> {
    let rel = path.strip_prefix(lore_dir(root)).ok()?;
    let rel = rel.with_extension("");
    let parts: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// Every page under `lore/` (subfolders too, hidden files left out),
/// sorted by id.
pub fn pages(root: &Path) -> Vec<Page> {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        if depth > 6 {
            return;
        }
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if path.is_dir() {
                walk(&path, depth + 1, out);
            } else if has_md_extension(&path) {
                out.push(path);
            }
        }
    }
    let mut paths = Vec::new();
    walk(&lore_dir(root), 0, &mut paths);
    let mut pages: Vec<Page> = paths
        .into_iter()
        .filter_map(|path| {
            let text = crate::platform::read_text(&path).ok()?;
            let id = page_id(root, &path)?;
            Some(Page::new(path, id, text))
        })
        .collect();
    pages.sort_by(|a, b| a.id.cmp(&b.id));
    pages
}

/// The file a lore path names, checked: `characters/keiga`,
/// `characters/keiga.md` and `lore/characters/keiga.md` all name
/// `<root>/lore/characters/keiga.md`. A path that leaves `lore/` (`..`,
/// an absolute path), has a hidden part or another extension is refused.
pub fn checked_path(root: &Path, path: &str) -> anyhow::Result<PathBuf> {
    let mut trimmed = path.trim().replace('\\', "/");
    // An absolute path into this set's lore/ is the same page.
    let lore = crate::paths::slashed(&lore_dir(root));
    if let Some(inside) = trimmed.strip_prefix(&format!("{lore}/")) {
        trimmed = inside.to_string();
    }
    // `./x.md`, `lore/./x.md`: the `.` parts say nothing.
    let trimmed = trimmed.split('/').filter(|part| *part != ".").collect::<Vec<_>>().join("/");
    let trimmed = trimmed.trim_start_matches('/').to_string();
    let trimmed =
        if path.trim().starts_with('/') && !path.trim().starts_with(&lore) { format!("/{trimmed}") } else { trimmed };
    let rel = trimmed.strip_prefix(&format!("{LORE_DIR}/")).unwrap_or(&trimmed);
    if rel.is_empty() || trimmed.starts_with('/') || rel.contains(':') {
        bail!("“{path}” isn't a path inside lore/");
    }
    let parts: Vec<&str> = rel.split('/').collect();
    if parts.iter().any(|part| part.is_empty() || part.starts_with('.') || *part == "..") {
        bail!("“{path}” isn't a path inside lore/");
    }
    let file = Path::new(rel);
    let rel = match file.extension().map(|ext| ext.to_string_lossy().to_lowercase()) {
        Some(ext) if ext == "md" => rel.to_string(),
        None => format!("{rel}.md"),
        Some(_) => bail!("“{path}” isn't a Markdown (.md) file"),
    };
    Ok(lore_dir(root).join(rel))
}

/// Why a card refers to a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reference {
    /// The card lists the page in its `lore` field.
    Linked,
    /// The page is about a creature type on the card's type line
    /// ([`by_type`]).
    ByType,
    /// The card's name, rules or flavor text mentions one of the page's names.
    Mentioned,
}

/// The page a card's `lore` entry names, if it is among `pages`:
/// `characters/keiga`, with or without `lore/` and `.md`.
pub fn resolve<'a>(entry: &str, pages: &'a [Page]) -> Option<&'a Page> {
    let entry = entry.trim().replace('\\', "/");
    let entry = entry.strip_prefix(&format!("{LORE_DIR}/")).unwrap_or(&entry);
    let entry = entry.strip_suffix(".md").unwrap_or(entry);
    pages.iter().find(|page| page.id.eq_ignore_ascii_case(entry))
}

/// The pages `card` links to in its `lore` field that exist, in its order.
pub fn linked<'a>(card: &Card, pages: &'a [Page]) -> Vec<&'a Page> {
    let mut out: Vec<&Page> = Vec::new();
    for page in card.lore.iter().filter_map(|entry| resolve(entry, pages)) {
        if !out.iter().any(|seen| seen.id == page.id) {
            out.push(page);
        }
    }
    out
}

/// The card's text that can mention a page: its faces' names, rules and
/// flavor text.
fn card_text(card: &Card) -> String {
    let mut text = String::new();
    for face in (0..card.face_count()).filter_map(|ix| card.face(ix)) {
        for field in [Some(&face.name), face.rules_text.as_ref(), face.flavor_text.as_ref()].into_iter().flatten() {
            text.push_str(field);
            text.push('\n');
        }
    }
    text
}

/// Whether `haystack` holds `needle` as whole words, ignoring case.
pub fn mentions(haystack: &str, needle: &str) -> bool {
    mentions_lower(&haystack.to_lowercase(), &needle.trim().to_lowercase())
}

/// [`mentions`] of a `haystack` and a `needle` already in lower case (and
/// the needle trimmed), for many needles in one text: the text isn't
/// lowered again for each.
pub fn mentions_lower(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    let mut from = 0;
    while let Some(found) = haystack[from..].find(needle) {
        let start = from + found;
        let end = start + needle.len();
        let before = haystack[..start].chars().next_back();
        let after = haystack[end..].chars().next();
        if before.is_none_or(|c| !c.is_alphanumeric()) && after.is_none_or(|c| !c.is_alphanumeric()) {
            return true;
        }
        from = start + needle.chars().next().map_or(1, char::len_utf8);
    }
    false
}

/// The cards that refer to `page`, linked ones first, then those of its
/// creature types (`dict`, the set's, reads them: [`english_type`]), then
/// those naming it; each group by name.
pub fn references<'a>(
    page: &Page,
    pages: &[Page],
    dict: &Dictionary,
    cards: &'a [(PathBuf, Card)],
) -> Vec<(&'a Path, &'a Card, Reference)> {
    let names = page.names();
    let types = page.english_types(dict);
    let mut out: Vec<(&Path, &Card, Reference)> = cards
        .iter()
        .filter_map(|(path, card)| {
            if card.lore.iter().any(|entry| resolve(entry, pages).is_some_and(|linked| linked.id == page.id)) {
                return Some((path.as_path(), card, Reference::Linked));
            }
            if !types.is_empty() && is_of_type(card, &types) {
                return Some((path.as_path(), card, Reference::ByType));
            }
            let text = card_text(card);
            names.iter().any(|name| mentions(&text, name)).then_some((path.as_path(), card, Reference::Mentioned))
        })
        .collect();
    out.sort_by(|a, b| a.2.cmp(&b.2).then_with(|| a.1.name.cmp(&b.1.name)));
    out
}

/// Who a flavor text quotes: the name on its attribution line
/// (`—Jace Beleren` or `—Tezzeret, to Jace`), when that is a proper
/// name (at most four words, each capitalized: not "—Ancient proverb"
/// or "—Observations of the Kami War").
pub fn quoted_speaker(flavor: &str) -> Option<String> {
    let line = flavor.lines().rev().map(str::trim).find(|line| !line.is_empty())?;
    let rest = line.strip_prefix('—').or_else(|| line.strip_prefix("--")).or_else(|| line.strip_prefix('―'))?;
    let name = rest.split(',').next()?.trim();
    let words: Vec<&str> = name.split_whitespace().collect();
    let small = ["of", "the", "de", "von", "van", "al", "ul"];
    let proper = !words.is_empty()
        && words.len() <= 4
        && words[0].chars().next().is_some_and(char::is_uppercase)
        && words.iter().all(|word| small.contains(word) || word.chars().next().is_some_and(char::is_uppercase));
    proper.then(|| name.to_string())
}

/// Whether a page is about the person called `speaker`: one of its names
/// holds the speaker's name as words, or the other way round.
fn about(page: &Page, speaker: &str) -> bool {
    page.names().iter().any(|name| mentions(name, speaker) || mentions(speaker, name))
}

/// Lints about the card's lore: a flavor text quoting a character the
/// set's lore has no page for (only once the set has a `lore/` folder).
pub fn lints(root: &Path, card: &Card, pages: &[Page]) -> Vec<Lint> {
    if !lore_dir(root).is_dir() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for face in (0..card.face_count()).filter_map(|ix| card.face(ix)) {
        let Some(speaker) = face.flavor_text.as_deref().and_then(quoted_speaker) else { continue };
        if pages.iter().any(|page| about(page, &speaker)) {
            continue;
        }
        out.push(Lint {
            id: "lore-speaker-missing",
            severity: Severity::Info,
            message: format!("The flavor text quotes {speaker}, who has no lore page (lore/characters/)"),
            fix: None,
        });
    }
    out
}

/// The most characters of the digest's page list.
pub const DIGEST_CHARS: usize = 4000;
/// The most characters of one page's line in the list.
const SUMMARY_CHARS: usize = 140;
/// The most characters of the open lore page given in full: as many as a
/// file referenced with `@` (the app's `refs::MAX_FILE_CHARS`), since it
/// is what "this page" means and the lore tab's quick actions rewrite it
/// whole.
pub const OPEN_PAGE_CHARS: usize = 100_000;
/// The most characters of the pages linked to the open card given in
/// full, in all ([`FULL_CHARS`]) and each ([`PAGE_CHARS`]). They come with
/// every message about the card without being asked for, so they stay
/// short; a page referenced with `@` goes whole.
pub const FULL_CHARS: usize = 12_000;
pub const PAGE_CHARS: usize = 6_000;
/// The most characters of the pages marked `Agent: always` ([`always`]),
/// in all. They come with every request, so they stay short.
pub const ALWAYS_CHARS: usize = 8_000;

/// A page the prompt gives in full ([`in_full`]).
#[derive(Clone, Debug, PartialEq)]
pub struct InFull<'a> {
    pub page: &'a Page,
    /// Its text as given (trimmed).
    pub text: String,
    /// Its whole length in characters, when the text was cut.
    pub cut_from: Option<usize>,
}

fn give(page: &Page, max: usize) -> InFull<'_> {
    let whole = page.text.trim();
    let len = whole.chars().count();
    match len > max {
        true => InFull { page, text: whole.chars().take(max).collect(), cut_from: Some(len) },
        false => InFull { page, text: whole.to_string(), cut_from: None },
    }
}

/// The pages marked `Agent: always`, which every request gives in full:
/// by id, up to [`ALWAYS_CHARS`] in all (a page past it with none of its
/// text), the page `open` left out (it goes whole as the open page,
/// [`in_full`]).
pub fn always<'a>(pages: &'a [Page], open: Option<&str>) -> Vec<InFull<'a>> {
    let mut marked: Vec<&Page> =
        pages.iter().filter(|page| page.always_for_agent && Some(page.id.as_str()) != open).collect();
    marked.sort_by(|a, b| a.id.cmp(&b.id));
    let mut budget = ALWAYS_CHARS;
    marked
        .into_iter()
        .map(|page| {
            let shown = give(page, budget);
            budget -= shown.text.chars().count();
            shown
        })
        .collect()
}

/// The always section of the prompt ([`always`]), with a note under a
/// page that was cut; empty when no page is marked.
/// AI prompt: agent-request
pub fn always_section(pages: &[Page], open: Option<&str>) -> String {
    use std::fmt::Write as _;
    let open_marked = pages.iter().find(|page| page.always_for_agent && Some(page.id.as_str()) == open);
    let shown = always(pages, open);
    if shown.is_empty() && open_marked.is_none() {
        return String::new();
    }
    let mut out = String::from(
        "\n# The set's own rules (lore pages marked 'Agent: always'): follow them when writing, translating and naming cards and pages\n",
    );
    for shown in shown {
        let _ = write!(out, "\n## lore/{}.md (in full)\n{}\n", shown.page.id, shown.text);
        if let Some(len) = shown.cut_from {
            let _ = writeln!(out, "{}", cut_note(shown.text.chars().count(), len));
        }
    }
    if let Some(page) = open_marked {
        let _ = writeln!(out, "\n(lore/{}.md is the open lore page, in full below.)", page.id);
    }
    out
}

/// The pages the prompt gives in full: the page `open` (an id) up to
/// [`OPEN_PAGE_CHARS`], then the `linked` ones (by id, the open page and
/// the pages marked `Agent: always`, which [`always`] gives, left out) up
/// to [`PAGE_CHARS`] each and [`FULL_CHARS`] in all.
pub fn in_full<'a>(pages: &'a [Page], open: Option<&str>, linked: &[String]) -> Vec<InFull<'a>> {
    let find = |id: &str| pages.iter().find(|page| page.id == id);
    let mut out: Vec<InFull<'a>> = open.and_then(find).map(|page| give(page, OPEN_PAGE_CHARS)).into_iter().collect();
    let mut budget = FULL_CHARS;
    for id in linked {
        if budget == 0 {
            break;
        }
        let Some(page) =
            find(id).filter(|page| !page.always_for_agent && !out.iter().any(|shown| shown.page.id == page.id))
        else {
            continue;
        };
        let shown = give(page, PAGE_CHARS.min(budget));
        budget -= shown.text.chars().count().min(budget);
        out.push(shown);
    }
    out
}

/// What the digest says once a page names a creature type.
/// AI prompt: agent-request
pub const TYPE_NOTE: &str = "Lore pages marked 'Creature type: X' describe that creature type: follow them (look, \
    behavior, art direction) when writing a card of that type and its art_prompt. They are the set's creature types \
    (the pages in lore/creature types/ and those with the line): a new creature card takes its type from them when \
    one fits.";

/// The lore for the agent's prompt: a line per page (id, title, first
/// line, "(always read)" after a marked page's and "(Creature type: X)"
/// after a creature-type page's; marked pages first, then creature-type
/// pages, with [`TYPE_NOTE`] above when there are any), at most
/// [`DIGEST_CHARS`], then the whole text of the open page and the `linked`
/// pages ([`in_full`]), with a note under a page that was cut. Empty when
/// there are no pages but the README.
/// AI prompt: agent-request
pub fn digest(pages: &[Page], dict: &Dictionary, open: Option<&str>, linked: &[String]) -> String {
    use std::fmt::Write as _;
    // Marked pages first, so the cap never drops them.
    let mut listed: Vec<&Page> = pages.iter().filter(|page| !page.is_readme()).collect();
    listed.sort_by_key(|page| (!page.always_for_agent, !page.is_creature_type_page()));
    if listed.is_empty() {
        return String::new();
    }
    let mut out = String::new();
    if listed.iter().any(|page| page.is_creature_type_page()) {
        let _ = writeln!(out, "{TYPE_NOTE}");
    }
    let mut left = 0;
    for (ix, page) in listed.iter().enumerate() {
        let always = if page.always_for_agent { " (always read)" } else { "" };
        let typed = match (page.creature_types.is_empty(), page.in_type_folder()) {
            (false, _) => format!(" (Creature type: {})", type_words(page, dict)),
            (true, true) => format!(" (Creature type: {}, from its name)", page.english_types(dict).join(", ")),
            (true, false) => String::new(),
        };
        let line = format!("- {}: {}{always}{typed} — {}\n", page.id, page.title, cut(&page.summary(), SUMMARY_CHARS));
        if out.len() + line.len() > DIGEST_CHARS {
            left = listed.len() - ix;
            break;
        }
        out.push_str(&line);
    }
    if left > 0 {
        let _ = writeln!(out, "- … and {left} more pages");
    }
    for shown in in_full(pages, open, linked) {
        let _ = write!(out, "\n## lore/{}.md (in full)\n{}\n", shown.page.id, shown.text);
        if let Some(len) = shown.cut_from {
            let _ = writeln!(out, "{}", cut_note(shown.text.chars().count(), len));
        }
    }
    out
}

/// A page's creature types for the digest, as written, each with its
/// English type line word after it when that's another (`Drake =
/// Dragon`).
fn type_words(page: &Page, dict: &Dictionary) -> String {
    let words: Vec<String> = page
        .creature_types
        .iter()
        .map(|word| match english_type(word, dict) {
            english if english.eq_ignore_ascii_case(word) => word.clone(),
            english => format!("{word} = {english}"),
        })
        .collect();
    words.join(", ")
}

/// The note under a page given in full that was cut: only its first
/// `shown` of `len` characters are there, so it mustn't be rewritten.
/// AI prompt: agent-request
pub fn cut_note(shown: usize, len: usize) -> String {
    format!(
        "(Cut: only the first {shown} of its {len} characters are here, so don't rewrite this page with update_lore.)"
    )
}

fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut cut: String = text.chars().take(max).collect();
    cut.push('…');
    cut
}

#[cfg(test)]
#[path = "lore_tests.rs"]
mod tests;
