//! The Print Run tab's header dropdowns as data, apart from drawing them
//! ([`super::run_header`]): which dropdowns a kind has, what each lists,
//! which entry is ticked and what each does to the run file's text
//! ([`apply`]), so they can be tested without a window. Every change is a
//! recipe edit ([`card::print_run::edit`], comments kept); none
//! regenerates.

use card::print_run::edit::{self, int};
use card::print_run::{Kind, Mythics, Order, Paper, PoolCounts, PrintSettings, ProxyCards, ProxyFilter, Recipe, Run};

/// What a dropdown entry does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum RunAction {
    Kind(Kind),
    Boosters(u32),
    Players(u32),
    PerPlayer(u32),
    SealedBooster(Kind),
    FoilOneIn(u32),
    Mythics(Mythics),
    SpecialSlot(bool),
    Copies(u32),
    PlaysetLands(u32),
    PlaysetOrder(Order),
    Pool(PoolCounts),
    PoolOrder(Order),
    ProxiesAll(u32),
    ProxiesOrder(Order),
    ExtraLands(u32),
    ExtraProxies(u32),
    /// `None`: a list of cards (kept as it is in the file).
    ProxyFilter(Option<ProxyFilter>),
    /// A new seed.
    Reshuffle,
    Paper(Paper),
    Bleed(f32),
    Gap(f32),
    CropMarks,
    Backs,
}

/// A line of a dropdown.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Row {
    /// A section's name, greyed.
    Label(&'static str),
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

/// One dropdown: its button's id and label, and its rows.
pub(super) struct Menu {
    pub id: &'static str,
    pub label: String,
    pub rows: Vec<Row>,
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

/// Pool presets: the default cube-like pool, a bigger one for 8 players.
pub(super) const POOL_PRESETS: [(&str, PoolCounts); 3] = [
    ("Default", PoolCounts { mythic: 1, rare: 1, uncommon: 2, common: 6, special: 1, basic_land: 0 }),
    ("Singleton", PoolCounts { mythic: 1, rare: 1, uncommon: 1, common: 1, special: 1, basic_land: 0 }),
    ("Large", PoolCounts { mythic: 1, rare: 2, uncommon: 4, common: 10, special: 1, basic_land: 0 }),
];

fn foil_label(n: u32) -> String {
    if n == 0 { "No foils".into() } else { format!("1 booster in {n}") }
}

/// The header's dropdowns for `recipe`: the kind, then the kind's own
/// numbers, then extras for boosters.
pub(super) fn menus(recipe: &Recipe) -> Vec<Menu> {
    let mut menus = vec![Menu {
        id: "run-kind",
        label: recipe.kind.label().to_string(),
        rows: Kind::ALL.iter().map(|&k| item(k.label(), k == recipe.kind, RunAction::Kind(k))).collect(),
    }];
    let s = |n: u32| if n == 1 { "" } else { "s" };
    let booster = recipe.booster_kind();
    match recipe.kind {
        Kind::Sealed => {
            let sealed = &recipe.sealed;
            menus.push(Menu {
                id: "run-players",
                label: format!("{} player{}", sealed.players, s(sealed.players)),
                rows: numbers(sealed.players, &[1, 2, 4, 6, 8], |n| format!("{n} player{}", s(n)), RunAction::Players),
            });
            menus.push(Menu {
                id: "run-per-player",
                label: format!("{} booster{} each", sealed.boosters, s(sealed.boosters)),
                rows: numbers(sealed.boosters, &[3, 4, 6], |n| format!("{n} each"), RunAction::PerPlayer),
            });
            menus.push(Menu {
                id: "run-sealed-booster",
                label: sealed.booster.label().to_string(),
                rows: Kind::BOOSTERS
                    .iter()
                    .map(|&k| item(k.label(), k == sealed.booster, RunAction::SealedBooster(k)))
                    .collect(),
            });
        }
        kind if kind.boosters() => {
            let count = recipe.booster.count;
            menus.push(Menu {
                id: "run-boosters",
                label: format!("{count} booster{}", s(count)),
                rows: numbers(
                    count,
                    &[1, 6, 12, 18, 24, 36, 48],
                    |n| format!("{n} booster{}", s(n)),
                    RunAction::Boosters,
                ),
            });
        }
        Kind::Playset => {
            let p = &recipe.playset;
            menus.push(Menu {
                id: "run-copies",
                label: format!("{}× each", p.copies),
                rows: numbers(p.copies, &[1, 2, 3, 4], |n| format!("{n}× each"), RunAction::Copies),
            });
            menus.push(Menu {
                id: "run-playset-lands",
                label: format!("{}× basic lands", p.basic_lands),
                rows: numbers(
                    p.basic_lands,
                    &[0, 4, 10, 20],
                    |n| format!("{n}× each basic land"),
                    RunAction::PlaysetLands,
                ),
            });
            menus.push(order_menu(p.order, &[Order::Name, Order::Rarity], RunAction::PlaysetOrder));
        }
        Kind::Pool => {
            let counts = recipe.pool.counts;
            let mut rows: Vec<Row> = POOL_PRESETS
                .iter()
                .map(|(name, preset)| {
                    item(format!("{name} ({})", preset.label()), *preset == counts, RunAction::Pool(*preset))
                })
                .collect();
            rows.push(Row::Label("Other counts: [pool] in the TOML"));
            menus.push(Menu { id: "run-pool", label: counts.label(), rows });
            menus.push(order_menu(recipe.pool.order, &[Order::Sheets, Order::Rarity], RunAction::PoolOrder));
        }
        _ => {
            let all = recipe.proxies.all;
            let mut rows = vec![item(
                format!("The list ({} lines)", recipe.proxies.cards.len()),
                all == 0,
                RunAction::ProxiesAll(0),
            )];
            rows.extend([1, 2, 4].map(|n| item(format!("{n} of every card"), all == n, RunAction::ProxiesAll(n))));
            let label = if all == 0 { "The list".to_string() } else { format!("{all} of every card") };
            menus.push(Menu { id: "run-proxies", label, rows });
            if all == 0 {
                menus.push(order_menu(recipe.proxies.order, &[Order::List, Order::Sheets], RunAction::ProxiesOrder));
            }
        }
    }
    if matches!(booster, Kind::DraftBooster | Kind::ClassicBooster) && recipe.kind.boosters() {
        let foil = recipe.booster.foil_one_in;
        menus.push(Menu {
            id: "run-foils",
            label: if foil == 0 { "No foils".into() } else { format!("Foil 1 in {foil}") },
            rows: numbers(foil, &[0, 6, 100], foil_label, RunAction::FoilOneIn),
        });
    }
    if booster == Kind::ClassicBooster && recipe.kind.boosters() {
        let b = &recipe.booster;
        menus.push(Menu {
            id: "run-classic",
            label: "Classic".into(),
            rows: vec![
                Row::Label("Mythics"),
                item("Drawn as rares", b.mythics == Mythics::AsRare, RunAction::Mythics(Mythics::AsRare)),
                item("Left out", b.mythics == Mythics::Exclude, RunAction::Mythics(Mythics::Exclude)),
                Row::Separator,
                item("Time Spiral special slot", b.special_slot, RunAction::SpecialSlot(!b.special_slot)),
            ],
        });
    }
    if recipe.kind.boosters() {
        let e = &recipe.extras;
        let filter = match &e.proxy_cards {
            ProxyCards::Filter(f) => Some(*f),
            ProxyCards::List(_) => None,
        };
        let mut rows = vec![Row::Label("Basic lands per booster")];
        rows.extend([0, 1, 2, 5].map(|n| item(format!("{n}"), e.basic_lands == n, RunAction::ExtraLands(n))));
        rows.push(Row::Label("Proxies per booster"));
        rows.extend([0, 1, 2].map(|n| item(format!("{n}"), e.proxies == n, RunAction::ExtraProxies(n))));
        rows.push(Row::Label("Proxies from"));
        let listed = match &e.proxy_cards {
            ProxyCards::List(cards) => cards.len(),
            ProxyCards::Filter(_) => 0,
        };
        rows.push(item(format!("The proxy_cards list ({listed})"), filter.is_none(), RunAction::ProxyFilter(None)));
        for (f, label) in [
            (ProxyFilter::Mythic, "Mythics"),
            (ProxyFilter::RarePlus, "Rares and mythics"),
            (ProxyFilter::UncommonPlus, "Uncommon and up"),
            (ProxyFilter::All, "Any card"),
        ] {
            rows.push(item(label, filter == Some(f), RunAction::ProxyFilter(Some(f))));
        }
        let mut label = Vec::new();
        if e.basic_lands > 0 {
            label.push(format!("+{} land{}", e.basic_lands, s(e.basic_lands)));
        }
        if e.proxies > 0 {
            label.push(format!("+{} prox{}", e.proxies, if e.proxies == 1 { "y" } else { "ies" }));
        }
        let label = if label.is_empty() { "No extras".into() } else { label.join(" ") };
        menus.push(Menu { id: "run-extras", label, rows });
    }
    menus
}

fn order_menu(current: Order, choices: &[Order], action: fn(Order) -> RunAction) -> Menu {
    let label = |o: Order| match o {
        Order::Name => "By name",
        Order::Rarity => "By rarity",
        Order::Sheets => "Print sheets",
        Order::List => "As listed",
    };
    Menu {
        id: "run-order",
        label: label(current).to_string(),
        rows: choices.iter().map(|&o| item(label(o), o == current, action(o))).collect(),
    }
}

/// "Print setup": paper, bleed, gap, crop marks and card backs.
pub(super) fn setup_menu(print: &PrintSettings) -> Vec<Row> {
    let mut rows = vec![Row::Label("Paper")];
    rows.extend(Paper::ALL.iter().map(|&paper| item(paper.label(), print.paper == paper, RunAction::Paper(paper))));
    rows.push(Row::Label("Bleed"));
    rows.extend([0., 1., 3.].map(|mm| item(format!("{mm} mm"), print.bleed_mm == mm, RunAction::Bleed(mm))));
    rows.push(Row::Label("Gap"));
    rows.extend([0., 2., 4.].map(|mm| item(format!("{mm} mm"), print.gap_mm == mm, RunAction::Gap(mm))));
    rows.push(Row::Separator);
    rows.push(item("Crop marks", print.crop_marks, RunAction::CropMarks));
    rows.push(item("Card backs (back.png, mirrored for duplex)", print.backs, RunAction::Backs));
    rows
}

/// `action` applied to `text`, with a source of new seeds.
pub(super) fn apply(action: RunAction, text: &str, fresh_seed: impl FnOnce() -> u64) -> Result<String, String> {
    let (run, _) = Run::parse(text)?;
    let print = |change: &dyn Fn(&mut PrintSettings)| {
        let mut print = run.print.clone();
        change(&mut print);
        edit::set_print(text, &print)
    };
    let set = |path: &[&str], value: toml_edit::Value| edit::set_value(text, path, value);
    match action {
        RunAction::Kind(kind) => edit::set_kind(text, kind),
        RunAction::Boosters(n) => set(&["booster", "count"], int(n)),
        RunAction::Players(n) => set(&["sealed", "players"], int(n)),
        RunAction::PerPlayer(n) => set(&["sealed", "boosters"], int(n)),
        RunAction::SealedBooster(kind) => set(&["sealed", "booster"], kind.key().into()),
        RunAction::FoilOneIn(n) => set(&["booster", "foil_one_in"], int(n)),
        RunAction::Mythics(m) => {
            set(&["booster", "mythics"], if m == Mythics::AsRare { "as-rare" } else { "exclude" }.into())
        }
        RunAction::SpecialSlot(on) => set(&["booster", "special_slot"], on.into()),
        RunAction::Copies(n) => set(&["playset", "copies"], int(n)),
        RunAction::PlaysetLands(n) => set(&["playset", "basic_lands"], int(n)),
        RunAction::PlaysetOrder(o) => set(&["playset", "order"], o.key().into()),
        RunAction::Pool(counts) => {
            let mut text = text.to_string();
            for key in PoolCounts::KEYS {
                text = edit::set_value(&text, &["pool", key], int(counts.get(key)))?;
            }
            Ok(text)
        }
        RunAction::PoolOrder(o) => set(&["pool", "order"], o.key().into()),
        RunAction::ProxiesAll(n) => set(&["proxies", "all"], int(n)),
        RunAction::ProxiesOrder(o) => set(&["proxies", "order"], o.key().into()),
        RunAction::ExtraLands(n) => set(&["extras", "basic_lands"], int(n)),
        RunAction::ExtraProxies(n) => set(&["extras", "proxies"], int(n)),
        RunAction::ProxyFilter(Some(f)) => set(&["extras", "proxy_cards"], f.key().into()),
        RunAction::ProxyFilter(None) => match &run.recipe.extras.proxy_cards {
            ProxyCards::List(_) => Ok(text.to_string()),
            ProxyCards::Filter(_) => set(&["extras", "proxy_cards"], toml_edit::Value::Array(toml_edit::Array::new())),
        },
        RunAction::Reshuffle => set(&["seed"], int(fresh_seed() as i64)),
        RunAction::Paper(paper) => print(&|p| p.paper = paper),
        RunAction::Bleed(mm) => print(&|p| p.bleed_mm = mm),
        RunAction::Gap(mm) => print(&|p| p.gap_mm = mm),
        RunAction::CropMarks => print(&|p| p.crop_marks = !p.crop_marks),
        RunAction::Backs => print(&|p| p.backs = !p.backs),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "name = \"Night\"\nkind = \"play-booster\" # the kind\nseed = 5\n\n[booster]\ncount = 24\n\n[print]\npaper = \"a4\"\n";

    fn run(text: &str) -> Run {
        Run::parse(text).unwrap().0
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
    fn each_kind_has_its_dropdowns() {
        let ids = |text: &str| menus(&run(text).recipe).iter().map(|m| m.id).collect::<Vec<_>>();
        assert_eq!(ids(TEXT), ["run-kind", "run-boosters", "run-extras"]);
        assert_eq!(ids("kind = \"draft-booster\""), ["run-kind", "run-boosters", "run-foils", "run-extras"]);
        assert_eq!(
            ids("kind = \"classic-booster\""),
            ["run-kind", "run-boosters", "run-foils", "run-classic", "run-extras"]
        );
        assert_eq!(
            ids("kind = \"sealed\""),
            ["run-kind", "run-players", "run-per-player", "run-sealed-booster", "run-extras"]
        );
        assert_eq!(ids("kind = \"playset\""), ["run-kind", "run-copies", "run-playset-lands", "run-order"]);
        assert_eq!(ids("kind = \"pool\""), ["run-kind", "run-pool", "run-order"]);
        assert_eq!(ids("kind = \"proxies\""), ["run-kind", "run-proxies", "run-order"]);
        let menus = menus(&run(TEXT).recipe);
        assert_eq!(ticked(&menus[0]), ["Play Booster"]);
        assert_eq!(ticked(&menus[1]), ["24 boosters"]);
        assert_eq!(menus[2].label, "No extras");
        let setup = Menu { id: "run-setup", label: String::new(), rows: setup_menu(&PrintSettings::default()) };
        assert_eq!(ticked(&setup), ["A4", "0 mm", "0 mm", "Crop marks"]);
    }

    #[test]
    fn actions_edit_the_recipe_keeping_comments() {
        let text = |action| apply(action, TEXT, || 77).unwrap();
        let boosters = text(RunAction::Boosters(36));
        assert_eq!(run(&boosters).recipe.booster.count, 36);
        assert!(boosters.contains("# the kind"));
        assert_eq!(run(&text(RunAction::Reshuffle)).recipe.seed, 77);
        let sealed = text(RunAction::Kind(Kind::Sealed));
        assert_eq!(run(&sealed).recipe.kind, Kind::Sealed);
        assert_eq!(run(&text(RunAction::ExtraLands(1))).recipe.extras.basic_lands, 1);
        let filtered = text(RunAction::ProxyFilter(Some(ProxyFilter::RarePlus)));
        assert_eq!(run(&filtered).recipe.extras.proxy_cards, ProxyCards::Filter(ProxyFilter::RarePlus));
        let listed = apply(RunAction::ProxyFilter(None), &filtered, || 0).unwrap();
        assert_eq!(run(&listed).recipe.extras.proxy_cards, ProxyCards::List(Vec::new()));
        let pool = apply(RunAction::Pool(POOL_PRESETS[2].1), &text(RunAction::Kind(Kind::Pool)), || 0).unwrap();
        assert_eq!(run(&pool).recipe.pool.counts, POOL_PRESETS[2].1);
        let letter = text(RunAction::Paper(Paper::Letter));
        assert_eq!(run(&letter).print.paper, Paper::Letter);
        // Print settings don't make the print out of date; the rest does.
        assert_eq!(run(&letter).hash, run(TEXT).hash);
        assert_ne!(run(&boosters).hash, run(TEXT).hash);
    }
}
