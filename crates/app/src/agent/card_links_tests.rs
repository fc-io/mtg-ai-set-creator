use std::path::{Path, PathBuf};

use card::Card;

use super::{LinkNames, linkify, target};
use crate::workspace::tree_filter::Names;

const ROOT: &str = "/set";

fn card(toml: &str) -> Card {
    Card::from_toml(toml).unwrap()
}

/// A set with a translated giant, a double-faced card, an Island, a card
/// with a two-letter name, a lore page and a keyword.
fn names() -> LinkNames {
    let cards = [
        (
            "card/giant_of_hesterslid.toml",
            card("name = \"Giant of Hesterslid\"\n[lang.sv]\nname = \"Jätten i Hesterslid\"\n"),
        ),
        ("card/delver.toml", card("name = \"Delver of Secrets\"\n[[faces]]\nname = \"Insectile Aberration\"\n")),
        ("card/island.toml", card("name = \"Island\"\n")),
        ("card/ox.toml", card("name = \"Ox\"\n")),
        ("card/flying.toml", card("name = \"Flying\"\n")),
        ("card/bjara.toml", card("name = \"Bjära Ridge\"\n")),
    ];
    let cards: Vec<(PathBuf, Card)> = cards.into_iter().map(|(rel, card)| (Path::new(ROOT).join(rel), card)).collect();
    let page = Names {
        title: Some("Keiga, the Tide Star".into()),
        translated: Vec::new(),
        aliases: vec!["The Tide Star".into()],
    };
    let keyword = Names { title: Some("Undertow".into()), ..Names::default() };
    let files = [
        (Path::new(ROOT).join("lore/characters/keiga.md"), page),
        (Path::new(ROOT).join("keywords/undertow.toml"), keyword),
    ];
    LinkNames::build(
        Path::new(ROOT),
        cards.iter().map(|(path, card)| (path.as_path(), card)),
        files.iter().map(|(path, names)| (path.as_path(), names)),
    )
}

fn link(label: &str, rel: &str) -> String {
    format!("[{label}](<mtg-open:{rel}>)")
}

#[test]
fn links_names_face_names_and_translations_ignoring_case_and_accents() {
    let names = names();
    let giant = "card/giant_of_hesterslid.toml";
    assert_eq!(
        linkify("Giant of Hesterslid hits hard.", &names),
        format!("{} hits hard.", link("Giant of Hesterslid", giant))
    );
    assert_eq!(linkify("Try jätten i hesterslid.", &names), format!("Try {}.", link("jätten i hesterslid", giant)));
    // Accents folded either way.
    assert_eq!(linkify("Jatten i Hesterslid", &names), link("Jatten i Hesterslid", giant));
    assert_eq!(linkify("Bjara Ridge!", &names), format!("{}!", link("Bjara Ridge", "card/bjara.toml")));
    assert_eq!(
        linkify("It flips into Insectile Aberration.", &names),
        format!("It flips into {}.", link("Insectile Aberration", "card/delver.toml"))
    );
    assert_eq!(linkify("**Island**", &names), format!("**{}**", link("Island", "card/island.toml")));
}

#[test]
fn needs_word_boundaries() {
    let names = names();
    assert_eq!(linkify("Islands and Islander", &names), "Islands and Islander");
    assert_eq!(linkify("an Island's tide", &names), format!("an {}'s tide", link("Island", "card/island.toml")));
}

#[test]
fn links_file_names_whole_or_alone() {
    let names = names();
    let giant = "card/giant_of_hesterslid.toml";
    assert_eq!(
        linkify("See card/giant_of_hesterslid.toml.", &names),
        format!("See {}.", link("card/giant_of_hesterslid.toml", giant))
    );
    assert_eq!(linkify("giant_of_hesterslid.toml", &names), link("giant_of_hesterslid.toml", giant));
    // A file the set doesn't have.
    assert_eq!(linkify("card/nope.toml", &names), "card/nope.toml");
}

#[test]
fn code_urls_and_images_stay_as_they_are() {
    let names = names();
    assert_eq!(linkify("`Island` and ``Island``", &names), "`Island` and ``Island``");
    let fenced = "```\nIsland\n```\nIsland";
    assert_eq!(linkify(fenced, &names), format!("```\nIsland\n```\n{}", link("Island", "card/island.toml")));
    assert_eq!(linkify("https://x.test/Island", &names), "https://x.test/Island");
    assert_eq!(linkify("![Island](island.png)", &names), "![Island](island.png)");
    assert_eq!(linkify("[Island](https://scryfall.com)", &names), "[Island](https://scryfall.com)");
}

#[test]
fn explicit_references_lose_their_brackets() {
    let names = names();
    assert_eq!(
        linkify("Made [[Giant of Hesterslid]].", &names),
        format!("Made {}.", link("Giant of Hesterslid", "card/giant_of_hesterslid.toml"))
    );
    // A common word or short name links when the agent marks it.
    assert_eq!(
        linkify("[[Flying]] [[Ox]]", &names),
        format!("{} {}", link("Flying", "card/flying.toml"), link("Ox", "card/ox.toml"))
    );
    // A name the set doesn't have: the text alone.
    assert_eq!(linkify("[[Nobody Card]] here", &names), "Nobody Card here");
    // A Markdown link to a set file points at it.
    assert_eq!(
        linkify("[the giant](card/giant_of_hesterslid.toml)", &names),
        link("the giant", "card/giant_of_hesterslid.toml")
    );
}

#[test]
fn skips_short_and_common_names_and_unknown_ones() {
    let names = names();
    assert_eq!(linkify("An Ox with flying and Flying.", &names), "An Ox with flying and Flying.");
    assert_eq!(linkify("Giant of Nowhere", &names), "Giant of Nowhere");
}

#[test]
fn links_lore_pages_and_keywords() {
    let names = names();
    assert_eq!(
        linkify("Keiga, the Tide Star rises; the tide star sets.", &names),
        format!(
            "{} rises; {} sets.",
            link("Keiga, the Tide Star", "lore/characters/keiga.md"),
            link("the tide star", "lore/characters/keiga.md")
        )
    );
    assert_eq!(linkify("Undertow 2", &names), format!("{} 2", link("Undertow", "keywords/undertow.toml")));
    assert_eq!(linkify("characters/keiga.md", &names), link("characters/keiga.md", "lore/characters/keiga.md"));
}

#[test]
fn a_link_url_names_its_file() {
    assert_eq!(target("mtg-open:card/x.toml"), Some("card/x.toml"));
    assert_eq!(target("https://example.com"), None);
}

/// An answer streaming in is linked as the whole of it would be, at every
/// length it has on its way, fenced code and all, and anew when it starts
/// over.
#[test]
fn an_answer_streaming_in_is_linked_as_the_whole_of_it() {
    use crate::agent::mana_text::to_markdown;
    let names = names();
    let text = "Add Giant of Hesterslid and an Island.\n\nIt costs {2}{R}:  \n```toml\nname = \"Island\"\n```\n\
                ~~~\nIsland {G}\n~~~\nThen `Island` and Island again, {W}{U}.\n   \nDelver of Secrets, last";
    let mut streaming = super::Streaming::default();
    for end in (0..=text.len()).filter(|&end| text.is_char_boundary(end)) {
        let shown = &text[..end];
        assert_eq!(streaming.markdown(shown, &names), to_markdown(&linkify(shown, &names), false), "{shown:?}");
    }
    let other = "Another answer: Island\nand more";
    assert_eq!(streaming.markdown(other, &names), to_markdown(&linkify(other, &names), false));
}

/// How long an answer of 400 lines takes to link while it streams in, a
/// chunk of 40 characters at a time, as a redraw for each chunk did it
/// before (the whole answer each time) and does now: ignored, run with
/// `-- --ignored --nocapture an_answer_streaming_in_is_timed` (release).
#[test]
#[ignore = "timing"]
fn an_answer_streaming_in_is_timed() {
    use crate::agent::mana_text::to_markdown;
    let cards: Vec<(PathBuf, Card)> = (0..2_000)
        .map(|n| {
            (Path::new(ROOT).join(format!("card/c{n}.toml")), card(&format!("name = \"Stormcaller Number {n}\"\n")))
        })
        .collect();
    let names =
        LinkNames::build(Path::new(ROOT), cards.iter().map(|(path, card)| (path.as_path(), card)), std::iter::empty());
    let line =
        |n: usize| format!("- Stormcaller Number {n} costs {{2}}{{U}}: a flier that draws a card when it attacks.\n");
    let text: String = (0..400).map(line).collect();
    let ends: Vec<usize> =
        (40..text.len()).step_by(40).filter(|&end| text.is_char_boundary(end)).chain([text.len()]).collect();
    let started = std::time::Instant::now();
    for &end in &ends {
        std::hint::black_box(to_markdown(&linkify(&text[..end], &names), false));
    }
    let whole = started.elapsed();
    let started = std::time::Instant::now();
    let mut streaming = super::Streaming::default();
    for &end in &ends {
        std::hint::black_box(streaming.markdown(&text[..end], &names));
    }
    let now = started.elapsed();
    println!(
        "{} characters in {} chunks: linked whole each time {:.1} ms, as it comes {:.1} ms",
        text.len(),
        ends.len(),
        whole.as_secs_f64() * 1000.0,
        now.as_secs_f64() * 1000.0
    );
}
