use std::collections::BTreeMap;

use super::scryfall::{Page, ScryCard, SetInfo};
use super::*;
use crate::{Card, CardLayout};

/// A card of each layout, as Scryfall answers with them.
const LAYOUTS: &str = include_str!("../../tests/fixtures/scryfall/layouts.json");

fn layouts() -> BTreeMap<String, Mapped> {
    let page = Page::<ScryCard>::parse(LAYOUTS).unwrap();
    assert_eq!((page.data.len(), page.next, page.total), (18, None, Some(18)));
    mapped(&page.data).into_iter().map(|card| (card.file.clone(), card)).collect()
}

#[test]
fn every_layout_becomes_the_apps_own_and_reads_back_from_its_file() {
    let cards = layouts();
    let layout = |file: &str| cards[file].card.card_layout();
    assert_eq!(layout("bonecrusher_giant"), CardLayout::Adventure);
    assert_eq!(layout("bushi_tenderfoot"), CardLayout::Flip);
    assert_eq!(layout("delver_of_secrets"), CardLayout::Transform);
    assert_eq!(layout("destined"), CardLayout::Split);
    assert_eq!(layout("fire"), CardLayout::Split);
    assert_eq!(layout("unholy_annex"), CardLayout::Split);
    assert_eq!(layout("druid_class"), CardLayout::Class);
    assert_eq!(layout("history_of_benalia"), CardLayout::Saga);
    assert_eq!(layout("invasion_of_tarkir"), CardLayout::Battle);
    assert_eq!(layout("student_of_warfare"), CardLayout::Leveler);
    assert_eq!(layout("valakut_awakening"), CardLayout::ModalDfc);
    assert_eq!(layout("gisela_the_broken_blade"), CardLayout::Meld);
    assert_eq!(layout("lightning_bolt"), CardLayout::Normal);
    for (file, mapped) in &cards {
        let card = &mapped.card;
        assert!(card.artist.is_some() && card.rarity.is_some() && card.collector_number.is_some(), "{file}");
        assert_eq!(Card::from_toml(&card.to_toml()).unwrap(), *card, "{file}");
        assert!(card.art_prompt.is_none(), "{file} is no AI art");
    }
    let split = crate::faces::SplitKind::Aftermath;
    assert_eq!(cards["destined"].card.split_kind(), split);
    assert_eq!(cards["fire"].card.full_name(), "Fire // Ice");
    assert_eq!(cards["fire"].card.mana_cost.as_deref(), Some("{1}{R}"));
    assert_eq!(cards["invasion_of_tarkir"].card.defense.as_deref(), Some("5"));
    assert_eq!(cards["jace_the_mind_sculptor"].card.loyalty.as_deref(), Some("3"));
    // Colors a mana cost doesn't tell.
    assert_eq!(cards["dryad_arbor"].card.color.as_deref(), Some("land, green"));
    assert_eq!(cards["delver_of_secrets"].card.faces[0].color.as_deref(), Some("blue"));
    assert_eq!(cards["lightning_bolt"].card.color, None);
}

#[test]
fn melded_cards_are_a_face_of_one_and_named_by_the_other() {
    let cards = layouts();
    let (top, bottom) = (&cards["gisela_the_broken_blade"], &cards["bruna_the_fading_light"]);
    assert!(!cards.contains_key("brisela_voice_of_nightmares"));
    assert_eq!(top.card.faces[0].name, "Brisela, Voice of Nightmares");
    assert_eq!(top.card.meld_with.as_deref(), Some("Bruna, the Fading Light"));
    assert_eq!(bottom.card.melds_into.as_deref(), Some("Brisela, Voice of Nightmares"));
    assert_eq!(bottom.card.meld_with.as_deref(), Some("Gisela, the Broken Blade"));
    assert_eq!(top.art.iter().map(|art| art.face).collect::<Vec<_>>(), [0, 1]);
}

#[test]
fn art_is_one_image_a_side_and_only_from_scryfall() {
    let cards = layouts();
    let faces = |file: &str| cards[file].art.iter().map(|art| art.face).collect::<Vec<_>>();
    assert_eq!(faces("delver_of_secrets"), [0, 1]);
    assert_eq!(faces("valakut_awakening"), [0, 1]);
    assert_eq!((faces("bonecrusher_giant"), faces("bushi_tenderfoot")), (vec![0], vec![0]), "one for both");
    // One image with a picture a half.
    let seams = |file: &str| cards[file].art.iter().map(|art| (art.face, art.seam)).collect::<Vec<_>>();
    assert_eq!(seams("fire"), [(0, Some(512)), (1, Some(512))]);
    assert_eq!(seams("unholy_annex"), [(0, Some(512)), (1, Some(512))]);
    assert_eq!(seams("destined"), [(0, Some(628)), (1, Some(628))]);
    assert_eq!(cards["fire"].art[0].url, cards["fire"].art[1].url);
    assert!(cards["delver_of_secrets"].art.iter().all(|art| art.seam.is_none()));
    let mut page = Page::<ScryCard>::parse(LAYOUTS).unwrap();
    for card in &mut page.data {
        for face in card.card_faces.iter_mut().chain([&mut card.whole]) {
            if let Some(uris) = &mut face.image_uris {
                uris.art_crop = Some("https://example.com/cards.scryfall.io/a.jpg".into());
            }
        }
    }
    assert!(mapped(&page.data).iter().all(|card| card.art.is_empty()));
}

#[test]
fn a_layout_the_app_doesnt_have_is_plain_text_and_listed() {
    let cards = layouts();
    let notes: Vec<_> = cards.values().filter_map(|card| card.note.as_deref()).collect();
    assert_eq!(notes, ["Emeritus of Conflict: a prepare card, added as plain text"]);
    let card = &cards["emeritus_of_conflict"].card;
    assert!(card.faces.is_empty() && card.card_layout() == CardLayout::Normal);
    assert!(card.rules_text.as_deref().unwrap().contains("Lightning Bolt {R}\n"), "{:?}", card.rules_text);
}

#[test]
fn cards_of_one_name_get_files_of_their_own() {
    let card = |number: &str| ScryCard {
        whole: scryfall::CardFace { name: "Forest".into(), ..Default::default() },
        layout: "normal".into(),
        collector_number: number.into(),
        ..Default::default()
    };
    let files: Vec<String> = mapped(&[card("1"), card("2")]).into_iter().map(|card| card.file).collect();
    assert_eq!(files, ["forest", "forest_2"]);
}

#[test]
fn an_answer_that_isnt_a_whole_list_is_an_error() {
    assert_eq!(Page::<ScryCard>::parse(r#"{"object":"error","code":"not_found","details":"x"}"#).unwrap().data, []);
    let limited = r#"{"object":"error","code":"too_many_requests","details":"Slow down."}"#;
    assert_eq!(Page::<ScryCard>::parse(limited).unwrap_err().to_string(), "Scryfall says: Slow down.");
    for bad in ["", "<html>", "{}", r#"{"object":"list"}"#, r#"{"object":"list","data":[{"name":4}]}"#] {
        assert!(Page::<ScryCard>::parse(bad).is_err(), "{bad}");
    }
    let next = |url: &str| format!(r#"{{"object":"list","has_more":true,"next_page":"{url}","data":[]}}"#);
    assert!(Page::<ScryCard>::parse(&next("https://api.scryfall.com/cards/search?page=2")).unwrap().next.is_some());
    assert!(Page::<ScryCard>::parse(&next("https://example.com/")).is_err());
}

#[test]
fn the_mark_is_written_kept_and_stops_an_upload() {
    let info = SetInfo {
        code: "dsk".into(),
        name: "Duskmourn: House of Horror".into(),
        released_at: "2024-09-27".into(),
        ..SetInfo::default()
    };
    let meta = set_meta(&info, "DSK");
    assert_eq!(meta.copyright, "™ & © 2024 Wizards of the Coast");
    let again = SetMeta::from_toml(&meta.to_toml()).unwrap();
    assert_eq!((scryfall_code(&again), again.code.as_str()), (Some("dsk"), "DSK"));

    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("set.toml");
    let shareable = |text: &str| {
        std::fs::write(&file, text).unwrap();
        check_shareable(dir.path()).is_ok()
    };
    assert!(!shareable(&meta.to_toml()));
    // A slip in the file doesn't make it shareable.
    assert!(!shareable(&format!("{}\noops", meta.to_toml())));
    assert!(shareable("name = \"Mine\"\ndescription = \"like [scryfall] sets\""));
    std::fs::remove_file(&file).unwrap();
    assert!(check_shareable(dir.path()).is_ok());
}

fn info(code: &str, released: &str) -> SetInfo {
    SetInfo { code: code.into(), name: code.to_uppercase(), released_at: released.into(), ..SetInfo::default() }
}

fn print(name: &str, set: &str) -> ScryCard {
    let faces = if name.contains(" // ") { name.split(" // ").collect() } else { Vec::new() };
    let face = |name: &str| scryfall::CardFace { name: name.into(), ..Default::default() };
    ScryCard {
        whole: face(name),
        set: set.into(),
        card_faces: faces.into_iter().map(face).collect(),
        ..ScryCard::default()
    }
}

fn wanted(names: &[(&str, Option<&str>)]) -> Vec<cover::Wanted> {
    names.iter().map(|(name, set)| cover::Wanted { name: (*name).into(), set: set.map(str::to_owned) }).collect()
}

#[test]
fn the_fewest_sets_are_proposed_the_newest_first_among_equals() {
    // Newest first. The set with most cards (big) isn't in the fewest.
    let sets =
        [info("new", "2026"), info("big", "2025"), info("two", "2024"), info("one", "2020"), info("old", "1993")];
    let mut prints = Vec::new();
    for (name, codes) in [
        ("A", &["big", "one"][..]),
        ("B", &["big", "one"]),
        ("C", &["big", "two"]),
        ("D", &["big", "two"]),
        ("E", &["one"]),
        ("F", &["two"]),
        ("Fire // Ice", &["new", "old"]),
        ("A", &["mtgo"]),
    ] {
        prints.extend(codes.iter().map(|code| print(name, code)));
    }
    let cards = wanted(&[("a", None), ("B", None), ("C", None), ("D", None), ("E", None), ("F", None)]);
    let of = cover::printings(&cards, &prints, &sets);
    assert!(!of[0].contains("mtgo"), "only sets of the list");
    let got = cover::proposed(&cards, &of, &sets);
    let codes: Vec<&str> = got.iter().map(|(code, _)| code.as_str()).collect();
    assert_eq!(codes.len(), 2, "{got:?}");
    assert!(codes.contains(&"one") && codes.contains(&"two"));
    assert_eq!(got.iter().map(|(_, cards)| cards.len()).sum::<usize>(), 6, "each card once");

    // As good, so the newest; a line's own set is always used, and serves
    // the others too.
    let cards = wanted(&[("Ice", None)]);
    let of = cover::printings(&cards, &prints, &sets);
    assert_eq!(cover::proposed(&cards, &of, &sets), [("new".to_owned(), vec![0])]);
    let cards = wanted(&[("Ice", None), ("Fire/Ice", Some("OLD")), ("Nothing", Some("new"))]);
    let of = cover::printings(&cards, &prints, &sets);
    assert_eq!(cover::proposed(&cards, &of, &sets), [("old".to_owned(), vec![0, 1])]);
    assert_eq!(cover::proposed(&[], &[], &sets), []);
}

#[test]
fn sets_with_a_missing_card_are_ranked_regular_ones_before_the_odd_kinds() {
    let of = |code: &str, kind: &str, released: &str| SetInfo { set_type: kind.into(), ..info(code, released) };
    let sets = [
        of("cmd", "commander", "2026-02-01"),
        of("pro", "promo", "2026-01-01"),
        of("box", "box", "2025-12-01"),
        of("dmr", "masters", "2023-01-13"),
        of("ice", "expansion", "1995-06-03"),
        of("mmq", "expansion", "1999-10-04"),
    ];
    // Brainstorm in many, a card in one set, one in none.
    let mut prints: Vec<ScryCard> = sets.iter().map(|set| print("Brainstorm", &set.code)).collect();
    prints.extend([print("Dark Ritual", "ice"), print("Dark Ritual", "cmd"), print("Dust Bowl", "mmq")]);
    let missing = wanted(&[("Brainstorm", Some("dsk")), ("Dark Ritual", None), ("Dust Bowl", None), ("Nope", None)]);
    let printings = cover::printings(&missing, &prints, &sets);
    let ranked = cover::ranked(&printings, &sets);
    let codes: Vec<&str> = ranked.iter().map(|(code, _)| code.as_str()).collect();
    assert_eq!(codes, ["mmq", "ice", "cmd", "dmr", "pro", "box"]);
    assert_eq!(ranked[1].1, [0, 1]);
    // Preselected: the fewest, a regular set over a newer Commander deck.
    // The set a line names that hasn't the card is no choice.
    assert_eq!(
        cover::proposed(&missing, &printings, &sets),
        [("mmq".to_owned(), vec![0, 2]), ("ice".to_owned(), vec![1])]
    );
    let one = cover::printings(&missing[..1], &prints, &sets);
    assert_eq!(cover::proposed(&missing[..1], &one, &sets), [("dmr".to_owned(), vec![0])]);
    let big = SetInfo { card_count: 417, ..info("dsk", "2024") };
    assert_eq!(big.size(), ("417 printings".to_owned(), "up to 25 MB".to_owned()));
    let known = SetInfo { printed_size: Some(276), ..big };
    assert_eq!(known.size(), ("276 cards".to_owned(), "about 17 MB".to_owned()));
    assert_eq!((sets[0].kind(), sets[3].is_regular(), sets[0].is_regular()), ("Commander".to_owned(), true, false));
}

#[test]
fn a_real_card_isnt_asked_for_an_art_prompt_or_other_words_for_itself() {
    let card = &layouts()["lightning_bolt"].card;
    let ids = |set: &SetMeta| crate::lint::lint_for_set(card, set).iter().map(|l| l.id).collect::<Vec<_>>();
    // One's own card of the same text is.
    let own = ids(&SetMeta::default());
    assert!(own.contains(&"missing-art-prompt") && own.contains(&"self-name"), "{own:?}");
    assert_eq!(ids(&set_meta(&info("msc", "2026"), "MSC")), Vec::<&str>::new());
}

#[test]
fn flavor_text_is_without_scryfalls_marks() {
    let flavor = |text: &str| {
        let whole = scryfall::CardFace { name: "A".into(), flavor_text: Some(text.into()), ..Default::default() };
        let card = ScryCard { whole, layout: "normal".into(), ..Default::default() };
        mapped(&[card]).remove(0).card.flavor_text.unwrap()
    };
    assert_eq!(flavor("We don't *need* to. *Really.*"), "We don't need to. Really.");
    assert_eq!(flavor("A lone * stays"), "A lone * stays");
}

#[test]
fn ability_words_are_in_italics_as_printed_and_keywords_arent() {
    let text = |oracle: &str| {
        let whole = scryfall::CardFace { name: "A".into(), oracle_text: Some(oracle.into()), ..Default::default() };
        let card = ScryCard { whole, layout: "normal".into(), ..Default::default() };
        mapped(&[card]).remove(0).card.rules_text.unwrap()
    };
    assert_eq!(text("Eerie — Whenever you unlock."), "<i>Eerie</i> — Whenever you unlock.");
    assert_eq!(text("Flying\nDelirium — Draw."), "Flying\n<i>Delirium</i> — Draw.");
    for as_it_is in ["Choose one —\n• Draw.", "Ward—Pay 2 life.", "I, II — Draw a card."] {
        assert_eq!(text(as_it_is), as_it_is);
    }
    let class = &layouts()["druid_class"].card;
    assert!(class.rules_text.as_deref().unwrap().contains("<i>Landfall</i> — "), "{:?}", class.rules_text);
}

#[test]
fn a_real_card_raises_no_lint_of_our_making() {
    let set = set_meta(&info("all", "2026"), "ALL");
    let mut found: Vec<(String, &str)> = Vec::new();
    for (file, mapped) in layouts() {
        let lints = crate::lint::lint_for_set(&mapped.card, &set);
        found.extend(lints.into_iter().map(|l| (file.clone(), l.id)));
    }
    assert_eq!(found, []);
}

#[test]
fn each_card_keeps_its_printings_id() {
    let cards = layouts();
    let id = |file: &str| cards[file].card.scryfall_id.as_deref().unwrap();
    assert_eq!(id("lightning_bolt"), "7673784e-db4b-43a1-8d55-1bb9fc1e284f");
    assert!(cards.values().all(|mapped| mapped.card.scryfall_id.as_deref().is_some_and(is_id)));
    // Both sides of a card have the card's; a melded card is one of its own.
    let sides = |file: &str| [0, 1].map(|face| cards[file].card.face(face).unwrap().scryfall_id.unwrap());
    let delver = "6904ea20-e504-47da-95a0-08739fdde260";
    assert_eq!(sides("delver_of_secrets"), [delver, delver]);
    let gisela = ["04506bad-3856-4184-8dda-941ded60f41a", "7e926e19-553c-470a-afde-358541af5caa"];
    assert_eq!(sides("gisela_the_broken_blade"), gisela);
    // An answer without one, or with something else.
    let strange = ScryCard { id: "../x".into(), ..print("Opt", "ice") };
    assert_eq!(mapped(&[strange]).remove(0).card.scryfall_id, None);
}

#[test]
fn ids_are_added_to_a_file_and_taken_from_a_copy_and_nothing_else_changes() {
    let new = &layouts()["gisela_the_broken_blade"].card;
    let old = "# Mine\nname = 'Gisela, the Broken Blade' # angel\n\n[[faces]]\nname = 'Brisela, Voice of Nightmares'\npower = '9'\n";
    let text = with_ids(old, new).unwrap();
    let card = Card::from_toml(&text).unwrap();
    assert_eq!((card.scryfall_id, &card.faces[0].scryfall_id), (new.scryfall_id.clone(), &new.faces[0].scryfall_id));
    assert_eq!(with_ids(&text, new).unwrap(), text, "once");
    assert_eq!(without_ids(&text), old);
    assert_eq!(without_ids(old), old);
    assert_eq!(without_ids("name = "), "name = ");
    let own = "name = 'Gisela, the Broken Blade'\nscryfall_id = 'mine'\n";
    assert_eq!(with_ids(own, new).unwrap(), own, "never over one there");
}

/// A real card as Scryfall answers with it: its cost, colors and type.
fn colored(cost: &str, colors: &str, types: &str, text: &str) -> Card {
    let letters: Vec<String> = colors.chars().map(String::from).collect();
    let json = serde_json::json!({
        "name": "Real Card", "layout": "normal", "rarity": "rare", "collector_number": "1", "set": "tst",
        "mana_cost": cost, "colors": letters, "type_line": types, "oracle_text": text,
    });
    let page = serde_json::json!({"object": "list", "data": [json], "has_more": false, "total_cards": 1});
    let page = Page::<ScryCard>::parse(&page.to_string()).unwrap();
    let card = mapped(&page.data).remove(0).card;
    // As its file has it.
    Card::from_toml(&toml::to_string(&card).unwrap()).unwrap()
}

#[test]
fn a_color_the_cost_doesnt_tell_is_kept() {
    use crate::mana::ManaColor::*;
    let of = |cost: &str, colors: &str, types: &str| {
        let card = colored(cost, colors, types, "");
        (card.color.clone().unwrap_or_default(), card.colors())
    };
    // Ancestral Vision and Slaughter Pact.
    assert_eq!(of("", "U", "Sorcery"), ("blue".into(), vec![Blue]));
    assert_eq!(of("{0}", "B", "Instant"), ("black".into(), vec![Black]));
    // Dryad Arbor.
    assert_eq!(of("", "G", "Land Creature — Forest Dryad"), ("land, green".into(), vec![Green]));
    // Two and five, each named, in the order cards print them.
    assert_eq!(of("", "GW", "Creature — Elf"), ("green, white, multicolor".into(), vec![White, Green]));
    let all = vec![White, Blue, Black, Red, Green];
    assert_eq!(of("{4}", "WUBRG", "Artifact Creature — Golem").1, all);
    // The cost tells: no color of its own; none at all: none.
    assert_eq!(of("{1}{R}", "R", "Instant"), (String::new(), vec![Red]));
    assert_eq!(of("{0}", "", "Artifact"), (String::new(), vec![]));
    assert_eq!(of("", "", "Land"), (String::new(), vec![]));
    assert_eq!(layouts()["dryad_arbor"].card.colors(), [Green]);
}

#[test]
fn a_set_says_when_it_came_out() {
    let meta = set_meta(&info("dsk", "2024-09-27"), "DSK");
    assert_eq!(released(&meta).as_deref(), Some("2024-09-27"));
    // Downloaded by an earlier version: the year of its copyright line,
    // until Update Set writes the day.
    let old = meta.to_toml().replace("released = \"2024-09-27\"\n", "");
    let read = |text: &str| released(&toml::from_str(text).unwrap());
    assert_eq!(read(&old).as_deref(), Some("2024"));
    assert_eq!(read(&with_fetched(&old, &info("dsk", "2024-09-27")).unwrap()).as_deref(), Some("2024-09-27"));
    // No day known: a Magic set still.
    assert_eq!(released(&set_meta(&info("abc", ""), "ABC")).as_deref(), Some(""));
    assert_eq!(read("name = \"Mine\"\ncopyright = \"2024 Me\""), None, "not from Scryfall");
}
