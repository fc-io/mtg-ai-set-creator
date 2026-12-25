//! Smaller edges of pinning and snapshots: read-only sets, changes that
//! keep coming, meld partners, names the disk can't hold, leftovers and
//! oversized card files. Those with permissions are for Unix; the rest
//! run anywhere.
#[cfg(unix)]
use super::tests::shared_set;
use super::tests::{cards, deal, new_set, read, write};
use super::*;
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

fn head(history: &History) -> String {
    history.log(0, 1).unwrap()[0].entry.id.clone()
}

/// Makes `dirs` read-only until dropped.
#[cfg(unix)]
struct ReadOnly(Vec<PathBuf>);

#[cfg(unix)]
impl ReadOnly {
    fn new(dirs: &[PathBuf]) -> ReadOnly {
        for dir in dirs {
            fs::set_permissions(dir, fs::Permissions::from_mode(0o555)).unwrap();
        }
        ReadOnly(dirs.to_vec())
    }
}

#[cfg(unix)]
impl Drop for ReadOnly {
    fn drop(&mut self) {
        for dir in &self.0 {
            let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o755));
        }
    }
}

#[cfg(unix)]
#[test]
fn a_pinned_draft_reads_its_version_in_a_set_it_cant_write() {
    let (dir, history) = shared_set();
    let root = dir.path();
    let d = deal(root, &["bear"]);
    assert!(d.deal.commit.is_some());
    // A clone whose config never got the app's name, its exclude file gone.
    history.git(&["config", "--unset", "user.name"]).unwrap();
    history.git(&["config", "--unset", "user.email"]).unwrap();
    fs::remove_file(root.join(".git/info/exclude")).unwrap();
    let frozen = {
        let _read_only = ReadOnly::new(&[root.join(".git"), root.join(".git/info")]);
        Frozen::for_draft(root, &d)
    };
    assert_eq!(frozen.unpinned_reason(), None);
    assert_eq!(frozen.root(), root);
}

#[test]
fn a_pin_records_changes_a_few_times_at_most_while_they_keep_coming() {
    let (dir, history) = new_set();
    let root = dir.path().to_path_buf();
    let before = history.log(0, 1000).unwrap().len();
    let stop = Arc::new(AtomicBool::new(false));
    let painter = {
        let (root, stop) = (root.clone(), stop.clone());
        std::thread::spawn(move || {
            let start = std::time::Instant::now();
            let mut i = 0;
            while !stop.load(Ordering::Relaxed) && start.elapsed() < Duration::from_secs(2) {
                write(&root, "card art/Bear.png", format!("bear {i}"));
                i += 1;
                std::thread::sleep(Duration::from_millis(2));
            }
        })
    };
    std::thread::sleep(Duration::from_millis(20));
    let pin = pin(&root, &cards(&root, &["bear"]));
    stop.store(true, Ordering::Relaxed);
    painter.join().unwrap();
    let made = history.log(0, 1000).unwrap().len() - before;
    assert!(made <= 4, "{made} commits");
    assert!(pin.commit().is_some());
}

/// Gisela holds the melded card's face, with art of its own; Bruna's
/// back is that face.
fn meld_pair(root: &Path, history: &History) {
    write(
        root,
        "card/gisela.toml",
        "name = \"Gisela\"\nlayout = \"meld\"\nmeld_with = \"Bruna\"\n\n[[faces]]\nname = \"Brisela\"\nart = \"card art/big.png\"\n",
    );
    write(
        root,
        "card/bruna.toml",
        "name = \"Bruna\"\nlayout = \"meld\"\nmeld_with = \"Gisela\"\nmelds_into = \"Brisela\"\n",
    );
    write(root, "card art/big.png", "big");
    history.commit("Add the meld pair").unwrap().unwrap();
}

#[test]
fn a_meld_deal_follows_its_partners_card_file_and_no_other() {
    let (dir, history) = new_set();
    let root = dir.path();
    meld_pair(root, &history);
    write(root, "card/wolf.toml", "name = \"Wolf\"\nrules_text = \"Haste\"\n");
    let d = deal(root, &["bruna"]);
    assert!(history.changed_files().unwrap().contains(&"card/wolf.toml".to_string()), "the wolf isn't the deal's");
    history.commit("Edit card/wolf.toml").unwrap().unwrap();
    assert_eq!(Frozen::for_draft(root, &d).root(), root, "another card's edit isn't the meld's");
    write(
        root,
        "card/gisela.toml",
        "name = \"Gisela\"\nlayout = \"meld\"\nmeld_with = \"Bruna\"\n\n[[faces]]\nname = \"Brisela\"\npower = \"9\"\nart = \"card art/big.png\"\n",
    );
    history.commit("Edit card/gisela.toml").unwrap().unwrap();
    assert_ne!(Frozen::for_draft(root, &d).root(), root, "the partner's is");
}

#[test]
fn a_file_the_disk_cant_hold_is_left_out_of_a_snapshot_rather_than_all_of_it() {
    let (dir, history) = new_set();
    let root = dir.path();
    // A name longer than file systems take, recorded with git's own tools.
    write(root, "blob.tmp", "long");
    let oid = history.git(&["hash-object", "-w", "blob.tmp"]).unwrap().trim().to_string();
    fs::remove_file(root.join("blob.tmp")).unwrap();
    let long = format!("template/{}.png", "a".repeat(300));
    history.git(&["update-index", "--add", "--cacheinfo", &format!("100644,{oid},{long}")]).unwrap();
    history.git(&["commit", "-q", "-m", "Long"]).unwrap();
    let mut d = deal(root, &["bear"]);
    d.deal.commit = Some(head(&history));
    write(root, "card art/Bear.png", "new bear");
    history.commit_files("Paint", &["card art/Bear.png".into()]).unwrap().unwrap();
    let frozen = Frozen::for_draft(root, &d);
    assert_ne!(frozen.root(), root);
    assert_eq!(read(frozen.root(), "card art/Bear.png"), "old bear");
    assert!(
        frozen.unpinned_reason().is_some_and(|note| note.contains("can't be stored")),
        "{:?}",
        frozen.unpinned_reason()
    );
}

#[test]
fn files_a_stopped_write_left_in_a_snapshot_are_cleared() {
    let (dir, history) = new_set();
    let root = dir.path();
    let d = deal(root, &["bear"]);
    let snap = root.join(snapshot::DIR).join(d.deal.commit.as_deref().unwrap());
    // Another process's, from a write that stopped a while ago.
    write(&snap, ".mtg/tmp-1-1", "half a file");
    let then = std::time::SystemTime::now() - Duration::from_secs(10 * 60);
    fs::File::options().write(true).open(snap.join(".mtg/tmp-1-1")).unwrap().set_modified(then).unwrap();
    write(root, "card art/Bear.png", "new bear");
    history.commit_files("Paint", &["card art/Bear.png".into()]).unwrap().unwrap();
    assert_eq!(Frozen::for_draft(root, &d).root(), snap);
    assert!(!snap.join(".mtg/tmp-1-1").exists());
}

#[test]
fn card_files_too_large_to_be_cards_are_left_out_of_an_old_version() {
    let (dir, history) = new_set();
    let root = dir.path();
    write(root, "card/big.toml", format!("name = \"Big\"\nrules_text = \"{}\"\n", "a".repeat(2 << 20)));
    let commit = history.commit("Add a big card").unwrap().unwrap();
    let then = set_cards_at(root, &commit).unwrap();
    assert!(then.contains_key("bear"));
    assert!(!then.contains_key("big"));
}
