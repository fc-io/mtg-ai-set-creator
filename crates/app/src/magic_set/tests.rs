//! Downloading Magic sets from a made-up Scryfall: never the network.
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::Ordering;

use anyhow::{Result, bail};
use card::magic_set::scryfall::SetInfo;

use super::download::{self, Progress, Source, Stopped};
use super::*;

/// A Scryfall with a few sets, that keeps what it was asked.
#[derive(Default)]
pub(crate) struct Fake {
    /// The JSON of each card, with its set's code.
    cards: Vec<(String, serde_json::Value)>,
    sets: Vec<serde_json::Value>,
    pub asked: Mutex<Vec<String>>,
    /// Fails: `Some("…")`, what it says.
    pub down: Mutex<Option<&'static str>>,
    /// Stops this once so many images were given.
    pub stop_after: Mutex<Option<(usize, std::sync::Arc<Progress>)>>,
    /// The list of sets kept from before, and when.
    pub kept: Mutex<Option<(String, std::time::SystemTime)>>,
    /// Cards of a set not out yet, by its code: shown when this is set.
    pub later: Mutex<bool>,
    /// What every image is, in place of a few bytes.
    pub picture: Mutex<Option<Vec<u8>>>,
}

/// The first bytes of a JPEG, then the name asked for.
fn jpeg(url: &str) -> Vec<u8> {
    [&[0xFF, 0xD8, 0xFF, 0xE0][..], url.as_bytes()].concat()
}

impl Fake {
    pub(super) fn icon(&mut self, url: &str) {
        self.sets[0]["icon_svg_uri"] = url.into();
    }

    /// Sets of `(code, name, kind, released, cards)`.
    pub fn new(sets: &[(&str, &str, &str, &str, &[&str])]) -> Fake {
        let mut fake = Fake::default();
        for (code, name, kind, released, cards) in sets {
            fake.sets.push(serde_json::json!({
                "code": code, "name": name, "set_type": kind, "released_at": released,
                "card_count": cards.len(), "digital": *kind == "alchemy",
            }));
            for (n, card) in cards.iter().enumerate() {
                let url = format!("https://cards.scryfall.io/art_crop/{code}/{n}.jpg");
                fake.cards.push((
                    (*code).to_owned(),
                    serde_json::json!({
                        "id": scryfall_id(n), "name": card, "layout": "normal", "mana_cost": "{U}", "type_line": "Instant",
                        "oracle_text": "Flying\nEerie — Draw a card.", "rarity": "common", "set": code, "artist": "An Artist",
                        "collector_number": (n + 1).to_string(), "image_uris": {"art_crop": url},
                    }),
                ));
            }
        }
        fake
    }

    pub fn searches(&self) -> Vec<String> {
        self.asked.lock().unwrap().iter().filter(|url| url.contains("/cards/search")).cloned().collect()
    }

    fn images(&self) -> usize {
        self.asked.lock().unwrap().iter().filter(|url| url.contains("cards.scryfall.io")).count()
    }
}

impl Fake {
    /// The answer with every set.
    pub fn list(&self) -> String {
        serde_json::json!({"object": "list", "has_more": false, "data": self.sets}).to_string()
    }
}

impl Source for Fake {
    fn kept(&self, _: &str) -> Option<(String, std::time::SystemTime)> {
        self.kept.lock().unwrap().clone()
    }

    fn text(&self, url: &str) -> Result<String> {
        self.asked.lock().unwrap().push(url.to_owned());
        if let Some(why) = *self.down.lock().unwrap() {
            bail!("{why}");
        }
        if url.ends_with("/sets") {
            return Ok(self.list());
        }
        let query = url.split("q=").nth(1).unwrap().split('&').next().unwrap();
        let query = query.replace("%3A", ":").replace("%20", " ").replace("%22", "\"").replace("%21", "!");
        let query = query.replace("%2C", ",").replace("%27", "'");
        let found: Vec<&serde_json::Value> = match query.strip_prefix("e:") {
            Some(code) => {
                let later = *self.later.lock().unwrap();
                let shown = |card: &serde_json::Value| later || card["name"].as_str() != Some("Shown Later");
                let of_set = self.cards.iter().filter(|(set, card)| set == code && shown(card));
                of_set.map(|(_, card)| card).collect()
            }
            None => {
                let asked = |name: &str| query.to_lowercase().contains(&format!("!\"{}\"", name.to_lowercase()));
                self.cards.iter().map(|(_, card)| card).filter(|card| asked(card["name"].as_str().unwrap())).collect()
            }
        };
        if found.is_empty() {
            return Ok(r#"{"object":"error","code":"not_found","details":"none"}"#.into());
        }
        // Two cards a page, to have pages.
        let page: usize = url.split("page=").nth(1).map_or(1, |page| page.parse().unwrap());
        let (from, more) = ((page - 1) * 2, found.len() > page * 2);
        let next = format!("{}&page={}", url.split("&page=").next().unwrap(), page + 1);
        let data: Vec<_> = found.iter().skip(from).take(2).collect();
        let total = found.len();
        Ok(serde_json::json!({
            "object": "list", "total_cards": total, "has_more": more, "next_page": next, "data": data,
        })
        .to_string())
    }

    fn image(&self, url: &str) -> Result<Vec<u8>> {
        self.asked.lock().unwrap().push(url.to_owned());
        if let Some(why) = *self.down.lock().unwrap() {
            bail!("{why}");
        }
        if let Some((after, progress)) = &*self.stop_after.lock().unwrap()
            && self.images() >= *after
        {
            progress.stop.store(true, Ordering::Relaxed);
        }
        Ok(self.picture.lock().unwrap().clone().unwrap_or_else(|| jpeg(url)))
    }
}

const FIVE: &[&str] = &["Brainstorm", "Island", "Dark Ritual", "Counterspell", "Opt"];

fn five() -> (Fake, SetInfo) {
    let fake = Fake::new(&[("ice", "Ice Age", "expansion", "1995-06-03", FIVE)]);
    let info = download::list_sets(&fake).unwrap().remove(0);
    (fake, info)
}

fn files(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> =
        std::fs::read_dir(dir).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

#[test]
fn a_whole_set_is_added_with_its_art_artists_and_copyright() {
    let (fake, info) = five();
    let dir = tempfile::tempdir().unwrap();
    let progress = Progress::default();
    let added = download::add_text(&fake, &info, "ICE", dir.path(), &progress).unwrap();
    assert_eq!(files(dir.path()), ["Ice Age"]);
    assert_eq!(progress.say(), "Cards 5 of 5");
    let set = card::project::load_set(&added.root).unwrap();
    assert_eq!((set.name.as_str(), set.code.as_str()), ("Ice Age", "ICE"));
    assert_eq!(set.copyright, "™ & © 1995 Wizards of the Coast");
    assert!(card::magic_set::check_shareable(&added.root).is_err());
    assert_eq!(card::project::card_files(&added.root).len(), 5);
    assert_eq!(download::left(&added.root).len(), 5, "its art is still to come");

    assert_eq!(download::fetch_art(&fake, &added.root, &progress).unwrap(), 0);
    assert_eq!(progress.say(), "Art 5 of 5");
    assert!(download::left(&added.root).is_empty());
    let text = std::fs::read_to_string(added.root.join("card/brainstorm.toml")).unwrap();
    let card = card::Card::from_toml(&text).unwrap();
    assert_eq!((card.artist.as_deref(), card.art_prompt.is_none()), (Some("An Artist"), true));
    // The card finds its art, exactly the bytes that came.
    let art = card::art_versions::card_versions(&added.root, &card).remove(0).path;
    assert_eq!(std::fs::read(added.root.join(art)).unwrap(), jpeg("https://cards.scryfall.io/art_crop/ice/0.jpg"));
    // Nothing is fetched twice.
    let asked = fake.asked.lock().unwrap().len();
    assert_eq!(download::fetch_art(&fake, &added.root, &Progress::default()).unwrap(), 0);
    assert_eq!(fake.asked.lock().unwrap().len(), asked);
}

#[test]
fn a_set_cut_short_is_never_there_and_its_art_goes_on_where_it_stopped() {
    let (fake, info) = five();
    let dir = tempfile::tempdir().unwrap();
    // Stopped, or offline, while the cards come: nothing is left behind.
    let progress = Progress::default();
    progress.stop.store(true, Ordering::Relaxed);
    let err = download::add_text(&fake, &info, "ICE", dir.path(), &progress).unwrap_err();
    assert!(err.is::<Stopped>());
    *fake.down.lock().unwrap() = Some("Scryfall can't be reached");
    assert!(download::add_text(&fake, &info, "ICE", dir.path(), &Progress::default()).is_err());
    assert_eq!(files(dir.path()), Vec::<String>::new());

    // Cancelled in the middle of the art.
    *fake.down.lock().unwrap() = None;
    let added = download::add_text(&fake, &info, "ICE", dir.path(), &Progress::default()).unwrap();
    let progress = std::sync::Arc::new(Progress::default());
    *fake.stop_after.lock().unwrap() = Some((2, progress.clone()));
    assert!(download::fetch_art(&fake, &added.root, &progress).unwrap_err().is::<Stopped>());
    assert_eq!(download::left(&added.root).len(), 3);
    assert!(!download::was_cut_short(&added.root), "cancelled: it waits to be asked");
    // Offline: it gives up, and forgets none.
    *fake.stop_after.lock().unwrap() = None;
    *fake.down.lock().unwrap() = Some("Scryfall can't be reached");
    let missing = download::fetch_art(&fake, &added.root, &Progress::default());
    assert!(missing.is_err() || missing.unwrap() == 3);
    assert_eq!(download::left(&added.root).len(), 3);
    assert!(download::was_cut_short(&added.root));
    // Then the rest, and only that. A card renamed meanwhile gets its art
    // by its new name; one taken away needs none.
    *fake.down.lock().unwrap() = None;
    let left: Vec<String> = download::left(&added.root).into_iter().map(|art| art.card).collect();
    let file = added.root.join(format!("card/{}.toml", left[0]));
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, card::project::set_string_field(&text, "name", "Mine")).unwrap();
    std::fs::remove_file(added.root.join(format!("card/{}.toml", left[1]))).unwrap();
    let before = fake.images();
    assert_eq!(download::fetch_art(&fake, &added.root, &Progress::default()).unwrap(), 0);
    assert_eq!(fake.images() - before, 2);
    assert!(added.root.join("card art/mine.jpg").is_file());
    assert_eq!(files(&added.root.join("card art")).iter().filter(|f| f.ends_with(".jpg")).count(), 4);
}

#[test]
fn a_set_is_put_beside_what_is_there_and_its_code_is_its_own() {
    let (fake, info) = five();
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("Ice Age")).unwrap();
    let mine = dir.path().join("Mine");
    std::fs::create_dir(&mine).unwrap();
    std::fs::write(mine.join("set.toml"), "name = 'Mine'\ncode = 'ice'").unwrap();
    let own = own_sets_in(dir.path(), []);
    assert_eq!(own.len(), 1);
    assert!(code_problem(&own, "ICE").unwrap().contains("Mine has the code ICE already"));
    assert!(code_problem(&own, "I/E").is_some() && code_problem(&own, "ICE2").is_none());
    assert!(here(&own, "ice").is_none(), "a set of that code isn't the Magic set");
    let added = download::add_text(&fake, &info, "ICE2", dir.path(), &Progress::default()).unwrap();
    assert_eq!(added.root, dir.path().join("Ice Age 2"));
    let own = own_sets_in(dir.path(), [mine]);
    assert_eq!(own.len(), 2, "each once");
    assert_eq!(here(&own, "ICE").unwrap().code, "ICE2");
}

#[test]
fn only_sets_of_cards_on_paper_are_listed_newest_first() {
    let fake = Fake::new(&[
        ("ice", "Ice Age", "expansion", "1995-06-03", &["Brainstorm"]),
        ("tdsk", "Duskmourn Tokens", "token", "2024-09-27", &["Demon"]),
        ("dsk", "Duskmourn", "expansion", "2024-09-27", &["Opt"]),
        ("yone", "Alchemy", "alchemy", "2025-01-01", &["Opt"]),
        ("cmm", "Commander Masters", "masters", "2023-08-04", &["Brainstorm"]),
    ]);
    let sets = download::list_sets(&fake).unwrap();
    let codes = |on_paper: bool| -> Vec<&str> {
        sets.iter().filter(|set| !on_paper || set.is_playable()).map(|set| set.code.as_str()).collect()
    };
    assert_eq!(codes(true), ["dsk", "cmm", "ice"]);
    assert_eq!(codes(false), ["yone", "dsk", "tdsk", "cmm", "ice"]);
    let names: Vec<String> = (0..30).map(|n| format!("Card {n}")).chain(["Brainstorm".into()]).collect();
    let prints = download::find_printings(&fake, &names).unwrap();
    let mut sets: Vec<&str> = prints.iter().map(|card| card.set.as_str()).collect();
    sets.sort();
    assert_eq!(sets, ["cmm", "ice"]);
    assert_eq!(fake.searches().len(), 3, "a few names a search");
    assert!(download::fetch_cards(&fake, "ice&x=1", &Progress::default()).is_err());
}

#[test]
fn an_update_adds_only_new_cards_and_leaves_the_persons_changes() {
    let cards = &["Opt", "Bog", "Shown Later"][..];
    let fake = Fake::new(&[("trk", "Star Trek", "expansion", "2099-01-01", cards)]);
    let info = download::list_sets(&fake).unwrap().remove(0);
    assert!(info.is_coming(&today()));
    let dir = tempfile::tempdir().unwrap();
    let then = SetInfo { card_count: 2, ..info.clone() };
    let root = download::add_text(&fake, &then, "TRK", dir.path(), &Progress::default()).unwrap().root;
    assert_eq!(card::project::card_files(&root).len(), 2);
    // One changed and renamed, one taken away.
    let opt = root.join("card/opt.toml");
    let text = std::fs::read_to_string(&opt).unwrap();
    std::fs::write(&opt, card::project::set_string_field(&text, "name", "My Opt")).unwrap();
    let mine = std::fs::read_to_string(&opt).unwrap();
    std::fs::remove_file(root.join("card/bog.toml")).unwrap();

    *fake.later.lock().unwrap() = true;
    let added = download::update(&fake, &root, &info, &Progress::default()).unwrap();
    assert_eq!(added.notes, ["Shown Later"]);
    assert_eq!(files(&root.join("card")), ["opt.toml", "shown_later.toml"]);
    assert_eq!(std::fs::read_to_string(&opt).unwrap(), mine);
    let set = card::project::load_set(&root).unwrap();
    assert_eq!(card::magic_set::printings_then(&set), Some(3));
    assert!(download::left(&root).iter().any(|art| art.card == "shown_later"));
    // Again: nothing more.
    assert_eq!(download::update(&fake, &root, &info, &Progress::default()).unwrap().notes, Vec::<String>::new());
}

/// The cards of the set in `root` that find no art.
fn without_art(root: &Path) -> Vec<String> {
    let cards = card::project::card_files(root).into_iter();
    let cards = cards.map(|path| card::Card::from_toml(&std::fs::read_to_string(path).unwrap()).unwrap());
    cards.filter(|card| card::art_versions::card_versions(root, card).is_empty()).map(|card| card.name).collect()
}

#[test]
fn every_card_finds_its_art_whatever_is_in_its_name() {
    // Names of Duskmourn's and others that a file's name can't have.
    let names = &[
        "Dollmaker's Shop",
        "Attack-in-the-Box",
        "Zimone, All-Questioning",
        "Don't Make a Sound",
        "Lim-Dûl's Vault",
        "Jötun Grunt",
        "Borrowing 100,000 Arrows",
        "+2 Mace",
        "Kongming, \"Sleeping Dragon\"",
        "Who // What",
        "Opt",
    ][..];
    let fake = Fake::new(&[("all", "All Names", "expansion", "2020-01-01", names)]);
    let info = download::list_sets(&fake).unwrap().remove(0);
    let dir = tempfile::tempdir().unwrap();
    let root = download::add_text(&fake, &info, "ALL", dir.path(), &Progress::default()).unwrap().root;
    assert_eq!(without_art(&root).len(), names.len());
    assert_eq!(download::fetch_art(&fake, &root, &Progress::default()).unwrap(), 0);
    assert_eq!(without_art(&root), Vec::<String>::new());
    assert_eq!(download::mend_art_names(&root), 0);

    // A set from before, its art by the cards' slugs.
    let art = card::folders::art_dir(&root);
    let shop = files(&art).into_iter().find(|file| file.starts_with("Dollmaker")).unwrap();
    std::fs::rename(art.join(shop), art.join("dollmaker_s_shop.jpg")).unwrap();
    assert_eq!(without_art(&root), ["Dollmaker's Shop"]);
    assert_eq!(download::mend_art_names(&root), 1);
    assert_eq!(without_art(&root), Vec::<String>::new());
}

#[test]
fn an_update_writes_texts_as_printed_but_never_over_an_edit() {
    let fake = Fake::new(&[("ice", "Ice Age", "expansion", "1995-06-03", &["Opt", "Bog"])]);
    let info = download::list_sets(&fake).unwrap().remove(0);
    let dir = tempfile::tempdir().unwrap();
    let root = download::add_text(&fake, &info, "ICE", dir.path(), &Progress::default()).unwrap().root;
    let set = |root: &Path| card::project::load_set(root).unwrap();
    assert!(!card::magic_set::can_update(&set(&root), info.card_count));
    // As an earlier version wrote them, one edited since.
    let (opt, bog) = (root.join("card/opt.toml"), root.join("card/bog.toml"));
    let write = |file: &Path, from: &str, to: &str| {
        let card = std::fs::read_to_string(file).unwrap();
        assert!(card.contains(from), "{card}");
        std::fs::write(file, card.replace(from, to)).unwrap();
    };
    write(&opt, "<i>Eerie</i>", "Eerie");
    // The app numbered its cards anew, too, as it does with one's own.
    write(&opt, "collector_number = \"1\"", "collector_number = \"002\"");
    write(&bog, "<i>Eerie</i> — Draw a card", "Eerie — Draw two cards");
    let file = root.join("set.toml");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.replace("written = 3\n", "")).unwrap();
    assert!(card::magic_set::can_update(&set(&root), info.card_count));
    download::update(&fake, &root, &info, &Progress::default()).unwrap();
    let rules =
        |file: &Path| card::Card::from_toml(&std::fs::read_to_string(file).unwrap()).unwrap().rules_text.unwrap();
    assert_eq!(rules(&opt), "Flying\n<i>Eerie</i> — Draw a card.");
    assert_eq!(rules(&bog), "Flying\nEerie — Draw two cards.", "the person's");
    let number =
        |file: &Path| card::Card::from_toml(&std::fs::read_to_string(file).unwrap()).unwrap().collector_number.unwrap();
    assert_eq!((number(&opt), number(&bog)), ("1".to_owned(), "2".to_owned()), "as printed");
    assert_eq!(card::project::card_files(&root).len(), 2, "no card twice");
    assert!(!card::magic_set::can_update(&set(&root), info.card_count));
}

#[test]
fn a_magic_sets_cards_keep_the_numbers_printed_on_them() {
    // Not in the order of the app's own numbers: by color, then name.
    let fake = Fake::new(&[("ice", "Ice Age", "expansion", "1995-06-03", &["Zap", "Opt", "Bog"])]);
    let info = download::list_sets(&fake).unwrap().remove(0);
    let dir = tempfile::tempdir().unwrap();
    let root = download::add_text(&fake, &info, "ICE", dir.path(), &Progress::default()).unwrap().root;
    let cards = |root: &Path| -> Vec<String> {
        card::project::card_files(root).iter().map(|file| std::fs::read_to_string(file).unwrap()).collect()
    };
    let before = cards(&root);
    crate::workspace::renumber_now(&root);
    assert_eq!(cards(&root), before);
    // One's own set is numbered as ever.
    let text = std::fs::read_to_string(root.join("set.toml")).unwrap();
    std::fs::write(root.join("set.toml"), &text[..text.find("[scryfall]").unwrap()]).unwrap();
    crate::workspace::renumber_now(&root);
    assert_ne!(cards(&root), before);
}

/// The ID of the card at an index of a [`Fake`]'s set.
fn scryfall_id(n: usize) -> String {
    format!("00000000-0000-4000-8000-{n:012}")
}

#[test]
fn an_update_gives_older_cards_their_ids_and_changes_nothing_else() {
    let fake = Fake::new(&[("ice", "Ice Age", "expansion", "1995-06-03", &["Opt", "Bog", "Zap"])]);
    let info = download::list_sets(&fake).unwrap().remove(0);
    let dir = tempfile::tempdir().unwrap();
    let root = download::add_text(&fake, &info, "ICE", dir.path(), &Progress::default()).unwrap().root;
    let read = |name: &str| std::fs::read_to_string(root.join(name)).unwrap();
    let line = |n: usize| format!("scryfall_id = \"{}\"\n", scryfall_id(n));
    let (opt, bog, zap) = (read("card/opt.toml"), read("card/bog.toml"), read("card/zap.toml"));
    assert!(opt.contains(&line(0)) && bog.contains(&line(1)) && zap.contains(&line(2)));
    // As the version before wrote the set: no IDs. One card edited since,
    // one renamed, by the person.
    let write = |name: &str, text: &str| std::fs::write(root.join(name), text).unwrap();
    let edited = format!("# Mine\n{}", opt.replace(&line(0), "").replace("Draw a card", "Draw nine cards"));
    let renamed = zap.replace(&line(2), "").replace("name = \"Zap\"", "name = \"My Zap\"");
    write("card/opt.toml", &edited);
    write("card/bog.toml", &bog.replace(&line(1), ""));
    write("card/zap.toml", &renamed);
    write("set.toml", &read("set.toml").replace("written = 3", "written = 2"));
    let set = || card::project::load_set(&root).unwrap();
    assert!(card::magic_set::can_update(&set(), info.card_count), "Update Set is offered");
    download::update(&fake, &root, &info, &Progress::default()).unwrap();
    let after = read("card/opt.toml");
    assert!(after.contains(&line(0)), "{after}");
    assert_eq!(after.replace(&line(0), ""), edited, "the edit and comment stay");
    let card = |text: &str| card::Card::from_toml(text).unwrap();
    assert_eq!(card(&read("card/bog.toml")), card(&bog));
    assert_eq!(read("card/zap.toml"), renamed, "no longer that card");
    assert!(!card::magic_set::can_update(&set(), info.card_count));
}

/// A JPEG `width` by 280, red left of `seam` (of 1024) and blue right of it.
fn two_pictures(width: u32, seam: u32) -> Vec<u8> {
    let image = image::RgbImage::from_fn(width, 280, |x, _| match x * 1024 / width < seam {
        true => image::Rgb([220, 20, 20]),
        false => image::Rgb([20, 20, 220]),
    });
    let mut out = std::io::Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Jpeg).unwrap();
    out.into_inner()
}

#[test]
fn each_half_of_a_split_card_gets_its_own_picture() {
    for seam in [512, 628] {
        let bytes = two_pictures(808, seam);
        let halves = halves::both(&bytes, seam).unwrap().unwrap();
        for (second, half) in halves.iter().enumerate() {
            assert_eq!(*half, halves::half(&bytes, second == 1, seam).unwrap());
            let picture = image::load_from_memory(half).unwrap().to_rgb8();
            assert_eq!(picture.height(), 280, "as it was, only cut");
            // One color to its edges but the last few columns' blur.
            let (left, right) = (picture.get_pixel(12, 140).0, picture.get_pixel(picture.width() - 13, 140).0);
            let red = |pixel: [u8; 3]| pixel[0] > 150 && pixel[2] < 80;
            assert_eq!((red(left), red(right)), (second == 0, second == 0), "{seam} {second}");
        }
        let width: u32 = halves.iter().map(|half| image::load_from_memory(half).unwrap().width()).sum();
        assert_eq!(width, 808);
    }
    assert!(halves::both(&two_pictures(400, 512), 512).unwrap().is_none(), "one picture's shape");
    assert!(halves::half(b"no image", false, 512).is_err());
}

#[test]
fn a_room_is_fetched_once_and_one_from_before_is_mended() {
    let name = "Dollmaker's Shop // Porcelain Gallery";
    let mut fake = Fake::new(&[("dsk", "Duskmourn", "expansion", "2024-09-27", &[name])]);
    let card = &mut fake.cards[0].1;
    card["layout"] = "split".into();
    card["card_faces"] = serde_json::json!([
        {"name": "Dollmaker's Shop", "type_line": "Enchantment — Room", "oracle_text": "A.", "mana_cost": "{W}"},
        {"name": "Porcelain Gallery", "type_line": "Enchantment — Room", "oracle_text": "B.", "mana_cost": "{4}{W}"},
    ]);
    *fake.picture.lock().unwrap() = Some(two_pictures(808, 512));
    let info = download::list_sets(&fake).unwrap().remove(0);
    let dir = tempfile::tempdir().unwrap();
    let root = download::add_text(&fake, &info, "DSK", dir.path(), &Progress::default()).unwrap().root;
    assert_eq!(download::fetch_art(&fake, &root, &Progress::default()).unwrap(), 0);
    assert_eq!(fake.images(), 1);
    let art = card::folders::art_dir(&root);
    let pictures = |art: &Path| files(art).into_iter().filter(|f| f.ends_with("g")).collect::<Vec<_>>();
    assert_eq!(pictures(&art), ["Dollmakers Shop.png", "porcelain_gallery.png"]);
    let card = card::Card::from_toml(&std::fs::read_to_string(&card::project::card_files(&root)[0]).unwrap()).unwrap();
    for face in card.face_cards() {
        assert!(!card::art_versions::card_versions(&root, &face).is_empty(), "{}", face.name);
    }

    // As before: one picture, under the front's slug.
    let after = std::fs::read(art.join("porcelain_gallery.png")).unwrap();
    for file in pictures(&art) {
        std::fs::remove_file(art.join(file)).unwrap();
    }
    std::fs::write(art.join("dollmaker_s_shop.jpg"), two_pictures(808, 512)).unwrap();
    download::mend_art_names(&root);
    assert_eq!(pictures(&art), ["Dollmakers Shop.png", "porcelain_gallery.png"]);
    assert_eq!(std::fs::read(art.join("porcelain_gallery.png")).unwrap(), after);
    assert_eq!(download::mend_art_names(&root), 0);
}
