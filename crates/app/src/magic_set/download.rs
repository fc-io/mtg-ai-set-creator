//! Downloading a Magic set from Scryfall: its cards as text first, into a
//! hidden folder that gets the set's name only once every card is in it,
//! so a set half fetched is never taken for a whole one; then its art, one
//! image at a time into the set's `card art/`, those still to come listed
//! in the set's `.mtg/scryfall-art.json` ([`left`]) until the last is
//! there. Stopped anywhere, it goes on from there.
//!
//! No GPUI, and no network of its own: what it fetches comes from a
//! [`Source`], Scryfall ([`super::client::Live`]) or a test's.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::SystemTime;

use anyhow::{Context as _, Result, bail, ensure};
use card::magic_set::managed::{self, Operation, rules::Receipt};
use card::magic_set::scryfall::{API, IMAGES, Page, ScryCard, SetInfo};
use card::magic_set::{self, Art};

/// Where the answers come from.
pub trait Source: Send + Sync {
    /// Only a live source or an isolated fixture has a bulk catalog.
    fn catalog_dir(&self) -> Option<PathBuf> {
        None
    }

    /// A single gzip feed, copied to a temporary file. Only the live
    /// source reaches the network; tests provide their own feeds.
    fn bulk_file(
        &self,
        _feed: &card::magic_set::bulk::Feed,
        _file: &Path,
        _report: &dyn Fn(String) -> Result<()>,
    ) -> Result<()> {
        bail!("Card data isn't available from this source")
    }

    fn catalog(&self) -> Result<Option<card::magic_set::bulk::Catalog>> {
        let Some(dir) = self.catalog_dir() else { return Ok(None) };
        card::magic_set::bulk::Catalog::open(&dir)
    }

    /// The text at `url`, one of [`API`]'s.
    fn text(&self, url: &str) -> Result<String>;
    /// The answer to `url` kept from before, however old, and when it came.
    fn kept(&self, _url: &str) -> Option<(String, SystemTime)> {
        None
    }
    /// The text at `url` as it is now, whatever is kept.
    fn fresh(&self, url: &str) -> Result<String> {
        self.text(url)
    }
    /// An art image from [`IMAGES`] or a set icon from Scryfall's SVG host.
    fn image(&self, url: &str) -> Result<Vec<u8>>;
}

/// How far a download is, and whether to stop it: shared with whoever
/// shows it.
#[derive(Debug, Default)]
pub struct Progress {
    pub done: AtomicUsize,
    /// 0 until it is known.
    pub total: AtomicUsize,
    /// Whether it is at the art.
    pub art: AtomicBool,
    pub stop: AtomicBool,
}

impl Progress {
    fn at(&self, done: usize, total: usize) {
        self.done.store(done, Ordering::Relaxed);
        self.total.store(total, Ordering::Relaxed);
    }

    /// The cards are there: the art is counted anew.
    pub fn at_start_of_art(&self) {
        self.art.store(true, Ordering::Relaxed);
        self.at(0, 0);
    }

    pub fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    /// "Cards 175 of 276", "Art 12 of 280".
    pub fn say(&self) -> String {
        let what = if self.art.load(Ordering::Relaxed) { "Art" } else { "Cards" };
        match (self.done.load(Ordering::Relaxed), self.total.load(Ordering::Relaxed)) {
            (_, 0) => format!("{what}…"),
            (done, total) => format!("{what} {done} of {total}"),
        }
    }
}

/// The error of a download the person stopped.
#[derive(Debug)]
pub struct Stopped;

impl std::fmt::Display for Stopped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Stopped")
    }
}

impl std::error::Error for Stopped {}

/// The most pages of an answer read: 175 cards each.
const MAX_PAGES: usize = 60;
/// The largest image taken, in bytes.
const MAX_IMAGE: usize = 8 << 20;

fn pages<T: serde::de::DeserializeOwned>(source: &dyn Source, url: String, progress: &Progress) -> Result<Vec<T>> {
    let (mut all, mut next) = (Vec::new(), Some(url));
    let mut total = None;
    for _ in 0..MAX_PAGES {
        let Some(url) = next.take() else { break };
        if progress.stopped() {
            return Err(Stopped.into());
        }
        ensure!(url.starts_with(API), "Scryfall's next page isn't at Scryfall");
        let page = Page::<T>::parse(&source.text(&url)?)?;
        total = total.or(page.total);
        all.extend(page.data);
        progress.at(all.len(), total.unwrap_or(0));
        next = page.next;
    }
    ensure!(next.is_none(), "Scryfall's list never ended");
    if let Some(total) = total {
        ensure!(all.len() >= total, "Scryfall sent {} of {total} cards: try again", all.len());
    }
    Ok(all)
}

/// Where the list of all sets is: one answer.
fn sets_url() -> String {
    format!("{API}sets")
}

fn sets_in(text: &str) -> Result<Vec<SetInfo>> {
    let mut sets = Page::<SetInfo>::parse(text)?.data;
    sets.retain(|set| set.card_count > 0);
    sets.sort_by(|a, b| b.released_at.cmp(&a.released_at).then(a.name.cmp(&b.name)));
    Ok(sets)
}

/// The list of sets kept from before, and when it came: to show at once,
/// also offline.
pub fn kept_sets(source: &dyn Source) -> Option<(Vec<SetInfo>, SystemTime)> {
    if let Some(db) = source.catalog().ok().flatten() {
        let at = card::magic_set::bulk::Catalog::modified(&source.catalog_dir()?).ok()?;
        return Some((db.sets().ok()?, at));
    }
    let (text, at) = source.kept(&sets_url())?;
    Some((sets_in(&text).ok()?, at))
}

/// Every set, newest first, as Scryfall has them now.
pub fn fresh_sets(source: &dyn Source) -> Result<Vec<SetInfo>> {
    sets_in(&source.fresh(&sets_url())?)
}

/// Every set, newest first; of today will do.
pub fn list_sets(source: &dyn Source) -> Result<Vec<SetInfo>> {
    if let Some(db) = source.catalog()? {
        return db.sets();
    }
    online_sets(source)
}

/// Reuse the same cached set list the picker just read on first import.
pub(super) fn online_sets(source: &dyn Source) -> Result<Vec<SetInfo>> {
    sets_in(&source.text(&sets_url())?)
}

/// `text` in a URL's query.
fn encoded(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(char::from(byte)),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn search(query: &str) -> String {
    format!("{API}cards/search?q={}&unique=prints&order=set", encoded(query))
}

/// A Scryfall set code: letters and digits.
fn is_code(code: &str) -> bool {
    (2..=8).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// A collector number's order: its digits, then the rest.
fn number(card: &ScryCard) -> (u32, String) {
    let digits: String = card.collector_number.chars().filter(char::is_ascii_digit).take(8).collect();
    (digits.parse().unwrap_or(u32::MAX), card.collector_number.clone())
}

/// How many names one search asks for: a URL has its length.
pub(super) const NAMES_A_SEARCH: usize = 12;

/// The printings on paper of the cards called `names`.
pub fn find_printings(source: &dyn Source, names: &[String]) -> Result<Vec<ScryCard>> {
    if names.is_empty() {
        return Ok(Vec::new());
    }
    if let Some(db) = source.catalog()? {
        return db.printings(names);
    }
    ensure!(
        source.catalog_dir().is_none() || names.len() <= NAMES_A_SEARCH,
        "Waiting for shared card data to look up these names."
    );
    let mut out = Vec::new();
    // A name is asked for as its front face's: `Fire // Ice` as `Fire`.
    let mut asked: Vec<String> = names
        .iter()
        .map(|name| name.split('/').next().unwrap_or(name).replace(['"', '\\'], " ").trim().to_owned())
        .filter(|name| !name.is_empty())
        .collect();
    asked.sort();
    asked.dedup();
    for names in asked.chunks(NAMES_A_SEARCH) {
        let any = names.iter().map(|name| format!("!\"{name}\"")).collect::<Vec<_>>().join(" or ");
        out.extend(pages::<ScryCard>(source, search(&format!("({any}) game:paper")), &Progress::default())?);
    }
    Ok(out)
}

/// Every card of the set `code`, each once: of several printings of one in
/// the set (borderless, showcase) the one numbered lowest, the ordinary.
pub fn fetch_cards(source: &dyn Source, code: &str, progress: &Progress) -> Result<Vec<ScryCard>> {
    ensure!(is_code(code), "{code:?} isn't a set's code");
    if progress.stopped() {
        return Err(Stopped.into());
    }
    if let Some(db) = source.catalog()? {
        let cards = db.cards(code)?;
        progress.at(cards.len(), cards.len());
        return Ok(cards);
    }
    // Tokens and art cards are left out of a search as it is, so a set of
    // only those has none.
    let mut all: Vec<ScryCard> = pages(source, search(&format!("e:{code}")), progress)?;
    if all.is_empty() {
        all = pages(source, search(&format!("e:{code} include:extras")), progress)?;
    }
    let mut cards: BTreeMap<String, ScryCard> = BTreeMap::new();
    for card in all {
        match cards.get(&card.whole.name) {
            Some(have) if number(have) <= number(&card) => {}
            _ => {
                cards.insert(card.whole.name.clone(), card);
            }
        }
    }
    let mut cards: Vec<ScryCard> = cards.into_values().collect();
    cards.sort_by_key(number);
    ensure!(!cards.is_empty(), "Scryfall has no cards of the set {}", code.to_uppercase());
    Ok(cards)
}

/// The set's list of the art still to fetch.
fn list_path(root: &Path) -> PathBuf {
    root.join(card::history::APP_DIR).join("scryfall-art.json")
}

/// What the list holds.
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Left {
    /// Whether the person cancelled: it goes on only when asked to.
    #[serde(default)]
    cancelled: bool,
    #[serde(default)]
    art: Vec<Art>,
}

fn read_left(root: &Path) -> Left {
    let text = card::platform::read_text(&list_path(root)).unwrap_or_default();
    serde_json::from_str(&text).unwrap_or_default()
}

/// The art a set from Scryfall still lacks; none for any other set.
pub fn left(root: &Path) -> Vec<Art> {
    read_left(root).art
}

/// Whether its art was cut short (the app quit, the network went) rather
/// than cancelled: it goes on when the set is opened.
pub fn was_cut_short(root: &Path) -> bool {
    let left = read_left(root);
    !left.cancelled && !left.art.is_empty()
}

fn save_left(root: &Path, art: &[Art], cancelled: bool) -> Result<()> {
    let path = list_path(root);
    if art.is_empty() {
        if path.exists() {
            std::fs::remove_file(&path)?;
        }
        return Ok(());
    }
    std::fs::create_dir_all(path.parent().context("no folder")?)?;
    card::project::atomic_write(&path, &serde_json::to_string(&Left { cancelled, art: art.to_vec() })?)
        .context("couldn't write the list of art")
}

/// The collector numbers fetched so far, so that an update knows a new card
/// from one the person took away.
fn seen_path(root: &Path) -> PathBuf {
    root.join(card::history::APP_DIR).join("scryfall-seen.json")
}

fn save_seen(root: &Path, numbers: &[String]) -> Result<()> {
    let path = seen_path(root);
    std::fs::create_dir_all(path.parent().context("no folder")?)?;
    Ok(card::project::atomic_write(&path, &serde_json::to_string(numbers)?)?)
}

fn numbers_of(cards: &[card::magic_set::Mapped]) -> Vec<String> {
    cards.iter().filter_map(|card| card.card.collector_number.clone()).collect()
}

/// A set added.
#[derive(Clone, Debug, PartialEq)]
pub struct Added {
    pub root: PathBuf,
    /// The cards the app had no layout for, or something else to know.
    pub notes: Vec<String>,
}

/// Downloads the cards of `info` into a new set in `dir`, called by `code`
/// there. The folder is there with every card or not at all.
pub fn add_text(source: &dyn Source, info: &SetInfo, code: &str, dir: &Path, progress: &Progress) -> Result<Added> {
    let mapped = magic_set::mapped(&fetch_cards(source, &info.code, progress)?);
    std::fs::create_dir_all(dir)?;
    let taken: Vec<String> =
        std::fs::read_dir(dir)?.flatten().filter_map(|entry| entry.file_name().into_string().ok()).collect();
    let root = dir.join(card::play::plain_name(&info.name, &taken, "Magic Set", " set"));
    let making = tempfile::Builder::new().prefix(".adding-").tempdir_in(dir)?;
    let receipt = Receipt::downloaded(&info.code, &mapped);
    managed::maintain(making.path(), Operation::Install, || -> Result<()> {
        let mut set = magic_set::set_meta(info, code);
        let preferences = super::catalog::preferences(source);
        if !card::lang::is_english(&preferences.language) {
            set.language = preferences.language;
        }
        card::project::atomic_write(&making.path().join(card::project::SET_FILE), &set.to_toml())?;
        if source.catalog_dir().is_some_and(|dir| card::magic_set::bulk::Catalog::installed(&dir)) {
            // A whole format would otherwise copy the built-in template
            // (over 60 MB) into every read-only set.
            std::fs::create_dir_all(card::folders::cards_dir(making.path()))?;
            std::fs::create_dir_all(card::folders::art_dir(making.path()))?;
        } else {
            crate::project::init(making.path(), Some(&info.name), Some(code))?;
        }
        let cards = card::folders::cards_dir(making.path());
        for card in &mapped {
            if progress.stopped() {
                return Err(Stopped.into());
            }
            card::project::atomic_write(&cards.join(format!("{}.toml", card.file)), &card.card.to_toml())?;
        }
        let art: Vec<Art> = mapped.iter().flat_map(|card| card.art.clone()).collect();
        save_left(making.path(), &art, !preferences.art)?;
        save_seen(making.path(), &numbers_of(&mapped))?;
        // The cards still arrive when the icon server is unavailable.
        super::symbol::install_missing(source, info, making.path());
        Ok(())
    })?;
    // Its own name at last. Never over a folder made meanwhile.
    ensure!(!root.exists(), "{} is there already", root.display()); // slash-ok: a real path, shown as is
    std::fs::rename(making.path(), &root).context("couldn't put the set in place")?;
    if let Err(error) = receipt.save(&root) {
        std::fs::rename(&root, making.path()).context("Couldn't roll back the incomplete installation")?;
        return Err(error);
    }
    Ok(Added { root, notes: mapped.into_iter().filter_map(|card| card.note).collect() })
}

/// Adds the cards Scryfall has got since to the set from there in `root`:
/// only new ones. A card that is there stays as it is, and one taken away
/// stays away. The notes are the names of those added.
pub fn update(source: &dyn Source, root: &Path, info: &SetInfo, progress: &Progress) -> Result<Added> {
    managed::maintain(root, Operation::Update, || update_managed(source, root, info, progress))
}

fn update_managed(source: &dyn Source, root: &Path, info: &SetInfo, progress: &Progress) -> Result<Added> {
    let set = card::project::load_set(root)?;
    let code = magic_set::scryfall_code(&set).context("Only a set from Scryfall is updated from there")?.to_owned();
    // What there is now, not what was kept since the cards came.
    let mapped = magic_set::mapped(&fetch_cards(&Fresh(source), &code, progress)?);
    ensure!(code.eq_ignore_ascii_case(&info.code), "That update belongs to a different Magic set");
    let receipt = Receipt::downloaded(&code, &mapped);
    as_printed(root, &mapped)?;
    let have: Vec<card::Card> = card::project::card_files(root)
        .iter()
        .filter_map(|path| card::Card::from_toml(&card::platform::read_text(path).ok()?).ok())
        .collect();
    let seen = card::platform::read_text(&seen_path(root)).unwrap_or_default();
    let seen: Vec<String> = serde_json::from_str(&seen).unwrap_or_default();
    let mut numbers: Vec<String> = have.iter().filter_map(|card| card.collector_number.clone()).chain(seen).collect();
    let is_new = |card: &card::Card| {
        // One renamed here still has its number.
        !have.iter().any(|old| old.name == card.name)
            && card.collector_number.as_ref().is_none_or(|number| !numbers.contains(number))
    };
    let cards = card::folders::cards_dir(root);
    let (mut art, mut notes) = (left(root), Vec::new());
    let new: Vec<_> = mapped.into_iter().filter(|card| is_new(&card.card)).collect();
    let defer_art = !super::catalog::preferences(source).art;
    numbers.extend(numbers_of(&new));
    for mut card in new {
        if progress.stopped() {
            return Err(Stopped.into());
        }
        let base = card.file.clone();
        let mut n = 2;
        while cards.join(format!("{}.toml", card.file)).exists() {
            card.file = format!("{base}_{n}");
            n += 1;
        }
        card::project::atomic_write(&cards.join(format!("{}.toml", card.file)), &card.card.to_toml())?;
        notes.push(card.card.name.clone());
        art.extend(card.art.into_iter().map(|art| Art { card: card.file.clone(), ..art }));
        save_left(root, &art, defer_art)?;
    }
    save_seen(root, &numbers)?;
    let file = root.join(card::project::SET_FILE);
    let text = magic_set::with_fetched(&card::platform::read_text(&file)?, info)?;
    card::project::atomic_write(&file, &text)?;
    super::symbol::install_missing(source, info, root);
    receipt.save(root)?;
    Ok(Added { root: root.to_path_buf(), notes })
}

/// Writes what an earlier version of the app didn't as on the cards: their
/// numbers, which it changed as it does those of one's own cards; and
/// ability words in italics, where nothing else of the text differs, so
/// never over an edit; and their Scryfall IDs, where they have none.
fn as_printed(root: &Path, mapped: &[magic_set::Mapped]) -> Result<()> {
    for path in card::project::card_files(root) {
        let Ok(before) = card::platform::read_text(&path) else { continue };
        let Ok(have) = card::Card::from_toml(&before) else { continue };
        let Some(new) = mapped.iter().map(|new| &new.card).find(|new| new.name == have.name) else { continue };
        let mut text = before.clone();
        if let Some(number) = new.collector_number.as_deref().filter(|n| have.collector_number.as_deref() != Some(*n)) {
            text = card::project::set_string_field(&text, "collector_number", number);
        }
        let rules = new.rules_text.as_deref().unwrap_or_default();
        let old = have.rules_text.as_deref().unwrap_or_default();
        if old != rules && old == card::rules_markup::plain(rules) {
            // The lint's own change, which knows texts of several lines.
            let fix = card::lint::lint(&have).into_iter().find(|lint| lint.id == "ability-word");
            text = fix.and_then(|lint| card::lint::apply_fix(&text, &lint.fix?).ok()).unwrap_or(text);
        }
        text = magic_set::with_ids(&text, new).unwrap_or(text);
        // Only a card that reads, and as meant.
        if text != before && card::Card::from_toml(&text).is_ok_and(|card| card.name == have.name) {
            card::project::atomic_write(&path, &text)?;
        }
    }
    Ok(())
}

/// A source whose texts are always asked for anew.
struct Fresh<'s>(&'s dyn Source);

impl Source for Fresh<'_> {
    fn catalog_dir(&self) -> Option<PathBuf> {
        self.0.catalog_dir()
    }

    fn text(&self, url: &str) -> Result<String> {
        self.0.fresh(url)
    }

    fn image(&self, url: &str) -> Result<Vec<u8>> {
        self.0.image(url)
    }
}

/// The file type of an image, by its first bytes; none for what isn't one.
fn extension(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0xFF, 0xD8, 0xFF, ..] => Some("jpg"),
        [0x89, b'P', b'N', b'G', ..] => Some("png"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("webp"),
        _ => None,
    }
}

/// Fetches the art `root` still lacks. Images that can't be fetched stay
/// on its list, their number returned: the next run tries them again.
pub fn fetch_art(source: &dyn Source, root: &Path, progress: &Progress) -> Result<usize> {
    ensure!(managed::is_original(root), "Only a set from Scryfall gets its art there");
    managed::maintain(root, Operation::Art, || fetch_managed_art(source, root, progress))
}

fn fetch_managed_art(source: &dyn Source, root: &Path, progress: &Progress) -> Result<usize> {
    progress.at_start_of_art();
    let mut left = left(root);
    let total = left.len();
    let ids: HashMap<String, PathBuf> =
        card::card_ids::ids(root).into_iter().map(|card| (card.id, card.path)).collect();
    let (mut failed, mut fails_in_row, mut done) = (Vec::new(), 0, 0);
    progress.at(0, total);
    // An image two halves share is fetched once.
    let mut last = (String::new(), Vec::new());
    while let Some(art) = left.first().cloned() {
        if progress.stopped() {
            left.extend(failed);
            save_left(root, &left, true)?;
            return Err(Stopped.into());
        }
        let name = ids.get(&art.card).and_then(|path| {
            // A card renamed or taken away meanwhile, or given art by the
            // person, needs none.
            let card = card::Card::from_toml(&card::platform::read_text(path).ok()?).ok()?;
            Some(art_name(&card.face(art.face)?.name))
        });
        let result = match &name {
            None => Ok(()),
            Some(name) => one_image(source, root, name, &art, &mut last),
        };
        left.remove(0);
        match result {
            Ok(()) => fails_in_row = 0,
            Err(err) => {
                failed.push(art);
                fails_in_row += 1;
                // The network is gone, or Scryfall says no: later, then.
                if fails_in_row >= 5 {
                    left.extend(failed);
                    save_left(root, &left, false)?;
                    return Err(err);
                }
            }
        }
        done += 1;
        progress.at(done, total);
        // Now and then, so that a run cut short loses little.
        if done % 10 == 0 {
            let rest: Vec<Art> = left.iter().chain(&failed).cloned().collect();
            save_left(root, &rest, false)?;
        }
    }
    save_left(root, &failed, false)?;
    Ok(failed.len())
}

/// The name of the art file by which a card called `name` finds it: its
/// slug, or where that isn't found by the name (an apostrophe or a hyphen
/// is no letter between two words there: `dollmaker_s_shop`), its letters
/// (`Dollmakers Shop`).
fn art_name(name: &str) -> String {
    let slug = card::project::slug(name);
    let keys = card::art_match::name_keys(name);
    match keys.contains(&card::art_match::art_key(&slug).0) {
        true => slug,
        false => card::art_match::clean_name(name),
    }
}

/// Gives the art of the set in `root` that its cards don't find the names
/// they do: sets added before [`art_name`] had it by their slugs. How many.
pub fn mend_art_names(root: &Path) -> usize {
    managed::maintain(root, Operation::Art, || mend_managed_art(root))
}

fn mend_managed_art(root: &Path) -> usize {
    if !managed::is_original(root) {
        return 0;
    }
    let dir = card::folders::art_dir(root);
    let cards = card::project::card_files(root).into_iter();
    let cards = cards.filter_map(|path| card::Card::from_toml(&card::platform::read_text(&path).ok()?).ok());
    let mut mended = 0;
    for name in cards.flat_map(|card| card.face_names().into_iter().map(str::to_owned).collect::<Vec<_>>()) {
        let (old, new) = (card::project::slug(&name), art_name(&name));
        for ext in ["jpg", "png", "webp"].into_iter().filter(|_| old != new) {
            let (from, to) = (dir.join(format!("{old}.{ext}")), dir.join(format!("{new}.{ext}")));
            if from.is_file() && !to.exists() && std::fs::rename(&from, &to).is_ok() {
                mended += 1;
            }
        }
    }
    mended + mend_halves(root, &dir)
}

/// Gives each half of the split cards of a set added before halves had
/// pictures of their own its part of the one both had as the front's.
fn mend_halves(root: &Path, dir: &Path) -> usize {
    let mut mended = 0;
    for path in card::project::card_files(root) {
        let card = card::platform::read_text(&path).ok().and_then(|text| card::Card::from_toml(&text).ok());
        let Some(card) = card.filter(|card| card.card_layout() == card::CardLayout::Split) else { continue };
        let ([other], None) = (card.faces.as_slice(), &card.art) else { continue };
        let (front, second) = (art_name(&card.name), art_name(&other.name));
        let whole = dir.join(format!("{front}.jpg"));
        if other.art.is_some() || ["jpg", "png"].iter().any(|ext| dir.join(format!("{second}.{ext}")).exists()) {
            continue;
        }
        let seam = if card.split_kind() == card::SplitKind::Aftermath { 628 } else { 512 };
        let both = std::fs::read(&whole).ok().and_then(|bytes| super::halves::both(&bytes, seam).ok().flatten());
        let Some([left, right]) = both else { continue };
        let done = put_image(dir, &front, &left).and_then(|()| put_image(dir, &second, &right));
        if done.is_ok() && std::fs::remove_file(&whole).is_ok() {
            mended += 1;
        }
    }
    mended
}

/// Puts `art`'s image in `card art/` as `name`'s, by which the card finds
/// it, exactly as it is, or its half of it; not when the card has art there
/// already. `last` is the image fetched last, with its address.
fn one_image(source: &dyn Source, root: &Path, name: &str, art: &Art, last: &mut (String, Vec<u8>)) -> Result<()> {
    let dir = card::folders::art_dir(root);
    if ["jpg", "png", "webp", "jpeg"].iter().any(|ext| dir.join(format!("{name}.{ext}")).exists()) {
        return Ok(());
    }
    ensure!(art.url.starts_with(IMAGES), "The art isn't at Scryfall");
    if last.0 != art.url {
        *last = (art.url.clone(), source.image(&art.url)?);
    }
    ensure!(last.1.len() <= MAX_IMAGE, "The art of {name} is too large");
    let bytes = match art.seam {
        Some(seam) => super::halves::half(&last.1, art.face > 0, seam)?,
        None => last.1.clone(),
    };
    put_image(&dir, name, &bytes)
}

/// Writes `bytes`, an image, as `name`'s in `dir`, whole or not at all and
/// over nothing.
fn put_image(dir: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    let Some(extension) = extension(bytes) else { bail!("What came for the art of {name} isn't an image") };
    let making = tempfile::Builder::new().prefix(".art-").tempfile_in(dir)?;
    std::fs::write(making.path(), bytes)?;
    making.persist_noclobber(dir.join(format!("{name}.{extension}")))?;
    Ok(())
}
