//! A set project: a folder with `set.toml` and one card per file in
//! `card/*.toml`, their images usually in `card art/` (the folder names,
//! and the older `cards/` and `art/`: [`crate::folders`]).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::Card;
use crate::folders;
use crate::targets::{Archetype, Targets};

pub const SET_FILE: &str = "set.toml";

/// `set.toml`: the set's metadata. Unknown fields are kept, as a card's are.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SetMeta {
    #[serde(default)]
    pub name: String,
    /// Three to five letters, shown as the set symbol when a card has none.
    #[serde(default)]
    pub code: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// The set's default art style: a style id in `art styles/`
    /// (`classic-painterly`, [`crate::art_styles`]), or, as in older sets,
    /// the style as text ("oil painting, muted palette").
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub art_style: String,
    /// The legal line printed at the bottom right of every card (`™ & ©
    /// 2026 …`); none if empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub copyright: String,
    /// The set's language, a code (`sv`; English when empty or `EN`):
    /// what its cards are drawn and shown in (their `[lang.sv]` text over
    /// the English, [`crate::lang`]), and the code on every card's
    /// collector line (`EN`, or the dictionary's, `SV`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub language: String,
    /// The language with its dictionary ([`crate::lang::Locale`]):
    /// [`load_set`] reads it for `language`. Not in set.toml.
    #[serde(skip)]
    pub locale: crate::lang::Locale,
    #[serde(skip)]
    pub card_types: crate::card_types::Catalog,
    /// What the set aims for, from `goals.toml` ([`crate::goals`]; [`load_set`]
    /// reads it), or an older `set.toml`'s `[targets]`; see [`crate::targets`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub targets: Option<Targets>,
    /// Its draft archetypes (`[[archetypes]]`), one per color pair.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub archetypes: Vec<Archetype>,
    /// Its own keywords ([`crate::keywords`]): [`load_set`] reads them from
    /// the files in `keywords/` ([`crate::keywords::files`]), with any
    /// `[[keywords]]` an older `set.toml` still has (read, never written).
    #[serde(default, skip_serializing)]
    pub keywords: Vec<crate::keywords::Keyword>,
    /// Its own checks, from `checks.toml` ([`crate::checks`]; [`load_set`]
    /// reads them). Not in set.toml.
    #[serde(skip)]
    pub checks: crate::checks::Checks,
    /// Optional per-set policy for the built-in keyword reminders.
    #[serde(default, skip_serializing_if = "crate::lint::reminders::Policy::is_default")]
    pub reminder_lints: crate::lint::reminders::Policy,
    #[serde(flatten)]
    pub extra: toml::Table,
}

impl SetMeta {
    pub fn from_toml(text: &str) -> Result<SetMeta, toml::de::Error> {
        toml::from_str(text)
    }

    pub fn to_toml(&self) -> String {
        toml::to_string_pretty(self).expect("set metadata always serializes")
    }

    /// The set drawn in English: `language` and its locale cleared (the
    /// card tab's EN preview of a set in another language).
    pub fn in_english(&self) -> SetMeta {
        SetMeta { language: String::new(), locale: crate::lang::Locale::english(), ..self.clone() }
    }
}

/// Reads `<root>/set.toml`, with its goals from `goals.toml` when there is
/// one ([`crate::goals`]; it wins over an older `[targets]`; one that
/// doesn't parse leaves the goals as `set.toml` has them); a missing
/// `set.toml` is an empty set named after the folder.
pub fn load_set(root: &Path) -> anyhow::Result<SetMeta> {
    load_set_taking(root, &|_| true)
}

/// [`load_set`] of only the files `take` takes, each of its sources as if
/// the file weren't there: `set.toml`, the keyword files, `goals.toml`,
/// the language's dictionary, the card type files, `checks.toml` and the
/// lore pages it reads. For a request that may carry only what is not
/// behind a link out of the set nobody allowed ([`crate::links::may_take`]).
pub fn load_set_taking(root: &Path, take: &dyn Fn(&Path) -> bool) -> anyhow::Result<SetMeta> {
    let path = root.join(SET_FILE);
    let read = match take(&path) {
        true => crate::platform::read_text(&path),
        false => Err(std::io::ErrorKind::NotFound.into()),
    };
    let mut set = match read {
        Ok(text) => {
            let mut set = SetMeta::from_toml(&text)?;
            set.keywords = crate::keywords::files::merged_taking(root, std::mem::take(&mut set.keywords), take);
            set
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => SetMeta {
            name: root.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default(),
            keywords: crate::keywords::files::merged_taking(root, Vec::new(), take),
            ..Default::default()
        },
        Err(err) => return Err(err.into()),
    };
    if take(&root.join(crate::goals::GOALS_FILE))
        && let Ok(Some(goals)) = crate::goals::load(root)
    {
        set.targets = Some(goals);
    }
    crate::set_symbol::appearance::load_local(root, &mut set, take);
    set.locale = crate::lang::Locale::load_taking(root, &set.language, take);
    set.card_types = crate::card_types::Catalog::load_taking(root, take);
    set.locale.add_types(&set.card_types);
    set.checks = crate::checks::load_taking(root, &set.locale.dict, take);
    Ok(set)
}

/// The card files of the project at `root`, in subfolders of the card
/// folder too, sorted by path.
pub fn card_files(root: &Path) -> Vec<PathBuf> {
    folders::files_under(&folders::cards_dir(root)).into_iter().filter(|path| is_card_file(path)).collect()
}

/// Whether `path` is a `.toml` file in a card folder (`card`, or `cards` in
/// an older set), or in a subfolder of it at any depth
/// ([`folders::content_ancestor`]).
pub fn is_card_file(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "toml")
        && !path.file_name().is_some_and(|name| name.to_string_lossy().starts_with('.'))
        && folders::content_ancestor(path, folders::is_cards_dir_name).is_some()
}

/// `Serra Angel` → `serra_angel`: accented letters as their plain ones
/// ([`crate::fold`]: `Bjära` → `bjara`, `Straße` → `strasse`), lower case
/// ASCII letters and digits, the rest (other scripts too) one underscore.
pub fn slug(name: &str) -> String {
    crate::fold::slug(name, '_', "card")
}

/// A path in the card folder for a new card named `name` whose file name
/// no card has yet, in any subfolder (so plain names keep naming one card,
/// [`crate::card_ids`]).
pub fn new_card_path(root: &Path, name: &str) -> PathBuf {
    new_card_path_in(root, &folders::cards_dir(root), name)
}

/// [`new_card_path`] in `dir` (the card folder or a subfolder of it).
pub fn new_card_path_in(root: &Path, dir: &Path, name: &str) -> PathBuf {
    let taken = crate::card_ids::stems(root);
    let base = slug(name);
    let free = |stem: &str| !taken.contains(stem) && !dir.join(format!("{stem}.toml")).exists();
    let mut stem = base.clone();
    let mut n = 2;
    while !free(&stem) {
        stem = format!("{base}_{n}");
        n += 1;
    }
    dir.join(format!("{stem}.toml"))
}

/// Writes `text` to `path` through a temporary file beside it, so a reader
/// never sees half a file.
pub fn atomic_write(path: &Path, text: &str) -> std::io::Result<()> {
    atomic_write_bytes(path, text.as_bytes())
}

/// [`atomic_write`] of any bytes (an image, a file of unknown kind).
///
/// The temporary file is new for each call, `.<name>.<8 hex>.partial`
/// beside the file: hidden, so nothing that lists a set's files takes it
/// for one, and `*.partial`, which the set's history never records
/// ([`crate::history::EXCLUDE`]), even when a crash leaves it behind. It is
/// made with `create_new`, so a file or link already at that name (a set
/// from someone else can bring one) is never written through or reused:
/// another name is tried. The name can't be guessed, and two writers of
/// one file never share it. On any failure the call removes the file it
/// made, and nothing else.
///
/// The rename replaces whatever is at `path`, a link included, never what
/// a link there points to. An existing file's permissions (Unix) are kept.
/// A folder on the way that is a link is followed, as any write follows it.
pub fn atomic_write_bytes(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    atomic_write_with(path, |file| std::io::Write::write_all(file, bytes))
}

/// [`atomic_write_bytes`] of what `write` writes into the temporary file,
/// for what is better not held whole (a ZIP, an encoded image).
pub fn atomic_write_with<E: From<std::io::Error>>(
    path: &Path,
    write: impl FnOnce(&mut std::fs::File) -> Result<(), E>,
) -> Result<(), E> {
    #[cfg(any(test, feature = "test-writes"))]
    if refused(path) {
        return Err(std::io::Error::other(format!("{} can't be written (a test)", path.display())).into());
    }
    // Never through a link out of the set nobody allowed, nor over one
    // (what is saved was read from behind it); through one allowed at the
    // file itself, to where it leads ([`crate::links::write_target`]).
    let target = crate::links::write_target(path)?;
    let path = target.as_deref().unwrap_or(path);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|err| crate::links::explained(dir, err))?;
    }
    let (tmp, mut file) = new_temp_file(path)?;
    let result = write(&mut file).and_then(|()| finish_temp(file, path, &tmp).map_err(E::from));
    if result.is_err() {
        std::fs::remove_file(&tmp).ok();
    }
    result
}

/// A temporary file beside `path`, new (`create_new`) and named as
/// [`atomic_write_bytes`] names them, and its path: for a caller that
/// renames several into place at once. Removing it on failure is the
/// caller's.
pub fn temp_file_beside(path: &Path) -> std::io::Result<(PathBuf, std::fs::File)> {
    // Its caller renames it over `path`: a link there is replaced.
    crate::links::write_target(path)?;
    new_temp_file(path)
}

/// Gives `file` (made at `tmp`, written) the mode of the file at `path`
/// when that is this user's ([`mode_to_keep`]), as far as the disk lets
/// it: a save never fails for want of a mode (FAT and ExFAT keep none,
/// some network shares refuse). Then renames it over `path`.
fn finish_temp(file: std::fs::File, path: &Path, tmp: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    if let (Ok(old), Ok(new)) = (std::fs::symlink_metadata(path), file.metadata())
        && let Some(mode) = mode_to_keep(&old, &new)
    {
        set_mode(&file, mode).ok();
    }
    // Closed first: Windows renames no file that is open.
    drop(file);
    std::fs::rename(tmp, path)
}

/// The mode a new copy (`new`, just made by this user) keeps of the file
/// `old` it replaces: its mode when `old` is a file of the same user's.
/// Someone else's file (in a folder shared by a group, on a network
/// share) becomes this user's when saved, whatever is done, so copying
/// its mode (0600, 0640) could leave its owner or group without access:
/// it gets this user's usual mode and group instead, as every save gave
/// it before modes were kept.
#[cfg(unix)]
fn mode_to_keep(old: &std::fs::Metadata, new: &std::fs::Metadata) -> Option<u32> {
    use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
    (old.is_file() && old.uid() == new.uid()).then(|| old.permissions().mode() & 0o777)
}

#[cfg(unix)]
fn set_mode(file: &std::fs::File, mode: u32) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    #[cfg(test)]
    if MODE_FAILS.get() {
        return Err(std::io::Error::other("this disk keeps no modes (a test)"));
    }
    file.set_permissions(std::fs::Permissions::from_mode(mode))
}

#[cfg(all(test, unix))]
thread_local! {
    /// Makes [`set_mode`] fail on this thread, as some disks do.
    static MODE_FAILS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// How many names [`new_temp_file`] tries before it gives up.
const TEMP_TRIES: usize = 16;

/// A temporary file beside `path` made by this call (`create_new`), and
/// its path; see [`atomic_write_bytes`]. Where the disk's names are short
/// (eCryptfs and some encrypted shares allow about 143 bytes) and the
/// file's own is near that, a name too long for it is followed by one
/// without the file's name, `.<8 hex>.partial`: still hidden, still new.
fn new_temp_file(path: &Path) -> std::io::Result<(PathBuf, std::fs::File)> {
    use std::hash::{BuildHasher as _, RandomState};
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    // Within the 255 bytes a file name may have, whatever `name` is.
    let name = &name[..name.floor_char_boundary(200)];
    let mut short = false;
    let mut last = None;
    for _ in 0..TEMP_TRIES {
        // RandomState is seeded from the system's random source.
        let n = COUNT.fetch_add(1, Ordering::Relaxed);
        let token = RandomState::new().hash_one((std::process::id(), n)) as u32;
        let tmp = match short {
            false => path.with_file_name(format!(".{name}.{token:08x}.partial")),
            true => path.with_file_name(format!(".{token:08x}.partial")),
        };
        match open_new(&tmp) {
            Ok(file) => return Ok((tmp, file)),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => last = Some(err),
            Err(err) if err.kind() == std::io::ErrorKind::InvalidFilename && !short => {
                short = true;
                last = Some(err);
            }
            Err(err) => return Err(err),
        }
    }
    Err(last.unwrap_or_else(|| std::io::Error::other("no temporary file")))
}

/// A new file at `path`, never one already there (nor a link).
fn open_new(path: &Path) -> std::io::Result<std::fs::File> {
    #[cfg(test)]
    if let Some(limit) = NAME_LIMIT.get()
        && path.file_name().is_some_and(|name| name.len() > limit)
    {
        return Err(std::io::ErrorKind::InvalidFilename.into());
    }
    std::fs::OpenOptions::new().write(true).create_new(true).open(path)
}

#[cfg(test)]
thread_local! {
    /// The longest file name [`open_new`] makes on this thread, as a disk
    /// with short names allows.
    static NAME_LIMIT: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// Files [`atomic_write_bytes`] fails to write while a [`RefusedWrite`]
/// for them lives.
#[cfg(any(test, feature = "test-writes"))]
static REFUSED: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

/// Whether `path` is refused, however either is spelled (`/var` or
/// `/private/var` on a Mac).
#[cfg(any(test, feature = "test-writes"))]
fn refused(path: &Path) -> bool {
    let refused = REFUSED.lock().unwrap_or_else(|e| e.into_inner());
    if refused.is_empty() {
        return false;
    }
    let resolve = |path: &Path| match (path.parent(), path.file_name()) {
        (Some(dir), Some(name)) => {
            crate::platform::canonical(dir).map_or_else(|_| path.to_path_buf(), |d| d.join(name))
        }
        _ => path.to_path_buf(),
    };
    let wanted = resolve(path);
    refused.iter().any(|refused| refused == path || resolve(refused) == wanted)
}

/// While it lives, [`atomic_write_bytes`] fails to write `path`, as a full
/// disk would, and leaves nothing: for tests of what the app does then,
/// never the app (feature `test-writes`; the app's tests turn it on).
#[cfg(any(test, feature = "test-writes"))]
pub fn refuse_writes(path: &Path) -> RefusedWrite {
    REFUSED.lock().unwrap_or_else(|e| e.into_inner()).push(path.to_path_buf());
    RefusedWrite(path.to_path_buf())
}

/// [`refuse_writes`]' guard: dropping it lets the file be written again.
#[cfg(any(test, feature = "test-writes"))]
#[must_use]
pub struct RefusedWrite(PathBuf);

#[cfg(any(test, feature = "test-writes"))]
impl Drop for RefusedWrite {
    fn drop(&mut self) {
        let mut refused = REFUSED.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(at) = refused.iter().position(|path| *path == self.0) {
            refused.remove(at);
        }
    }
}

/// `text` with its top-level `key` set to the string `value`, the rest of
/// the file (comments, order, other fields) as it was. A missing key goes
/// after the last top-level field, before any `[table]`.
pub fn set_string_field(text: &str, key: &str, value: &str) -> String {
    let line = format!("{key} = {}", toml::Value::String(value.into()));
    let mut out: Vec<String> = Vec::new();
    let mut in_multiline = false;
    let mut in_table = false;
    let mut done = false;
    let mut last_field = None;
    for raw in text.lines() {
        let trimmed = raw.trim_start();
        let starts_key = !in_multiline
            && !in_table
            && trimmed.strip_prefix(key).is_some_and(|rest| rest.trim_start().starts_with('='));
        if !in_multiline && trimmed.starts_with('[') {
            in_table = true;
        }
        if starts_key && !done {
            out.push(line.clone());
            done = true;
        } else {
            out.push(raw.to_string());
        }
        if raw.matches("\"\"\"").count() % 2 == 1 || raw.matches("'''").count() % 2 == 1 {
            in_multiline = !in_multiline;
        }
        if !in_table && !in_multiline && !trimmed.is_empty() && !trimmed.starts_with('#') {
            last_field = Some(out.len());
        }
    }
    if !done {
        out.insert(last_field.unwrap_or(0), line);
    }
    let mut result = out.join("\n");
    if text.ends_with('\n') || text.is_empty() {
        result.push('\n');
    }
    result
}

/// The collector number after the set's highest, zero-padded to three
/// digits: `011` after `010`, `001` in an empty set.
pub fn next_collector_number(root: &Path) -> String {
    let highest = card_files(root)
        .iter()
        .filter_map(|path| Card::from_toml(&crate::platform::read_text(path).ok()?).ok())
        .filter_map(|card| {
            let number = card.collector_number?;
            let digits: String = number.trim().chars().take_while(char::is_ascii_digit).collect();
            digits.parse::<u32>().ok()
        })
        .max()
        .unwrap_or(0);
    format!("{:03}", highest + 1)
}

/// A new card's file: a vanilla creature to edit, with the fields to fill
/// in commented out (`art` in the set at `root`'s art folder).
pub fn card_template(root: &Path, name: &str, collector_number: &str) -> String {
    let string = |text: &str| toml::Value::String(text.into()).to_string();
    format!(
        "# A new card: see docs/card-format.md for every field.\n\
         name = {}\n\
         mana_cost = \"{{1}}{{W}}\"\n\
         type_line = \"Creature — Human Soldier\"\n\
         rarity = \"common\"\n\
         collector_number = {}\n\
         rules_text = \"Vigilance\"\n\
         # flavor_text = \"\"\n\
         # art = {}\n\
         # art_prompt = \"\"\n\
         power = \"2\"\n\
         toughness = \"2\"\n",
        string(name),
        string(collector_number),
        string(&format!("{}/{}.png", folders::art_dir_name(root), slug(name))),
    )
}

/// Renames the card file at `path` to `<slug of new_name>.toml` beside it
/// and returns the new path; fails if another file has that name.
pub fn rename_card_file(path: &Path, new_name: &str) -> std::io::Result<PathBuf> {
    let stem = new_name.trim().trim_end_matches(".toml");
    let to = path.with_file_name(format!("{}.toml", slug(stem)));
    if to == path {
        return Ok(to);
    }
    if to.exists() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            format!("{} already exists", to.file_name().unwrap_or_default().to_string_lossy()),
        ));
    }
    crate::links::rename(path, &to)?;
    Ok(to)
}

/// Writes `card` to a new file in the card folder and returns its path.
pub fn create_card(root: &Path, card: &Card) -> std::io::Result<PathBuf> {
    create_card_in(root, "", card)
}

/// [`create_card`] in the card folder's subfolder `folder` (`red`,
/// `red/goblins`; made if missing), or the card folder itself for "" or a
/// folder that would leave it.
pub fn create_card_in(root: &Path, folder: &str, card: &Card) -> std::io::Result<PathBuf> {
    let mut dir = folders::cards_dir(root);
    let parts: Vec<&str> = folder.split(['/', '\\']).filter(|part| !part.is_empty()).collect();
    if !parts.iter().any(|part| *part == ".." || *part == "." || part.starts_with('.') || part.contains(':')) {
        dir.extend(parts);
    }
    crate::links::create_dir_all(&dir)?;
    let path = new_card_path_in(root, &dir, &card.name);
    atomic_write(&path, &card.to_toml())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs() {
        assert_eq!(slug("Serra Angel"), "serra_angel");
        assert_eq!(slug("Jace, the Mind Sculptor"), "jace_the_mind_sculptor");
        assert_eq!(slug("!!!"), "card");
    }

    #[test]
    fn slugs_fold_accented_letters() {
        // Swedish, as the agent's rename rule writes them.
        assert_eq!(slug("Bjära"), "bjara");
        assert_eq!(slug("Gruvrået som lånade Stinas gryta"), "gruvraet_som_lanade_stinas_gryta");
        assert_eq!(slug("Bästa med silverstäven"), "basta_med_silverstaven");
        assert_eq!(slug("Häxans kittel"), "haxans_kittel");
        assert_eq!(slug("Ödets Hand"), "odets_hand");
        assert_eq!(slug("Brännande  åska!"), "brannande_aska");
        // German, French, Nordic and others.
        assert_eq!(slug("Straße der Æsir"), "strasse_der_aesir");
        assert_eq!(slug("Über-Drache"), "uber_drache");
        assert_eq!(slug("Cœur de l'Élan"), "coeur_de_l_elan");
        assert_eq!(slug("Garçon à la fenêtre"), "garcon_a_la_fenetre");
        assert_eq!(slug("Þórr Ðrótt"), "thorr_drott");
        assert_eq!(slug("Señor Ýmir"), "senor_ymir");
        assert_eq!(slug("Æther Vial"), "aether_vial");
        // Letters with no folding still count as a gap.
        assert_eq!(slug("竜 Dragon"), "dragon");
    }

    #[test]
    fn creates_cards_in_a_subfolder_of_the_card_folder() {
        let dir = tempfile::tempdir().unwrap();
        let red = create_card_in(dir.path(), "red", &Card::named("Goblin Guide")).unwrap();
        assert!(red.ends_with("card/red/goblin_guide.toml"), "{red:?}");
        let top = create_card_in(dir.path(), "", &Card::named("Top")).unwrap();
        assert!(top.ends_with("card/top.toml"));
        let escaped = create_card_in(dir.path(), "../outside", &Card::named("Sneaky")).unwrap();
        assert!(escaped.ends_with("card/sneaky.toml"), "{escaped:?}");
    }

    #[test]
    fn creates_and_lists_cards() {
        let dir = tempfile::tempdir().unwrap();
        let a = create_card(dir.path(), &Card::named("Grizzly Bears")).unwrap();
        let b = create_card(dir.path(), &Card::named("Grizzly Bears")).unwrap();
        assert!(a.ends_with("card/grizzly_bears.toml"));
        assert!(b.ends_with("card/grizzly_bears_2.toml"));
        assert_eq!(card_files(dir.path()), vec![a.clone(), b]);
        let text = std::fs::read_to_string(a).unwrap();
        assert_eq!(Card::from_toml(&text).unwrap().name, "Grizzly Bears");
    }

    #[test]
    fn templates_number_and_rename() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(next_collector_number(dir.path()), "001");
        let path = new_card_path(dir.path(), "New Card");
        atomic_write(&path, &card_template(dir.path(), "New Card", "009")).unwrap();
        let card = Card::from_toml(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(card.name, "New Card");
        assert_eq!(card.collector_number.as_deref(), Some("009"));
        assert!(std::fs::read_to_string(&path).unwrap().contains("# art = \"card art/new_card.png\""));
        assert_eq!(next_collector_number(dir.path()), "010");
        let renamed = rename_card_file(&path, "Fire Drake").unwrap();
        assert!(renamed.ends_with("card/fire_drake.toml"));
        assert!(!path.exists());
        atomic_write(&path, "name = \"B\"").unwrap();
        assert!(rename_card_file(&path, "fire_drake.toml").is_err());
    }

    #[test]
    fn sets_a_field_in_place() {
        let text = "# A card\nname = \"A\"\ncollector_number = 7\nrules_text = \"\"\"\ncollector_number = 1\"\"\"\n";
        assert_eq!(
            set_string_field(text, "collector_number", "003"),
            "# A card\nname = \"A\"\ncollector_number = \"003\"\nrules_text = \"\"\"\ncollector_number = 1\"\"\"\n"
        );
        let text = "name = \"A\"\n\n[ai]\nnote = \"x\"\n";
        assert_eq!(
            set_string_field(text, "collector_number", "1"),
            "name = \"A\"\ncollector_number = \"1\"\n\n[ai]\nnote = \"x\"\n"
        );
    }

    #[test]
    fn set_meta_keeps_unknown_fields() {
        let text = "name = \"Alpha\"\ncode = \"LEA\"\nrelease = 1993\n";
        let set = SetMeta::from_toml(text).unwrap();
        assert_eq!(set.extra["release"].as_integer(), Some(1993));
        assert_eq!(set.to_toml(), text);
    }

    #[test]
    fn set_meta_reads_the_art_style() {
        let text = "name = \"Alpha\"\ncode = \"LEA\"\nart_style = \"Watercolor\"\nrelease = 1993\n";
        let set = SetMeta::from_toml(text).unwrap();
        assert_eq!(set.art_style, "Watercolor");
        assert_eq!(set.to_toml(), text);
    }

    #[test]
    fn set_meta_reads_targets_and_archetypes() {
        let text = "name = \"A\"\n\n[targets]\nsize = 60\nmood = \"grim\"\n\n[[archetypes]]\npair = \"WU\"\nname = \"Fliers\"\n";
        let set = SetMeta::from_toml(text).unwrap();
        let targets = set.targets.as_ref().unwrap();
        assert_eq!(targets.size, Some(60));
        assert_eq!(targets.extra["mood"].as_str(), Some("grim"));
        assert_eq!(set.archetypes[0].name, "Fliers");
        assert_eq!(SetMeta::from_toml(&set.to_toml()).unwrap(), set);
    }
}

#[cfg(test)]
#[path = "project_write_tests.rs"]
mod write_tests;
