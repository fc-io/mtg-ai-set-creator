//! Explicit repair after a comparison, never a migration on open.
//! Keep a separate editable set before switching the original's cards.
use anyhow::{Context as _, Result, ensure};
use card::magic_set::{self, managed::rules::Receipt};
use std::path::{Path, PathBuf};

pub(crate) struct Review {
    pub root: PathBuf,
    pub differences: Vec<String>,
    receipt: Receipt,
    cards: Vec<magic_set::Mapped>,
}

pub(crate) fn compare(source: &dyn super::download::Source, root: &Path, code: &str) -> Result<Review> {
    let objects = super::download::fetch_cards(source, code, &Default::default())?;
    ensure!(
        !objects.is_empty() && objects.iter().all(|c| c.set.eq_ignore_ascii_case(code)),
        "Wrong set returned by Scryfall"
    );
    let cards = magic_set::mapped(&objects);
    let receipt = Receipt::downloaded(code, &cards);
    ensure!(
        !cards.is_empty() && receipt.cards.values().all(|s| magic_set::is_id(&s.printing)),
        "Incomplete Scryfall data; nothing changed"
    );
    if let Some(old) = Receipt::load(root) {
        ensure!(
            old.set == receipt.set,
            "Original set identity differs. Keep a custom copy and download the correct set."
        );
    }
    let differences = receipt.differences(root);
    if differences.is_empty() {
        receipt.save(root)?;
    }
    Ok(Review { root: root.into(), differences, receipt, cards })
}

impl Review {
    pub fn repair(&self, parent: &Path, code: &str) -> Result<PathBuf> {
        let root = &self.root;
        let set = card::project::load_set(root)?;
        ensure!(magic_set::scryfall_code(&set) == Some(self.receipt.set.as_str()), "The source changed. Check again.");
        ensure!(
            self.receipt.differences(root) == self.differences,
            "The set changed. Check it again before replacing cards."
        );
        ensure!(!self.differences.is_empty(), "No repair is needed");
        let target = card::folders::cards_dir(root);
        ensure!(target.symlink_metadata()?.is_dir(), "The original card folder must be a regular folder");
        ensure!(!card::platform::canonical_or_same(parent).starts_with(root), "Save the backup outside this set");
        std::fs::create_dir_all(parent)?;
        let name = format!("{} · Before repair", set.name);
        let backup = card::duplicate::folder_for(parent, &name);
        let copy = tempfile::Builder::new().prefix(".backup-").tempdir_in(parent)?;
        card::duplicate::copy_content(root, copy.path())?;
        card::duplicate::rename(copy.path(), &name, Some(code))?;
        let sibling = root.parent().context("No folder for a staged repair")?;
        let stage = tempfile::Builder::new().prefix(".restoring-").tempdir_in(sibling)?;
        let fresh = stage.path().join("card");
        std::fs::create_dir(&fresh)?;
        for mapped in &self.cards {
            card::project::atomic_write(&fresh.join(format!("{}.toml", mapped.file)), &mapped.card.to_toml())?;
        }
        ensure!(self.receipt.differences(stage.path()).is_empty(), "Replacement did not verify; original unchanged");
        ensure!(!backup.exists(), "Backup destination already exists");
        std::fs::rename(copy.path(), &backup)?;
        let old = stage.path().join("old");
        std::fs::rename(&target, &old)?;
        let result =
            std::fs::rename(&fresh, &target).map_err(anyhow::Error::from).and_then(|_| self.receipt.save(root));
        if let Err(err) = result {
            if target.exists() {
                std::fs::rename(&target, &fresh)?;
            }
            if let Err(restore) = std::fs::rename(&old, &target) {
                let kept = stage.keep();
                anyhow::bail!("Repair stopped: {restore}. Previous cards kept at {}", kept.display());
            }
            return Err(err);
        }
        Ok(backup)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::magic_set::{download, tests::Fake};
    #[test]
    fn repair_keeps_changed_cards_in_an_independent_copy() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Fake::new(&[("ice", "Ice Age", "expansion", "1995-06-03", &["Opt", "Bog"])]);
        let info = download::list_sets(&fake).unwrap().remove(0);
        let root = download::add_text(&fake, &info, "ICE", dir.path(), &Default::default()).unwrap().root;
        let file = root.join("card/opt.toml");
        let before = std::fs::read_to_string(&file).unwrap();
        std::fs::write(&file, "name='Changed'").unwrap();
        let review = compare(&fake, &root, "ice").unwrap();
        assert_eq!(review.differences, ["opt"]);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "name='Changed'");
        let backup = review.repair(dir.path(), "ICE2").unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
        assert!(std::fs::read_to_string(backup.join("card/opt.toml")).unwrap().contains("Changed"));
        assert!(!magic_set::managed::is_original(&backup));
        assert!(magic_set::check_shareable(&backup).is_err());
    }
}
