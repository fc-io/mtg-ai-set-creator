//! A synthetic Play library as big as a person's Legacy format, for tests
//! and timings only (`cfg(test)` or the `test-writes` feature, which the
//! app's tests turn on; never the app). [`big_library`] writes `sets` Magic
//! sets of `cards` cards each as the importer writes them
//! (`crates/app/src/magic_set/download.rs`, `add_text`): a `set.toml` with
//! its `[scryfall]` mark ([`crate::magic_set::set_meta`]), one card file per
//! card ([`Card::to_toml`]) with `[lang.*]` tables in up to ten languages,
//! Scryfall's rulings and tags and its oracle ID among the unknown fields,
//! and the receipt [`Receipt::save`] keeps
//! ([`crate::magic_set::managed`]). A share of each set's cards after the
//! first reprints a card of an earlier set (the same name, rules and oracle
//! ID, another printing). The first `own_sets` are a person's own sets
//! instead: no mark, no receipt. All of them are registered in a library
//! with one collection whose format lists them, as an import leaves it.
//!
//! Everything is made from the set's and card's numbers, so two runs write
//! the same files; so the sets of a spec are written once on this computer
//! and shared by every test run after ([`shared_sets`]), each test with a
//! small library of its own that knows them. A test never changes a shared
//! set's files: it takes its own copy of each set it changes
//! ([`big_library_with_own`]).

use std::path::{Path, PathBuf};

use crate::faces::Face;
use crate::lang::Translation;
use crate::magic_set::{self, Mapped, managed::rules::Receipt, scryfall::SetInfo};
use crate::play::{Candidate, Collection, Format, Library, Sets};
use crate::{Card, project};

/// Scryfall's language codes, as a Magic set's `[lang.*]` tables have them.
pub const LANGUAGES: [&str; 10] = ["de", "es", "fr", "it", "ja", "ko", "pt", "ru", "zhs", "zht"];

/// What [`big_library`] makes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spec {
    pub sets: usize,
    pub cards: usize,
    /// Of each set after the first, the share of its cards (in percent)
    /// that reprint a card of an earlier set.
    pub reprints: u32,
    /// How many of [`LANGUAGES`] each card has a `[lang.*]` table for.
    pub languages: usize,
    /// How many of the sets, the first ones, are a person's own sets
    /// rather than Magic sets.
    pub own_sets: usize,
    /// The language every set is in (`set.toml`'s `language`, as an import
    /// in that language writes it); English when `None`.
    pub language: Option<String>,
}

impl Spec {
    /// `sets` Magic sets of `cards` cards, 30% reprints, ten languages.
    pub fn of(sets: usize, cards: usize) -> Spec {
        Spec { sets, cards, reprints: 30, languages: LANGUAGES.len(), own_sets: 0, language: None }
    }

    /// About Fredrik's Legacy format: 410 sets, about 100,000 printings.
    pub fn legacy() -> Spec {
        Spec::of(410, 240)
    }

    /// The library's code for set `index`: `M007` for a Magic set, `U002`
    /// for an own one.
    pub fn code(&self, index: usize) -> String {
        match index < self.own_sets {
            true => format!("U{index:03}"),
            false => format!("M{index:03}"),
        }
    }

    /// Set `index`'s code at Scryfall (a Magic set's): `m007`.
    pub fn scryfall_code(&self, index: usize) -> String {
        self.code(index).to_ascii_lowercase()
    }

    /// Set `index`'s name: `Synthetic Set 7`.
    pub fn name(&self, index: usize) -> String {
        format!("Synthetic Set {index}")
    }

    /// Whether card `n` of set `set` reprints one of an earlier set, and
    /// which: `(set, n)` of the card it reprints, else its own.
    fn first_printing(&self, set: usize, n: usize) -> (usize, usize) {
        let (mut set, mut n) = (set, n);
        while set > 0 && mix(&[set as u64, n as u64, 1]) % 100 < u64::from(self.reprints) {
            let earlier = (mix(&[set as u64, n as u64, 2]) % set as u64) as usize;
            n = (mix(&[set as u64, n as u64, 3]) % self.cards.max(1) as u64) as usize;
            set = earlier;
        }
        (set, n)
    }

    /// Card `n` of set `set`, as its file has it.
    pub fn card(&self, set: usize, n: usize) -> Card {
        let (first_set, first_n) = self.first_printing(set, n);
        let oracle = (first_set * self.cards.max(1) + first_n) as u64;
        let mut words = Words::new(oracle);
        let kind = KINDS[(oracle % KINDS.len() as u64) as usize];
        let token = oracle % 50 == 49;
        let name = format!("{} {} {oracle}", cap(words.one()), cap(words.one()));
        let mut card = Card::named(name.clone());
        card.mana_cost =
            (kind != "Land").then(|| format!("{{{}}}{{{}}}", 1 + oracle % 4, COLORS[(oracle % 5) as usize]));
        card.type_line = Some(match (token, kind) {
            (true, _) => format!("Token Creature — {}", cap(words.one())),
            (false, "Creature") => format!("Creature — {} {}", cap(words.one()), cap(words.one())),
            (false, kind) => kind.to_owned(),
        });
        if token {
            card.layout = Some("token".into());
        }
        if token || kind == "Creature" {
            card.power = Some((1 + oracle % 5).to_string());
            card.toughness = Some((1 + oracle % 4).to_string());
        }
        card.rules_text = Some(words.text(180));
        card.rarity = Some(RARITIES[(mix(&[set as u64, n as u64, 4]) % 4) as usize].into());
        card.collector_number = Some((n + 1).to_string());
        card.scryfall_id = Some(uuid(set as u64 + 1, n as u64));
        // Each printing has its own flavor text and artist.
        let mut printing = Words::new(mix(&[set as u64, n as u64, 5]));
        card.flavor_text = Some(printing.text(100));
        card.artist = Some(format!("{} {}", cap(printing.one()), cap(printing.one())));
        card.lang = self.translations(&name, oracle, (set, n));
        if oracle % 20 == 7 {
            let back = format!("{} {} {oracle}", cap(words.one()), cap(words.one()));
            card.layout = Some("transform".into());
            card.faces = vec![Face {
                name: back.clone(),
                type_line: card.type_line.clone(),
                rules_text: Some(words.text(120)),
                power: card.power.clone(),
                toughness: card.toughness.clone(),
                lang: self.translations(&back, oracle + 1, (set, n)),
                ..Face::default()
            }];
        }
        let extra = &mut card.extra;
        extra.insert("scryfall_oracle_id".into(), uuid(0, oracle).into());
        let rulings: Vec<toml::Value> =
            (0..3).map(|i| format!("2020-0{}-1{i}: {}", 1 + oracle % 9, words.text(140)).into()).collect();
        extra.insert("scryfall_rulings".into(), rulings.into());
        let tags = |words: &mut Words, count| -> toml::Value {
            (0..count).map(|_| format!("{} {}", words.one(), words.one()).into()).collect::<Vec<toml::Value>>().into()
        };
        extra.insert("scryfall_oracle_tags".into(), tags(&mut words, 5));
        extra.insert("scryfall_art_tags".into(), tags(&mut printing, 4));
        card
    }

    /// The `[lang.*]` tables of a card or face named `name`.
    fn translations(
        &self,
        name: &str,
        oracle: u64,
        (set, n): (usize, usize),
    ) -> std::collections::BTreeMap<String, Translation> {
        let languages = LANGUAGES.iter().take(self.languages).enumerate();
        languages
            .map(|(i, lang)| {
                let mut words = Words::new(mix(&[oracle, i as u64, 6]));
                let mut printing = Words::new(mix(&[set as u64, n as u64, i as u64, 7]));
                let translation = Translation {
                    name: Some(format!("{name} ({lang})")),
                    type_line: Some(format!("{} — {}", cap(words.one()), cap(words.one()))),
                    rules_text: Some(words.text(170)),
                    flavor_text: Some(printing.text(80)),
                    ..Translation::default()
                };
                (lang.to_string(), translation)
            })
            .collect()
    }

    /// Set `index`'s `set.toml`: as a Magic set's is written, or an own
    /// set's.
    fn set_toml(&self, index: usize) -> String {
        if index < self.own_sets {
            let language = self.language.as_ref().map(|code| format!("language = \"{code}\"\n")).unwrap_or_default();
            return format!("name = \"{}\"\ncode = \"{}\"\n{language}", self.name(index), self.code(index));
        }
        let info = SetInfo {
            code: self.scryfall_code(index),
            name: self.name(index),
            released_at: format!("{}-01-01", 1993 + index % 33),
            set_type: "expansion".into(),
            card_count: self.cards,
            ..SetInfo::default()
        };
        let mut meta = magic_set::set_meta(&info, &self.code(index));
        if let Some(language) = &self.language {
            meta.language = language.clone();
        }
        meta.to_toml()
    }
}

/// [`big_library`]'s library.
pub struct BigLibrary {
    /// Holds the library, in `play/`, and the test's own copies of sets, in
    /// `sets/` ([`big_library_with_own`]).
    pub dir: tempfile::TempDir,
    pub library: Library,
    /// The library's `sets.toml` after registering them.
    pub sets: Sets,
    /// The sets' codes, in set order ([`Spec::code`]).
    pub codes: Vec<String>,
    /// The sets' folders, in set order, as registered.
    pub roots: Vec<PathBuf>,
    /// The collection whose format lists every set.
    pub collection: Collection,
    pub spec: Spec,
}

/// A library in a new temporary folder that knows the sets `spec`
/// describes ([`shared_sets`]: never change their files), and a collection
/// "Legacy" of them all.
pub fn big_library(spec: &Spec) -> BigLibrary {
    big_library_with_own(spec, &[])
}

/// [`big_library`] with its own copy of each set numbered in `own`, in the
/// temporary folder's `sets/`, for the test to change.
pub fn big_library_with_own(spec: &Spec, own: &[usize]) -> BigLibrary {
    let dir = tempfile::tempdir().expect("a temporary folder");
    let mut candidates = shared_sets(spec);
    for &index in own {
        let copy = dir.path().join("sets").join(spec.name(index));
        copy_folder(&candidates[index].path, &copy);
        candidates[index].path = crate::platform::canonical_or_same(&copy);
    }
    let library = Library::open(&dir.path().join("play")).expect("a library");
    let (sets, ..) = library.register(&candidates).expect("the sets registered");
    let codes: Vec<String> = (0..spec.sets).map(|index| spec.code(index)).collect();
    let roots = codes.iter().map(|code| sets.get(code).expect("a registered set").path.clone()).collect();
    let mut format = Format::of(&codes);
    for index in spec.own_sets..spec.sets {
        format.expect_magic_set(&spec.code(index), &spec.scryfall_code(index), &spec.name(index));
    }
    let collection = library.new_collection_with_format(format, Some("Legacy")).expect("a collection");
    BigLibrary { dir, library, sets, codes, roots, collection, spec: spec.clone() }
}

/// When [`shared_sets`] writes the sets again: raise it whenever what a spec
/// writes changes.
const VERSION: u32 = 1;

/// The file a folder of [`shared_sets`] is written with last.
const DONE: &str = "done";

/// The sets `spec` describes, each as a library registers it, written once
/// on this computer and then shared by every test and test run: in the
/// folder `MTG_FIXTURES_DIR` names, else in the workspace's
/// `target/fixtures/`, a folder per spec (`sets-<hash>-v1`). It is made
/// whole or not at all: written under another name, with a `done` file
/// last, then renamed into place, while any other test making it waits
/// (one that died is taken over from). Never change a file in it.
pub fn shared_sets(spec: &Spec) -> Vec<Candidate> {
    let dir = shared_folder(spec);
    candidates(&dir, spec)
}

/// The folder of [`shared_sets`] for `spec`, written now if it isn't there.
fn shared_folder(spec: &Spec) -> PathBuf {
    let base = match std::env::var_os("MTG_FIXTURES_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/fixtures"),
    };
    shared_folder_in(&base, spec)
}

/// [`shared_folder`] in `base`.
fn shared_folder_in(base: &Path, spec: &Spec) -> PathBuf {
    std::fs::create_dir_all(base).expect("the fixtures' folder");
    let base = crate::platform::canonical_or_same(base);
    let (languages, own) = (spec.languages as u64, spec.own_sets as u64);
    let mut parts = vec![spec.sets as u64, spec.cards as u64, u64::from(spec.reprints), languages, own];
    // Only when given: the sets of a spec without one keep their folder.
    parts.extend(spec.language.iter().flat_map(|code| code.bytes().map(u64::from)));
    let hash = mix(&parts);
    let name = format!("sets-{hash:016x}-v{VERSION}");
    let (at, lock) = (base.join(&name), base.join(format!(".{name}.lock")));
    let done = |dir: &Path| dir.join(DONE).is_file();
    loop {
        if done(&at) {
            return at;
        }
        match std::fs::create_dir(&lock) {
            Ok(()) => {
                std::fs::write(lock.join("pid"), std::process::id().to_string()).expect("the lock's pid");
                if !done(&at) {
                    let making = base.join(format!(".{name}.making"));
                    let _ = std::fs::remove_dir_all(&making);
                    write_sets(&making, spec);
                    std::fs::write(making.join(DONE), format!("{spec:?}\n")).expect("the done file");
                    let _ = std::fs::remove_dir_all(&at);
                    std::fs::rename(&making, &at).expect("the sets put in place");
                }
                let _ = std::fs::remove_dir_all(&lock);
                return at;
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                if !lock_held(&lock) {
                    let _ = std::fs::remove_dir_all(&lock);
                }
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            Err(err) => panic!("can't lock {}: {err}", lock.display()), // slash-ok: a real path, shown as is
        }
    }
}

/// Whether the test run that took `lock` is still making its sets: its
/// process is alive (on Unix), and it took the lock less than half an hour
/// ago. A lock without its pid yet is held.
fn lock_held(lock: &Path) -> bool {
    let age = lock.metadata().and_then(|meta| meta.modified()).ok().and_then(|at| at.elapsed().ok());
    if age.is_some_and(|age| age > std::time::Duration::from_secs(1800)) {
        return false;
    }
    let Ok(pid) = std::fs::read_to_string(lock.join("pid")) else { return true };
    #[cfg(unix)]
    if let Ok(pid) = pid.trim().parse::<i32>() {
        // SAFETY: signal 0 only asks whether the process is there.
        let alive =
            unsafe { libc::kill(pid, 0) } == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM);
        return alive;
    }
    let _ = pid;
    true
}

/// Copies the folder `from` to `to`, everything in it.
fn copy_folder(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("a folder for the copy");
    for entry in std::fs::read_dir(from).expect("the folder to copy").flatten() {
        let (path, into) = (entry.path(), to.join(entry.file_name()));
        match entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            true => copy_folder(&path, &into),
            false => drop(std::fs::copy(&path, &into).expect("a file copied")),
        }
    }
}

/// The sets of `spec` in `dir` (as [`write_sets`] writes them), each as a
/// library registers it.
fn candidates(dir: &Path, spec: &Spec) -> Vec<Candidate> {
    let candidate = |index| Candidate {
        path: crate::platform::canonical_or_same(&dir.join(spec.name(index))),
        name: spec.name(index),
        code: spec.code(index),
    };
    (0..spec.sets).map(candidate).collect()
}

/// Writes the sets `spec` describes into `dir`, one folder each
/// (`Synthetic Set 7`), several at once; each as a library registers it.
pub fn write_sets(dir: &Path, spec: &Spec) -> Vec<Candidate> {
    std::fs::create_dir_all(dir).expect("the sets' folder");
    let next = std::sync::atomic::AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(4, usize::from).min(8);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if index >= spec.sets {
                        break;
                    }
                    write_set(&dir.join(spec.name(index)), spec, index);
                }
            });
        }
    });
    candidates(dir, spec)
}

/// Writes set `index` of `spec` at `root`: its `set.toml`, its card files
/// and, for a Magic set, its receipt.
pub fn write_set(root: &Path, spec: &Spec, index: usize) {
    let cards_dir = root.join(crate::folders::CARDS_DIR);
    std::fs::create_dir_all(&cards_dir).expect("a card folder");
    std::fs::write(root.join(project::SET_FILE), spec.set_toml(index)).expect("set.toml written");
    let mut mapped = Vec::with_capacity(spec.cards);
    let mut taken = std::collections::HashSet::new();
    for n in 0..spec.cards {
        let card = spec.card(index, n);
        // A card reprinted twice in one set: `name_2`, as the importer names it.
        let mut file = project::slug(&card.name);
        if !taken.insert(file.clone()) {
            file = format!("{file}_{}", n + 1);
            taken.insert(file.clone());
        }
        std::fs::write(cards_dir.join(format!("{file}.toml")), card.to_toml()).expect("a card written");
        mapped.push(Mapped { file, card, art: Vec::new(), note: None });
    }
    if index >= spec.own_sets && !mapped.is_empty() {
        Receipt::downloaded(&spec.scryfall_code(index), &mapped).save(root).expect("the receipt written");
    }
}

const KINDS: [&str; 7] = ["Creature", "Creature", "Instant", "Sorcery", "Enchantment", "Artifact", "Land"];
const COLORS: [&str; 5] = ["W", "U", "B", "R", "G"];
const RARITIES: [&str; 4] = ["common", "uncommon", "rare", "mythic"];
const VOCABULARY: [&str; 32] = [
    "ember", "tide", "raven", "oath", "thorn", "gale", "spire", "hollow", "vesper", "drake", "lantern", "moss",
    "ashen", "crown", "whisper", "anvil", "harbor", "frost", "sable", "warden", "glimmer", "bramble", "cinder",
    "marsh", "zephyr", "quill", "rune", "tusk", "veil", "bastion", "ripple", "grove",
];

/// A stable hash of `parts` (splitmix64 over them).
fn mix(parts: &[u64]) -> u64 {
    let mut h = 0x9e37_79b9_7f4a_7c15_u64;
    for part in parts {
        h ^= part.wrapping_add(0x9e37_79b9_7f4a_7c15).wrapping_add(h << 6).wrapping_add(h >> 2);
        h = (h ^ (h >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        h = (h ^ (h >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        h ^= h >> 31;
    }
    h
}

/// A Scryfall-like ID: 36 characters.
fn uuid(high: u64, low: u64) -> String {
    format!(
        "{:08x}-{:04x}-4{:03x}-8{:03x}-{:012x}",
        high & 0xffff_ffff,
        low >> 48 & 0xffff,
        low >> 36 & 0xfff,
        low >> 24 & 0xfff,
        low & 0xffff_ffff_ffff
    )
}

fn cap(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// Words drawn from [`VOCABULARY`] by a seed.
struct Words(u64);

impl Words {
    fn new(seed: u64) -> Words {
        Words(mix(&[seed, 0x5eed]))
    }

    fn one(&mut self) -> &'static str {
        self.0 = mix(&[self.0]);
        VOCABULARY[(self.0 % VOCABULARY.len() as u64) as usize]
    }

    /// Sentences of about `len` characters.
    fn text(&mut self, len: usize) -> String {
        let mut text = String::with_capacity(len + 16);
        while text.len() < len {
            if !text.is_empty() {
                text.push(' ');
            }
            let word = self.one();
            match text.is_empty() || text.ends_with(". ") || text.ends_with('.') {
                true => text.push_str(&cap(word)),
                false => text.push_str(word),
            }
            if self.0 % 7 == 0 {
                text.push('.');
            }
        }
        if !text.ends_with('.') {
            text.push('.');
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CardMap as _;

    /// Tests only: how many times this process wrote a spec's shared sets.
    fn written(base: &Path) -> usize {
        std::fs::read_dir(base).unwrap().flatten().filter(|entry| entry.path().join(DONE).is_file()).count()
    }

    /// The shared sets of a spec are written once, whoever asks first, and
    /// then found as they are; several asking at once get the one folder;
    /// a lock left by a run that died is taken over.
    #[test]
    fn a_specs_shared_sets_are_written_once() {
        let base = tempfile::tempdir().unwrap();
        let spec = Spec::of(2, 3);
        let folders: Vec<PathBuf> = std::thread::scope(|scope| {
            let asks: Vec<_> = (0..4).map(|_| scope.spawn(|| shared_folder_in(base.path(), &spec))).collect();
            asks.into_iter().map(|ask| ask.join().unwrap()).collect()
        });
        assert!(folders.iter().all(|folder| *folder == folders[0]), "{folders:?}");
        assert_eq!(written(base.path()), 1);
        let first = std::fs::read(folders[0].join("Synthetic Set 1/set.toml")).unwrap();
        assert_eq!(shared_folder_in(base.path(), &spec), folders[0]);
        assert_eq!(std::fs::read(folders[0].join("Synthetic Set 1/set.toml")).unwrap(), first);
        let names: Vec<String> =
            std::fs::read_dir(base.path()).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into()).collect();
        assert_eq!(names.len(), 1, "no lock or half-written folder left: {names:?}");

        // Another spec, its lock left by a process that is gone.
        let other = Spec::of(1, 2);
        let made = shared_folder_in(tempfile::tempdir().unwrap().path(), &other);
        let lock = base.path().join(format!(".{}.lock", made.file_name().unwrap().to_string_lossy()));
        std::fs::create_dir(&lock).unwrap();
        std::fs::write(lock.join("pid"), i32::MAX.to_string()).unwrap();
        let taken = shared_folder_in(base.path(), &other);
        assert!(taken.join(DONE).is_file() && !lock.exists());
        assert_eq!(written(base.path()), 2);
    }

    /// Libraries of one spec share its sets; a set of a library's own is a
    /// copy in its temporary folder, the same cards.
    #[test]
    fn libraries_of_a_spec_share_its_sets_but_their_own_copies() {
        let spec = Spec::of(2, 4);
        let (a, b) = (big_library(&spec), big_library_with_own(&spec, &[1]));
        assert_eq!(a.roots[0], b.roots[0]);
        assert_ne!(a.roots[1], b.roots[1]);
        assert!(b.roots[1].starts_with(crate::platform::canonical_or_same(b.dir.path())));
        assert_eq!(project::card_files(&a.roots[1]).len(), project::card_files(&b.roots[1]).len());
        let pool = |big: &BigLibrary| crate::play::Pool::load_unstamped(&big.sets, &big.codes).cards.to_map();
        assert_eq!(pool(&a), pool(&b));
    }

    /// Small, as the tests' own libraries are: the same files every time,
    /// Magic sets marked and with receipts, own sets with neither, some
    /// cards reprinted, every card with its ten languages.
    #[test]
    fn a_big_library_is_written_as_the_importer_writes_magic_sets() {
        let spec = Spec { own_sets: 1, ..Spec::of(4, 30) };
        let big = big_library(&spec);
        assert_eq!(big.codes, ["U000", "M001", "M002", "M003"]);
        assert_eq!(big.collection.format.sets, big.codes);
        let magic = &big.roots[2];
        let meta = project::load_set(magic).unwrap();
        assert_eq!(magic_set::scryfall_code(&meta), Some("m002"));
        assert!(magic_set::managed::is_original(magic));
        assert!(!magic_set::managed::is_original(&big.roots[0]));
        let receipt = Receipt::load(magic).unwrap();
        assert_eq!(receipt.set, "m002");
        assert_eq!(receipt.cards.len(), 30);
        assert!(Receipt::load(&big.roots[0]).is_none(), "an own set has no receipt");

        let files = project::card_files(magic);
        assert_eq!(files.len(), 30);
        let text = std::fs::read_to_string(&files[0]).unwrap();
        let card = Card::from_toml(&text).unwrap();
        assert_eq!(card.lang.keys().map(String::as_str).collect::<Vec<_>>(), LANGUAGES);
        for field in ["scryfall_oracle_id", "scryfall_rulings", "scryfall_oracle_tags", "scryfall_art_tags"] {
            assert!(card.extra.contains_key(field), "{field}");
        }
        let id = crate::card_ids::id_of(magic, &files[0]).unwrap();
        assert!(receipt.cards[&id].agrees(&card), "the receipt is of the files written");
        // About 5 KB a card, most of it in other languages.
        assert!((3_500..8_000).contains(&text.len()), "{}", text.len());
        let lang_start = text.find("[lang.").unwrap();
        assert!(text.len() - lang_start > text.len() / 2, "the translations are most of it");

        let reprints = (1..4)
            .flat_map(|set| (0..30).map(move |n| (set, n)))
            .filter(|&(set, n)| spec.first_printing(set, n) != (set, n))
            .count();
        assert!((10..50).contains(&reprints), "about 30% of 90: {reprints}");
        assert_eq!(spec.card(3, 5), spec.card(3, 5), "the same every time");
        let (from, n) = (1..4)
            .flat_map(|set| (0..30).map(move |n| (set, n)))
            .find(|&(s, n)| spec.first_printing(s, n) != (s, n))
            .unwrap();
        let (first, m) = spec.first_printing(from, n);
        let (reprint, original) = (spec.card(from, n), spec.card(first, m));
        assert_eq!((&reprint.name, &reprint.rules_text), (&original.name, &original.rules_text));
        assert_ne!(reprint.scryfall_id, original.scryfall_id);
    }
}
