//! The changes a person settles when the same file changed on both sides
//! ([`MergeState`], kept in `<set>/.mtg/sync/merge.json` until they are
//! all settled, so "Resolve later" survives a restart): what kind each is
//! ([`classify`]), how to say it ([`describe`]) and what was chosen
//! ([`Resolution`]).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::merge::{FieldMerge, Side, apply};

/// What changed on each side.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    /// A TOML file both changed, with fields both changed differently.
    Fields,
    /// A text file (or TOML that doesn't parse) both changed.
    Text,
    /// An image (or other binary file) both changed.
    Binary,
    /// I deleted it; they changed it.
    DeletedByMe,
    /// They deleted it; I changed it.
    DeletedByThem,
}

/// What was chosen for a file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Resolution {
    /// My version (for a file I deleted: deleted).
    Mine,
    /// Theirs (for a file they deleted: deleted).
    Theirs,
    /// An image: mine stays, theirs is saved as the next art version.
    KeepBoth,
    /// Keep the file (with the changes the side that kept it made).
    Restore,
    /// Delete the file.
    Delete,
    /// This text: the fields chosen, an accepted AI merge or an edit.
    Merged(String),
}

/// One file to settle.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FileConflict {
    /// Relative to the set, with `/`.
    pub path: String,
    /// The blob ids of the three versions (none: no such file there).
    pub base: Option<String>,
    pub mine: Option<String>,
    pub theirs: Option<String>,
    pub kind: Kind,
    /// Who made their side's change ("Anna").
    #[serde(default)]
    pub who: String,
    /// For [`Kind::Fields`]: the side chosen for each conflicting field,
    /// by its path (`rules_text`, `faces[1].name`).
    #[serde(default)]
    pub fields: BTreeMap<String, Side>,
    pub resolution: Option<Resolution>,
    /// A merged text set aside with the choices ([`MergeState::load`]): the
    /// person's work, offered back on the Resolve page, never applied by
    /// itself. Not written when there is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft: Option<String>,
}

impl FileConflict {
    /// Whether it is settled: a resolution, or (for fields) every
    /// conflicting field chosen, given the fields' merge.
    pub fn is_resolved(&self, merge: Option<&FieldMerge>) -> bool {
        if self.resolution.is_some() {
            return true;
        }
        match (self.kind, merge) {
            (Kind::Fields, Some(merge)) => {
                merge.conflicts().all(|change| self.fields.contains_key(&change.path.to_string()))
            }
            _ => false,
        }
    }

    /// The merged text from the fields chosen (one-sided changes taken).
    pub fn merged_fields(&self, merge: &FieldMerge, mine: &str, theirs: &str) -> anyhow::Result<String> {
        apply(merge, mine, theirs, |change| self.fields.get(&change.path.to_string()).copied())
    }

    pub fn is_image(&self) -> bool {
        card::art_versions::is_image(Path::new(&self.path))
    }
}

/// The files waiting for a person, and what they merge. While they wait
/// the sync goes on around them ([`crate::engine`]): `HEAD` and GitHub
/// hold their version of each, the files here keep mine (held back from
/// commits, [`card::history::HELD`]) until [`crate::engine::finish`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MergeState {
    /// My commit and theirs, when the first conflict came up.
    pub ours: String,
    pub theirs: String,
    /// The merge's tree as git left it (conflicted files to be replaced).
    pub tree: String,
    /// The merge went ahead with their version of these files (`false`: a
    /// merge saved by an older version, which waited whole).
    #[serde(default)]
    pub held: bool,
    /// When the first of these files came up, in seconds since the Unix
    /// epoch (0: unknown).
    #[serde(default)]
    pub since: u64,
    /// Who made their changes, for the descriptions ("Anna").
    pub their_name: String,
    pub files: Vec<FileConflict>,
    /// Choices the file held that a read set aside, the app not having
    /// written them (another run whose record is gone: the set moved or
    /// renamed, or the record couldn't be kept; or the released app), for
    /// the Resolve page to say so: saved until it has (a sync reading and
    /// saving the state meanwhile keeps it), and not written while false,
    /// so a state without it is as before. The released app ignores it (its
    /// types take unknown fields).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub choices_reset: bool,
    /// The files the person has since put a folder in the place of, found
    /// when the state was read, for the Resolve page to say so
    /// ([`Self::describe_file`]). Never saved.
    #[serde(skip)]
    pub folders_here: std::collections::BTreeSet<String>,
}

pub const STATE_FILE: &str = ".mtg/sync/merge.json";

/// What this process last wrote to each merge state file
/// ([`MergeState::save`]): the SHA-256 of its bytes. Choices in a state
/// only count when they are what the app wrote: in this run, or in an
/// earlier one ([`CHOICES_DIR`]) ([`MergeState::load`]).
static WRITTEN: std::sync::Mutex<BTreeMap<PathBuf, [u8; 32]>> = std::sync::Mutex::new(BTreeMap::new());

/// Where the app keeps what it last wrote to each set's merge state, so
/// choices made before a restart still count: a folder of the app's own
/// beside its settings, which no set folder can supply
/// ([`set_choices_dir`]). Unset: this run's only ([`WRITTEN`]).
static CHOICES_DIR: std::sync::OnceLock<fn() -> Option<PathBuf>> = std::sync::OnceLock::new();

/// Sets where the app keeps what it wrote to merge states
/// ([`CHOICES_DIR`]); the app sets it once, at start.
pub fn set_choices_dir(dir: fn() -> Option<PathBuf>) {
    CHOICES_DIR.set(dir).ok();
}

#[cfg(test)]
thread_local! {
    /// Tests only: [`CHOICES_DIR`] for this thread.
    pub(crate) static TEST_CHOICES_DIR: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// The file holding what the app last wrote to the merge state at
/// `state` (its SHA-256, in hex), named by the state's path, hashed.
fn choices_file(state: &Path) -> Option<PathBuf> {
    #[cfg(test)]
    let dir = TEST_CHOICES_DIR.with(|dir| dir.borrow().clone());
    #[cfg(not(test))]
    let dir = CHOICES_DIR.get().and_then(|dir| dir());
    // verbatim-ok: only hashed, and as earlier versions of the app did.
    let state = state.canonicalize().unwrap_or_else(|_| state.to_path_buf());
    Some(dir?.join(hex(&digest(state.to_string_lossy().as_bytes()))))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Tests only: forgets what this run wrote to the merge state at `state`,
/// as a new run of the app would.
#[cfg(test)]
#[cfg(unix)]
pub(crate) fn forget_this_run(state: &Path) {
    WRITTEN.lock().unwrap_or_else(|e| e.into_inner()).remove(state);
}

fn digest(bytes: &[u8]) -> [u8; 32] {
    use sha2::Digest as _;
    sha2::Sha256::digest(bytes).into()
}

/// Whether `path`, read from a merge state, can name a file of this set:
/// relative, of plain parts only (no `..`, `.`, root or drive), in the set
/// (`card::history::in_set`) and not in the app's own folder. Any
/// character a file's name can hold (a tab, a line end) is one: shown
/// cleaned, never read as anything else. A state is a file in the set's folder, which a
/// ZIP of one can bring: checked when a state is read
/// ([`MergeState::load`]) and again by everything that reads, writes or
/// holds back the path ([`crate::held`], [`MergeState::reconcile_held`]).
pub fn is_set_path(path: &str) -> bool {
    use std::path::Component;
    card::history::in_set(path)
        && !card::app_dir::is_app_path(path)
        && Path::new(path).components().all(|part| matches!(part, Component::Normal(_)))
}

/// Why a set's merge state can't be read ([`MergeState::unreadable`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unreadable {
    /// The disk couldn't read it.
    Disk(String),
    /// It holds a kind of conflict or a choice this version doesn't know:
    /// a newer version of the app wrote it.
    Newer,
    /// Not a merge state (cut short, or damaged).
    Damaged(String),
}

impl std::fmt::Display for Unreadable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Unreadable::Disk(err) | Unreadable::Damaged(err) => f.write_str(err),
            Unreadable::Newer => f.write_str("written by a newer version of the app"),
        }
    }
}

/// `text` with its first letter a capital.
fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// Whether `text` is a git object id (SHA-1 or SHA-256, in hex).
fn is_oid(text: &str) -> bool {
    matches!(text.len(), 40 | 64) && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

impl MergeState {
    pub fn path(root: &Path) -> PathBuf {
        root.join(STATE_FILE)
    }

    /// The set's unsettled merge, if any, as far as it can be one: an entry
    /// whose path isn't a file of this set ([`is_set_path`]), is a folder
    /// here, names objects that aren't ids, or that isn't in `HEAD`, the
    /// merge's two commits or `HEAD`'s history, is left out; choices (a
    /// resolution, fields chosen) only count in a state this process wrote
    /// itself, so a state file planted in the set's folder (or left by an
    /// earlier run) settles nothing until the person chooses again.
    pub fn load(root: &Path) -> Option<MergeState> {
        let path = Self::path(root);
        let text = std::fs::read(&path).ok()?;
        let mut state: MergeState = serde_json::from_slice(&text).ok()?;
        let oid = |oid: &Option<String>| oid.as_deref().is_none_or(is_oid);
        if ![&state.ours, &state.theirs].iter().all(|rev| rev.is_empty() || is_oid(rev)) {
            return None;
        }
        // A path the person has since made a folder stays: held, and asked
        // about (their file against no file of mine), never dropped for
        // mine to be committed over theirs unasked.
        state.files.retain(|file| is_set_path(&file.path) && oid(&file.base) && oid(&file.mine) && oid(&file.theirs));
        state.keep_in_repository(root);
        state.folders_here = state
            .files
            .iter()
            .filter(|file| crate::held::folder_at(root, &file.path))
            .map(|file| file.path.clone())
            .collect();
        let sum = digest(&text);
        let written = WRITTEN.lock().unwrap_or_else(|e| e.into_inner()).get(&path) == Some(&sum)
            || choices_file(&path)
                .and_then(|file| std::fs::read_to_string(file).ok())
                .is_some_and(|kept| kept.trim() == hex(&sum));
        if !written {
            for file in &mut state.files {
                state.choices_reset |= file.resolution.is_some() || !file.fields.is_empty();
                // A merged text (written by hand, or an accepted AI merge)
                // is kept as a draft to offer back, not lost with the choice.
                if let Some(Resolution::Merged(text)) = file.resolution.take() {
                    file.draft = Some(text);
                }
                file.fields.clear();
            }
        }
        (!state.files.is_empty()).then_some(state)
    }

    /// Leaves out the files neither `HEAD`, the merge's two commits nor
    /// `HEAD`'s history have (`git cat-file --batch-check`, then `git
    /// rev-list`); as they are when git can't say.
    fn keep_in_repository(&mut self, root: &Path) {
        let repo = crate::git::Repo::new(root);
        let mut revs: Vec<&str> =
            ["HEAD", self.ours.as_str(), self.theirs.as_str()].into_iter().filter(|rev| !rev.is_empty()).collect();
        revs.dedup();
        // Each commit's files, read with `-z`: a name holding a tab or a
        // line end is read as it is.
        let mut names = std::collections::BTreeSet::new();
        for rev in revs {
            match repo.git(&["ls-tree", "-r", "-z", "--name-only", rev]) {
                Ok(out) => names.extend(out.split('\0').filter(|name| !name.is_empty()).map(String::from)),
                Err(_) if rev == "HEAD" => return,
                Err(_) => {}
            }
        }
        // A folder in those commits (`card`) is no file of the merge.
        let folder =
            |path: &str| names.iter().any(|name| name.strip_prefix(path).is_some_and(|rest| rest.starts_with('/')));
        self.files.retain(|file| {
            names.contains(&file.path)
                || (!folder(&file.path)
                    && repo
                        .git(&["rev-list", "-1", "HEAD", "--", &format!(":(literal){}", file.path)])
                        .is_ok_and(|out| !out.trim().is_empty()))
        });
    }

    /// Why the set's merge state is there but can't be read (an I/O error,
    /// or not a state this version of the app reads: another version wrote
    /// it, or it was cut short); `None` when there is none, or it reads.
    /// What it held stays held ([`Self::reconcile_held`]), and nothing is
    /// brought in over it (`crate::engine::integrate`).
    pub fn unreadable(root: &Path) -> Option<Unreadable> {
        match std::fs::read(Self::path(root)) {
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
            Err(err) => Some(Unreadable::Disk(err.to_string())),
            Ok(bytes) => serde_json::from_slice::<MergeState>(&bytes).err().map(|err| {
                // Every state a past release wrote reads (no version kept,
                // unknown fields taken, new ones defaulted): a kind or a
                // choice this version doesn't know is a newer one's.
                if err.to_string().contains("unknown variant") {
                    Unreadable::Newer
                } else {
                    Unreadable::Damaged(err.to_string())
                }
            }),
        }
    }

    /// What to tell the person when the set's merge state can't be read
    /// (`why`): what that stops, the files it holds back here, and what
    /// they can do: read it with the version that wrote it, or drop it,
    /// saying what dropping does, and where the file is for one who
    /// doesn't use Terminal.
    pub fn unreadable_message(root: &Path, why: &Unreadable) -> String {
        let held = card::history::held(root);
        let files = match held.as_slice() {
            [] => String::new(),
            [one] => format!(" ({})", crate::app_dir::clean(one, crate::app_dir::NOTED_CHARS)),
            [first, rest @ ..] => {
                format!(" ({} and {} more)", crate::app_dir::clean(first, crate::app_dir::NOTED_CHARS), rest.len())
            }
        };
        let cause = match why {
            Unreadable::Newer => {
                "a newer version of the app wrote them: sync with that version, which reads them".into()
            }
            Unreadable::Disk(err) => {
                format!("the file holding them couldn't be read ({err}): check the disk, then sync again")
            }
            Unreadable::Damaged(err) => format!("the file holding them is damaged ({err})"),
        };
        let file = Self::path(root);
        format!(
            "The changes waiting to be settled in this set can't be read, so nothing was brought in from GitHub, and \
             the files they hold stay as they are here{files}. {}. To drop them instead, delete {} (in \
             Finder, ⇧⌘. shows hidden folders such as .mtg): your version of each of these files will then replace \
             GitHub's at the next sync",
            capitalized(&cause),
            file.display()
        )
    }

    pub fn save(&self, root: &Path) -> anyhow::Result<()> {
        let path = Self::path(root);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_string_pretty(self)?;
        card::app_dir::write_replacing(&path, text.as_bytes())?;
        let sum = digest(text.as_bytes());
        // Kept beside the app's settings too, for the next run; logged,
        // never failing (the choices then wait for this run only).
        if let Some(file) = choices_file(&path) {
            let kept = file
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|_| card::app_dir::write_replacing(&file, hex(&sum).as_bytes()));
            if let Err(err) = kept {
                eprintln!("mtg-ai-set-creator: couldn't keep the choices made in {}: {err}", root.display());
            }
        }
        WRITTEN.lock().unwrap_or_else(|e| e.into_inner()).insert(path, sum);
        let held: Vec<String> = self
            .files
            .iter()
            .filter(|file| self.held && is_set_path(&file.path))
            .map(|file| file.path.clone())
            .collect();
        let held = card::history::held_text(&held);
        card::project::atomic_write(&root.join(card::history::HELD), &held)?;
        Ok(())
    }

    /// Makes `.mtg/sync/held` ([`card::history::HELD`], written as
    /// `card::history::held_text` writes it) say what the saved
    /// state holds back, and nothing else: a list with no merge waiting
    /// (planted in a set's folder, a ZIP of one, or left behind) would
    /// keep the files it names out of every commit and of the "↑" count,
    /// with no conflict shown. Run by each sync before it commits.
    pub fn reconcile_held(root: &Path) -> anyhow::Result<()> {
        // A state that can't be read holds back what it held: as it is.
        if let Some(why) = Self::unreadable(root) {
            eprintln!("mtg-ai-set-creator: {} can't be read ({why}): what it holds back stays held", STATE_FILE);
            return Ok(());
        }
        let want: String = match Self::load(root) {
            Some(state) if state.held => {
                let paths: Vec<String> =
                    state.files.iter().filter(|file| is_set_path(&file.path)).map(|file| file.path.clone()).collect();
                card::history::held_text(&paths)
            }
            _ => String::new(),
        };
        let path = root.join(card::history::HELD);
        let Ok(meta) = path.symlink_metadata() else {
            return if want.is_empty() { Ok(()) } else { Ok(card::project::atomic_write(&path, &want)?) };
        };
        if want.is_empty() {
            if meta.is_dir() { std::fs::remove_dir_all(&path)? } else { std::fs::remove_file(&path)? }
        } else if !meta.is_file() || std::fs::read_to_string(&path).ok().as_deref() != Some(want.as_str()) {
            if meta.is_dir() {
                std::fs::remove_dir_all(&path)?;
            }
            card::project::atomic_write(&path, &want)?;
        }
        Ok(())
    }

    pub fn clear(root: &Path) -> anyhow::Result<()> {
        // And the record of the choices the app wrote, beside its settings:
        // nothing waits any more.
        if let Some(kept) = choices_file(&Self::path(root)) {
            std::fs::remove_file(kept).ok();
        }
        for path in [Self::path(root), root.join(card::history::HELD)] {
            match std::fs::remove_file(path) {
                Err(err) if err.kind() != std::io::ErrorKind::NotFound => return Err(err.into()),
                _ => {}
            }
        }
        Ok(())
    }

    /// How long the oldest file has waited, in seconds (0: unknown).
    pub fn waited(&self, now: u64) -> u64 {
        if self.since == 0 { 0 } else { now.saturating_sub(self.since) }
    }

    pub fn file_mut(&mut self, path: &str) -> Option<&mut FileConflict> {
        self.files.iter_mut().find(|file| file.path == path)
    }
}

/// How a file both sides touched merges.
#[derive(Clone, Debug, PartialEq)]
pub enum Classified {
    /// By itself: these bytes (`None`: deleted).
    Auto(Option<Vec<u8>>),
    /// A person decides.
    Ask(Kind),
}

/// Whether `bytes` look like text.
pub fn is_text(bytes: &[u8]) -> bool {
    !bytes.contains(&0) && std::str::from_utf8(bytes).is_ok()
}

fn is_toml(path: &str) -> bool {
    path.to_lowercase().ends_with(".toml")
}

/// Whether every field both sides changed differently is a card's
/// `collector_number`: the app renumbers the set after the merge
/// (`card::numbering`), so mine stands in until then and nobody is asked.
fn only_numbers_differ(path: &str, merge: &FieldMerge) -> bool {
    card::project::is_card_file(Path::new(path))
        && merge.conflicts().all(|change| change.path.to_string() == "collector_number")
}

/// Sorts a file both sides touched: the same on both, a TOML file whose
/// fields merge by themselves (a card whose collector numbers alone
/// differ counts: [`only_numbers_differ`]), or one a person must decide.
pub fn classify(path: &str, base: Option<&[u8]>, mine: Option<&[u8]>, theirs: Option<&[u8]>) -> Classified {
    match (mine, theirs) {
        (None, None) => Classified::Auto(None),
        (None, Some(theirs)) if Some(theirs) == base => Classified::Auto(None),
        (Some(mine), None) if Some(mine) == base => Classified::Auto(None),
        (None, Some(_)) => Classified::Ask(Kind::DeletedByMe),
        (Some(_), None) => Classified::Ask(Kind::DeletedByThem),
        (Some(mine), Some(theirs)) if mine == theirs => Classified::Auto(Some(mine.to_vec())),
        (Some(mine), Some(theirs)) => {
            let base_text = base.filter(|base| is_text(base)).map(|base| String::from_utf8_lossy(base).into_owned());
            if !is_text(mine) || !is_text(theirs) || base.is_some() && base_text.is_none() {
                return Classified::Ask(Kind::Binary);
            }
            let (mine, theirs) = (String::from_utf8_lossy(mine), String::from_utf8_lossy(theirs));
            if !is_toml(path) {
                return Classified::Ask(Kind::Text);
            }
            match FieldMerge::new(base_text.as_deref(), &mine, &theirs) {
                Ok(merge) if !merge.has_conflicts() || only_numbers_differ(path, &merge) => {
                    match apply(&merge, &mine, &theirs, |_| None) {
                        Ok(merged) => Classified::Auto(Some(merged.into_bytes())),
                        Err(_) => Classified::Ask(Kind::Text),
                    }
                }
                Ok(_) => Classified::Ask(Kind::Fields),
                Err(_) => Classified::Ask(Kind::Text),
            }
        }
    }
}

/// "a", "a and b", "a, b and c".
pub fn and_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// The file's name for people: a card's or set's `name`, else its file
/// name.
pub fn title(path: &str, texts: &[Option<&str>]) -> String {
    if is_toml(path) {
        for text in texts.iter().flatten() {
            if let Ok(table) = toml::from_str::<toml::Table>(text)
                && let Some(name) = table.get("name").and_then(|name| name.as_str())
                && !name.trim().is_empty()
            {
                return name.trim().to_string();
            }
        }
    }
    Path::new(path).file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| path.into())
}

/// A sentence on what each side did: "Serra Angel: you changed the rules
/// text, Anna changed the flavor text and the rules text".
impl MergeState {
    /// [`describe`] for `file` of this state, saying what is true of one the
    /// person has since put a folder in the place of ([`Self::folders_here`]):
    /// not that they deleted it, and what each choice then does.
    pub fn describe_file(
        &self,
        file: &FileConflict,
        base: Option<&str>,
        mine: Option<&str>,
        theirs: Option<&str>,
        them: &str,
    ) -> String {
        if file.kind == Kind::DeletedByMe && self.folders_here.contains(&file.path) {
            return format!(
                "{}: you put a folder in its place, {them} changed it. “Keep It Deleted” keeps your folder, which then \
                 goes up to GitHub with the rest; to restore their file instead, move your folder out of the set's \
                 folder first",
                title(&file.path, &[mine, theirs, base])
            );
        }
        describe(file, base, mine, theirs, them)
    }
}

pub fn describe(
    file: &FileConflict,
    base: Option<&str>,
    mine: Option<&str>,
    theirs: Option<&str>,
    them: &str,
) -> String {
    let title = title(&file.path, &[mine, theirs, base]);
    let fields = |side: Side| -> Option<Vec<String>> {
        let merge = FieldMerge::new(base, mine?, theirs?).ok()?;
        let mut labels: Vec<String> =
            merge
                .changed_by(side)
                .map(|change| change.path.label())
                .map(|label| {
                    if label.starts_with("the ") || label.starts_with("face ") { label } else { format!("the {label}") }
                })
                .collect();
        labels.dedup();
        (!labels.is_empty()).then_some(labels)
    };
    let changed = |side: Side, who: &str| match fields(side) {
        Some(labels) => format!("{who} changed {}", and_list(&labels)),
        None => format!("{who} changed it"),
    };
    let what = match file.kind {
        Kind::Fields => format!("{}, {}", changed(Side::Mine, "you"), changed(Side::Theirs, them)),
        Kind::Text => format!("you and {them} both changed it"),
        Kind::Binary if file.is_image() => format!("you and {them} both changed this image"),
        Kind::Binary => format!("you and {them} both changed this file"),
        Kind::DeletedByMe => format!("you deleted it, {them} changed it"),
        Kind::DeletedByThem => format!("{them} deleted it, you changed it"),
    };
    format!("{title}: {what}")
}

/// Where "Keep both" saves their image, by the art-version rule: the
/// version after the highest `path`'s base has among `existing` (paths
/// relative to the set: both sides' files and the disk's), at least `-2`,
/// in their file's format: `card art/serra_angel.png` with `-2` and `-3`
/// there is `card art/serra_angel-4.png`.
pub fn keep_both_path(path: &str, existing: &[String]) -> String {
    let parts = |path: &str| {
        let file = Path::new(path);
        let folder = file.parent().map(|dir| dir.to_string_lossy().into_owned()).unwrap_or_default();
        let stem = file.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
        let (base, number) = card::art_versions::split_version(&stem);
        (folder, card::art_match::normalize(base), number)
    };
    let (folder, base, number) = parts(path);
    let highest = existing
        .iter()
        .map(|other| parts(other))
        .filter(|(other_folder, other_base, _)| *other_folder == folder && *other_base == base)
        .map(|(_, _, number)| number)
        .chain([number])
        .max()
        .unwrap_or(1);
    let ext = Path::new(path).extension().map(|ext| ext.to_string_lossy().into_owned()).unwrap_or_else(|| "png".into());
    card::art_versions::numbered_path(path, highest + 1, &ext)
}

#[cfg(test)]
#[path = "conflict_tests.rs"]
mod tests;
