//! The render cache's key: a hash of everything a render depends on.

use std::path::Path;
use std::sync::Mutex;

use card::art_match::ArtFolders;
use card::{Card, SetMeta};

use crate::{RENDERER_VERSION, RenderOptions, Template};

/// `blake3` of the card (as TOML, its `art` resolved as drawn: the
/// options' `art_override`, else its own, else the image matching its
/// name, [`crate::resolved_card`]), the set's metadata, the art,
/// `card_image` and set symbol files (path, size and modification time, so the files
/// aren't read), the set's template (every file in `template/`, the same
/// way, and the built-in default: [`Template::fingerprint`]; per-card part
/// overrides in `template/cards/` with them, and the card's `[parts]` in
/// its TOML), the scale
/// and [`RENDERER_VERSION`].
/// Equal keys mean equal images.
pub fn cache_key(card: &Card, set: &SetMeta, root: &Path, opts: &RenderOptions) -> blake3::Hash {
    cache_key_at(card, set, root, opts, RENDERER_VERSION)
}

/// [`cache_key`] as renderer `version` made it: for a test that a render
/// cached by an older renderer isn't served.
#[doc(hidden)]
pub fn cache_key_at(card: &Card, set: &SetMeta, root: &Path, opts: &RenderOptions, version: u32) -> blake3::Hash {
    // The art folder is read (or its stamp checked) once for every face.
    let folders = ArtFolders::new(root);
    let card = &*crate::resolved_card_in(card, &folders, opts);
    let mut hasher = blake3::Hasher::new();
    let mut field = |bytes: &[u8]| {
        hasher.update(&(bytes.len() as u64).to_le_bytes());
        hasher.update(bytes);
    };
    field(&version.to_le_bytes());
    field(&opts.scale.to_le_bytes());
    field(&(crate::drawn_face(card, opts.face) as u64).to_le_bytes());
    field(Template::for_set(root).fingerprint.as_bytes());
    field(card.to_toml().as_bytes());
    field(set_fingerprint(set).as_bytes());
    // Only the Play renders using this illustration need a new cache entry.
    if let Some(land) = crate::basic_lands::fallback(card, set, opts) {
        field(crate::basic_lands::HASHES[land].as_bytes());
    }
    // A meld card's back drawn from the card holding the melded card.
    let melded = crate::faces::meld_back(card, root, opts.face);
    if let Some(melded) = &melded {
        field(melded.to_toml().as_bytes());
    }
    let symbol = crate::set_symbol::symbol_path(card, set);
    // The other faces' art too: a split card's right half, an MDFC's hint.
    let arts = crate::faces::arts_in(card, &folders, opts.face, opts.art_override.as_deref(), melded.as_ref());
    for path in [&card.art, &card.card_image, &symbol].into_iter().chain(arts.iter().skip(1)).flatten() {
        field(path.as_bytes());
        let stamp = std::fs::metadata(root.join(path)).ok().map(|meta| {
            let modified = meta
                .modified()
                .ok()
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |since| since.as_nanos());
            (meta.len(), modified)
        });
        match stamp {
            Some((len, modified)) => {
                field(&len.to_le_bytes());
                field(&modified.to_le_bytes());
            }
            None => field(b"missing"),
        }
    }
    hasher.finalize()
}

/// The set's part of the key: its metadata, card types, the language's
/// dictionary (the built-in one and the set's `locales/<code>.toml`; the
/// translations are in the card's TOML) and its keywords (in their own
/// files, not in set.toml). The same for every card, so it's kept for the
/// last few sets hashed: comparing a set with an equal one costs a
/// fraction of serializing it again.
fn set_fingerprint(set: &SetMeta) -> blake3::Hash {
    static SEEN: Mutex<Vec<(SetMeta, blake3::Hash)>> = Mutex::new(Vec::new());
    /// A set and its English preview, and a set being edited.
    const KEPT: usize = 4;
    let mut seen = SEEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some((_, hash)) = seen.iter().find(|(seen, _)| seen == set) {
        return *hash;
    }
    let mut hasher = blake3::Hasher::new();
    let mut field = |bytes: &[u8]| {
        hasher.update(&(bytes.len() as u64).to_le_bytes());
        hasher.update(bytes);
    };
    field(set.to_toml().as_bytes());
    field(set.card_types.source().as_bytes());
    field(set.locale.code.as_bytes());
    field(set.locale.fingerprint.as_bytes());
    for keyword in &set.keywords {
        field(keyword.to_toml().as_bytes());
    }
    let hash = hasher.finalize();
    if seen.len() == KEPT {
        seen.remove(0);
    }
    seen.push((set.clone(), hash));
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_changes_with_inputs() {
        let dir = tempfile::tempdir().unwrap();
        let mut card = Card::named("Bolt");
        card.art = Some("bolt.png".into());
        let set = SetMeta::default();
        let opts = RenderOptions::default();
        let key = cache_key(&card, &set, dir.path(), &opts);
        assert_eq!(key, cache_key(&card, &set, dir.path(), &opts));
        std::fs::write(dir.path().join("bolt.png"), b"png").unwrap();
        let with_art = cache_key(&card, &set, dir.path(), &opts);
        assert_ne!(key, with_art);
        card.rules_text = Some("Deal 3.".into());
        assert_ne!(with_art, cache_key(&card, &set, dir.path(), &opts));
        let big = RenderOptions { scale: 2, ..Default::default() };
        assert_ne!(cache_key(&card, &set, dir.path(), &opts), cache_key(&card, &set, dir.path(), &big));
    }

    #[test]
    fn key_follows_the_language_its_dictionary_and_translations() {
        let dir = tempfile::tempdir().unwrap();
        let mut card = Card::named("Bolt");
        let opts = RenderOptions::default();
        let english = SetMeta::default();
        let swedish = SetMeta { language: "sv".into(), locale: card::lang::Locale::built_in("sv"), ..english.clone() };
        let key = |card: &Card, set: &SetMeta| cache_key(card, set, dir.path(), &opts);
        let sv = key(&card, &swedish);
        assert_ne!(key(&card, &english), sv);
        let own = card::lang::Locale::from_texts("sv", Some("[types]\nInstant = \"Snabb\"\n")).unwrap();
        assert_ne!(sv, key(&card, &SetMeta { locale: own, ..swedish.clone() }), "the set's dictionary");
        card.lang.entry("sv".into()).or_default().name = Some("Blixt".into());
        assert_ne!(sv, key(&card, &swedish), "the card's translation");
    }

    #[test]
    fn key_follows_the_art_drawn() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("art")).unwrap();
        let card = Card::named("Lightning Bolt");
        let (set, opts) = (SetMeta::default(), RenderOptions::default());
        let none = cache_key(&card, &set, dir.path(), &opts);
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(dir.path().join("art/Lightning Bolt.png"), b"one").unwrap();
        let matched = cache_key(&card, &set, dir.path(), &opts);
        assert_ne!(none, matched, "an image named after the card is its art");
        std::fs::write(dir.path().join("art/lightning_bolt – 2.png"), b"two").unwrap();
        let other = RenderOptions { art_override: Some("art/lightning_bolt – 2.png".into()), ..opts.clone() };
        assert_ne!(matched, cache_key(&card, &set, dir.path(), &other));
        // Overriding with the art it shows anyway is the same image.
        let same = RenderOptions { art_override: Some("art/Lightning Bolt.png".into()), ..opts.clone() };
        assert_eq!(matched, cache_key(&card, &set, dir.path(), &same));
    }

    #[test]
    fn key_follows_the_sets_keywords_and_metadata_both_ways() {
        let dir = tempfile::tempdir().unwrap();
        let card = Card::named("Bolt");
        let opts = RenderOptions::default();
        let key = |set: &SetMeta| cache_key(&card, set, dir.path(), &opts);
        let keyword = card::keywords::Keyword { name: "Surge".into(), reminder: "Draw.".into(), ..Default::default() };
        let one = SetMeta { keywords: vec![keyword.clone()], ..SetMeta::default() };
        let mut two = one.clone();
        two.keywords[0].reminder = "Draw two.".into();
        let renamed = SetMeta { name: "Other".into(), ..one.clone() };
        let (k1, k2, k3) = (key(&one), key(&two), key(&renamed));
        assert_ne!(k1, k2, "a keyword's reminder");
        assert_ne!(k1, k3, "the set's name");
        assert_ne!(k2, k3);
        // Alternating between sets gives each its own key again.
        for _ in 0..2 {
            assert_eq!((key(&one), key(&two), key(&renamed)), (k1, k2, k3));
        }
    }

    #[test]
    fn art_added_in_a_nested_subfolder_changes_the_key() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("card art/red/old");
        std::fs::create_dir_all(&nested).unwrap();
        let card = Card::named("Lightning Bolt");
        let (set, opts) = (SetMeta::default(), RenderOptions::default());
        let none = cache_key(&card, &set, dir.path(), &opts);
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(nested.join("Lightning Bolt.png"), b"one").unwrap();
        let found = cache_key(&card, &set, dir.path(), &opts);
        assert_ne!(none, found, "art in a nested subfolder is matched");
        assert_eq!(
            crate::resolved_card(&card, dir.path(), &opts).art.as_deref(),
            Some("card art/red/old/Lightning Bolt.png")
        );
    }

    #[test]
    fn editing_a_template_file_changes_the_key() {
        let dir = tempfile::tempdir().unwrap();
        let card = Card::named("Bolt");
        let (set, opts) = (SetMeta::default(), RenderOptions::default());
        let plain = cache_key(&card, &set, dir.path(), &opts);
        let frame = dir.path().join("template/frames/r/frame.png");
        std::fs::create_dir_all(frame.parent().unwrap()).unwrap();
        std::fs::write(&frame, b"one").unwrap();
        crate::invalidate_template(dir.path());
        let with_frame = cache_key(&card, &set, dir.path(), &opts);
        assert_ne!(plain, with_frame);
        std::fs::write(&frame, b"two!").unwrap();
        crate::invalidate_template(dir.path());
        assert_ne!(with_frame, cache_key(&card, &set, dir.path(), &opts));
    }

    #[test]
    fn the_template_set_symbol_changes_the_key() {
        let dir = tempfile::tempdir().unwrap();
        let card = Card::named("Bolt");
        let (set, opts) = (SetMeta::default(), RenderOptions::default());
        let plain = cache_key(&card, &set, dir.path(), &opts);
        let symbol = dir.path().join(card::set_symbol::TEMPLATE_SYMBOL);
        std::fs::create_dir_all(symbol.parent().unwrap()).unwrap();
        std::fs::write(&symbol, b"<svg/>").unwrap();
        crate::invalidate_template(dir.path());
        let with_symbol = cache_key(&card, &set, dir.path(), &opts);
        assert_ne!(plain, with_symbol);
        std::fs::write(&symbol, b"<svg></svg>").unwrap();
        crate::invalidate_template(dir.path());
        assert_ne!(with_symbol, cache_key(&card, &set, dir.path(), &opts));
    }

    #[test]
    fn part_overrides_and_their_versions_change_the_key() {
        let dir = tempfile::tempdir().unwrap();
        let mut card = Card::named("Island");
        let (set, opts) = (SetMeta::default(), RenderOptions::default());
        let plain = cache_key(&card, &set, dir.path(), &opts);
        let part = dir.path().join("template/cards/landsymbol-Island.png");
        std::fs::create_dir_all(part.parent().unwrap()).unwrap();
        std::fs::write(&part, b"one").unwrap();
        crate::invalidate_template(dir.path());
        let with_part = cache_key(&card, &set, dir.path(), &opts);
        assert_ne!(plain, with_part);
        card.parts.insert("landsymbol".into(), 2);
        assert_ne!(with_part, cache_key(&card, &set, dir.path(), &opts));
    }
}
