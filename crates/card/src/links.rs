//! Links in a set that lead out of its folder, and the rule for writing
//! through them.
//!
//! A set can bring links (a ZIP unpacked as it is, a folder copied):
//! `card art` leading to a folder elsewhere on the disk. Everything the
//! app writes, makes, renames, moves or deletes in a set passes [`check`]
//! (from [`crate::project::atomic_write_with`], and from this module's
//! [`create_dir_all`], [`rename`], [`remove_file`], [`remove_dir`] and
//! [`remove_dir_all`] in place of `std::fs`'s): when its real place is
//! outside the set's folder, reached through a link inside the set, it
//! happens only once the person allowed that link on this computer
//! ([`allow`]). A person's linked art library keeps working after one
//! Allow; a set that arrives with links nobody here allowed can't make the
//! app write or delete anything outside its folder.
//!
//! The same allowance gates what is *taken* from there ([`may_take`]):
//! content that would leave the computer (the agent's requests, an art
//! request's reference images) or be copied into the set or an export
//! (New Art Version, Override Part, the MSE export's art) never comes
//! through a link out of the set nobody allowed. Drawing is left as it
//! is: an image behind a link is drawn on the card, where the person sees
//! it, and exported images and print sheets are drawings.
//!
//! - **The set's folder** is the folder the app opened ([`opened`]: a
//!   window, Play Mode, the command line) that the path is in, whatever
//!   its `set.toml` is: missing, a folder, a link to nothing. Only a path
//!   in no opened folder (library code called from a tool or a test)
//!   falls back to the innermost folder above it with a `set.toml`,
//!   counted by its being there at all, not by its being a file; one
//!   beyond a link below a set already found doesn't count. Folders are compared by
//!   their real place: a set opened through a link (`~/Sets` on another
//!   disk) is the set itself, not outside it; on a Unix disk by the
//!   folder's identity, so letter case doesn't matter, on Windows by the
//!   resolved path in any case.
//! - **What counts** is each folder on the way from the set's folder to
//!   the path, looked at as it is (`lstat`): the first link whose real
//!   target is outside the set's folder is the one the write goes through.
//!   A link to a place inside the set doesn't matter. A link that leads
//!   nowhere yet counts by where it would lead. The path itself, when it
//!   is a link, is replaced, renamed or removed as a link, never followed,
//!   so it isn't one on the way.
//! - **Allowances** ([`Allowed`]) come from the app's own settings, never
//!   from the set, whose author controls every file in it: nothing a set
//!   holds can allow a link. Each names the set's real folder, the link's
//!   path in it and its real target, so a link pointed elsewhere, or the
//!   set moved, asks again.
//! - **Cost**: what was found about a folder (inside its set, or reached
//!   through which link) is remembered for [`CACHE_LIFE`], so a save after
//!   the first in a folder is one lookup. Never an answer about a folder
//!   in no set, or one not there yet. [`forget`] drops what the watcher
//!   saw change at a link, everything in a set when it opens ([`opened`])
//!   and when the watcher lost track; past that, an answer is at most
//!   [`CACHE_LIFE`] old.
//!
//! The agent's own tools keep refusing any file whose real path leaves
//! the set, allowed or not (`crates/app/src/agent/tools`).

use std::collections::HashMap;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::{LazyLock, Mutex, RwLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// A link the person allowed on this computer: what the app's settings
/// keep (`[[allowed_link]]`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Allowed {
    /// The set's folder, real.
    pub set: PathBuf,
    /// The link, relative to the set's folder, with `/`.
    pub link: String,
    /// Where it leads, real (as it reads, made absolute, when that isn't
    /// there yet).
    pub target: PathBuf,
    /// The set's folder itself ([`identity`]): another set unpacked at
    /// the same path is another set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set_id: Option<String>,
    /// The target itself when it is a folder, likewise: another folder at
    /// the same path (a disk mounted under the same name) is another
    /// target. Not a file's: every save replaces the file, the app's and
    /// other programs' alike (a new file renamed over the old, a new
    /// inode), and the allowance would go with the first save. (Kept until
    /// [`Allowed::holder_id`] was, an allowance holds a file's own here.)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_id: Option<String>,
    /// The folder holding the target ([`identity`]), a file's or a
    /// folder's: another folder at that path is another target. For a link
    /// to a file this is what holds it to its place; for a folder it is
    /// kept too, so an allowance kept before it was is told apart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holder_id: Option<String>,
}

/// What is at `path` (links followed), itself: `<device>:<inode>` on
/// Unix, and on macOS `:<volume UUID>` after them when its volume has one;
/// none elsewhere, or when it isn't there. On Windows the same would be the
/// volume serial number and file index (`GetFileInformationByHandle`),
/// which stable Rust doesn't give yet.
///
/// A disk's device number changes when it is mounted again (16777245 one
/// day, 16777247 the next), its volume UUID doesn't: two identities are of
/// the same thing when their inodes are the same and their volumes' UUIDs
/// are, or, when either has none (an allowance kept before UUIDs were, a
/// volume without one), their devices are ([`same_thing`]).
pub fn identity(path: &Path) -> Option<String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        let meta = std::fs::metadata(path).ok()?;
        let id = format!("{}:{}", meta.dev(), meta.ino());
        #[cfg(target_os = "macos")]
        if let Some(volume) = volume_uuid(path) {
            return Some(format!("{id}:{volume}"));
        }
        Some(id)
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        None
    }
}

/// Whether the identities `kept` (an allowance's) and `now` (what is there
/// now) are of the same thing ([`identity`]).
pub fn same_thing(kept: &str, now: &str) -> bool {
    let ((kept_device, kept_inode, kept_volume), (device, inode, volume)) = (id_parts(kept), id_parts(now));
    kept_inode.is_some()
        && kept_inode == inode
        && match (kept_volume, volume) {
            (Some(kept_volume), Some(volume)) => kept_volume == volume,
            _ => kept_device == device,
        }
}

/// The UUID of the volume `path` is on (that of the volume mounted where
/// `statfs` says), as `getattrlist` gives it; none when it has none.
#[cfg(target_os = "macos")]
fn volume_uuid(path: &Path) -> Option<String> {
    use std::os::unix::ffi::OsStrExt as _;
    let path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    // SAFETY: `statfs` fills the zeroed struct, given a NUL-ended path.
    let mut fs: libc::statfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statfs(path.as_ptr(), &mut fs) } != 0 {
        return None;
    }
    let mut list: libc::attrlist = unsafe { std::mem::zeroed() };
    list.bitmapcount = libc::ATTR_BIT_MAP_COUNT;
    list.volattr = libc::ATTR_VOL_INFO | libc::ATTR_VOL_UUID;
    // What `getattrlist` returns: its length, then the UUID.
    #[repr(C, packed(4))]
    struct Answer {
        length: u32,
        uuid: [u8; 16],
    }
    let mut answer = Answer { length: 0, uuid: [0; 16] };
    // SAFETY: the mount point is NUL-ended (`statfs` ends it), the list
    // asks for the UUID alone, and the answer has room for it and its
    // length, as told.
    let done = unsafe {
        libc::getattrlist(
            fs.f_mntonname.as_ptr(),
            (&raw mut list).cast(),
            (&raw mut answer).cast(),
            std::mem::size_of::<Answer>(),
            0,
        )
    };
    let uuid = answer.uuid;
    let length = answer.length;
    (done == 0 && length as usize >= std::mem::size_of::<Answer>() && uuid != [0; 16])
        .then(|| uuid.iter().map(|byte| format!("{byte:02X}")).collect())
}

/// Whether two identities, either maybe unknown, are of the same thing
/// ([`same_thing`]); two unknown ones are (no identity on this system).
fn same_id(kept: &Option<String>, now: &Option<String>) -> bool {
    match (kept, now) {
        (Some(kept), Some(now)) => same_thing(kept, now),
        (kept, now) => kept == now,
    }
}

/// The parts of an identity: device, inode, volume UUID.
fn id_parts(id: &str) -> (Option<&str>, Option<&str>, Option<&str>) {
    let mut parts = id.splitn(3, ':');
    (parts.next(), parts.next(), parts.next())
}

/// Whether two identities are on the same volume: by their volumes' UUIDs
/// when both have one, else by their devices.
fn same_volume(a: &str, b: &str) -> bool {
    let ((a_device, _, a_volume), (b_device, _, b_volume)) = (id_parts(a), id_parts(b));
    match (a_volume, b_volume) {
        (Some(a), Some(b)) => a == b,
        _ => a_device.is_some() && a_device == b_device,
    }
}

/// Whether either identity lacks its volume's UUID, so a disk mounted again
/// (a new device number) looks like another.
fn remount_unknown(a: &Option<String>, b: &Option<String>) -> bool {
    [a, b].into_iter().flatten().any(|id| id_parts(id).2.is_none())
}

impl Allowed {
    /// Whether this allowance, as kept, is for `now` (a link as found
    /// now): the same set, link and target path, the same set folder, and
    /// what it leads to the same ([`Allowed::same_target`]), mounted again
    /// or not ([`same_thing`]).
    pub fn matches(&self, now: &Allowed) -> bool {
        self.same_paths(now) && same_id(&self.set_id, &now.set_id) && self.same_target(now)
    }

    /// Whether what `now` leads to is what this allowance was for: a folder
    /// allowed is the same folder, in the same folder; a file allowed is a
    /// file still, in the same folder, whatever file (a save replaces it).
    /// An allowance kept before the folder holding its target was (no
    /// [`Allowed::holder_id`]): a folder's is the same folder, a file's
    /// (whose own identity it kept, which the file's first save changed) a
    /// file on the same disk.
    fn same_target(&self, now: &Allowed) -> bool {
        let now_folder = now.target_id.is_some();
        match (&self.holder_id, now_folder) {
            (None, true) => same_id(&self.target_id, &now.target_id),
            (None, false) => match (&self.target_id, &now.holder_id) {
                (Some(kept), Some(holder)) => same_volume(kept, holder),
                (Some(_), None) => false,
                (None, _) => true,
            },
            (Some(_), true) => {
                self.target_id.is_some()
                    && same_id(&self.target_id, &now.target_id)
                    && same_id(&self.holder_id, &now.holder_id)
            }
            (Some(_), false) => self.target_id.is_none() && same_id(&self.holder_id, &now.holder_id),
        }
    }

    /// Why this allowance, kept for the same set and link, isn't for `now`,
    /// in words for the bar: only what is so.
    fn changed_for(&self, now: &Allowed) -> Option<String> {
        if self.target != now.target {
            return Some(format!("allowed before, when it led to {}", shown(&self.target.to_string_lossy())));
        }
        let mounted = |a: &Option<String>, b: &Option<String>| match remount_unknown(a, b) {
            true => ", or its disk was mounted again",
            false => "",
        };
        if !same_id(&self.set_id, &now.set_id) {
            return Some(format!(
                "allowed before, but this set's folder isn't the one it was allowed in: another folder at its \
                 path{}",
                mounted(&self.set_id, &now.set_id)
            ));
        }
        let now_folder = now.target_id.is_some();
        let gone = "allowed before, but the folder holding it isn't there now".to_string();
        match (&self.holder_id, now_folder) {
            (Some(_), true) if self.target_id.is_none() => {
                Some("allowed before, when a file was there; a folder is there now".into())
            }
            (Some(_), false) if self.target_id.is_some() => {
                Some("allowed before, when a folder was there; a file is there now".into())
            }
            (_, true) if !same_id(&self.target_id, &now.target_id) => Some(format!(
                "allowed before, but the folder it leads to isn't the one allowed then: another folder by that \
                 name{}",
                mounted(&self.target_id, &now.target_id)
            )),
            (Some(_), _) if now.holder_id.is_none() => Some(gone),
            (Some(_), _) if !same_id(&self.holder_id, &now.holder_id) => Some(format!(
                "allowed before, but the folder holding it isn't the one allowed then: another folder by that \
                 name{}",
                mounted(&self.holder_id, &now.holder_id)
            )),
            (None, false) if now.holder_id.is_none() => Some(gone),
            (None, false) => Some("allowed before, but what it leads to is on another disk than then".into()),
            _ => None,
        }
    }

    /// Whether this is an allowance for the same set, link and target as
    /// `other`, whatever their folders: allowing one replaces the other.
    pub fn same_paths(&self, other: &Allowed) -> bool {
        self.set == other.set && self.link == other.link && self.target == other.target
    }
}

/// For a link not allowed now: how the allowance kept for it (the same set
/// and link) stopped matching, in words for the bar, if there is one.
pub fn allowed_before(now: &Allowed) -> Option<String> {
    let allowed = ALLOWED.read().unwrap_or_else(|e| e.into_inner());
    if allowed.iter().any(|kept| kept.matches(now)) {
        return None;
    }
    let kept = allowed.iter().filter(|kept| kept.set == now.set && kept.link == now.link);
    kept.max_by_key(|kept| kept.target == now.target)?.changed_for(now)
}

/// A link in a set that leads out of its folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutsideLink {
    /// The set's folder, as the path named it.
    pub root: PathBuf,
    /// The set's real folder, the link and its real target: what allowing
    /// it keeps.
    pub key: Allowed,
}

impl OutsideLink {
    /// Whether the person allowed it on this computer.
    pub fn is_allowed(&self) -> bool {
        is_allowed(&self.key)
    }

    /// Why nothing was written, sent or copied through it, for the
    /// person.
    pub fn refusal(&self) -> String {
        format!(
            "“{}” in this set is a link to {}, outside the set: until it's allowed on this computer, nothing is \
             saved there, and nothing in it is sent or copied. Allow it in the bar about the set's links at the \
             bottom of the set's window",
            shown(&self.key.link),
            shown(&self.key.target.to_string_lossy())
        )
    }

    /// Its row in the bar about the set's links: where it really leads
    /// first, then the link, each written out safely ([`shown`]), so a
    /// name the set's author chose can't pose as another target; and, when
    /// it was allowed before, what changed since ([`allowed_before`]).
    pub fn row(&self) -> String {
        let row = format!("{}  ← “{}” in this set", shown(&self.key.target.to_string_lossy()), shown(&self.key.link));
        match allowed_before(&self.key) {
            None => row,
            Some(changed) => format!("{row} ({changed})"),
        }
    }
}

static ALLOWED: RwLock<Vec<Allowed>> = RwLock::new(Vec::new());

/// The links writes were refused through ([`check`]), each with the
/// refusal's number, newest last; the last [`REFUSED_KEPT`].
static REFUSED: Mutex<Vec<(u64, OutsideLink)>> = Mutex::new(Vec::new());
static REFUSAL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
const REFUSED_KEPT: usize = 256;

/// For the set whose real folder is `real_root`: the number of the last
/// write refused in it (0: none), and the links writes in it were refused
/// through, once each. A bar put away shows again when the number moves,
/// and lists those links, a link the bar's look over the set didn't reach
/// too.
pub fn refused_in(real_root: &Path) -> (u64, Vec<OutsideLink>) {
    let refused = REFUSED.lock().unwrap_or_else(|e| e.into_inner());
    let mut last = 0;
    let mut links: Vec<OutsideLink> = Vec::new();
    for (n, link) in refused.iter().filter(|(_, link)| link.key.set.starts_with(real_root)) {
        last = last.max(*n);
        if !links.iter().any(|seen| seen.key == link.key) {
            links.push(link.clone());
        }
    }
    (last, links)
}

/// What was found about each folder, by the path that named it, and
/// when: never about one in no set, nor one not there yet ([`resolve`]).
static FOUND: LazyLock<Mutex<HashMap<PathBuf, (Instant, Way)>>> = LazyLock::new(Default::default);

/// How many answers [`FOUND`] holds before the old ones are swept out:
/// twice what the last sweep left, at least 4096. A burst of lookups (a
/// pool read of many sets) sweeps now and then, not on every lookup.
static SWEEP_AT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(4096);

/// How a folder of a set is reached ([`resolve`]).
#[derive(Clone, Debug)]
enum Way {
    /// Inside the set, or in no set.
    Inside,
    /// Through a link out of the set.
    Through(OutsideLink),
    /// With `..` past a link or out of the set's folder: the app writes or
    /// takes no such path.
    Climbs(PathBuf),
}

/// How long what was found about a folder is kept ([`FOUND`]). Looking
/// again costs about 20 µs a save.
pub const CACHE_LIFE: Duration = if cfg!(test) { Duration::from_millis(200) } else { Duration::from_secs(2) };

/// The set folders the app opened ([`opened`]), as named and real.
static OPENED: RwLock<Vec<(PathBuf, PathBuf)>> = RwLock::new(Vec::new());

/// The app opened the set at `root` (a window, Play Mode, the command
/// line): a path in it is the set's whatever its `set.toml` is, and what
/// was found about its folders before is forgotten.
pub fn opened(root: &Path) {
    let real = crate::platform::canonical_or_same(root);
    crate::magic_set::managed::remember(&real);
    {
        let mut opened = OPENED.write().unwrap_or_else(|e| e.into_inner());
        if !opened.iter().any(|(given, was)| given == root && *was == real) {
            opened.push((root.to_path_buf(), real.clone()));
        }
    }
    forget(root);
    forget(&real);
}

/// Sets the links allowed on this computer, as the app's settings list
/// them (at start, and when the settings change).
pub fn set_allowed(list: Vec<Allowed>) {
    *ALLOWED.write().unwrap_or_else(|e| e.into_inner()) = list;
}

/// Allows `link` (the app keeps it in its settings too), in place of an
/// allowance for the same set, link and target kept before.
pub fn allow(link: Allowed) {
    let mut allowed = ALLOWED.write().unwrap_or_else(|e| e.into_inner());
    allowed.retain(|kept| !kept.same_paths(&link));
    allowed.push(link);
}

/// The links allowed on this computer.
pub fn allowed() -> Vec<Allowed> {
    ALLOWED.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Whether `link` is allowed on this computer.
pub fn is_allowed(link: &Allowed) -> bool {
    ALLOWED.read().unwrap_or_else(|e| e.into_inner()).iter().any(|kept| kept.matches(link))
}

/// Forgets what was found about the folders at and under `path` (a link
/// made, removed or pointed elsewhere there).
pub fn forget(path: &Path) {
    FOUND.lock().unwrap_or_else(|e| e.into_inner()).retain(|dir, _| !dir.starts_with(path));
    LOOKS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain(|root, _| !root.starts_with(path) && !path.starts_with(root));
}

/// The last look over each set ([`outside_links`]), by its folder as named.
static LOOKS: LazyLock<Mutex<HashMap<PathBuf, Vec<OutsideLink>>>> = LazyLock::new(Default::default);

/// The set at `root`'s links out of it as its last look found them (the
/// bar's), else looked for now: for naming what a request left out
/// without looking over the whole set for each. [`forget`] and
/// [`opened`] drop it, so a link the watcher saw come is in the next.
pub fn known_outside_links(root: &Path) -> Vec<OutsideLink> {
    if let Some(found) = LOOKS.lock().unwrap_or_else(|e| e.into_inner()).get(root) {
        return found.clone();
    }
    outside_links(root)
}

/// The link out of its set that writing, renaming or removing `path`
/// would go through, if any: a link on the way to it, not `path` itself.
pub fn leaving(path: &Path) -> Option<OutsideLink> {
    folder_leaving(path.parent()?)
}

/// The link out of its set that the folder `dir` is reached through
/// (`dir` itself included), if any.
pub fn folder_leaving(dir: &Path) -> Option<OutsideLink> {
    match way(dir) {
        Way::Through(link) => Some(link),
        _ => None,
    }
}

/// How the folder `dir` is reached, kept [`CACHE_LIFE`] ([`FOUND`]).
fn way(dir: &Path) -> Way {
    if let Some((at, found)) = FOUND.lock().unwrap_or_else(|e| e.into_inner()).get(dir)
        && at.elapsed() < CACHE_LIFE
    {
        return found.clone();
    }
    let (found, settled) = resolve(dir);
    if settled {
        use std::sync::atomic::Ordering::Relaxed;
        let mut kept = FOUND.lock().unwrap_or_else(|e| e.into_inner());
        if kept.len() > SWEEP_AT.load(Relaxed) {
            kept.retain(|_, (at, _)| at.elapsed() < CACHE_LIFE);
            SWEEP_AT.store((kept.len() * 2).max(4096), Relaxed);
        }
        kept.insert(dir.to_path_buf(), (Instant::now(), found.clone()));
    }
    found
}

/// The link out of its set, not allowed here, that the content at
/// `path` (a file or folder of the set) is reached through: the file
/// itself a link, or a folder on the way. While there is one, the content
/// isn't taken: not sent off the computer, not copied into the set or an
/// export.
pub fn taking_through(path: &Path) -> Option<OutsideLink> {
    folder_leaving(path).filter(|link| !link.is_allowed())
}

/// Whether the content at `path` may be sent off the computer or copied
/// into the set or an export ([`taking_through`]).
pub fn may_take(path: &Path) -> bool {
    match way(path) {
        Way::Inside => true,
        Way::Through(link) => link.is_allowed(),
        Way::Climbs(_) => false,
    }
}

/// [`may_take`] for the files of a folder listing (a set's card files),
/// each folder looked up once: a file that isn't a link itself, by its
/// listing's type (no `stat`), is reached as its folder is, so it may be
/// taken when its folder may. One that is a link is looked up itself.
#[derive(Debug, Default)]
pub struct Takes {
    folders: HashMap<PathBuf, bool>,
}

impl Takes {
    /// [`may_take`] of `file`; `is_link` is whether the listing says it is
    /// a link.
    pub fn may_take(&mut self, file: &Path, is_link: bool) -> bool {
        let Some(dir) = file.parent().filter(|_| !is_link) else { return may_take(file) };
        if let Some(&ok) = self.folders.get(dir) {
            return ok;
        }
        let ok = may_take(dir);
        self.folders.insert(dir.to_path_buf(), ok);
        ok
    }
}

/// `Ok` unless writing, renaming or removing `path` would go through a
/// link out of its set that isn't allowed, or climbs with `..` past a
/// link or out of the set; then why, as an error.
pub fn check(path: &Path) -> io::Result<()> {
    crate::magic_set::managed::check_write(path)?;
    match path.parent() {
        Some(dir) => refuse(way(dir)),
        None => Ok(()),
    }
}

/// [`check`] for making or using the folder `dir` itself.
pub fn check_folder(dir: &Path) -> io::Result<()> {
    refuse(way(dir))
}

/// The file a save of `path` writes ([`crate::project::atomic_write_with`]),
/// after [`check`]: `None` for `path` itself (a link there replaced), or,
/// when `path` is a link out of the set the person allowed, the file it
/// leads to (written through, the link kept as it is). Refused, said and
/// counted ([`refused_in`]), when `path` is a link out of the set nobody
/// allowed: what a save writes there was read from behind it (the file as
/// the editor or the agent had it), and replacing the link would put that
/// into the set. A link inside the set, or a file in a folder the person
/// allowed, is replaced as before.
pub fn write_target(path: &Path) -> io::Result<Option<PathBuf>> {
    crate::magic_set::managed::check_write(path)?;
    let Some(dir) = path.parent() else { return Ok(None) };
    match way(dir) {
        Way::Inside => {}
        other => return refuse(other).map(|()| None),
    }
    if !path.symlink_metadata().is_ok_and(|meta| meta.is_symlink()) {
        return Ok(None);
    }
    match way(path) {
        Way::Through(link) if link.is_allowed() => Ok(Some(real_target(path))),
        Way::Inside => Ok(None),
        other => refuse(other).map(|()| None),
    }
}

/// `Ok` when what is at `path` may be read into a save elsewhere in the set
/// (a copy, a migration moving it into another file): refused, said and
/// counted, when it is behind a link out of the set nobody allowed.
pub fn check_take(path: &Path) -> io::Result<()> {
    match way(path) {
        Way::Inside => Ok(()),
        other => refuse(other),
    }
}

fn refuse(way: Way) -> io::Result<()> {
    match way {
        Way::Climbs(dir) => Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!(
                "{} climbs with “..” out of the set's folder or back past a link: the app writes no such path",
                shown(&dir.to_string_lossy())
            ),
        )),
        Way::Through(link) if !link.is_allowed() => {
            let why = io::Error::new(io::ErrorKind::PermissionDenied, link.refusal());
            let n = REFUSAL.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            let mut refused = REFUSED.lock().unwrap_or_else(|e| e.into_inner());
            refused.push((n, link));
            let over = refused.len().saturating_sub(REFUSED_KEPT);
            refused.drain(..over);
            Err(why)
        }
        _ => Ok(()),
    }
}

/// [`std::fs::create_dir_all`], after [`check_folder`]; failing because a
/// file is where a folder goes, it says which and what it is
/// ([`in_the_way`]).
pub fn create_dir_all(dir: &Path) -> io::Result<()> {
    if !dir.is_dir() {
        crate::magic_set::managed::check_write(dir)?;
    }
    check_folder(dir)?;
    std::fs::create_dir_all(dir).map_err(|err| explained(dir, err))
}

/// `err`, from making the folder `dir`, with what is in the way said
/// when a file is ([`in_the_way`]).
pub fn explained(dir: &Path, err: io::Error) -> io::Error {
    match in_the_way(dir) {
        Some(why) => io::Error::new(err.kind(), why),
        None => err,
    }
}

/// When a file stands where the folder `dir` (or one on the way to it,
/// in a set) would go, what it is, for the person: in a shared set whose
/// repository holds it as a link, the small text file the app's clones
/// and syncs check out in its place (holding where it points, as the app
/// never makes a link from GitHub), and what to do; else that a file is
/// where a folder is needed.
pub fn in_the_way(dir: &Path) -> Option<String> {
    let file = dir.ancestors().find(|at| std::fs::symlink_metadata(at).is_ok_and(|meta| meta.is_file()))?;
    let (root, _) = set_of(file.parent()?)?;
    let rel = crate::paths::try_rel(&root, file)?;
    let link = root.join(".git").exists().then(|| {
        let out =
            crate::git::command().current_dir(&root).args(["ls-files", "-s", "-z", "--"]).arg(&rel).output().ok()?;
        String::from_utf8_lossy(&out.stdout).starts_with("120000 ").then_some(())
    });
    if link.flatten().is_none() {
        return Some(format!("“{rel}” is a file where a folder is needed"));
    }
    // Where it points, as the sync shows it: cut, control characters out.
    let mut head = Vec::new();
    std::io::Read::read_to_end(&mut std::io::Read::take(std::fs::File::open(file).ok()?, 4096), &mut head).ok()?;
    let (rel, target) = (shown(&rel), shown(String::from_utf8_lossy(&head).trim_end()));
    Some(format!(
        "“{rel}” here is a small text file holding where a link in this set's repository points ({target}), as the \
         app never makes a link from GitHub, so nothing can be saved in it. To use one here, put a link of your own \
         in its place (a folder put there stays on this computer and isn't uploaded)"
    ))
}

/// [`std::fs::rename`], after [`check`] of both ends: moving a file out of
/// a folder outside the set deletes it there, moving one in writes there.
pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    check(from)?;
    check(to)?;
    std::fs::rename(from, to)
}

/// [`std::fs::remove_file`], after [`check`].
pub fn remove_file(path: &Path) -> io::Result<()> {
    check(path)?;
    std::fs::remove_file(path)
}

/// [`std::fs::remove_dir`], after [`check`].
pub fn remove_dir(path: &Path) -> io::Result<()> {
    check(path)?;
    std::fs::remove_dir(path)
}

/// [`std::fs::remove_dir_all`], after [`check`] (which never follows a
/// link in the folder: those are removed as links).
pub fn remove_dir_all(path: &Path) -> io::Result<()> {
    check(path)?;
    std::fs::remove_dir_all(path)
}

/// How deep [`outside_links`] looks, and how many entries at most.
const SCAN_DEPTH: usize = 8;
const SCAN_ENTRIES: usize = 50_000;

/// The links in the set at `root` that lead out of its folder, in path
/// order: what to ask the person about. Its own folders only (not `.git`
/// or `.mtg`, never into a link), at most [`SCAN_DEPTH`] deep and
/// [`SCAN_ENTRIES`] entries looked at; off the UI thread.
pub fn outside_links(root: &Path) -> Vec<OutsideLink> {
    let Ok(real_root) = crate::platform::canonical(root) else { return Vec::new() };
    let mut found = Vec::new();
    let mut seen = 0;
    let mut stack = vec![(root.to_path_buf(), 0)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            seen += 1;
            if seen > SCAN_ENTRIES {
                break;
            }
            let name = entry.file_name();
            if depth == 0 && (name == ".git" || name == crate::history::APP_DIR) {
                continue;
            }
            let Ok(kind) = entry.file_type() else { continue };
            let path = entry.path();
            if kind.is_symlink() {
                let target = real_target(&path);
                if !within(&target, &real_root) {
                    let key = key_of(&path, &real_root, &crate::paths::rel(root, &path), target);
                    found.push(OutsideLink { root: root.to_path_buf(), key });
                }
            } else if kind.is_dir() && depth < SCAN_DEPTH {
                stack.push((path, depth + 1));
            }
        }
    }
    found.sort_by(|a, b| a.key.link.cmp(&b.key.link));
    LOOKS.lock().unwrap_or_else(|e| e.into_inner()).insert(root.to_path_buf(), found.clone());
    found
}

/// The set `dir` is in, as `dir` names its folder, and its real folder:
/// the innermost folder the app opened that holds it ([`opened`]), else
/// the innermost folder above it with a `set.toml` ([`fallback_root`]).
/// Either way the same folder the bar looks over for the set, so the
/// allowance it keeps is the one a write is checked against.
fn set_of(dir: &Path) -> Option<(PathBuf, PathBuf)> {
    let opened = OPENED.read().unwrap_or_else(|e| e.into_inner()).clone();
    let registered = opened
        .iter()
        .filter_map(|(given, real)| match () {
            () if dir.starts_with(given) => Some((given.clone(), real.clone())),
            () if dir.starts_with(real) => Some((real.clone(), real.clone())),
            () => None,
        })
        .max_by_key(|(prefix, _)| prefix.components().count());
    if registered.is_some() {
        return registered;
    }
    if let Some(registered) = opened_as_spelled(dir, &opened) {
        return Some(registered);
    }
    let root = fallback_root(dir)?;
    let real = crate::platform::canonical(&root).ok()?;
    Some((root, real))
}

/// For a path that spells a folder the app opened otherwise than it was
/// opened (relative, through a link to the set's folder, in another case
/// or Unicode form): the innermost folder at or above `dir` whose real
/// path is one the app opened, as `dir` names it. Going down from the top,
/// as [`fallback_root`] goes: the first link after such a folder ends the
/// search, so a link out of a set into another set the app opened is
/// still a link out of the first.
fn opened_as_spelled(dir: &Path, opened: &[(PathBuf, PathBuf)]) -> Option<(PathBuf, PathBuf)> {
    if opened.is_empty() {
        return None;
    }
    let mut found = None;
    for folder in dir.ancestors().collect::<Vec<_>>().into_iter().rev().filter(|f| !f.as_os_str().is_empty()) {
        if found.is_some() && folder.symlink_metadata().is_ok_and(|meta| meta.is_symlink()) {
            break;
        }
        let Ok(real) = crate::platform::canonical(folder) else { break };
        if let Some((_, real_root)) = opened.iter().find(|(_, opened)| *opened == real) {
            found = Some((folder.to_path_buf(), real_root.clone()));
        }
    }
    found
}

/// For a path in no folder the app opened: the innermost folder at or
/// above `dir` with a `set.toml` there at all (a file, a folder, a link
/// to nothing: a set can't make itself no set by its `set.toml`), as the
/// app's other lookups of a file's set go. Innermost, so a stray
/// `set.toml` higher up (a folder of sets opened by mistake) never makes
/// a link from a set below it into that folder fine. But a `set.toml`
/// beyond a link, below a set already found (another set of the
/// person's, linked into this one), doesn't count: going down from the
/// top, the first link after a set's folder ends the search.
fn fallback_root(dir: &Path) -> Option<PathBuf> {
    let has = |folder: &Path| folder.join(crate::project::SET_FILE).symlink_metadata().is_ok();
    let mut found: Option<&Path> = None;
    for folder in dir.ancestors().collect::<Vec<_>>().into_iter().rev().filter(|f| !f.as_os_str().is_empty()) {
        if found.is_some() && folder.symlink_metadata().is_ok_and(|meta| meta.is_symlink()) {
            break;
        }
        if has(folder) {
            found = Some(folder);
        }
    }
    found.map(Path::to_path_buf)
}

/// How the folder `dir` is reached ([`Way`]), and whether that answer may
/// be kept ([`FOUND`]): not when `dir` is in no set (a `set.toml` may
/// come), nor when a folder on the way isn't there yet (a link may come
/// in its place). A `..` goes back out of the real folder it follows; one
/// back past a link (which the system would follow to where the link
/// leads) or out of the set's folder climbs.
fn resolve(dir: &Path) -> (Way, bool) {
    let Some((root, real_root)) = set_of(dir) else { return (Way::Inside, false) };
    let Ok(rel) = dir.strip_prefix(&root) else { return (Way::Inside, false) };
    let mut at = root.clone();
    let mut parts: Vec<String> = Vec::new();
    let mut past_link = false;
    // Past a folder not there yet the rest is text: what it will be isn't
    // known, so a `..` after it climbs (`new/../../elsewhere`, which a
    // `create_dir_all` would make `new` for and then follow).
    let mut missing = false;
    for part in rel.components() {
        match part {
            Component::Normal(name) => {
                at.push(name);
                parts.push(name.to_string_lossy().into_owned());
            }
            Component::CurDir => continue,
            Component::ParentDir if !past_link && !missing && !parts.is_empty() => {
                at.pop();
                parts.pop();
                continue;
            }
            _ => return (Way::Climbs(dir.to_path_buf()), true),
        }
        if missing {
            continue;
        }
        let Ok(meta) = at.symlink_metadata() else {
            missing = true;
            continue;
        };
        if !meta.is_symlink() {
            continue;
        }
        past_link = true;
        let target = real_target(&at);
        if within(&target, &real_root) {
            continue;
        }
        let key = key_of(&at, &real_root, &parts.join("/"), target);
        return (Way::Through(OutsideLink { root, key }), true);
    }
    (Way::Inside, !missing)
}

/// `text` (a name or path a set's author chose) as the app shows it:
/// control and direction characters (a right-to-left override, a line
/// break) written out as `\u{…}`, so nothing can pose as another name
/// or path, and at most 200 characters.
pub fn shown(text: &str) -> String {
    let mut out = String::new();
    for (n, ch) in text.chars().enumerate() {
        if n == 200 {
            out.push('…');
            break;
        }
        let hidden = ch.is_control()
            || matches!(ch, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
        match hidden {
            true => out.push_str(&format!("\\u{{{:04x}}}", ch as u32)),
            false => out.push(ch),
        }
    }
    out
}

/// The allowance for the link at `link` (`spelled` as the path named it,
/// relative to the set), leading to `target`: its path in the set as the
/// disk has it, so the bar's listing and a write spelling it otherwise (in
/// another case, the other Unicode form, through a link inside the set to
/// its folder) agree: its folder's real path, relative to the set's real
/// folder, and its own name as that folder lists it.
fn key_of(link: &Path, real_root: &Path, spelled: &str, target: PathBuf) -> Allowed {
    let rel = (|| {
        let parent = crate::platform::canonical(link.parent()?).ok()?;
        let folder = parent.strip_prefix(real_root).ok()?;
        let name = disk_name(link)?;
        Some(match folder.as_os_str().is_empty() {
            true => name,
            false => format!("{}/{name}", crate::paths::slashed(folder)),
        })
    })();
    Allowed {
        set: real_root.to_path_buf(),
        link: rel.unwrap_or_else(|| spelled.to_string()),
        set_id: identity(real_root),
        // A file's own identity changes with every save ([`Allowed::target_id`]).
        target_id: std::fs::metadata(&target).is_ok_and(|meta| meta.is_dir()).then(|| identity(&target)).flatten(),
        holder_id: target.parent().and_then(identity),
        target,
    }
}

/// The name of `link` as its folder lists it: the entry that is the same
/// file (by inode, on Unix), whatever the path's case or Unicode form.
fn disk_name(link: &Path) -> Option<String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirEntryExt as _, MetadataExt as _};
        let ino = link.symlink_metadata().ok()?.ino();
        let entries = std::fs::read_dir(link.parent()?).ok()?;
        if let Some(entry) = entries.flatten().find(|entry| entry.ino() == ino) {
            return Some(entry.file_name().to_string_lossy().into_owned());
        }
    }
    Some(link.file_name()?.to_string_lossy().into_owned())
}

/// Where the link `link` leads, real; when that isn't there, as the link
/// reads, made absolute against the link's own (real) folder.
fn real_target(link: &Path) -> PathBuf {
    if let Ok(real) = crate::platform::canonical(link) {
        return real;
    }
    let read = std::fs::read_link(link).unwrap_or_default();
    let base = link.parent().map(crate::platform::canonical_or_same).unwrap_or_default();
    let mut out = if read.is_absolute() { PathBuf::new() } else { base };
    for part in read.components() {
        match part {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Whether `path` (real) is `root` (real) or inside it.
fn within(path: &Path, root: &Path) -> bool {
    path.ancestors().any(|folder| same_folder(folder, root))
}

#[cfg(unix)]
fn same_folder(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    if a == b {
        return true;
    }
    match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(a), Ok(b)) => a.dev() == b.dev() && a.ino() == b.ino(),
        _ => false,
    }
}

#[cfg(not(unix))]
fn same_folder(a: &Path, b: &Path) -> bool {
    a.as_os_str().to_string_lossy().to_lowercase() == b.as_os_str().to_string_lossy().to_lowercase()
}

#[cfg(test)]
#[path = "links_tests.rs"]
mod tests;
