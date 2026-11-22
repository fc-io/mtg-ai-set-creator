//! The configuration page's dropdowns as data, apart from drawing them
//! ([`super::run_config`], [`super::run_header`]'s `render_run_menu`):
//! what each lists, which entry is ticked and what each does to the
//! file's text ([`apply`]), so they can be tested without a window. Every
//! change is a recipe edit ([`card::print_run::edit`], comments kept);
//! none regenerates.
//!
//! - A print run: its template, its order.
//! - Boosters: the type (Play, Draft, Classic, Time Spiral or custom
//!   slots), the count (a number, fill, sealed), foils, which runs feed
//!   each slot (one dropdown per slot, `common-a + common-b`), where the
//!   extras come from.
//! - Both: print setup (quality, paper, bleed, gap, files).

use card::print_run::boosters::{self, Slot};
use card::print_run::edit::{self, int};
use card::print_run::{
    BoosterCount, Kind, Order, Paper, PrintSettings, ProxyCards, ProxyFilter, Quality, Recipe, Run, Template,
};

/// What a dropdown entry (or a number field) does.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum RunAction {
    // Print runs.
    Template(Template),
    Sheets(u32),
    Total(u32),
    /// One rarity's copies on a sheet: its `[sheet]` key and the number.
    Copies(&'static str, u32),
    Order(Order),
    // Boosters.
    Type(PackType),
    Boosters(u32),
    /// `count = "fill"` (on), or back to a number of boosters.
    Fill(bool),
    /// Grouped per player, or not.
    Sealed(bool),
    Players(u32),
    PerPlayer(u32),
    FoilOneIn(u32),
    /// `[booster] slots`: custom slots (on: the type's slots written out),
    /// or back to the type's.
    CustomSlots(bool),
    /// How many of a slot (its key) a custom booster has; 0 takes it out.
    SlotCount(&'static str, u32),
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
pub(crate) enum Row {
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
pub(crate) struct Menu {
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

/// What a booster file's packs are: a type's slots, or custom slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PackType {
    Play,
    Draft,
    Classic,
    /// Classic with Time Spiral's special (timeshifted) slot.
    TimeSpiral,
    Custom,
}

impl PackType {
    pub const ALL: [PackType; 5] =
        [PackType::Play, PackType::Draft, PackType::Classic, PackType::TimeSpiral, PackType::Custom];

    pub fn of(recipe: &Recipe) -> PackType {
        match recipe.kind {
            _ if !recipe.booster.slots.is_empty() => PackType::Custom,
            Kind::DraftBooster => PackType::Draft,
            Kind::ClassicBooster if recipe.booster.special_slot => PackType::TimeSpiral,
            Kind::ClassicBooster => PackType::Classic,
            _ => PackType::Play,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            PackType::Play => "Play Booster",
            PackType::Draft => "Draft Booster",
            PackType::Classic => "Classic Booster",
            PackType::TimeSpiral => "Classic, Time Spiral slot",
            PackType::Custom => "Custom slots",
        }
    }

    /// What's in the pack, in a line.
    pub fn detail(self) -> &'static str {
        match self {
            PackType::Play => {
                "14 cards (2024 on): 1 rare/mythic, 3 uncommons, 6 commons, 1 common or guest, 1 land, 1 wildcard, 1 foil wildcard."
            }
            PackType::Draft => "15 cards (2009–2023): 1 rare/mythic, 3 uncommons, 10 commons, 1 land; foils optional.",
            PackType::Classic => "15 cards (1993–2008): 1 rare, 3 uncommons, 11 commons.",
            PackType::TimeSpiral => "15 cards: 1 rare, 1 special (timeshifted), 3 uncommons, 10 commons.",
            PackType::Custom => {
                "You set how many of each slot a pack has (Planar Chaos, Future Sight, a cube in packs)."
            }
        }
    }
}

/// The booster type dropdown.
pub(super) fn type_menu(recipe: &Recipe) -> Menu {
    let current = PackType::of(recipe);
    let rows = PackType::ALL.iter().map(|&t| item(t.label(), t == current, RunAction::Type(t))).collect();
    Menu::new("run-kind", current.label(), rows)
}

/// How many boosters: a number, as many as the runs fill, or sealed.
pub(super) fn count_menu(recipe: &Recipe) -> Menu {
    let fill = recipe.booster.count == BoosterCount::Fill;
    let sealed = recipe.sealed.is_some();
    let label = match (sealed, fill) {
        (true, _) => "Sealed: players × boosters each",
        (false, true) => "As many as the print runs fill",
        (false, false) => "A number of boosters",
    };
    Menu::new(
        "run-count",
        label,
        vec![
            item("A number of boosters", !fill && !sealed, RunAction::Fill(false)),
            item("As many as the print runs fill", fill && !sealed, RunAction::Fill(true)),
            item("Sealed: players × boosters each", sealed, RunAction::Sealed(!sealed)),
        ],
    )
}

/// Foils (draft and classic boosters), else `None`.
pub(super) fn foils_menu(recipe: &Recipe) -> Option<Menu> {
    if !matches!(recipe.kind, Kind::DraftBooster | Kind::ClassicBooster) || !recipe.booster.slots.is_empty() {
        return None;
    }
    let foil = recipe.booster.foil_one_in;
    Some(Menu::new("run-foils", foil_label(foil), numbers(foil, &[0, 6, 100], foil_label, RunAction::FoilOneIn)))
}

/// One dropdown per slot key ([`slot_keys`]): the set's runs to tick,
/// and the default when the slot falls back; labelled `rare-sheet`,
/// `default (4 runs)`, `none ⚠`.
pub(super) fn source_menus(recipe: &Recipe, runs: &[(String, String)]) -> Vec<(Slot, Menu)> {
    let mut menus = Vec::new();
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
            (_, 0) => "none ⚠".to_string(),
            (None, 1) => format!("{} (default)", feeding[0]),
            (None, n) => format!("default ({n} runs)"),
            (Some(_), _) => feeding.join(" + "),
        };
        menus.push((slot, Menu::new(format!("run-source-{key}"), from, rows)));
    }
    menus
}

/// Where the extra basic lands come from: the set's, or a run.
pub(super) fn lands_from_menu(recipe: &Recipe, runs: &[(String, String)]) -> Menu {
    let e = &recipe.extras;
    let mut rows = vec![item("The set's basic lands (not a run)", e.lands_run.is_none(), RunAction::LandsRun(None))];
    for (stem, title) in runs {
        let on = e.lands_run.as_ref() == Some(stem);
        rows.push(item(format!("Print run {title}"), on, RunAction::LandsRun(Some(stem.clone()))));
    }
    let label = match &e.lands_run {
        Some(run) => format!("Print run {}", run_title(runs, run)),
        None => "The set's basic lands".into(),
    };
    Menu::new("run-lands-from", label, rows)
}

/// Where the proxies come from: the `proxy_cards` list, a filter or a run.
pub(super) fn proxies_from_menu(recipe: &Recipe, runs: &[(String, String)]) -> Menu {
    let e = &recipe.extras;
    let from_run = e.proxy_run.is_some();
    let (filter, listed) = match &e.proxy_cards {
        ProxyCards::Filter(f) => (Some(*f), 0),
        ProxyCards::List(cards) => (None, cards.len()),
    };
    let list = format!("The proxy_cards list ({listed})");
    let mut rows = vec![item(list.clone(), filter.is_none() && !from_run, RunAction::ProxyFilter(None))];
    let mut label = list;
    for (f, text) in PROXY_FILTERS {
        let on = filter == Some(f) && !from_run;
        if on {
            label = text.into();
        }
        rows.push(item(text, on, RunAction::ProxyFilter(Some(f))));
    }
    for (stem, title) in runs {
        let on = e.proxy_run.as_ref() == Some(stem);
        rows.push(item(format!("Print run {title}"), on, RunAction::ProxyRun(Some(stem.clone()))));
    }
    if let Some(run) = &e.proxy_run {
        label = format!("Print run {}", run_title(runs, run));
    }
    Menu::new("run-proxies-from", label, rows)
}

const PROXY_FILTERS: [(ProxyFilter, &str); 4] = [
    (ProxyFilter::Mythic, "Mythics"),
    (ProxyFilter::RarePlus, "Rares and mythics"),
    (ProxyFilter::UncommonPlus, "Uncommon and up"),
    (ProxyFilter::All, "Any card"),
];

/// Run `stem`'s name, as the set's runs have it.
fn run_title<'a>(runs: &'a [(String, String)], stem: &'a str) -> &'a str {
    runs.iter().find(|(s, _)| s == stem).map_or(stem, |(_, title)| title.as_str())
}

/// A print run's template dropdown.
pub(super) fn template_menu(recipe: &Recipe) -> Menu {
    let template = recipe.template;
    let rows = Template::ALL
        .iter()
        .map(|&t| item(format!("{} — {}", t.name(), t.detail()), t == template, RunAction::Template(t)))
        .collect();
    Menu::new("run-template", template.name(), rows)
}

/// A print run's order dropdown.
pub(super) fn order_menu(recipe: &Recipe) -> Menu {
    let order = recipe.sheet.order;
    let rows = Order::ALL.iter().map(|&o| item(o.label(), o == order, RunAction::Order(o))).collect();
    Menu::new("run-order", order.label(), rows)
}

/// Print setup's dropdowns: quality, paper, bleed, gap and files
/// (`boosters`: a PDF per N boosters, else per N pages). Crop marks and
/// backs are switches.
pub(super) fn setup_menus(print: &PrintSettings, boosters: bool) -> Vec<Menu> {
    let mm = |id: &str, current: f32, choices: [f32; 3], action: fn(f32) -> RunAction| {
        let mut choices = choices.to_vec();
        if !choices.contains(&current) {
            choices.push(current);
            choices.sort_by(f32::total_cmp);
        }
        let rows = choices.into_iter().map(|v| item(format!("{v} mm"), v == current, action(v))).collect();
        Menu::new(id, format!("{current} mm"), rows)
    };
    let (split, what, choices): (u32, &str, &[u32]) = if boosters {
        (print.split_every, "boosters", &[0, 8, 12, 24, 48])
    } else {
        (print.split_pages, "pages", &[0, 10, 25, 50])
    };
    let split_label = |n: u32| if n == 0 { "One PDF".into() } else { format!("A PDF per {n} {what}") };
    vec![
        Menu::new(
            "run-quality",
            print.quality.label(),
            Quality::ALL.iter().map(|&q| item(q.label(), print.quality == q, RunAction::Quality(q))).collect(),
        ),
        Menu::new(
            "run-paper",
            print.paper.label(),
            Paper::ALL.iter().map(|&p| item(p.label(), print.paper == p, RunAction::Paper(p))).collect(),
        ),
        mm("run-bleed", print.bleed_mm, [0., 1., 3.], RunAction::Bleed),
        mm("run-gap", print.gap_mm, [0., 2., 4.], RunAction::Gap),
        Menu::new("run-split", split_label(split), numbers(split, choices, split_label, RunAction::Split)),
    ]
}

/// `slots` entries for `counts`: `["rare", "uncommon 3", "common 10"]`.
fn slot_specs(counts: &[(Slot, usize)]) -> toml_edit::Value {
    let specs: Vec<String> = counts
        .iter()
        .map(|&(slot, n)| if n == 1 { slot.key().to_string() } else { format!("{} {n}", slot.key()) })
        .collect();
    edit::strings(&specs)
}

/// `action` applied to `text`, with a source of new seeds.
pub(crate) fn apply(action: RunAction, text: &str, fresh_seed: impl FnOnce() -> u64) -> Result<String, String> {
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
        RunAction::Type(PackType::Custom) => apply(RunAction::CustomSlots(true), text, fresh_seed),
        RunAction::Type(t) => {
            let kind = match t {
                PackType::Draft => Kind::DraftBooster,
                PackType::Classic | PackType::TimeSpiral => Kind::ClassicBooster,
                _ => Kind::PlayBooster,
            };
            let text = edit::remove_value(text, &["booster", "slots"])?;
            let text = edit::set_value(&text, &["kind"], kind.key())?;
            match t {
                PackType::Classic | PackType::TimeSpiral => {
                    edit::set_value(&text, &["booster", "special_slot"], t == PackType::TimeSpiral)
                }
                _ => Ok(text),
            }
        }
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
        RunAction::CustomSlots(true) => {
            let slots = boosters::slots_for(recipe.kind, &recipe.booster);
            edit::set_value(text, &["booster", "slots"], slot_specs(&boosters::slot_counts(&slots)))
        }
        RunAction::CustomSlots(false) => edit::remove_value(text, &["booster", "slots"]),
        RunAction::SlotCount(key, n) => {
            let slot = Slot::from_key(key).ok_or_else(|| format!("no slot {key}"))?;
            let mut counts = boosters::slot_counts(&boosters::slots_for(recipe.kind, &recipe.booster));
            match counts.iter().position(|(s, _)| *s == slot) {
                Some(ix) if n == 0 => _ = counts.remove(ix),
                Some(ix) => counts[ix].1 = n as usize,
                None if n > 0 => counts.push((slot, n as usize)),
                None => {}
            }
            if counts.is_empty() {
                return Err("A booster needs at least one slot".into());
            }
            edit::set_value(text, &["booster", "slots"], slot_specs(&counts))
        }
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
    fn each_setting_has_its_dropdown() {
        let recipe = run(BOOSTERS).recipe;
        assert_eq!(ticked(&type_menu(&recipe)), ["Draft Booster"]);
        assert_eq!(ticked(&count_menu(&recipe)), ["A number of boosters"]);
        assert_eq!(foils_menu(&recipe).unwrap().label, "No foils");
        assert!(foils_menu(&run("kind = \"play-booster\"").recipe).is_none());
        let sources = source_menus(&recipe, &runs());
        let keys: Vec<_> = sources.iter().map(|(slot, _)| slot.key()).collect();
        assert_eq!(keys, ["rare", "uncommon", "common", "land"]);
        assert_eq!(sources[0].1.label, "rare-sheet");
        assert_eq!(ticked(&sources[0].1), ["rare-sheet"]);
        assert_eq!(sources[2].1.label, "none ⚠");
        assert_eq!(source_menus(&run("kind = \"play-booster\"").recipe, &runs()).len(), 7);
        assert_eq!(lands_from_menu(&recipe, &runs()).label, "The set's basic lands");
        assert_eq!(proxies_from_menu(&recipe, &runs()).label, "The proxy_cards list (0)");
        let setup = setup_menus(&PrintSettings::default(), true);
        let labels: Vec<_> = setup.iter().map(|m| m.label.as_str()).collect();
        assert_eq!(labels, ["Standard (300 dpi)", "A4", "0 mm", "0 mm", "One PDF"]);
        let sheet = run("kind = \"print-run\"").recipe;
        assert_eq!(order_menu(&sheet).id, "run-order");
        assert_eq!(template_menu(&sheet).id, "run-template");
    }

    #[test]
    fn the_booster_type_sets_kind_special_slot_and_slots() {
        let text = |t, from: &str| apply(RunAction::Type(t), from, || 0).unwrap();
        let ts = run(&text(PackType::TimeSpiral, BOOSTERS)).recipe;
        assert_eq!((ts.kind, ts.booster.special_slot), (Kind::ClassicBooster, true));
        assert_eq!(PackType::of(&ts), PackType::TimeSpiral);
        let custom = text(PackType::Custom, BOOSTERS);
        assert_eq!(PackType::of(&run(&custom).recipe), PackType::Custom);
        let play = run(&text(PackType::Play, &custom)).recipe;
        assert_eq!((play.kind, play.booster.slots.len()), (Kind::PlayBooster, 0));
        assert!(text(PackType::Play, &custom).contains("# the kind"));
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

    #[test]
    fn custom_slots_write_the_slots_key() {
        let custom = apply(RunAction::CustomSlots(true), BOOSTERS, || 0).unwrap();
        assert!(custom.contains("slots = [\"rare\", \"uncommon 3\", \"common 10\", \"land\"]"), "{custom}");
        assert!(custom.contains("# the kind"));
        let fewer = apply(RunAction::SlotCount("common", 8), &custom, || 0).unwrap();
        let fewer = apply(RunAction::SlotCount("land", 0), &fewer, || 0).unwrap();
        let more = apply(RunAction::SlotCount("wildcard", 2), &fewer, || 0).unwrap();
        let slots = card::print_run::boosters::slots_for(run(&more).recipe.kind, &run(&more).recipe.booster);
        assert_eq!(slots.len(), 1 + 3 + 8 + 2);
        assert!(!slots.contains(&Slot::Land));
        assert!(
            apply(RunAction::SlotCount("rare", 0), "kind = \"draft-booster\"\n[booster]\nslots = [\"rare\"]\n", || 0)
                .is_err()
        );
        let back = run(&apply(RunAction::CustomSlots(false), &more, || 0).unwrap()).recipe;
        assert!(back.booster.slots.is_empty());
    }
}
