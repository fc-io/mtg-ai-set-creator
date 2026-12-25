//! Files referenced with `@` in the agent's composer. Typing `@` lists the
//! set's files ([`candidates`]: cards and keywords by name and path, lore
//! pages, art styles, print runs, boosters, `set.toml`, art images), ranked by the
//! pickers' fuzzy matcher ([`rank`]), so `@serra` finds Serra Angel by a
//! part of its name. The pick goes in as a token, `@card/serra_angel.toml`.
//! On sending, each referenced file goes with the request ([`attach`]):
//! a text file's whole TOML or Markdown (cut, with a note that tells the
//! agent to work from the part it has, past [`MAX_FILE_CHARS`]), an
//! image's name, size and which card's art version it is; the prompt puts
//! them ahead of the open card ([`prompt_section`]). No GPUI here.

use std::fmt::Write as _;
use std::path::Path;

use crate::palette::{self, PaletteItem};

/// The most characters of one referenced file the request carries:
/// enough for a set's design documents whole. A long world page (a
/// 1,650-line list of 200 creature entries is about 82,000 characters)
/// is some 25,000–30,000 tokens, still small next to the models' context
/// (200,000 tokens and more for Codex's and Claude's), with room for the
/// card list, the lore digest and the answer. The backends have no tools
/// to read files, so what isn't here they can't see.
pub const MAX_FILE_CHARS: usize = 100_000;
/// The most characters of all referenced files together: one long
/// document and some cards or pages beside it, about 45,000 tokens.
pub const MAX_TOTAL_CHARS: usize = 150_000;
/// The most files one message references.
pub const MAX_FILES: usize = 20;
/// The most rows the picker shows of the open set's files.
pub const MAX_ROWS: usize = 8;
/// The most rows it shows of other sets' cards, below those.
pub const MAX_OTHER_ROWS: usize = 5;

/// What kind of file a reference is: the picker's right-hand word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefKind {
    Card,
    Lore,
    ArtStyle,
    Keyword,
    PrintRun,
    Boosters,
    Set,
    Art,
    Other,
}

impl RefKind {
    pub fn label(self) -> &'static str {
        match self {
            RefKind::Card => "card",
            RefKind::Lore => "lore",
            RefKind::ArtStyle => "art style",
            RefKind::Keyword => "keyword",
            RefKind::PrintRun => "print run",
            RefKind::Boosters => "boosters",
            RefKind::Set => "set",
            RefKind::Art => "art",
            RefKind::Other => "file",
        }
    }

    /// Cards first, then the set's other design files, then images.
    fn boost(self) -> i32 {
        match self {
            RefKind::Card => 20,
            RefKind::Set | RefKind::Lore | RefKind::ArtStyle | RefKind::Keyword => 12,
            RefKind::PrintRun | RefKind::Boosters => 8,
            RefKind::Art => 4,
            RefKind::Other => 0,
        }
    }
}

/// A file the picker offers.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    /// Relative to the set, with `/`: what the token says after `@`.
    pub rel: String,
    /// A card's name (as the app lists it, [`crate::card_names`]), a
    /// page's or file's name.
    pub label: String,
    /// Dimmer, beside it: a card's type, else the file's folder.
    pub detail: String,
    pub kind: RefKind,
    /// A card's other names it's found by too: its English and translated
    /// names besides the label.
    pub also: Vec<String>,
    /// For another set's card, that set's code (or name): the picker lists
    /// those below the open set's files ([`super::other_sets::refs`]).
    pub set: Option<String>,
}

fn kind_of(rel: &str, path: &Path) -> RefKind {
    let top = rel.split('/').next().unwrap_or_default();
    let ext = path.extension().map(|ext| ext.to_string_lossy().to_lowercase()).unwrap_or_default();
    if rel == "set.toml" {
        RefKind::Set
    } else if card::project::is_card_file(path) {
        RefKind::Card
    } else if card::art_versions::is_image(path) {
        RefKind::Art
    } else if top == card::folders::LORE_DIR && ext == "md" {
        RefKind::Lore
    } else if top == card::folders::ART_STYLES_DIR && ext == "toml" {
        RefKind::ArtStyle
    } else if card::keywords::files::is_keyword_file(path) {
        RefKind::Keyword
    } else if top == card::print_run::Folder::Runs.name() && ext == "toml" {
        RefKind::PrintRun
    } else if top == card::print_run::Folder::Boosters.name() && ext == "toml" {
        RefKind::Boosters
    } else {
        RefKind::Other
    }
}

/// Every file of the set at `root` the picker offers: cards by name (with
/// their type, both as the app lists them, [`crate::card_names`]), then
/// the other files by name, in [`RefKind::boost`]'s order. Hidden folders
/// (`.mtg/`, `.git/`) aren't listed.
pub fn candidates(root: &Path) -> Vec<Candidate> {
    let set = card::project::load_set(root).unwrap_or_default();
    let names = crate::card_names::locale(&set);
    let mut out: Vec<Candidate> = crate::project::entries(root, &|_| true)
        .into_iter()
        .filter(|entry| !entry.is_dir)
        .map(|entry| {
            let rel = card::paths::rel(root, &entry.path);
            let kind = kind_of(&rel, &entry.path);
            let name = entry.path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
            let folder = rel.strip_suffix(&name).unwrap_or_default().trim_end_matches('/').to_string();
            let card = (kind == RefKind::Card)
                .then(|| card::Card::from_toml(&std::fs::read_to_string(&entry.path).ok()?).ok())
                .flatten();
            let keyword = (kind == RefKind::Keyword)
                .then(|| card::keywords::Keyword::from_toml(&std::fs::read_to_string(&entry.path).ok()?).ok())
                .flatten()
                .filter(|keyword| !keyword.name.trim().is_empty());
            match (card, keyword) {
                (Some(card), _) => {
                    let label = names.name(&card).to_string();
                    let also = card::lang::names_in(&card, &set.locale.code).into_iter().filter(|n| *n != label);
                    Candidate { detail: names.type_line(&card), also: also.collect(), label, rel, kind, set: None }
                }
                (None, Some(keyword)) => Candidate {
                    label: keyword.name.trim().to_string(),
                    detail: format!("{folder} · keyword"),
                    rel,
                    kind,
                    also: Vec::new(),
                    set: None,
                },
                // Any other TOML (an art style, a print run, booster file,
                // or a card that doesn't parse): found by its `name` too.
                (None, None) => {
                    let also = toml_name(&entry.path).filter(|own| *own != name).into_iter().collect();
                    Candidate { label: name, detail: folder, rel, kind, also, set: None }
                }
            }
        })
        .collect();
    out.sort_by(|a, b| {
        b.kind.boost().cmp(&a.kind.boost()).then_with(|| a.label.to_lowercase().cmp(&b.label.to_lowercase()))
    });
    out
}

/// The top-level `name` of a TOML file, if it has one.
fn toml_name(path: &Path) -> Option<String> {
    if path.extension().is_none_or(|ext| ext != "toml") {
        return None;
    }
    let text = std::fs::read_to_string(path).ok()?;
    let doc = text.parse::<toml_edit::DocumentMut>().ok()?;
    let name = doc.get("name")?.as_str()?.trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// The candidates that match `query` (what follows the `@`), best first,
/// at most [`MAX_ROWS`]: by name first, then by path, so a part of a
/// card's name (either: [`Candidate::also`]) or of its file finds it. Only
/// close matches count ([`matches_closely`]): "serra" doesn't find
/// `stasis-era.toml`. Other sets' cards come after, at most
/// [`MAX_OTHER_ROWS`] of them.
pub fn rank(candidates: &[Candidate], query: &str) -> Vec<usize> {
    let items: Vec<PaletteItem> = candidates
        .iter()
        .map(|candidate| PaletteItem {
            label: candidate.label.clone(),
            detail: candidate.detail.clone(),
            keys: String::new(),
            extra: candidate.rel.clone(),
            boost: candidate.kind.boost(),
            aliases: candidate.also.clone(),
        })
        .collect();
    let close = |candidate: &Candidate| {
        std::iter::once(&candidate.label)
            .chain(&candidate.also)
            .chain(std::iter::once(&candidate.rel))
            .any(|text| matches_closely(query, text))
    };
    let found: Vec<usize> = palette::rank(&items, query)
        .into_iter()
        .map(|ranked| ranked.index)
        .filter(|&ix| close(&candidates[ix]))
        .collect();
    let own = found.iter().copied().filter(|&ix| candidates[ix].set.is_none()).take(MAX_ROWS);
    let other = found.iter().copied().filter(|&ix| candidates[ix].set.is_some()).take(MAX_OTHER_ROWS);
    own.chain(other).collect()
}

/// Whether `query` is in `text` as it is typed (ignoring case), or is
/// made of the starts of `text`'s words in order ("sa" for "Serra Angel",
/// "shiv dra" for "Shivan Dragon"). Letters scattered over a word don't
/// count.
pub fn matches_closely(query: &str, text: &str) -> bool {
    let (query, text) = (query.trim().to_lowercase(), text.to_lowercase());
    if query.is_empty() || text.contains(&query) {
        return true;
    }
    let split = |s: &str| -> Vec<Vec<char>> {
        s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(|w| w.chars().collect()).collect()
    };
    let query: Vec<char> = split(&query).concat();
    word_starts(&query, &split(&text))
}

/// Whether `query` is the starts of some of `words`, in order.
fn word_starts(query: &[char], words: &[Vec<char>]) -> bool {
    if query.is_empty() {
        return true;
    }
    words.iter().enumerate().any(|(i, word)| {
        let common = query.iter().zip(word).take_while(|(a, b)| a == b).count();
        (1..=common).rev().any(|n| word_starts(&query[n..], &words[i + 1..]))
    })
}

/// The token's text: `@card/serra_angel.toml`.
pub fn token_text(rel: &str) -> String {
    format!("@{rel}")
}

/// The `@` query being typed in `text` with the cursor at byte `cursor`:
/// the `@`'s byte offset and what follows it, when the `@` starts a word
/// and nothing after it is a space or a line break.
pub fn query_at(text: &str, cursor: usize) -> Option<(usize, &str)> {
    let before = text.get(..cursor)?;
    let at = before.rfind('@')?;
    let query = &before[at + 1..];
    if query.chars().any(char::is_whitespace) || query.chars().count() > 60 {
        return None;
    }
    let starts_word = before[..at].chars().next_back().is_none_or(|c| c.is_whitespace() || "([{\"'".contains(c));
    starts_word.then_some((at, query))
}

/// The files `text` references: each `@<path>` that names one of
/// `candidates` (a token, or typed out whole; another set's card also as
/// `@SWE:<file>`), in order, once each, at most [`MAX_FILES`].
pub fn referenced(text: &str, candidates: &[Candidate]) -> Vec<String> {
    let mut found: Vec<(usize, String)> = Vec::new();
    for candidate in candidates {
        let short = candidate.also.iter().filter(|_| candidate.set.is_some()).filter(|also| also.contains(':'));
        let at = std::iter::once(&candidate.rel).chain(short).find_map(|rel| {
            let token = token_text(rel);
            // The whole path, not the start of a longer one.
            text.match_indices(&token).find(|(at, _)| {
                let after = text[at + token.len()..].chars().next();
                after.is_none_or(|c| c.is_whitespace() || ",.;:!?)]}\"'".contains(c))
            })
        });
        if let Some((at, _)) = at {
            found.push((at, candidate.rel.clone()));
        }
    }
    found.sort();
    found.into_iter().map(|(_, rel)| rel).take(MAX_FILES).collect()
}

/// A referenced file as the request carries it.
#[derive(Clone, Debug, PartialEq)]
pub struct Attachment {
    pub rel: String,
    pub body: Body,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    /// A text file's contents, and its whole length when it was cut.
    Text { text: String, cut_from: Option<usize> },
    /// An image: what the model gets to know of it.
    Image(String),
    /// Not there (any more), or not readable.
    Missing,
    /// Left out: the references' total was full.
    Skipped,
    /// Not sent: behind a link out of the set that isn't allowed on this
    /// computer ([`super::linked`]).
    NotSent,
}

/// The files `refs` (relative to `root`) as the request carries them, in
/// order: text files whole up to [`MAX_FILE_CHARS`] each and
/// [`MAX_TOTAL_CHARS`] in all, images as a line about them.
pub fn attach(root: &Path, refs: &[String]) -> Vec<Attachment> {
    let mut left = MAX_TOTAL_CHARS;
    refs.iter()
        .take(MAX_FILES)
        .map(|rel| {
            let path = root.join(rel);
            let body = if card::art_versions::is_image(&path) {
                match path.is_file() {
                    true => Body::Image(image_info(root, rel)),
                    false => Body::Missing,
                }
            } else {
                match std::fs::read_to_string(&path) {
                    Err(_) => Body::Missing,
                    Ok(_) if left == 0 => Body::Skipped,
                    Ok(text) => {
                        let len = text.chars().count();
                        let max = MAX_FILE_CHARS.min(left);
                        let (text, cut_from) = match len > max {
                            true => (text.chars().take(max).collect(), Some(len)),
                            false => (text, None),
                        };
                        left -= text.chars().count().min(left);
                        Body::Text { text, cut_from }
                    }
                }
            };
            Attachment { rel: rel.clone(), body }
        })
        .collect()
}

/// An image's name, format, size and pixels, and which card's art version
/// it is when its name matches a card's art.
fn image_info(root: &Path, rel: &str) -> String {
    let path = root.join(rel);
    let ext = path.extension().map(|ext| ext.to_string_lossy().to_uppercase()).unwrap_or_default();
    let bytes = std::fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
    let size = match bytes {
        b if b >= 1 << 20 => format!("{:.1} MB", b as f64 / (1u64 << 20) as f64),
        b => format!("{} KB", b.div_ceil(1024)),
    };
    let mut out = format!("An image ({ext}, {size}");
    if let Ok((w, h)) = card::image_file::dimensions(&path) {
        let _ = write!(out, ", {w}×{h} px");
    }
    out.push(')');
    let stem = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    let (base, number) = card::art_versions::split_version(&stem);
    let versions = card::art_versions::art_versions(root, rel);
    let card = card::project::card_files(root).into_iter().find_map(|file| {
        let card = card::Card::from_toml(&super::linked::read(&file)?).ok()?;
        card::art_match::name_keys(&card.name).contains(&card::art_match::normalize(base)).then_some((file, card))
    });
    if let Some((file, card)) = card {
        let file = card::paths::rel(root, &file);
        let _ = write!(out, ": art version {number} of {} of {} ({file})", versions.len().max(1), card.name);
        let chosen = card::art_versions::primary_art(root, &card);
        if chosen.as_deref() == Some(rel) {
            out.push_str(", the version the card shows");
        }
    } else if versions.len() > 1 {
        let _ = write!(out, ": version {number} of {}", versions.len());
    }
    out.push_str(". You can't see the picture itself.");
    out
}

/// The request's section of referenced files, ahead of the open card:
/// each under its path, text in a fenced block, with a note where it was
/// cut. Empty without any. AI prompt: agent-references
pub fn prompt_section(attachments: &[Attachment]) -> String {
    if attachments.is_empty() {
        return String::new();
    }
    let mut out =
        String::from("\n# Files the user referenced with @ (as they are now; the message names them as @path)\n");
    for attachment in attachments {
        match super::other_sets::refs::split(&attachment.rel) {
            Some((set, _)) => {
                let _ = writeln!(
                    out,
                    "## {} (a card of the other set {set}, read-only: bring it over with copy_card_from_set)",
                    attachment.rel
                );
            }
            None => {
                let _ = writeln!(out, "## {}", attachment.rel);
            }
        }
        match &attachment.body {
            Body::Text { text, cut_from } => {
                let lang = match attachment.rel.rsplit('.').next() {
                    Some("toml") => "toml",
                    Some("md") => "markdown",
                    _ => "",
                };
                let _ = writeln!(out, "```{lang}\n{}\n```", text.trim_end());
                if let Some(len) = cut_from {
                    let _ = writeln!(out, "{}", cut_note(text.chars().count(), *len));
                }
            }
            Body::Image(info) => {
                let _ = writeln!(out, "{info}");
            }
            Body::Missing => out.push_str("(There is no such file now.)\n"),
            Body::NotSent => {
                out.push_str("(Not sent: it is behind a link out of the set that isn't allowed on this computer.)\n")
            }
            Body::Skipped => {
                let _ = writeln!(
                    out,
                    "(Left out: the referenced files reached {MAX_TOTAL_CHARS} characters. If the request needs \
                     this file, say so in your message: the user can reference it in a message of its own.)"
                );
            }
        }
    }
    out
}

/// The note under a referenced file that was cut: the agent works from
/// the part it has, since no later round of the run gets more (it would
/// otherwise ask for the rest mid-run, and the run stall), and says in its
/// message what it couldn't do; not in "remaining", which would make the
/// app ask again with the same part. AI prompt: agent-references
fn cut_note(shown: usize, len: usize) -> String {
    format!(
        "(Cut: only the first {shown} of its {len} characters are here, and no later round gets more. Work from \
         this part and don't ask for the rest. If the request needs what is past the cut, do what this part allows \
         and say in your message where the file stops (not in \"remaining\"): the user can reference the rest as \
         a smaller file. Don't rewrite this file whole.)"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for folder in [
            "card",
            "card art",
            "lore/characters",
            "art styles",
            "keywords/mechanics",
            "print runs",
            "boosters",
            ".mtg",
        ] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        let files = [
            ("set.toml", "name = \"Demo\"\n"),
            ("card/serra_angel.toml", "name = \"Serra Angel\"\ntype_line = \"Creature — Angel\"\n"),
            ("card/shivan_dragon.toml", "name = \"Shivan Dragon\"\ntype_line = \"Creature — Dragon\"\n"),
            ("lore/world.md", "# The World\n"),
            ("lore/characters/serra.md", "# Serra\n"),
            ("art styles/ukiyo-e.toml", "name = \"Ukiyo-e\"\n"),
            ("keywords/mechanics/pack.toml", "name = \"Pack\"\npattern = \"Pack {N}\"\n"),
            ("print runs/rare-sheet.toml", "name = \"Rare sheet\"\n"),
            ("boosters/draft-night.toml", "name = \"Draft night\"\n"),
            (".mtg/secret.toml", "x = 1\n"),
        ];
        for (file, text) in files {
            std::fs::write(root.join(file), text).unwrap();
        }
        image::RgbImage::new(4, 3).save(root.join("card art/serra_angel.png")).unwrap();
        image::RgbImage::new(4, 3).save(root.join("card art/serra_angel-2.png")).unwrap();
        dir
    }

    fn rels(candidates: &[Candidate], rows: &[usize]) -> Vec<String> {
        rows.iter().map(|&ix| candidates[ix].rel.clone()).collect()
    }

    #[test]
    fn lists_the_sets_files_by_kind_cards_first() {
        let dir = set();
        let candidates = candidates(dir.path());
        let kinds: Vec<(&str, RefKind)> = candidates.iter().map(|c| (c.rel.as_str(), c.kind)).collect();
        assert_eq!(kinds[0], ("card/serra_angel.toml", RefKind::Card));
        assert_eq!(kinds[1], ("card/shivan_dragon.toml", RefKind::Card));
        for (rel, kind) in [
            ("set.toml", RefKind::Set),
            ("lore/world.md", RefKind::Lore),
            ("lore/characters/serra.md", RefKind::Lore),
            ("art styles/ukiyo-e.toml", RefKind::ArtStyle),
            ("keywords/mechanics/pack.toml", RefKind::Keyword),
            ("print runs/rare-sheet.toml", RefKind::PrintRun),
            ("boosters/draft-night.toml", RefKind::Boosters),
            ("card art/serra_angel.png", RefKind::Art),
        ] {
            assert!(kinds.contains(&(rel, kind)), "{rel}: {kinds:?}");
        }
        assert!(!kinds.iter().any(|(rel, _)| rel.starts_with(".mtg")), "hidden folders aren't listed");
        assert_eq!(candidates[0].label, "Serra Angel");
        assert_eq!(candidates[0].detail, "Creature — Angel");
        let pack = candidates.iter().find(|c| c.kind == RefKind::Keyword).unwrap();
        assert_eq!((pack.label.as_str(), pack.detail.as_str()), ("Pack", "keywords/mechanics · keyword"));
    }

    #[test]
    fn a_set_in_swedish_lists_its_cards_by_their_swedish_names_found_by_either() {
        let dir = set();
        let root = dir.path();
        std::fs::write(root.join("set.toml"), "name = \"Demo\"\nlanguage = \"sv\"\n").unwrap();
        std::fs::write(
            root.join("card/serra_angel.toml"),
            "name = \"Serra Angel\"\ntype_line = \"Creature — Angel\"\n\n[lang.sv]\nname = \"Serras ängel\"\n",
        )
        .unwrap();
        std::fs::write(
            root.join("card/shivan_dragon.toml"),
            "name = \"Shivan Dragon\"\ntype_line = \"Creature — Dragon\"\n\n[lang.sv]\nname = \"Draken från Shiv\"\n",
        )
        .unwrap();
        let candidates = candidates(root);
        let serra = candidates.iter().find(|c| c.rel == "card/serra_angel.toml").unwrap();
        // The type line from the dictionary, as the card is drawn.
        assert_eq!((serra.label.as_str(), serra.detail.as_str()), ("Serras ängel", "Varelse — Ängel"));
        assert_eq!(serra.also, ["Serra Angel"]);
        // Sorted by the names shown: Draken before Serras.
        assert_eq!(rels(&candidates, &[0, 1]), ["card/shivan_dragon.toml", "card/serra_angel.toml"]);
        // Found by either name.
        assert_eq!(rels(&candidates, &rank(&candidates, "ängel"))[0], "card/serra_angel.toml");
        assert_eq!(rels(&candidates, &rank(&candidates, "serra angel"))[0], "card/serra_angel.toml");
        assert_eq!(rels(&candidates, &rank(&candidates, "shivan"))[0], "card/shivan_dragon.toml");
    }

    #[test]
    fn a_part_of_a_name_or_a_path_finds_the_file() {
        let dir = set();
        let candidates = candidates(dir.path());
        // A card by a part of its name, before its art and its lore page.
        let found = rels(&candidates, &rank(&candidates, "serra"));
        assert_eq!(found[0], "card/serra_angel.toml");
        assert!(found.contains(&"lore/characters/serra.md".to_string()));
        assert!(found.contains(&"card art/serra_angel.png".to_string()));
        assert_eq!(rels(&candidates, &rank(&candidates, "shiv"))[0], "card/shivan_dragon.toml");
        assert_eq!(rels(&candidates, &rank(&candidates, "sa"))[0], "card/serra_angel.toml", "initials");
        // By path.
        assert_eq!(rels(&candidates, &rank(&candidates, "card/shivan"))[0], "card/shivan_dragon.toml");
        assert_eq!(rels(&candidates, &rank(&candidates, "draft"))[0], "boosters/draft-night.toml");
        assert_eq!(rels(&candidates, &rank(&candidates, "set.toml"))[0], "set.toml");
        assert!(rank(&candidates, "zzzz").is_empty());
        assert!(rank(&candidates, "").len() <= MAX_ROWS);
    }

    #[test]
    fn loose_letter_matches_are_left_out() {
        let dir = set();
        std::fs::write(dir.path().join("lore/stasis-era.toml"), "x = 1\n").unwrap();
        let candidates = candidates(dir.path());
        let found = rels(&candidates, &rank(&candidates, "serra"));
        assert!(!found.contains(&"lore/stasis-era.toml".to_string()), "{found:?}");
        assert!(found.contains(&"card/serra_angel.toml".to_string()));
        // Partial names still work: a part, word starts, initials, a path.
        assert!(matches_closely("rra ang", "Serra Angel"));
        assert!(matches_closely("ser ang", "Serra Angel"));
        assert!(matches_closely("shivdra", "Shivan Dragon"));
        assert!(matches_closely("card/serra", "card/serra_angel.toml"));
        assert!(!matches_closely("serra", "stasis-era.toml"));
        assert!(!matches_closely("sgl", "Serra Angel"));
    }

    #[test]
    fn the_query_is_what_follows_an_at_that_starts_a_word() {
        assert_eq!(query_at("@ser", 4), Some((0, "ser")));
        assert_eq!(query_at("make @serra a variant", 11), Some((5, "serra")));
        assert_eq!(query_at("make @", 6), Some((5, "")));
        assert_eq!(query_at("mail me@home", 12), None, "not inside a word");
        assert_eq!(query_at("@serra angel", 12), None, "a space ends it");
        assert_eq!(query_at("(@ser", 5), Some((1, "ser")));
        assert_eq!(query_at("no at here", 5), None);
    }

    #[test]
    fn finds_the_files_a_message_references() {
        let dir = set();
        let candidates = candidates(dir.path());
        let text = "@card/serra_angel.toml make a variant, like @lore/world.md. And @card/serra_angel.toml again; \
                    not @card/serra_angel.tomlx or @card/nobody.toml";
        assert_eq!(referenced(text, &candidates), ["card/serra_angel.toml", "lore/world.md"]);
        assert!(referenced("nothing", &candidates).is_empty());
    }

    #[test]
    fn attaches_text_whole_images_as_a_line_and_caps_the_rest() {
        let dir = set();
        let root = dir.path();
        std::fs::write(root.join("lore/long.md"), "x".repeat(MAX_FILE_CHARS + 500)).unwrap();
        let refs: Vec<String> =
            ["card/serra_angel.toml", "card art/serra_angel-2.png", "lore/long.md", "card/gone.toml"]
                .map(String::from)
                .to_vec();
        let attached = attach(root, &refs);
        assert_eq!(
            attached[0].body,
            Body::Text { text: "name = \"Serra Angel\"\ntype_line = \"Creature — Angel\"\n".into(), cut_from: None }
        );
        let Body::Image(info) = &attached[1].body else { panic!("{attached:?}") };
        assert!(
            info.starts_with("An image (PNG, 1 KB, 4×3 px): art version 2 of 2 of Serra Angel (card/serra_angel.toml)"),
            "{info}"
        );
        let Body::Text { text, cut_from } = &attached[2].body else { panic!("{attached:?}") };
        assert_eq!((text.chars().count(), *cut_from), (MAX_FILE_CHARS, Some(MAX_FILE_CHARS + 500)));
        assert_eq!(attached[3].body, Body::Missing);

        let section = prompt_section(&attached);
        assert!(section.starts_with("\n# Files the user referenced with @"), "{section}");
        assert!(section.contains("## card/serra_angel.toml\n```toml\nname = \"Serra Angel\""), "{section}");
        assert!(section.contains("## card art/serra_angel-2.png\nAn image"), "{section}");
        assert!(
            section
                .contains(&format!("(Cut: only the first {MAX_FILE_CHARS} of its {} characters", MAX_FILE_CHARS + 500))
        );
        // The note keeps the agent working from the part it has, rather
        // than asking for the rest mid-run.
        assert!(section.contains("Work from this part and don't ask for the rest."), "{section}");
        assert!(section.contains("say in your message where the file stops (not in \"remaining\")"), "{section}");
        assert!(section.contains("## card/gone.toml\n(There is no such file now.)"));
        assert!(prompt_section(&[]).is_empty());

        // The total is capped too: past it, files are left out with a note.
        let many: Vec<String> = (0..5)
            .map(|i| {
                std::fs::write(root.join(format!("lore/p{i}.md")), "y".repeat(MAX_FILE_CHARS)).unwrap();
                format!("lore/p{i}.md")
            })
            .collect();
        let attached = attach(root, &many);
        let total: usize = attached
            .iter()
            .map(|a| match &a.body {
                Body::Text { text, .. } => text.chars().count(),
                _ => 0,
            })
            .sum();
        assert_eq!(total, MAX_TOTAL_CHARS);
        assert_eq!(attached[4].body, Body::Skipped);
        assert!(prompt_section(&attached).contains("If the request needs this file, say so in your message"));
    }

    /// A long design document, as a set's lore/world.md with 200 numbered
    /// creature entries (82 KB, 1,651 lines), goes whole: the agent can
    /// make all 200 cards from it rather than stopping at entry 029.
    #[test]
    fn a_long_design_document_goes_whole() {
        let dir = set();
        let root = dir.path();
        let mut world = String::from("# Världen\n\n");
        for n in 1..=200 {
            world.push_str(&format!("## {n:03}. Väsen nummer {n}\n\n"));
            world.push_str(&format!("{}\n\n", "Ett väsen ur folktron, med sin plats och sin historia. ".repeat(7)));
        }
        assert!((70_000..MAX_FILE_CHARS).contains(&world.chars().count()), "{}", world.chars().count());
        std::fs::write(root.join("lore/world.md"), &world).unwrap();
        let attached = attach(root, &["lore/world.md".to_string(), "card/serra_angel.toml".to_string()]);
        let Body::Text { text, cut_from } = &attached[0].body else { panic!("{attached:?}") };
        assert_eq!((text.as_str(), *cut_from), (world.as_str(), None));
        assert!(matches!(attached[1].body, Body::Text { cut_from: None, .. }), "room for more beside it");
        let section = prompt_section(&attached);
        assert!(section.contains("## 200. Väsen nummer 200") && !section.contains("(Cut:"));
        // The open lore page goes in full as far as a referenced file.
        assert_eq!(card::lore::OPEN_PAGE_CHARS, MAX_FILE_CHARS);
    }

    #[test]
    fn other_toml_files_are_found_by_their_name_too() {
        let dir = set();
        std::fs::write(dir.path().join("art styles/glass.toml"), "name = \"Sea of Glass\"\n").unwrap();
        // A card file that doesn't parse as a card is still found by its name.
        std::fs::write(dir.path().join("card/broken.toml"), "name = \"Glimmer Wisp\"\ntype_line = [1]\n").unwrap();
        let candidates = candidates(dir.path());
        let found = |query: &str| -> Vec<String> {
            rank(&candidates, query).into_iter().map(|ix| candidates[ix].rel.clone()).collect()
        };
        assert!(found("sea of glass").contains(&"art styles/glass.toml".to_string()), "{:?}", found("sea of glass"));
        assert!(found("draft night").contains(&"boosters/draft-night.toml".to_string()));
        assert!(found("glimmer").contains(&"card/broken.toml".to_string()), "{:?}", found("glimmer"));
    }
}
