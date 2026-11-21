//! Card images at print size, drawn by `card_render` (the same drawing
//! the app shows) without a window: 744 × 1039, about 300 dpi, to
//! `<set>/export/images/<card>.png` (`card::cockatrice::image_path`).
//! These are blocking; the app runs them on a background thread.

use std::path::{Path, PathBuf};

use card::{Card, cockatrice};

/// Renders every card of the set at `root` to `export/images/` and
/// rewrites the Cockatrice database so it points at them. Returns the
/// images written.
pub fn render_set(root: &Path) -> anyhow::Result<Vec<PathBuf>> {
    let (cards, errors) = cockatrice::load_cards(root);
    for (path, err) in &errors {
        eprintln!("render: skipped {}: {err}", path.display());
    }
    let written = render_cards(root, &cards)?;
    cockatrice::export(root, None)?;
    Ok(written)
}

/// Renders `cards` of the set at `root` to `export/images/`, a few at a
/// time on as many threads, and returns the images written.
pub fn render_cards(root: &Path, cards: &[Card]) -> anyhow::Result<Vec<PathBuf>> {
    let set = card::project::load_set(root)?;
    let opts = card_render::RenderOptions::default();
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let chunk = cards.len().div_ceil(threads).max(1);
    let results: Vec<anyhow::Result<PathBuf>> = std::thread::scope(|scope| {
        let handles: Vec<_> = cards
            .chunks(chunk)
            .map(|cards| {
                let (set, opts) = (&set, &opts);
                scope.spawn(move || {
                    cards
                        .iter()
                        .map(|card| {
                            let path = cockatrice::image_path(root, card);
                            let image = card_render::render(card, set, root, opts)?;
                            if let Some(dir) = path.parent() {
                                std::fs::create_dir_all(dir)?;
                            }
                            image.save(&path)?;
                            eprintln!("render: wrote {}", path.display());
                            Ok(path)
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|handle| handle.join().expect("render thread panicked"))
            .collect()
    });
    results.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::render_set;

    #[test]
    fn renders_the_set_and_links_the_database() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("set.toml"), "name = \"Test\"\ncode = \"TST\"\n").unwrap();
        std::fs::create_dir(root.join("cards")).unwrap();
        std::fs::write(
            root.join("cards/bolt.toml"),
            "name = \"Bolt\"\nmana_cost = \"{R}\"\ntype_line = \"Instant\"\nrules_text = \"Deal 3.\"\n",
        )
        .unwrap();
        let written = render_set(root).unwrap();
        assert_eq!(written.len(), 1);
        let image = image::open(&written[0]).unwrap();
        assert_eq!((image.width(), image.height()), (744, 1039));
        let xml = std::fs::read_to_string(root.join("export/TST.xml")).unwrap();
        assert!(xml.contains("picurl=\"file://"), "{xml}");
    }
}
