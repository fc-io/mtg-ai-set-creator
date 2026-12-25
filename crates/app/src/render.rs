//! Card images at print size, drawn by `card_render` (the same drawing
//! the app shows) without a window: 744 × 1039, about 300 dpi, to
//! `<set>/export/images/<card>.png` (`card::cockatrice::ImagePaths`),
//! with the art the card shows; its other printed art versions
//! (`printed_art`) go beside it as `<card>-<version>.png`.
//! A render the app's disk cache has (`card_image::store`, under the same
//! key at the same size) is read from there instead of drawn again: about
//! 1 ms instead of 10–100 ms a card, and the same pixels.
//! These are blocking; the app runs them on a background thread.

use std::path::{Path, PathBuf};

use card::{Card, cockatrice};

/// Renders every card of the set at `root` to `export/images/` and
/// rewrites the Cockatrice database so it points at them. Returns the
/// images written. `cache`: the disk cache's folder
/// ([`crate::card_image::store::disk_dir`]) to read renders from.
pub fn render_set(root: &Path, cache: Option<&Path>) -> anyhow::Result<Vec<PathBuf>> {
    let (cards, errors) = cockatrice::load_cards(root);
    for (path, err) in &errors {
        eprintln!("render: skipped {}: {err}", path.display());
    }
    let written = render_cards(root, &cards, &cockatrice::ImagePaths::new(root, &cards), cache)?;
    cockatrice::export(root, None)?;
    Ok(written)
}

/// Renders `cards` of the set at `root` to `export/images/`, several at
/// once ([`card_render::parallel`]), and returns the images written (each
/// card's main image first). `paths` names the images, made from the
/// whole set so a back named like another image gets a name of its own.
/// A render `cache` has is read from there; it's never written to.
pub fn render_cards(
    root: &Path,
    cards: &[Card],
    paths: &cockatrice::ImagePaths,
    cache: Option<&Path>,
) -> anyhow::Result<Vec<PathBuf>> {
    let set = card::project::load_set(root)?;
    let opts = card_render::RenderOptions::default();
    let art = card::art_match::ArtFolders::new(root);
    let images: Vec<(&Card, PathBuf, Option<String>, usize)> = cards
        .iter()
        .flat_map(|card| images_of(paths, &art, card).into_iter().map(move |(path, art, face)| (card, path, art, face)))
        .collect();
    let results = card_render::parallel::map(&images, card_render::parallel::threads(), |(card, path, art, face)| {
        let opts = card_render::RenderOptions { art_override: art.clone(), face: *face, ..opts.clone() };
        let cached = cache.and_then(|dir| {
            let key = card_render::cache_key(card, &set, root, &opts);
            crate::card_image::store::load_disk(dir, &key, opts.size())
        });
        let image = match cached {
            Some(image) => image,
            None => card_render::render(card, &set, root, &opts)?,
        };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        image.save(path)?;
        eprintln!("render: wrote {}", path.display());
        Ok(path.clone())
    });
    results.into_iter().collect()
}

/// The images exported for `card`: its main image with the art it shows,
/// a double-faced card's back as `<back face>.png` (where the Cockatrice
/// database's back side points), then `<card>-<version>.png` for each
/// other printed art version; with the side each is of. `art` is the
/// set's art folders, read once for the whole export.
fn images_of(
    paths: &cockatrice::ImagePaths,
    art: &card::art_match::ArtFolders,
    card: &Card,
) -> Vec<(PathBuf, Option<String>, usize)> {
    use card::art_versions;
    let main = paths.side(card, 0);
    let mut images = vec![(main.clone(), None, 0)];
    for face in 1..card.sides() {
        if card.face(face).is_some() {
            images.push((paths.side(card, face), None, face));
        }
    }
    let primary = art_versions::primary_art_in(art, card);
    let versions = art_versions::card_versions_in(art, card);
    for printed in art_versions::printed_art_of(art, card, &versions) {
        if Some(&printed) == primary.as_ref() {
            continue;
        }
        let Some(version) = versions.iter().find(|v| v.path == printed) else { continue };
        let stem = main.file_stem().unwrap_or_default().to_string_lossy();
        images.push((main.with_file_name(format!("{stem}-{}.png", version.number)), Some(printed), 0));
    }
    images
}

#[cfg(test)]
mod tests {
    use super::render_set;

    /// A set of a plain card with two printed art versions and a
    /// transform card, for the export tests.
    fn set_with_versions_and_a_back(root: &std::path::Path) {
        std::fs::write(root.join("set.toml"), "name = \"Test\"\ncode = \"TST\"\n").unwrap();
        std::fs::create_dir_all(root.join("card")).unwrap();
        std::fs::create_dir_all(root.join("card art")).unwrap();
        std::fs::write(
            root.join("card/bolt.toml"),
            "name = \"Bolt\"\nmana_cost = \"{R}\"\ntype_line = \"Instant\"\nrules_text = \"Deal 3.\"\nprinted_art = [1, 2]\n",
        )
        .unwrap();
        for (file, shade) in [("Bolt.png", 40), ("Bolt-2.png", 200)] {
            image::RgbImage::from_pixel(16, 12, image::Rgb([shade, 30, 90]))
                .save(root.join("card art").join(file))
                .unwrap();
        }
        std::fs::write(
            root.join("card/delver.toml"),
            "name = \"Delver\"\nlayout = \"transform\"\nmana_cost = \"{U}\"\ntype_line = \"Creature\"\n\n\
             [[faces]]\nname = \"Aberration\"\ntype_line = \"Creature\"\nrules_text = \"Flying.\"\n",
        )
        .unwrap();
    }

    /// What each exported image should be: the card (by name) drawn with
    /// that image's art and face, by file name.
    fn expected_renders() -> Vec<(&'static str, &'static str, card_render::RenderOptions)> {
        let opts = |art: Option<&str>, face| card_render::RenderOptions {
            art_override: art.map(str::to_string),
            face,
            ..Default::default()
        };
        vec![
            ("bolt.png", "Bolt", opts(None, 0)),
            ("bolt-2.png", "Bolt", opts(Some("card art/Bolt-2.png"), 0)),
            ("delver.png", "Delver", opts(None, 0)),
            ("aberration.png", "Delver", opts(None, 1)),
        ]
    }

    /// A render the disk cache has under an image's key is what's
    /// exported (a stand-in here, to tell it apart); one of another size
    /// isn't, and the export writes nothing to the cache.
    #[test]
    fn renders_in_the_disk_cache_are_exported_as_they_are() {
        let dir = tempfile::tempdir().unwrap();
        let (root, cache) = (dir.path().join("set"), dir.path().join("cache"));
        std::fs::create_dir_all(&root).unwrap();
        set_with_versions_and_a_back(&root);
        let set = card::project::load_set(&root).unwrap();
        let cards = card::cockatrice::load_cards(&root).0;
        let expected = expected_renders();
        let key = |ix: usize| {
            let (_, name, opts) = &expected[ix];
            let card = cards.iter().find(|card| card.name == *name).unwrap();
            card_render::cache_key(card, &set, &root, opts)
        };
        let stand_in = image::RgbaImage::from_pixel(744, 1039, image::Rgba([1, 2, 3, 255]));
        // The other art version and the back: cached; the main image: the
        // wrong size.
        crate::card_image::store::save_disk(&cache, &key(1), &stand_in).unwrap();
        crate::card_image::store::save_disk(&cache, &key(3), &stand_in).unwrap();
        crate::card_image::store::save_disk(&cache, &key(0), &image::RgbaImage::new(10, 14)).unwrap();
        let files = || std::fs::read_dir(&cache).unwrap().count();
        assert_eq!(files(), 3);

        render_set(&root, Some(&cache)).unwrap();
        for (ix, (file, name, opts)) in expected.iter().enumerate() {
            let exported = image::open(root.join("export/images").join(file)).unwrap().into_rgba8();
            if ix == 1 || ix == 3 {
                assert!(exported == stand_in, "{file}: from the cache");
            } else {
                let card = cards.iter().find(|card| card.name == *name).unwrap();
                assert!(exported == card_render::render(card, &set, &root, opts).unwrap(), "{file}: drawn");
            }
        }
        assert_eq!(files(), 3, "nothing written to the cache");
    }

    /// Every image exported is the card's render, pixel for pixel: the
    /// main image, an other printed art version and a back.
    #[test]
    fn exported_images_are_the_cards_renders() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        set_with_versions_and_a_back(root);
        let written = render_set(root, None).unwrap();
        assert_eq!(written.len(), 4, "{written:?}");
        let set = card::project::load_set(root).unwrap();
        let cards = card::cockatrice::load_cards(root).0;
        for (file, name, opts) in expected_renders() {
            let card = cards.iter().find(|card| card.name == name).unwrap();
            let drawn = card_render::render(card, &set, root, &opts).unwrap();
            let exported = image::open(root.join("export/images").join(file)).unwrap().into_rgba8();
            assert!(exported == drawn, "{file}");
        }
    }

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
        let written = render_set(root, None).unwrap();
        assert_eq!(written.len(), 1);
        let image = image::open(&written[0]).unwrap();
        assert_eq!((image.width(), image.height()), (744, 1039));
        let xml = std::fs::read_to_string(root.join("export/TST.xml")).unwrap();
        assert!(xml.contains("picurl=\"file://"), "{xml}");

        // Other printed versions export beside the main image.
        std::fs::create_dir(root.join("art")).unwrap();
        for file in ["Bolt.png", "Bolt – 2.png", "Bolt-3.png"] {
            image::RgbImage::from_pixel(8, 6, image::Rgb([9, 9, 9])).save(root.join("art").join(file)).unwrap();
        }
        let text = std::fs::read_to_string(root.join("cards/bolt.toml")).unwrap();
        std::fs::write(root.join("cards/bolt.toml"), format!("{text}printed_art = [1, 3]\n")).unwrap();
        let written = render_set(root, None).unwrap();
        let names: Vec<_> = written.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["bolt.png", "bolt-3.png"]);
    }

    /// Two cards that transform into faces of the same name (copies of a
    /// card, or two cards making the same creature) export a back image
    /// each, and the database points each back at its own. They used to
    /// be drawn at once to one `<back>.png`, so which one was left there
    /// was down to the threads.
    #[test]
    fn backs_that_share_a_name_get_an_image_each() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("set.toml"), "name = \"Test\"\ncode = \"TST\"\n").unwrap();
        std::fs::create_dir(root.join("card")).unwrap();
        for (file, front, back_text) in [("delver", "Delver", "Flying."), ("pupil", "Pupil", "Trample.")] {
            std::fs::write(
                root.join(format!("card/{file}.toml")),
                format!(
                    "name = \"{front}\"\nlayout = \"transform\"\nmana_cost = \"{{U}}\"\ntype_line = \"Creature\"\n\n\
                     [[faces]]\nname = \"Insectile Aberration\"\ntype_line = \"Creature\"\nrules_text = \"{back_text}\"\n"
                ),
            )
            .unwrap();
        }
        // A third card whose front has the back's name: it keeps the name.
        std::fs::write(
            root.join("card/aberration.toml"),
            "name = \"Insectile Aberration\"\ntype_line = \"Creature\"\nrules_text = \"Hexproof.\"\n",
        )
        .unwrap();
        let written = render_set(root, None).unwrap();
        assert_eq!(written.len(), 5, "{written:?}");
        let unique: std::collections::BTreeSet<_> = written.iter().collect();
        assert_eq!(unique.len(), written.len(), "every image is a file of its own: {written:?}");
        let names: Vec<_> = written.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert!(names.contains(&"insectile_aberration.png".to_string()), "the front keeps its name: {names:?}");
        let xml = std::fs::read_to_string(root.join("export/TST.xml")).unwrap();
        let urls: std::collections::BTreeSet<String> =
            xml.split("picurl=\"").skip(1).map(|rest| rest.split('"').next().unwrap().to_string()).collect();
        let files: std::collections::BTreeSet<String> = written.iter().map(|p| card::cockatrice::file_url(p)).collect();
        assert_eq!(urls, files, "each entry points at its own image");
    }
}
