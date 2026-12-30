//! The repository's own sample set, `examples/sample-set` of a checkout
//! (`sync::sample::checkout`, `docs/sample-set.md`), is never a set the app
//! opens: its file tree could delete or rename it, its tabs would write in
//! it, Reset Sample Set… could move it, and Play Mode writes drafts and
//! games in its sets. Wherever a set folder comes in (the command line,
//! the set used last, Open Recent and the set switcher, Open Set Folder…,
//! Limited's Add Set…, Play Mode's and the agent's lists of sets), a
//! checkout's sample becomes the app's copy of the Sample Set in the sets
//! folder ([`crate::project::sets_dir`]): the one there, else one made
//! from the checkout ([`copy_for`]). The window opening it says so
//! ([`notice`]). Lists show the copy once in its place
//! ([`crate::recent::RecentSets::load`], [`fold_play_sets`]).
//!
//! The guard is where a set opens (`Workspace::open_project`, which every
//! way in goes through, and `open_claimed` behind it), so deleting,
//! renaming, archiving or resetting in the app only ever meets the copy.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use anyhow::Context as _;
use sync::sample::checkout;

/// What opening `root` opens: `root` itself, or, when it is a checkout's
/// sample (or a folder in or around one), the app's copy and what to say.
pub fn redirect(root: &Path) -> anyhow::Result<(PathBuf, Option<String>)> {
    let Some(sample) = checkout::sample_of(root) else { return Ok((root.to_path_buf(), None)) };
    let copy = copy_for(&sample)?;
    // Never round again (a sets folder inside the sample).
    anyhow::ensure!(checkout::sample_of(&copy).is_none(), "{} is in the repository's sample set", copy.display());
    let told = notice(&copy);
    Ok((copy, Some(told)))
}

/// The app's copy of the Sample Set in the sets folder: the one there,
/// else one made there from the checkout's sample at `sample`. One at a
/// time, so two windows (or tests) never both make one.
pub fn copy_for(sample: &Path) -> anyhow::Result<PathBuf> {
    static MAKING: Mutex<()> = Mutex::new(());
    let _one = MAKING.lock().unwrap_or_else(PoisonError::into_inner);
    // The workspace opens the resolved folder. Use that same spelling
    // for the notice and recent sets, even under a Windows 8.3 alias.
    let copy = copy_in(&crate::project::sets_dir(), sample)?;
    Ok(card::platform::canonical_or_same(&copy))
}

/// [`copy_for`] with `sets` as the sets folder.
fn copy_in(sets: &Path, sample: &Path) -> anyhow::Result<PathBuf> {
    match sync::sample::local_copy(sets) {
        Some(copy) => Ok(copy),
        None => checkout::copy(sample, sets).context("Couldn't copy the repository's sample set"),
    }
}

/// What the status bar says as the copy at `copy` opens for a checkout's
/// sample: its path last, which a long one may run past the bar's end.
pub fn notice(copy: &Path) -> String {
    format!(
        "Opened your copy of the Sample Set, not the repository's examples/sample-set: {}",
        crate::set_dialog::tilde(copy)
    )
}

/// Points the sets Play Mode knows in a checkout's sample at the app's
/// copy, which Play Mode then writes its drafts and games in
/// ([`card::play::Library::fold_sets_into`]): one entry for the Sample
/// Set, the copy's own if it has one. Said on stderr when it can't (no
/// copy, and the checkout's sample is gone).
pub fn fold_play_sets(library: &card::play::Library) {
    let (sets, _) = library.sets();
    let Some(sample) = sets.list().iter().map(|set| set.path.clone()).find(|path| checkout::is_checkout_sample(path))
    else {
        return;
    };
    let folded = copy_for(&sample).and_then(|copy| {
        let message = "Use the Sample Set's copy, not the repository's examples/sample-set";
        library.fold_sets_into(&checkout::is_checkout_sample, &copy, message)
    });
    if let Err(err) = folded {
        eprintln!("mtg-ai-set-creator: Play Mode still lists the repository's sample set: {err:#}");
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::path::{Path, PathBuf};

    use super::*;

    fn write(root: &Path, rel: &str, text: &str) {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// A checkout of this repository in `dir` (as far as telling one goes),
    /// with its sample set; the sample's folder.
    pub(crate) fn fake_checkout(dir: &Path) -> PathBuf {
        let repo = dir.join("checkout");
        write(&repo, "crates/app/Cargo.toml", "[package]\nname = \"app\"\n\n[[bin]]\nname = \"mtg-ai-set-creator\"\n");
        let sample = repo.join("examples/sample-set");
        write(&sample, "set.toml", "name = \"Sample Set\"\ncode = \"SMP\"\n");
        write(&sample, "card/bear.toml", "name = \"Bear\"\n");
        write(&sample, "export/cards.xml", "<x/>");
        card::platform::canonical_or_same(&sample)
    }

    #[test]
    fn the_copy_is_made_once_and_then_reused() {
        let dir = tempfile::tempdir().unwrap();
        let sample = fake_checkout(dir.path());
        write(&sample, ".mtg/session.toml", "tabs = []\n");
        let sets = dir.path().join("MTG Sets");
        let copy = copy_in(&sets, &sample).unwrap();
        assert_eq!(copy, sets.join("Sample Set"));
        assert!(copy.join("card/bear.toml").is_file());
        assert!(!copy.join("export").exists() && !copy.join(".mtg/session.toml").exists(), "only what a release holds");
        // An edit in the copy stays: the next open finds it, not a new copy.
        write(&copy, "card/bear.toml", "name = \"Edited Bear\"\n");
        assert_eq!(copy_in(&sets, &sample).unwrap(), copy);
        assert_eq!(std::fs::read_to_string(copy.join("card/bear.toml")).unwrap(), "name = \"Edited Bear\"\n");
        assert!(!sets.join("Sample Set 2").exists());
        // The checkout's sample is as it was.
        assert_eq!(std::fs::read_to_string(sample.join("card/bear.toml")).unwrap(), "name = \"Bear\"\n");
    }

    #[test]
    fn a_downloaded_copy_is_opened_rather_than_a_new_one() {
        let dir = tempfile::tempdir().unwrap();
        let sample = fake_checkout(dir.path());
        let sets = dir.path().join("MTG Sets");
        let downloaded = sets.join("Sample Set");
        write(&downloaded, "set.toml", "name = \"Sample Set\"\ncode = \"SMP\"\n");
        write(&downloaded, ".mtg/sample.json", "");
        let manifest = sync::sample::Manifest {
            set_code: "SMP".into(),
            set_name: "Sample Set".into(),
            version: 4,
            files: 1,
            size: 1,
            sha256: "x".into(),
            content_sha256: "y".into(),
        };
        sync::sample::mark(&downloaded, &manifest).unwrap();
        assert_eq!(copy_in(&sets, &sample).unwrap(), downloaded);
        assert_eq!(sync::sample::marked(&downloaded).unwrap().version, 4);
    }

    #[test]
    fn an_explicit_path_to_a_checkouts_sample_opens_the_copy() {
        let dir = tempfile::tempdir().unwrap();
        let sample = fake_checkout(dir.path());
        // Unit tests' sets folder is their own (`project::sets_dir`).
        for asked in [sample.clone(), sample.join("card"), sample.parent().unwrap().to_path_buf()] {
            let (opened, told) = redirect(&asked).unwrap();
            assert_eq!(opened, crate::project::sample_copy().unwrap(), "{asked:?}");
            assert!(told.unwrap().contains(&crate::set_dialog::tilde(&opened)));
        }
        // Any other folder opens as it is, a set called sample-set too.
        let other = dir.path().join("mine/examples/sample-set");
        write(&other, "set.toml", "name = \"Mine\"\n");
        assert_eq!(redirect(&other).unwrap(), (other.clone(), None));
    }
}
