//! The print run and booster tabs' header dropdowns as data, apart from
//! drawing them ([`super::run_header`]): which dropdowns a file has, what
//! each lists, which entry is ticked and what each does to the file's
//! text ([`apply`]), so they can be tested without a window. Every change
//! is a recipe edit ([`card::print_run::edit`], comments kept); none
//! regenerates.
//!
//! - A print run: its template, its order.
//! - Boosters: the booster type, grouping (sealed), foils and the Time
//!   Spiral slot, which runs feed each slot (one dropdown per slot,
//!   `common ← common-a + common-b`), and the extras.

use card::print_run::boosters::{self, Slot};
use card::print_run::edit::{self, int};
use card::print_run::{
    BoosterCount, Kind, Order, Paper, PrintSettings, ProxyCards, ProxyFilter, Quality, Recipe, Run, Template,
};

/// What a dropdown entry (or a number field) does.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum RunAction {
    // Print runs.
    Template(Template),
    Sheets(u32),
    Total(u32),
    /// One rarity's copies on a sheet: its `[sheet]` key and the number.
    Copies(&'static str, u32),
    Order(Order),
    // Boosters.
    Kind(Kind),
    Boosters(u32),
    /// `count = "fill"` (on), or back to a number of boosters.
    Fill(bool),
    /// Grouped per player, or not.
    Sealed(bool),
    Players(u32),
    PerPlayer(u32),
    FoilOneIn(u32),
    SpecialSlot(bool),
    /// Adds or takes out a run from a slot's `[sources]`.
    ToggleSource {
        slot: &'static str,
        run: String,
    },
    /// The slot's `[sources]` key taken out: it falls back.
    DefaultSource(&'static str),
    ExtraLands(u32),
    /// `None`: the set's basics.
    LandsRun(Option<String>),
    ExtraProxies(u32),
    /// `None`: a list of cards (kept as it is in the file).
    ProxyFilter(Option<ProxyFilter>),
    ProxyRun(Option<String>),
    // Both.
    /// A new seed.
    Reshuffle,
    Paper(Paper),
    Bleed(f32),
    Gap(f32),
    CropMarks,
    Backs,
    Quality(Quality),
    /// `split_every` (boosters) or `split_pages`; 0: one file.
    Split(u32),
}

/// A line of a dropdown.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Row {
    /// A section's name, greyed.
    Label(String),
    Separator,
    /// A choice, ticked when `checked`.
    Item {
        label: String,
        checked: bool,
        action: RunAction,
    },
}

fn item(label: impl Into<String>, checked: bool, action: RunAction) -> Row {
    Row::Item { label: label.into(), checked, action }
}

fn label(text: impl Into<String>) -> Row {
    Row::Label(text.into())
}

/// One dropdown: its button's id and label, and its rows.
pub(super) struct Menu {
    pub id: String,
    pub label: String,
    pub rows: Vec<Row>,
}

impl Menu {
    fn new(id: impl Into<String>, label: impl Into<String>, rows: Vec<Row>) -> Menu {
        Menu { id: id.into(), label: label.into(), rows }
    }
}

/// Choices of a number, the current one ticked (and added if it isn't one
/// of them).
fn numbers(
    current: u32,
    choices: &[u32],
    label: impl Fn(u32) -> String,
    action: impl Fn(u32) -> RunAction,
) -> Vec<Row> {
    let mut choices = choices.to_vec();
    if !choices.contains(&current) {
        choices.push(current);
        choices.sort();
    }
    choices.into_iter().map(|n| item(label(n), n == current, action(n))).collect()
}

fn foil_label(n: u32) -> String {
    if n == 0 { "No foils".into() } else { format!("1 booster in {n}") }
}

/// The slot keys a booster file shows a dropdown for: its slots' (in
/// order), then the wildcard's fallback when the slots don't have one.
pub(super) fn slot_keys(recipe: &Recipe) -> Vec<Slot> {
    let slots = boosters::slots_for(recipe.kind, &recipe.booster);
    let mut keys: Vec<Slot> = boosters::slot_counts(&slots).into_iter().map(|(s, _)| s).collect();
    if recipe.booster.foil_one_in > 0 && !keys.contains(&Slot::FoilWildcard) {
        keys.push(Slot::FoilWildcard);
    }
    keys
}

/// What a slot falls back to with no `[sources]` key, if anything.
fn fallback(slot: Slot) -> Option<&'static str> {
    match slot {
        Slot::Mythic => Some("the rare slot's runs"),
        Slot::CommonOrGuest => Some("the common and special slots' runs"),
        Slot::Wildcard => Some("the rare, uncommon and common slots' runs"),
        Slot::FoilWildcard => Some("the wildcard's runs"),
        _ => None,
    }
}

/// The header's dropdowns for `recipe`; `runs` are the set's print runs
/// (stem, name), for the slots' dropdowns. Its numbers are fields
/// ([`super::run_fields`]).
pub(super) fn menus(recipe: &Recipe, runs: &[(String, String)]) -> Vec<Menu> {
    if !recipe.kind.boosters() {
        let template = recipe.template;
        let rows = Template::ALL
            .iter()
            .map(|&t| item(format!("{} — {}", t.name(), t.detail()), t == template, RunAction::Template(t)))
            .collect();
        let order = recipe.sheet.order;
        return vec![
            Menu::new("run-template", template.name(), rows),
            Menu::new(
                "run-order",
                order.label(),
                Order::ALL.iter().map(|&o| item(o.label(), o == order, RunAction::Order(o))).collect(),
            ),
        ];
    }
    let mut menus = vec![Menu::new(
        "run-kind",
        recipe.kind.label(),
        Kind::BOOSTERS.iter().map(|&k| item(k.label(), k == recipe.kind, RunAction::Kind(k))).collect(),
    )];
    let fill = recipe.booster.count == BoosterCount::Fill;
    let sealed = recipe.sealed.is_some();
    menus.push(Menu::new(
        "run-count",
        if sealed {
            "Sealed".to_string()
        } else if fill {
            "As many as the runs fill".to_string()
        } else {
            "Boosters".to_string()
        },
        vec![
            item("A number of boosters", !fill && !sealed, RunAction::Fill(false)),
            item("As many as the runs fill", fill && !sealed, RunAction::Fill(true)),
            item("Sealed: players × boosters each", sealed, RunAction::Sealed(!sealed)),
        ],
    ));
    if matches!(recipe.kind, Kind::DraftBooster | Kind::ClassicBooster) {
        let foil = recipe.booster.foil_one_in;
        menus.push(Menu::new(
            "run-foils",
            if foil == 0 { "No foils".into() } else { format!("Foil 1 in {foil}") },
            numbers(foil, &[0, 6, 100], foil_label, RunAction::FoilOneIn),
        ));
    }
    if recipe.kind == Kind::ClassicBooster {
        let on = recipe.booster.special_slot;
        menus.push(Menu::new(
            "run-classic",
            if on { "Time Spiral slot" } else { "Classic" },
            vec![item("Time Spiral special slot (timeshifted)", on, RunAction::SpecialSlot(!on))],
        ));
    }
    for slot in slot_keys(recipe) {
        let key = slot.key();
        let listed = recipe.listed_sources(key);
        let feeding = card::print_run::collate::sources_for(recipe, slot);
        let mut rows = vec![label(format!("Print runs feeding the {key} slot"))];
        for (stem, title) in runs {
            let on = listed.is_some_and(|l| l.contains(stem));
            let shown = if title == stem { stem.clone() } else { format!("{title} ({stem})") };
            rows.push(item(shown, on, RunAction::ToggleSource { slot: key, run: stem.clone() }));
        }
        if runs.is_empty() {
            rows.push(label("No print runs yet: Print ▸ New Print Run…, or Size runs"));
        }
        if let Some(fallback) = fallback(slot) {
            rows.push(Row::Separator);
            rows.push(item(format!("Default: {fallback}"), listed.is_none(), RunAction::DefaultSource(key)));
        }
        let from = match (listed, feeding.len()) {
            (_, 0) => "none".to_string(),
            (None, 1) => format!("{} (default)", feeding[0]),
            (None, n) => format!("default ({n} runs)"),
            (Some(_), _) => feeding.join(" + "),
        };
        let warn = if feeding.is_empty() { " ⚠" } else { "" };
        menus.push(Menu::new(format!("run-source-{key}"), format!("{} ← {from}{warn}", slot.label()), rows));
    }
    let e = &recipe.extras;
    let filter = match &e.proxy_cards {
        ProxyCards::Filter(f) => Some(*f),
        ProxyCards::List(_) => None,
    };
    let mut rows = vec![label("Basic lands per booster")];
    rows.extend([0, 1, 2, 5].map(|n| item(format!("{n}"), e.basic_lands == n, RunAction::ExtraLands(n))));
    rows.push(label("Basic lands from"));
    rows.push(item("The set's basic lands (not a run)", e.lands_run.is_none(), RunAction::LandsRun(None)));
    for (stem, title) in runs {
        let on = e.lands_run.as_ref() == Some(stem);
        rows.push(item(format!("Print run {title}"), on, RunAction::LandsRun(Some(stem.clone()))));
    }
    rows.push(Row::Separator);
    rows.push(label("Proxies per booster"));
    rows.extend([0, 1, 2].map(|n| item(format!("{n}"), e.proxies == n, RunAction::ExtraProxies(n))));
    rows.push(label("Proxies from"));
    let listed = match &e.proxy_cards {
        ProxyCards::List(cards) => cards.len(),
        ProxyCards::Filter(_) => 0,
    };
    let from_run = e.proxy_run.is_some();
    rows.push(item(
        format!("The proxy_cards list ({listed})"),
        filter.is_none() && !from_run,
        RunAction::ProxyFilter(None),
    ));
    for (f, text) in [
        (ProxyFilter::Mythic, "Mythics"),
        (ProxyFilter::RarePlus, "Rares and mythics"),
        (ProxyFilter::UncommonPlus, "Uncommon and up"),
        (ProxyFilter::All, "Any card"),
    ] {
        rows.push(item(text, filter == Some(f) && !from_run, RunAction::ProxyFilter(Some(f))));
    }
    for (stem, title) in runs {
        let on = e.proxy_run.as_ref() == Some(stem);
        rows.push(item(format!("Print run {title}"), on, RunAction::ProxyRun(Some(stem.clone()))));
    }
    let mut text = Vec::new();
    if e.basic_lands > 0 {
        text.push(format!("+{} land{}", e.basic_lands, if e.basic_lands == 1 { "" } else { "s" }));
    }
    if e.proxies > 0 {
        text.push(format!("+{} prox{}", e.proxies, if e.proxies == 1 { "y" } else { "ies" }));
    }
    let text = if text.is_empty() { "No extras".into() } else { text.join(" ") };
    menus.push(Menu::new("run-extras", text, rows));
    menus
}

/// "Print setup": quality, paper, bleed, gap, splitting, crop marks and
/// card backs. `boosters`: split by boosters, else by pages.
pub(super) fn setup_menu(print: &PrintSettings, boosters: bool) -> Vec<Row> {
    let mut rows = vec![label("Quality")];
    rows.extend(Quality::ALL.iter().map(|&q| item(q.label(), print.quality == q, RunAction::Quality(q))));
    rows.push(label("Paper"));
    rows.extend(Paper::ALL.iter().map(|&paper| item(paper.label(), print.paper == paper, RunAction::Paper(paper))));
    rows.push(label("Bleed"));
    rows.extend([0., 1., 3.].map(|mm| item(format!("{mm} mm"), print.bleed_mm == mm, RunAction::Bleed(mm))));
    rows.push(label("Gap"));
    rows.extend([0., 2., 4.].map(|mm| item(format!("{mm} mm"), print.gap_mm == mm, RunAction::Gap(mm))));
    let (split, what, choices): (u32, &str, &[u32]) = if boosters {
        (print.split_every, "boosters", &[0, 8, 12, 24, 48])
    } else {
        (print.split_pages, "pages", &[0, 10, 25, 50])
    };
    rows.push(label(if boosters { "Files (split every N boosters)" } else { "Files (split every N pages)" }));
    rows.extend(numbers(
        split,
        choices,
        |n| if n == 0 { "One PDF".into() } else { format!("A PDF per {n} {what}") },
        RunAction::Split,
    ));
    rows.push(Row::Separator);
    rows.push(item("Crop marks", print.crop_marks, RunAction::CropMarks));
    rows.push(item("Card backs (back.png, mirrored for duplex)", print.backs, RunAction::Backs));
    rows
}

/// `action` applied to `text`, with a source of new seeds.
pub(super) fn apply(action: RunAction, text: &str, fresh_seed: impl FnOnce() -> u64) -> Result<String, String> {
    let (run, _) = Run::parse(text)?;
    let recipe = &run.recipe;
    let print = |change: &dyn Fn(&mut PrintSettings)| {
        let mut print = run.print.clone();
        change(&mut print);
        edit::set_print(text, &print)
    };
    let set = |path: &[&str], value: toml_edit::Value| edit::set_value(text, path, value);
    let run_name = |run: &Option<String>| toml_edit::Value::from(run.clone().unwrap_or_default());
    match action {
        RunAction::Template(t) => edit::set_template(text, t),
        RunAction::Sheets(n) => set(&["sheet", "sheets"], int(n)),
        RunAction::Total(n) => set(&["sheet", "total"], int(n)),
        RunAction::Copies(key, n) => set(&["sheet", key], int(n)),
        RunAction::Order(o) => set(&["sheet", "order"], o.key().into()),
        RunAction::Kind(kind) => set(&["kind"], kind.key().into()),
        RunAction::Boosters(n) => set(&["booster", "count"], int(n)),
        RunAction::Fill(true) => {
            let text = edit::remove_value(text, &["sealed"])?;
            edit::set_value(&text, &["booster", "count"], "fill")
        }
        RunAction::Fill(false) => {
            let n = recipe.booster_count().unwrap_or(card::print_run::DEFAULT_BOOSTERS);
            let text = edit::remove_value(text, &["sealed"])?;
            edit::set_value(&text, &["booster", "count"], int(n))
        }
        RunAction::Sealed(true) => {
            let text = edit::set_value(text, &["sealed", "players"], int(8))?;
            edit::set_value(&text, &["sealed", "boosters"], int(3))
        }
        RunAction::Sealed(false) => edit::remove_value(text, &["sealed"]),
        RunAction::Players(n) => set(&["sealed", "players"], int(n)),
        RunAction::PerPlayer(n) => set(&["sealed", "boosters"], int(n)),
        RunAction::FoilOneIn(n) => set(&["booster", "foil_one_in"], int(n)),
        RunAction::SpecialSlot(on) => set(&["booster", "special_slot"], on.into()),
        RunAction::ToggleSource { slot, run } => {
            let mut runs: Vec<String> = recipe.listed_sources(slot).map(<[String]>::to_vec).unwrap_or_default();
            match runs.iter().position(|r| *r == run) {
                Some(ix) => _ = runs.remove(ix),
                None => runs.push(run),
            }
            edit::set_sources(text, slot, &runs)
        }
        RunAction::DefaultSource(slot) => edit::set_sources(text, slot, &[]),
        RunAction::ExtraLands(n) => set(&["extras", "basic_lands"], int(n)),
        RunAction::LandsRun(run) => set(&["extras", "lands_run"], run_name(&run)),
        RunAction::ExtraProxies(n) => set(&["extras", "proxies"], int(n)),
        RunAction::ProxyFilter(filter) => {
            let text = edit::set_value(text, &["extras", "proxy_run"], "")?;
            match (filter, &recipe.extras.proxy_cards) {
                (Some(f), _) => edit::set_value(&text, &["extras", "proxy_cards"], f.key()),
                (None, ProxyCards::List(_)) => Ok(text),
                (None, ProxyCards::Filter(_)) => {
                    edit::set_value(&text, &["extras", "proxy_cards"], toml_edit::Value::Array(toml_edit::Array::new()))
                }
            }
        }
        RunAction::ProxyRun(run) => set(&["extras", "proxy_run"], run_name(&run)),
        RunAction::Reshuffle => set(&["seed"], int(fresh_seed() as i64)),
        RunAction::Paper(paper) => print(&|p| p.paper = paper),
        RunAction::Bleed(mm) => print(&|p| p.bleed_mm = mm),
        RunAction::Gap(mm) => print(&|p| p.gap_mm = mm),
        RunAction::CropMarks => print(&|p| p.crop_marks = !p.crop_marks),
        RunAction::Backs => print(&|p| p.backs = !p.backs),
        RunAction::Quality(q) => print(&|p| p.quality = q),
        RunAction::Split(n) if recipe.kind.boosters() => print(&|p| p.split_every = n),
        RunAction::Split(n) => print(&|p| p.split_pages = n),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOOSTERS: &str = "name = \"Night\"\nkind = \"draft-booster\" # the kind\nseed = 5\n\n[booster]\ncount = 24\n\n[sources]\nrare = [\"rare-sheet\"]\n\n[print]\npaper = \"a4\"\n";

    fn run(text: &str) -> Run {
        Run::parse(text).unwrap().0
    }

    fn runs() -> Vec<(String, String)> {
        ["rare-sheet", "common-a", "common-b"].iter().map(|s| (s.to_string(), s.to_string())).collect()
    }

    fn ticked(menu: &Menu) -> Vec<String> {
        menu.rows
            .iter()
            .filter_map(|row| match row {
                Row::Item { label, checked: true, .. } => Some(label.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn each_file_has_its_dropdowns() {
        let ids = |text: &str| menus(&run(text).recipe, &runs()).iter().map(|m| m.id.clone()).collect::<Vec<_>>();
        assert_eq!(
            ids(BOOSTERS),
            [
                "run-kind",
                "run-count",
                "run-foils",
                "run-source-rare",
                "run-source-uncommon",
                "run-source-common",
                "run-source-land",
                "run-extras"
            ]
        );
        assert_eq!(ids("kind = \"play-booster\"").len(), 10, "{:?}", ids("kind = \"play-booster\""));
        assert_eq!(ids("kind = \"print-run\""), ["run-template", "run-order"]);
        let menus = menus(&run(BOOSTERS).recipe, &runs());
        assert_eq!(ticked(&menus[0]), ["Draft Booster"]);
        assert_eq!(menus[3].label, "Rare ← rare-sheet");
        assert_eq!(ticked(&menus[3]), ["rare-sheet"]);
        assert_eq!(menus[5].label, "Common ← none ⚠");
        let setup = Menu::new("run-setup", "", setup_menu(&PrintSettings::default(), true));
        assert_eq!(ticked(&setup), ["Standard (300 dpi)", "A4", "0 mm", "0 mm", "One PDF", "Crop marks"]);
    }

    #[test]
    fn actions_edit_the_recipe_keeping_comments() {
        let text = |action| apply(action, BOOSTERS, || 77).unwrap();
        let boosters = text(RunAction::Boosters(36));
        assert_eq!(run(&boosters).recipe.booster_count(), Some(36));
        assert!(boosters.contains("# the kind"));
        assert_eq!(run(&text(RunAction::Reshuffle)).recipe.seed, 77);
        assert_eq!(run(&text(RunAction::Fill(true))).recipe.booster.count, BoosterCount::Fill);
        let sealed = run(&text(RunAction::Sealed(true))).recipe;
        assert_eq!(sealed.booster_count(), Some(24));
        let common = text(RunAction::ToggleSource { slot: "common", run: "common-a".into() });
        let common = apply(RunAction::ToggleSource { slot: "common", run: "common-b".into() }, &common, || 0).unwrap();
        assert_eq!(run(&common).recipe.listed_sources("common").unwrap(), ["common-a", "common-b"]);
        let off = apply(RunAction::ToggleSource { slot: "rare", run: "rare-sheet".into() }, &common, || 0).unwrap();
        assert_eq!(run(&off).recipe.listed_sources("rare"), None);
        let lands = run(&text(RunAction::LandsRun(Some("basic-lands".into())))).recipe;
        assert_eq!(lands.extras.lands_run.as_deref(), Some("basic-lands"));
        let filtered = text(RunAction::ProxyFilter(Some(ProxyFilter::RarePlus)));
        assert_eq!(run(&filtered).recipe.extras.proxy_cards, ProxyCards::Filter(ProxyFilter::RarePlus));
        let letter = text(RunAction::Paper(Paper::Letter));
        assert_eq!(run(&letter).print.paper, Paper::Letter);
        let split = run(&text(RunAction::Split(24))).print;
        assert_eq!((split.split_every, split.split_pages), (24, 0));
        // Print settings don't make the print out of date; the rest does.
        assert_eq!(run(&letter).hash, run(BOOSTERS).hash);
        assert_ne!(run(&boosters).hash, run(BOOSTERS).hash);
        // A print run's template and numbers.
        let sheet = card::print_run::templates::run_text("R", Template::Common, 1, 1, &PrintSettings::default());
        let rare = apply(RunAction::Template(Template::RareMythic), &sheet, || 0).unwrap();
        assert_eq!(run(&rare).recipe.sheet.copies.rare, 2);
        let three = apply(RunAction::Sheets(3), &rare, || 0).unwrap();
        assert_eq!(run(&three).recipe.sheet.sheets, 3);
        let more = apply(RunAction::Copies("mythic", 2), &three, || 0).unwrap();
        assert_eq!(run(&more).recipe.sheet.copies.mythic, 2);
    }
}
