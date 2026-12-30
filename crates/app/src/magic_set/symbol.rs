//! Scryfall's actual icon, not the set's local code or its parent guessed
//! from the name. An automatic download only fills an empty symbol slot.

use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, ensure};
use card::magic_set::scryfall::SetInfo;
use card::set_symbol;

use super::download::{Source, list_sets};

pub(super) fn icon_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://svgs.scryfall.io/sets/") else { return false };
    let (file, version) = rest.split_once('?').unwrap_or((rest, ""));
    file.strip_suffix(".svg").is_some_and(|stem| {
        !stem.is_empty() && stem.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
    }) && version.bytes().all(|c| c.is_ascii_digit())
}

fn fetch(source: &dyn Source, info: &SetInfo) -> Result<String> {
    let url = info.icon_svg_uri.as_deref().context("Scryfall lists no symbol for this set")?;
    ensure!(icon_url(url), "Not a Scryfall set icon");
    card_render::svg_safe::clean_icon(&source.image(url)?)
}

pub(crate) fn for_code(source: &dyn Source, code: &str) -> Result<String> {
    let list = list_sets(source)?;
    let info = list.iter().find(|s| s.code.eq_ignore_ascii_case(code)).context("Scryfall doesn't list that set")?;
    fetch(source, info)
}

fn missing(root: &Path) -> Option<String> {
    let meta = card::project::load_set(root).ok()?;
    if set_symbol::resolved(root, &meta).is_some() {
        return None;
    }
    card::magic_set::scryfall_code(&meta).map(str::to_owned)
}

pub(super) fn install_missing(source: &dyn Source, info: &SetInfo, root: &Path) {
    if info.icon_svg_uri.is_none() || missing(root).as_deref() != Some(&info.code) {
        return;
    }
    if let Ok(svg) = fetch(source, info)
        && missing(root).as_deref() == Some(&info.code)
    {
        // A symbol created while the request was in flight always wins.
        use card::magic_set::managed::{self, Operation};
        managed::maintain(root, Operation::Symbol, || set_symbol::install_default(root, &svg)).ok();
    }
}

/// Older downloads: one set index for the whole library, and none when
/// there is nothing to mend. Retry a failed download on the next open.
pub(crate) fn backfill(source: &dyn Source, roots: &[PathBuf]) {
    let mut needed = roots.iter().filter_map(|root| Some((root, missing(root)?))).peekable();
    if needed.peek().is_none() {
        return;
    }
    let Ok(list) = list_sets(source) else { return };
    for (root, code) in needed {
        if let Some(info) = list.iter().find(|s| s.code == code) {
            install_missing(source, info, root);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::magic_set::{download, tests::Fake};

    const ICON: &str = "https://svgs.scryfall.io/sets/parent.svg?123";

    #[test]
    fn only_a_set_icon_can_be_fetched() {
        assert!(icon_url(ICON));
        for other in [
            "http://svgs.scryfall.io/sets/abc.svg",
            "https://example.com/sets/a.svg",
            "https://svgs.scryfall.io/sets/../a.svg",
            "https://svgs.scryfall.io/sets/a.svg?redirect=other",
        ] {
            assert!(!icon_url(other));
        }
        assert!(card_render::svg_safe::clean_icon(b"<html/>").is_err());
        assert!(
            card_render::svg_safe::clean_icon(
                br#"<svg xmlns="http://www.w3.org/2000/svg"><image href="/etc/hosts"/></svg>"#
            )
            .is_err()
        );
    }

    #[test]
    fn an_import_uses_the_listed_icon_and_only_backfills_when_missing() {
        let dir = tempfile::tempdir().unwrap();
        let mut source = Fake::new(&[("ice", "Ice Age", "expansion", "1995-06-03", &["Opt"])]);
        source.icon(ICON);
        let info = list_sets(&source).unwrap().remove(0);
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><path d="M1 1H9V9Z"/></svg>"#;
        *source.picture.lock().unwrap() = Some(svg.to_vec());
        let root = download::add_text(&source, &info, "ICE2", dir.path(), &Default::default()).unwrap().root;
        let path = root.join(set_symbol::TEMPLATE_SYMBOL);
        assert!(std::fs::read_to_string(&path).unwrap().contains("<path"));
        assert!(source.asked.lock().unwrap().iter().any(|s| s == ICON));
        std::fs::write(&path, "custom").unwrap();
        source.asked.lock().unwrap().clear();
        backfill(&source, std::slice::from_ref(&root));
        assert!(source.asked.lock().unwrap().is_empty());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "custom");
        std::fs::remove_file(&path).unwrap();
        backfill(&source, std::slice::from_ref(&root));
        assert!(path.is_file());
        std::fs::remove_file(&path).unwrap();
        *source.picture.lock().unwrap() = Some(b"not an icon".to_vec());
        backfill(&source, &[root]);
        assert!(!path.exists());
    }
}
