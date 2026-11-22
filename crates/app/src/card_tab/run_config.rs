//! The print run and booster tabs' configuration page as data, apart
//! from drawing it ([`super::run_config_view`]): its sections (a booster
//! file's type, count, sources, extras, seed and print setup; a run's
//! template, copies, listed cards, order and print setup), each setting
//! with a line or two of plain instructions and its control: a dropdown
//! ([`super::run_menu`]), a number field ([`super::run_fields`]), a
//! switch or a button. Every control is a recipe edit, written straight
//! to the file (comments kept), so the print shows as out of date until
//! it is generated.

use card::print_run::boosters::Slot;
use card::print_run::{Order, PrintSettings, Recipe};

use super::run_fields::SLOT_FIELDS;
use super::run_menu::{self, Menu, PackType, RunAction};

/// A setting's control.
pub(crate) enum Control {
    Menu(Menu),
    /// A number field, by its id ([`super::run_fields::fields`]).
    Field(&'static str),
    Switch {
        id: &'static str,
        on: bool,
        action: RunAction,
    },
    /// Size runs for this many boosters (`None`: no number to size for yet).
    SizeRuns(Option<u32>),
    /// The seed, and Reshuffle.
    Reshuffle(u64),
    /// Opens the TOML, where lists are edited.
    EditToml,
}

/// One row: what it is, how it works, its control.
pub(crate) struct Setting {
    pub label: String,
    /// One line, or a few (`\n`).
    pub help: String,
    pub control: Control,
}

/// A card on the page: a heading, what the section is for, its settings.
pub(crate) struct Section {
    pub title: &'static str,
    pub help: &'static str,
    pub settings: Vec<Setting>,
}

fn setting(label: impl Into<String>, help: impl Into<String>, control: Control) -> Setting {
    Setting { label: label.into(), help: help.into(), control }
}

/// The page's sections for `recipe` (printed with `print`); `runs` are
/// the set's print runs (stem, name); `made` how many boosters the file
/// has now, for Size runs when it fills.
pub(super) fn sections(
    recipe: &Recipe,
    print: &PrintSettings,
    runs: &[(String, String)],
    made: Option<u32>,
) -> Vec<Section> {
    if recipe.kind.boosters() { booster_sections(recipe, print, runs, made) } else { run_sections(recipe, print) }
}

fn booster_sections(
    recipe: &Recipe,
    print: &PrintSettings,
    runs: &[(String, String)],
    made: Option<u32>,
) -> Vec<Section> {
    let current = PackType::of(recipe);
    let types: Vec<String> = PackType::ALL
        .iter()
        .map(|&t| format!("{}{}: {}", if t == current { "▸ " } else { "" }, t.label(), t.detail()))
        .collect();
    let mut kind = vec![setting("Type", types.join("\n"), Control::Menu(run_menu::type_menu(recipe)))];
    if let Some(foils) = run_menu::foils_menu(recipe) {
        kind.push(setting(
            "Foils",
            "A foil of any rarity replaces the last common in 1 booster in this many.",
            Control::Menu(foils),
        ));
    }
    if current == PackType::Custom {
        for (ix, key) in Slot::KEYS.into_iter().enumerate() {
            let slot = Slot::from_key(key).expect("a slot key");
            kind.push(setting(slot.label(), slot_help(slot), Control::Field(SLOT_FIELDS[ix])));
        }
    }

    let mut count = vec![setting(
        "Make",
        "A number: exactly that many. Fill: as many whole boosters as the print runs' cards make. \
         Sealed: players × boosters each, labelled per player.",
        Control::Menu(run_menu::count_menu(recipe)),
    )];
    if recipe.sealed.is_some() {
        count.push(setting("Players", "How many people play.", Control::Field("run-players")));
        count.push(setting(
            "Boosters per player",
            "Usually 6 for sealed deck, 3 for a draft.",
            Control::Field("run-per-player"),
        ));
    } else if recipe.booster_count().is_some() {
        count.push(setting("Boosters", "How many packs to make.", Control::Field("run-boosters")));
    }

    let mut sources: Vec<Setting> = run_menu::source_menus(recipe, runs)
        .into_iter()
        .map(|(slot, menu)| setting(slot.label(), slot_help(slot), Control::Menu(menu)))
        .collect();
    let size_for = recipe.booster_count().or(made).filter(|n| *n > 0);
    sources.push(setting(
        match size_for {
            Some(n) => format!("Size runs for {n} boosters"),
            None => "Size runs".to_string(),
        },
        "Sets each run's number of sheets so the runs make exactly this many boosters, with real sheet ratios \
         (rares twice as often as mythics), makes runs for slots that have none, then generates the boosters.",
        Control::SizeRuns(size_for),
    ));

    vec![
        Section { title: "Booster type", help: "What each pack holds.", settings: kind },
        Section {
            title: "Number of boosters",
            help: "How many packs to make, or a sealed event's packs per player.",
            settings: count,
        },
        Section {
            title: "Sources",
            help: "Each slot takes its cards from print runs (the sheets you print). Tick the runs a slot takes \
                   from; a slot left on Default falls back as its line says.",
            settings: sources,
        },
        Section {
            title: "Extras per booster",
            help: "Added to every booster after its cards: basic lands to build decks with, and proxies.",
            settings: vec![
                setting("Basic lands", "How many basic lands each booster gets.", Control::Field("run-extra-lands")),
                setting(
                    "Lands from",
                    "The set's basic land cards, or a print run of them (then they count against that run).",
                    Control::Menu(run_menu::lands_from_menu(recipe, runs)),
                ),
                setting("Proxies", "How many proxy cards each booster gets.", Control::Field("run-extra-proxies")),
                setting(
                    "Proxies from",
                    "The proxy_cards list in the file, every card of a rarity and up, or a print run, in its order.",
                    Control::Menu(run_menu::proxies_from_menu(recipe, runs)),
                ),
            ],
        },
        seed_section(recipe.seed, "The same seed and print runs always make the same boosters."),
        print_section(print, true),
    ]
}

fn run_sections(recipe: &Recipe, print: &PrintSettings) -> Vec<Section> {
    let copies = [
        ("Mythic", "run-copies-mythic"),
        ("Rare", "run-copies-rare"),
        ("Uncommon", "run-copies-uncommon"),
        ("Common", "run-copies-common"),
        ("Special", "run-copies-special"),
        ("Basic lands", "run-copies-lands"),
    ];
    let mut sheet = vec![setting("Sheets", "How many times the sheet is printed.", Control::Field("run-sheets"))];
    for (label, id) in copies {
        let what = label.to_lowercase();
        sheet.push(setting(label, format!("Copies of each {what} card on one sheet (0: none)."), Control::Field(id)));
    }
    sheet.push(setting(
        "Stop at",
        "Stop after this many copies, a partial last sheet; 0 prints whole sheets.",
        Control::Field("run-total"),
    ));
    let s = &recipe.sheet;
    let listed = format!(
        "{} listed card{} · {} per-card count{} · {} excluded{}. Lists are edited in the file.",
        s.cards.len(),
        plural(s.cards.len()),
        recipe.counts.len(),
        plural(recipe.counts.len()),
        recipe.exclude.len(),
        if s.parts > 1 { format!(" · part {} of {}", s.part, s.parts) } else { String::new() },
    );
    let mut sections = vec![
        Section {
            title: "Template",
            help: "Where the run started. Picking one fills in the copies per rarity below.",
            settings: vec![setting(
                "Template",
                recipe.template.detail(),
                Control::Menu(run_menu::template_menu(recipe)),
            )],
        },
        Section {
            title: "Copies on a sheet",
            help: "One sheet holds these copies of each card of a rarity; the run prints the sheet this many times.",
            settings: sheet,
        },
        Section {
            title: "Listed cards and overrides",
            help: "Cards added by name (cards), per-card copies (counts) and cards left out (exclude).",
            settings: vec![setting("In this run", listed, Control::EditToml)],
        },
        Section {
            title: "Order",
            help: "The order the copies print in.",
            settings: vec![setting(
                "Order",
                "Print sheets: shuffled and striped like a real sheet. By rarity, by name, or as listed.",
                Control::Menu(run_menu::order_menu(recipe)),
            )],
        },
    ];
    if s.order == Order::Sheets {
        sections.push(seed_section(recipe.seed, "The same seed always lays the sheet out the same way."));
    }
    sections.push(print_section(print, false));
    sections
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

fn seed_section(seed: u64, help: &'static str) -> Section {
    Section {
        title: "Seed",
        help,
        settings: vec![setting("Seed", "Reshuffle picks a new seed: a different shuffle.", Control::Reshuffle(seed))],
    }
}

pub(crate) fn print_section(print: &PrintSettings, boosters: bool) -> Section {
    let helps = [
        "How sharp the cards are drawn; higher is slower and makes bigger files.",
        "The page size; 9 cards (3 × 3) to a page.",
        "Art printed past the cut line, so a slightly off cut shows no white edge; 3 mm for print shops.",
        "Space between cards; leave one with bleed so the cards' edges don't touch.",
        if boosters {
            "Split a big job into several PDFs, by boosters."
        } else {
            "Split a big job into several PDFs, by pages."
        },
    ];
    let labels = ["Quality", "Paper", "Bleed", "Gap", "Files"];
    let mut settings: Vec<Setting> = run_menu::setup_menus(print, boosters)
        .into_iter()
        .zip(labels.into_iter().zip(helps))
        .map(|(menu, (label, help))| setting(label, help, Control::Menu(menu)))
        .collect();
    settings.push(setting(
        "Crop marks",
        "Short lines in the margins showing where to cut.",
        Control::Switch { id: "run-crop-marks", on: print.crop_marks, action: RunAction::CropMarks },
    ));
    settings.push(setting(
        "Card backs",
        "A page of back.png after each page, mirrored for double-sided printing.",
        Control::Switch { id: "run-backs", on: print.backs, action: RunAction::Backs },
    ));
    Section {
        title: "Print setup",
        help: "How the PDF is laid out. It doesn't change the cards, so it never makes the print out of date.",
        settings,
    }
}

/// What a slot takes, and where it falls back to.
fn slot_help(slot: Slot) -> &'static str {
    match slot {
        Slot::RareOrMythic => "A rare or mythic: whichever comes next on the rare sheet.",
        Slot::Mythic => "A mythic. Default: the rare slot's runs.",
        Slot::Uncommon => "An uncommon.",
        Slot::Common => "A common.",
        Slot::CommonOrGuest => {
            "A common, or a special guest in 1.5% of boosters. Default: the common and special runs."
        }
        Slot::Special => "A special-rarity card (Time Spiral's timeshifted slot).",
        Slot::Land => "A basic land.",
        Slot::Wildcard => "Any rarity (C 8/24, U 13/24, R/M 3/24). Default: the rare, uncommon and common runs.",
        Slot::FoilWildcard => "A wildcard marked foil. Default: the wildcard's runs.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use card::print_run::Run;

    fn titles(text: &str) -> Vec<&'static str> {
        let run = Run::parse(text).unwrap().0;
        sections(&run.recipe, &run.print, &[], None).iter().map(|s| s.title).collect()
    }

    fn labels(text: &str, title: &str) -> Vec<String> {
        let run = Run::parse(text).unwrap().0;
        let sections = sections(&run.recipe, &run.print, &[], Some(12));
        let section = sections.into_iter().find(|s| s.title == title).unwrap();
        section.settings.into_iter().map(|s| s.label).collect()
    }

    #[test]
    fn each_file_has_its_sections() {
        assert_eq!(
            titles("kind = \"play-booster\""),
            ["Booster type", "Number of boosters", "Sources", "Extras per booster", "Seed", "Print setup"]
        );
        assert_eq!(
            titles("kind = \"print-run\""),
            ["Template", "Copies on a sheet", "Listed cards and overrides", "Order", "Seed", "Print setup"]
        );
        // A run in name order has no shuffle, so no seed.
        assert!(!titles("kind = \"print-run\"\n[sheet]\norder = \"name\"\n").contains(&"Seed"));
    }

    #[test]
    fn settings_follow_the_recipe() {
        assert_eq!(labels("kind = \"draft-booster\"", "Booster type"), ["Type", "Foils"]);
        assert_eq!(labels("kind = \"play-booster\"", "Booster type"), ["Type"]);
        let custom = "kind = \"draft-booster\"\n[booster]\nslots = [\"rare\", \"common 10\"]\n";
        assert_eq!(labels(custom, "Booster type").len(), 1 + 9);
        assert_eq!(labels("kind = \"draft-booster\"", "Number of boosters"), ["Make", "Boosters"]);
        let sealed = "kind = \"draft-booster\"\n[sealed]\nplayers = 4\n";
        assert_eq!(labels(sealed, "Number of boosters"), ["Make", "Players", "Boosters per player"]);
        let fill = "kind = \"draft-booster\"\n[booster]\ncount = \"fill\"\n";
        assert_eq!(labels(fill, "Number of boosters"), ["Make"]);
        // Fill sizes for the boosters it made.
        assert_eq!(labels(fill, "Sources"), ["Rare", "Uncommon", "Common", "Land", "Size runs for 12 boosters"]);
        let print = labels("kind = \"draft-booster\"", "Print setup");
        assert_eq!(print, ["Quality", "Paper", "Bleed", "Gap", "Files", "Crop marks", "Card backs"]);
    }

    #[test]
    fn every_setting_explains_itself() {
        for text in ["kind = \"play-booster\"", "kind = \"print-run\"", "kind = \"classic-booster\""] {
            let run = Run::parse(text).unwrap().0;
            for section in sections(&run.recipe, &run.print, &[], None) {
                assert!(!section.help.is_empty(), "{}", section.title);
                for s in section.settings {
                    assert!(!s.help.is_empty(), "{}", s.label);
                }
            }
        }
    }

    #[test]
    fn a_config_edit_makes_the_boosters_stale_until_generated() {
        use super::super::{run_menu::apply, run_state::RunState};
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sample-set");
        let path = root.join("boosters/draft-night.toml");
        let text = std::fs::read_to_string(&path).unwrap();
        let stale = |text: &str| RunState::read(&path, text).unwrap().warnings.iter().any(|w| w.stale());
        let (fresh, _) = card::print_run::generate::generate_text(&root, &text).unwrap();
        assert!(!stale(&fresh));
        // Extras from the page: the recipe key written, comments kept, out of date.
        let edited = apply(RunAction::ExtraProxies(2), &fresh, || 0).unwrap();
        assert!(edited.contains("proxies = 2"), "{edited}");
        assert_eq!(fresh.matches('#').count(), edited.matches('#').count());
        assert!(stale(&edited));
        // Print setup doesn't make it out of date.
        assert!(!stale(&apply(RunAction::CropMarks, &fresh, || 0).unwrap()));
        // Generate Boosters: up to date again, with the extra proxies.
        let (generated, _) = card::print_run::generate::generate_text(&root, &edited).unwrap();
        assert!(!stale(&generated));
        let run = card::print_run::Run::parse(&generated).unwrap().0;
        assert_eq!(run.recipe.extras.proxies, 2);
    }
}
