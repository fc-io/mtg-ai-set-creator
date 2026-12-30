//! The set page, Cards, Issues and `goals.toml` in a headless workspace:
//! the tree's virtual rows, their tabs coming back, the goals moving out
//! of `set.toml` and edited on `goals.toml`'s Preview, and the commands.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext};

use super::session::Session;
use super::set_views::Virtual;
use super::{TabItem, Workspace};
use crate::agent::AgentBackend;
use crate::set_overview::CardsFocus;

/// A set folder: `set_toml` and a card per `(name, toml)`.
pub(super) fn set_folder(set_toml: &str, cards: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("set.toml"), set_toml).unwrap();
    std::fs::create_dir(dir.path().join("card")).unwrap();
    for (name, toml) in cards {
        std::fs::write(dir.path().join("card").join(format!("{name}.toml")), toml).unwrap();
    }
    dir
}

/// The workspace on `root` in a new window, without the file watcher.
pub(super) fn open_on<'a>(root: &Path, cx: &'a mut TestAppContext) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
    });
    let root = root.to_path_buf();
    let mut workspace = None;
    let window = cx.add_window(|window, cx| {
        let backend: Arc<dyn AgentBackend> = Arc::new(crate::agent::stub::StubBackend);
        let view = cx.new(|cx| {
            let mut this = Workspace::new(root, backend, window, cx);
            this._watcher = None;
            this._watch_task = None;
            this
        });
        workspace = Some(view.clone());
        gpui_kit::base::Root::new(view, window, cx)
    });
    let cx = VisualTestContext::from_window(window.into(), cx).into_mut();
    cx.run_until_parked();
    (workspace.unwrap(), cx)
}

/// The active pane's tabs: "set", "cards", "issues", or a file's name.
fn tabs(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<String> {
    workspace.read_with(cx, |this, cx| {
        this.pane()
            .items()
            .map(|tab| match tab {
                TabItem::Overview(_) => "set".to_string(),
                TabItem::Cards(_) => "cards".to_string(),
                TabItem::Issues(_) => "issues".to_string(),
                TabItem::Compare(view) => view.read(cx).kind().title().to_string(),
                tab => tab.path(cx).file_name().unwrap().to_string_lossy().into_owned(),
            })
            .collect()
    })
}

const ALPHA: &str = "name = \"Alpha\"\ntype_line = \"Creature — Elf\"\nrarity = \"common\"\nmana_cost = \"{G}\"\n\
                     power = \"1\"\ntoughness = \"1\"\nrules_text = \"When this creature enters the battlefield, draw a card.\"\n";
const BETA: &str = "name = \"Beta\"\ntype_line = \"Instant\"\nrarity = \"rare\"\nmana_cost = \"{R}\"\n\
                    rules_text = \"Beta deals 3 damage to any target.\"\nflag = \"Too strong?\"\n";

#[gpui_kit::test]
fn symbol_overview_is_a_child_of_the_svg_folder_in_the_tree_and_search(cx: &mut TestAppContext) {
    let dir = set_folder("name='Set'\ncode='SET'\n", &[]);
    let symbols = dir.path().join(card::set_symbol::DIR);
    std::fs::create_dir_all(&symbols).unwrap();
    std::fs::write(symbols.join("rare.svg"), "<svg/>").unwrap();
    let (workspace, cx) = open_on(dir.path(), cx);
    let root = workspace.read_with(cx, |v, cx| v.root(cx));
    let page = root.join(crate::symbol_view::TAB_FILE);
    let folder = root.join(card::set_symbol::DIR);
    assert!(workspace.read_with(cx, |v, _| v.entries.iter().all(|e| e.path != page)));
    workspace.update_in(cx, |v, window, cx| v.open_path(page.clone(), window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    workspace.read_with(cx, |v, _| {
        let at = v.entries.iter().position(|e| e.path == folder).unwrap();
        assert_eq!(v.entries[at + 1].path, page);
        assert_eq!(v.entries[at + 1].depth, 2);
        assert_eq!(v.entries[at + 2].path, folder.join("rare.svg"));
    });
    let query = super::tree_filter::Query::parse("symbol overview").unwrap();
    let index = super::tree_filter::Index::build(&root);
    let rows = index.rows(&query, &Default::default()).0;
    assert_eq!(rows.iter().map(|e| e.path.clone()).collect::<Vec<_>>(), [root.join("template"), folder, page]);
}

#[gpui_kit::test]
fn cards_and_issues_are_tree_rows_with_no_file_whose_tabs_come_back(cx: &mut TestAppContext) {
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("alpha", ALPHA), ("beta", BETA)]);
    let (workspace, cx) = open_on(dir.path(), cx);
    // The set's folder as the workspace names its rows: resolved
    // (`/private/var/…` for a temporary folder on macOS).
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    // Right under set.toml, by name, and no file on disk.
    let rows: Vec<PathBuf> = workspace.read_with(cx, |this, _| this.entries.iter().map(|e| e.path.clone()).collect());
    let at = rows.iter().position(|path| *path == root.join("set.toml")).expect("set.toml's row");
    assert_eq!(rows[at + 1], root.join(".mtg/cards"));
    assert_eq!(rows[at + 2], root.join(".mtg/creatures"));
    assert_eq!(rows[at + 3], root.join(".mtg/issues"));
    assert_eq!(rows[at + 4], root.join(".mtg/mana-costs"));
    assert_eq!(rows[at + 5], root.join(".mtg/drafts-view"));
    assert_eq!(rows[at + 6], root.join(".mtg/news"));
    assert_eq!(rows[at + 7], root.join(".set-overview"));
    assert!(!rows.contains(&root.join(".mtg/set-symbol")));
    // Their menus only open them.
    let labels: Vec<&str> = super::virtual_rows::menu_items(Virtual::Cards).iter().map(|(label, _)| *label).collect();
    assert_eq!(labels, ["Open", "Open in New Tab"]);
    assert_eq!(super::virtual_rows::menu_items(Virtual::Drafts), &[("Limited", false), ("Constructed", false)]);
    use crate::workspace::drafts::Mode;
    let modes: Vec<_> = super::virtual_rows::menu_items(Virtual::Drafts)
        .iter()
        .map(|(label, _)| super::virtual_rows::play_mode_of(label))
        .collect();
    assert_eq!(modes, [Some(Mode::Limited), Some(Mode::Constructed)]);
    // Opened from the tree's rows (as a click does) or the commands.
    workspace.update_in(cx, |this, window, cx| this.open_path(rows[at + 1].clone(), window, cx));
    workspace.update_in(cx, |this, window, cx| this.open_issues(window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    assert_eq!(tabs(&workspace, cx), ["cards", "issues"]);
    // Opening Cards again shows the tab it has.
    workspace.update_in(cx, |this, window, cx| this.open_cards(CardsFocus::Filter, window, cx));
    assert_eq!(tabs(&workspace, cx), ["cards", "issues"]);
    for v in Virtual::ALL {
        assert!(!root.join(v.rel()).exists(), "{} made a file", v.label());
    }
    // Issues has the lints by kind, and the tree's count.
    let issues = workspace.read_with(cx, |this, _| {
        this.all_items().find_map(|tab| match tab {
            TabItem::Issues(view) => Some(view.clone()),
            _ => None,
        })
    });
    let ids: Vec<&str> = issues.unwrap().read_with(cx, |view, _| view.groups().iter().map(|g| g.id).collect());
    assert!(ids.contains(&"etb-wording") && ids.contains(&"no-art"), "{ids:?}");
    let badge = workspace.read_with(cx, |this, cx| this.issue_badge(cx));
    assert!(matches!(badge, Some((n, card::lint::Severity::Warn)) if n >= 3), "{badge:?}");
    // Saved by their names, and back when the set opens again.
    assert_eq!(Session::load(&root).panes[0].tabs, [".mtg/cards", ".mtg/issues"]);
    let (again, cx) = open_on(&root, cx);
    assert_eq!(tabs(&again, cx), ["cards", "issues"]);
}

#[gpui_kit::test]
fn set_toml_and_set_overview_are_two_rows_with_tabs_of_their_own(cx: &mut TestAppContext) {
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("alpha", ALPHA)]);
    let (workspace, cx) = open_on(dir.path(), cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let (set_toml, overview) = (root.join("set.toml"), root.join(".set-overview"));
    let rows: Vec<PathBuf> = workspace.read_with(cx, |this, _| this.entries.iter().map(|e| e.path.clone()).collect());
    let at = rows.iter().position(|path| *path == set_toml).expect("set.toml's row");
    // The overviews follow by name.
    assert_eq!(rows[at + Virtual::ALL.len()], overview);
    assert_eq!(Virtual::of(&root, &overview).map(Virtual::label), Some("Set overview"));
    // The tree's search finds both by "set", and the overviews by theirs.
    let search = |query: &str| {
        let query = super::tree_filter::Query::parse(query).unwrap();
        let index = super::tree_filter::Index::build(&root);
        index.rows(&query, &Default::default()).0.into_iter().map(|e| e.path).collect::<Vec<_>>()
    };
    let found = search("set");
    assert!(found.contains(&set_toml) && found.contains(&overview), "{found:?}");
    let found = search("overview");
    for v in [Virtual::Overview, Virtual::Cards, Virtual::Creatures, Virtual::ManaCosts] {
        assert!(found.contains(&root.join(v.rel())), "{} not found: {found:?}", v.label());
    }
    // set.toml's row (as a click) opens the file, on its Preview;
    // Set overview's the set page.
    workspace.update_in(cx, |this, window, cx| this.open_path(set_toml.clone(), window, cx));
    workspace.update_in(cx, |this, window, cx| this.open_path(overview.clone(), window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    assert_eq!(tabs(&workspace, cx), ["set.toml", "set"]);
    let view = workspace.read_with(cx, |this, cx| {
        this.all_items().find_map(|tab| match tab {
            TabItem::Card(tab) => Some(tab.read(cx).view()),
            _ => None,
        })
    });
    assert_eq!(view, Some(crate::card_tab::CardView::Preview));
    // The page's selected row is its own; ⌘⇧O shows the same tab.
    assert_eq!(workspace.read_with(cx, |this, cx| this.active_tree_path(cx)), Some(overview.clone()));
    workspace.update_in(cx, |this, window, cx| this.open_overview(window, cx));
    assert_eq!(tabs(&workspace, cx), ["set.toml", "set"]);
    // Both kept in session.toml, and back when the set opens again.
    assert_eq!(Session::load(&root).panes[0].tabs, ["set.toml", ".set-overview"]);
    let (again, cx) = open_on(&root, cx);
    assert_eq!(tabs(&again, cx), ["set.toml", "set"]);
}

const SET_TOML: &str = "# Our set\nname = \"Test\"   # the title\ncode = \"TST\"\nmystery = 3\n\n\
                        [[archetypes]]\npair = \"WU\"\nname = \"Skies\"\n";

#[gpui_kit::test]
fn set_toml_preview_edits_in_place_and_follows_the_text(cx: &mut TestAppContext) {
    let dir = set_folder(SET_TOML, &[("alpha", ALPHA)]);
    let (workspace, cx) = open_on(dir.path(), cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    // The set page's "Edit set.toml" opens the file's tab, on its Preview.
    workspace.update_in(cx, |this, window, cx| {
        this.set_view_event(&crate::set_overview::OverviewEvent::EditSet, window, cx)
    });
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    let tab = workspace.read_with(cx, |this, _| this.active_card_tab().cloned()).expect("set.toml's tab");
    let view = tab.read_with(cx, |tab, _| tab.set_view_for_test()).expect("its Preview drew");
    let (name, other) = view.read_with(cx, |view, _| (view.settings().name.clone(), view.other_settings().to_vec()));
    assert_eq!((name.as_str(), other), ("Test", vec!["mystery".to_string()]));

    // A field typed into: the tab's text, only that line changed, and the file.
    view.update_in(cx, |view, window, cx| {
        view.type_name("Skyward", window, cx);
        view.write_now(cx);
    });
    let text = tab.read_with(cx, |tab, cx| tab.shown_text(cx));
    assert_eq!(text, SET_TOML.replace("\"Test\"", "\"Skyward\""));
    tab.update(cx, |tab, cx| tab.write_now(cx));
    cx.run_until_parked();
    assert_eq!(std::fs::read_to_string(root.join("set.toml")).unwrap(), text);

    // An archetype added and the first removed; comments and the unknown setting stay.
    view.update_in(cx, |view, _, cx| {
        view.add_archetype(cx);
        view.remove_archetype(0, cx);
    });
    let text = tab.read_with(cx, |tab, cx| tab.shown_text(cx));
    for kept in ["# Our set", "# the title", "mystery = 3", "pair = \"UB\""] {
        assert!(text.contains(kept), "{kept} lost:\n{text}");
    }
    assert!(!text.contains("Skies"));

    // The TOML edited: the fields follow; broken, the last values stay.
    tab.update_in(cx, |tab, window, cx| tab.set_text(&text.replace("Skyward", "Outside"), window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    assert_eq!(view.read_with(cx, |view, cx| view.name_field(cx)).as_deref(), Some("Outside"));
    tab.update_in(cx, |tab, window, cx| tab.set_text("name = ", window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    let (error, name) = view.read_with(cx, |view, cx| (view.error().map(str::to_string), view.name_field(cx)));
    assert!(error.is_some());
    assert_eq!(name.as_deref(), Some("Outside"));
}

#[gpui_kit::test]
fn the_creature_and_mana_cost_overviews_follow_the_shared_filter(cx: &mut TestAppContext) {
    use crate::compare_view::Kind;
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("alpha", ALPHA), ("beta", BETA)]);
    std::fs::write(dir.path().join("goals.toml"), "preset = \"zendikar\"\nsize = 60\n").unwrap();
    let (workspace, cx) = open_on(dir.path(), cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    workspace.update_in(cx, |this, window, cx| this.open_compare(Kind::Creatures, window, cx));
    workspace.update_in(cx, |this, window, cx| this.open_compare(Kind::ManaCosts, window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    assert_eq!(tabs(&workspace, cx), ["Creature overview", "Mana cost overview"]);
    let creatures = workspace.read_with(cx, |this, _| {
        this.all_items().find_map(|tab| match tab {
            TabItem::Compare(view) => Some(view.clone()),
            _ => None,
        })
    });
    let creatures = creatures.unwrap();
    let heading = creatures.read_with(cx, |view, _| view.comparison().unwrap().heading());
    assert_eq!(heading, "Compared with Zendikar (ZEN), 229 cards");
    assert_eq!(creatures.read_with(cx, |view, _| view.counts()), (2, 2));
    // Red only, as the filter row's R does on any of the pages.
    workspace.update(cx, |this, cx| this.filters.update(cx, |state, cx| state.change(|f| f.colors = "R".into(), cx)));
    cx.run_until_parked();
    assert_eq!(creatures.read_with(cx, |view, _| view.counts()), (1, 2));
    let goal_red = creatures.read_with(cx, |view, _| {
        let goal = &view.comparison().unwrap().goal;
        goal.iter().all(|s| card::mana::colors(&s.cost).contains(&card::mana::ManaColor::Red)) && !goal.is_empty()
    });
    assert!(goal_red, "the goal is filtered to red too");
    // Saved by their names, and back when the set opens again.
    assert_eq!(Session::load(&root).panes[0].tabs, [".mtg/creatures", ".mtg/mana-costs"]);
    let (again, cx) = open_on(&root, cx);
    assert_eq!(tabs(&again, cx), ["Creature overview", "Mana cost overview"]);
}

/// A mana value column lists its cards in place, as the other bars do:
/// the filter stays as it was, and a second click lets go.
#[gpui_kit::test]
fn a_mana_value_column_lists_its_cards_and_leaves_the_filter(cx: &mut TestAppContext) {
    use crate::compare_view::Kind;
    use card::compare::Selection;
    const GIANT: &str = "name = \"Giant\"\ntype_line = \"Creature — Giant\"\nrarity = \"common\"\n\
                         mana_cost = \"{2}{R}\"\npower = \"3\"\ntoughness = \"3\"\n";
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("alpha", ALPHA), ("beta", BETA), ("giant", GIANT)]);
    std::fs::write(dir.path().join("goals.toml"), "preset = \"zendikar\"\nsize = 60\n").unwrap();
    let (workspace, cx) = open_on(dir.path(), cx);
    // Not the default filter, so a change to it would show.
    workspace.update(cx, |this, cx| {
        this.filters.update(cx, |state, cx| {
            state.change(|f| (f.colors, f.color_mode) = ("RG".into(), card::filter::ColorMode::Including), cx)
        })
    });
    let filter = |cx: &mut VisualTestContext| workspace.read_with(cx, |this, cx| this.filters.read(cx).with_search());
    let before = filter(cx);
    let click = |selector: &'static str, cx: &mut VisualTestContext| {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
        let at = cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} isn't drawn"));
        // Near its top: the P+T bars sit low on the page, by the status bar.
        let point = gpui_kit::point(at.center().x, at.origin.y + gpui_kit::px(8.));
        cx.simulate_click(point, gpui_kit::Modifiers::default());
        cx.run_until_parked();
    };
    let compare = |kind: Kind, cx: &mut VisualTestContext| {
        workspace.update_in(cx, |this, window, cx| this.open_compare(kind, window, cx));
        workspace.read_with(cx, |this, cx| {
            this.all_items()
                .find_map(|tab| match tab {
                    TabItem::Compare(view) if view.read(cx).kind() == kind => Some(view.clone()),
                    _ => None,
                })
                .unwrap()
        })
    };
    // Mana cost overview: column 1 is Alpha and Beta, any type.
    let mana = compare(Kind::ManaCosts, cx);
    click("mana-curve-1", cx);
    let picked = mana.read_with(cx, |view, _| (view.selection().cloned(), view.listed_names()));
    assert_eq!(picked, (Some(Selection::ManaValue(1)), vec!["Alpha".to_string(), "Beta".to_string()]));
    assert_eq!(filter(cx), before, "the filter is as it was");
    assert_eq!(tabs(&workspace, cx), ["Mana cost overview"], "Cards overview doesn't open");
    click("mana-curve-3", cx);
    assert_eq!(mana.read_with(cx, |view, _| view.listed_names()), ["Giant"]);
    click("mana-curve-3", cx);
    assert_eq!(mana.read_with(cx, |view, _| view.selection().cloned()), None, "a second click lets go");
    // Creature overview: the creatures only, by a row or a P+T column.
    let creatures = compare(Kind::Creatures, cx);
    click("creature-mv-1", cx);
    let picked = creatures.read_with(cx, |view, _| (view.selection().cloned(), view.listed_names()));
    assert_eq!(picked, (Some(Selection::CreatureMv(1)), vec!["Alpha".to_string()]));
    click("creature-sum-1", cx);
    assert_eq!(creatures.read_with(cx, |view, _| view.selection().cloned()), None);
    click("creature-sum-3", cx);
    assert_eq!(creatures.read_with(cx, |view, _| view.listed_names()), ["Giant"]);
    assert_eq!(filter(cx), before, "the filter is as it was");
    assert_eq!(tabs(&workspace, cx), ["Mana cost overview", "Creature overview"]);
}

#[gpui_kit::test]
fn the_mana_cost_overviews_colour_mode_filters_both_sides(cx: &mut TestAppContext) {
    use crate::compare_view::Kind;
    let card = |name: &str, cost: &str| {
        format!("name = \"{name}\"\ntype_line = \"Instant\"\nrarity = \"common\"\nmana_cost = \"{cost}\"\n")
    };
    let (w, wu, ub) = (card("Mono", "{W}"), card("Pair", "{W}{U}"), card("Other", "{U}{B}"));
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("mono", &w), ("pair", &wu), ("other", &ub)]);
    std::fs::write(dir.path().join("goals.toml"), "preset = \"invasion\"\n").unwrap();
    let (workspace, cx) = open_on(dir.path(), cx);
    workspace.update_in(cx, |this, window, cx| this.open_compare(Kind::ManaCosts, window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    let view = workspace.read_with(cx, |this, _| {
        this.all_items().find_map(|tab| match tab {
            TabItem::Compare(view) => Some(view.clone()),
            _ => None,
        })
    });
    let view = view.unwrap();
    let sides = |cx: &mut VisualTestContext| {
        view.read_with(cx, |view, _| (view.counts().0, view.comparison().unwrap().goal.len()))
    };
    // W and U on: Including lets any white or blue card through.
    workspace.update(cx, |this, cx| {
        this.filters.update(cx, |state, cx| {
            state.change(|f| (f.colors, f.color_mode) = ("WU".into(), card::filter::ColorMode::Including), cx)
        })
    });
    cx.run_until_parked();
    let (ours, goal) = sides(cx);
    assert_eq!(ours, 3);
    // The row's Including pill, clicked: Exactly again, in the shared filter.
    workspace.update(cx, |this, cx| {
        this.filters.update(cx, |state, cx| state.change(crate::filter_bar::row::toggle_color_mode, cx))
    });
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    let mode = workspace.read_with(cx, |this, cx| this.filters.read(cx).filter().color_mode);
    assert_eq!(mode, card::filter::ColorMode::Exactly);
    let (ours_exactly, goal_exactly) = sides(cx);
    assert_eq!(ours_exactly, 1, "only the white-blue card");
    assert!(0 < goal_exactly && goal_exactly < goal, "{goal_exactly} of {goal}");
    let white_blue = view.read_with(cx, |view, _| {
        // A split card's cost is its front half's: one of its colors.
        view.comparison().unwrap().goal.iter().all(|s| {
            let colors = card::mana::colors(&s.cost);
            !colors.is_empty()
                && colors.iter().all(|c| matches!(c, card::mana::ManaColor::White | card::mana::ManaColor::Blue))
        })
    });
    assert!(white_blue, "the goal's cards are exactly white-blue too");
}

#[gpui_kit::test]
fn the_mana_cost_overviews_summary_follows_the_type_picked(cx: &mut TestAppContext) {
    use crate::compare_view::Kind;
    let card = |name: &str, types: &str, cost: &str| {
        format!("name = \"{name}\"\ntype_line = \"{types}\"\nrarity = \"common\"\nmana_cost = \"{cost}\"\n")
    };
    let (bolt, shock, golem) =
        (card("Bolt", "Instant", "{R}"), card("Shock", "Instant", "{1}{R}"), card("Golem", "Artifact Creature", "{3}"));
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("bolt", &bolt), ("shock", &shock), ("golem", &golem)]);
    std::fs::write(dir.path().join("goals.toml"), "preset = \"zendikar\"\n").unwrap();
    let (workspace, cx) = open_on(dir.path(), cx);
    workspace.update_in(cx, |this, window, cx| this.open_compare(Kind::ManaCosts, window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    let view = workspace.read_with(cx, |this, _| {
        this.all_items().find_map(|tab| match tab {
            TabItem::Compare(view) => Some(view.clone()),
            _ => None,
        })
    });
    let view = view.unwrap();
    let summary = |cx: &mut VisualTestContext| view.read_with(cx, |view, _| view.type_summary_shown().unwrap());
    let all = summary(cx);
    assert_eq!((all.heading.as_str(), all.count.ours), ("NONLAND CARDS", 3.));
    let pick = |word: &'static str, cx: &mut VisualTestContext| {
        workspace.update(cx, |this, cx| {
            this.filters.update(cx, |state, cx| state.change(|f| f.types = vec![word.into()], cx))
        });
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    };
    pick("instant", cx);
    let instants = summary(cx);
    assert_eq!((instants.heading.as_str(), instants.label.as_str()), ("INSTANTS", "Instants"));
    assert_eq!((instants.count.ours, instants.average_mana_value.ours), (2., 1.5));
    // Two of the three cards shown with no type picked, on our side.
    assert!((instants.share.ours - 2. / 3.).abs() < 1e-6);
    assert!(instants.count.goal > 0. && instants.count.goal < all.count.goal);
    pick("creature", cx);
    let creatures = summary(cx);
    assert_eq!((creatures.heading.as_str(), creatures.count.ours, creatures.pips_per_card.ours), ("CREATURES", 1., 0.));
    pick("land", cx);
    let lands = summary(cx);
    assert!(lands.lands_only() && lands.count.goal > 0.);
}

#[gpui_kit::test]
fn the_costs_setting_changes_what_the_overviews_count(cx: &mut TestAppContext) {
    use crate::compare_view::Kind;
    let giant = "name = \"Bonecrusher Giant\"\nlayout = \"adventure\"\nmana_cost = \"{2}{R}\"\n\
        type_line = \"Creature — Giant\"\nrarity = \"rare\"\npower = \"4\"\ntoughness = \"3\"\n\
        [[faces]]\nname = \"Stomp\"\nmana_cost = \"{1}{R}\"\ntype_line = \"Instant — Adventure\"\n";
    let shock = "name = \"Shock\"\ntype_line = \"Instant\"\nrarity = \"common\"\nmana_cost = \"{R}\"\n";
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("giant", giant), ("shock", shock)]);
    std::fs::write(dir.path().join("goals.toml"), "preset = \"zendikar\"\n").unwrap();
    let (workspace, cx) = open_on(dir.path(), cx);
    workspace.update_in(cx, |this, window, cx| this.open_compare(Kind::ManaCosts, window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    let view = workspace.read_with(cx, |this, _| {
        this.all_items().find_map(|tab| match tab {
            TabItem::Compare(view) => Some(view.clone()),
            _ => None,
        })
    });
    let view = view.unwrap();
    let change = |f: &dyn Fn(&mut card::filter::CardFilter), cx: &mut VisualTestContext| {
        workspace.update(cx, |this, cx| this.filters.update(cx, |state, cx| state.change(f, cx)));
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    };
    let counts = |cx: &mut VisualTestContext| {
        view.read_with(cx, |view, _| {
            let comparison = view.comparison().unwrap();
            (view.counts().0, comparison.ours.len(), comparison.goal.iter().map(|s| s.weight).sum::<f32>())
        })
    };
    // Instant, MV 2, Each face: Stomp by its own cost.
    change(
        &|f| {
            f.costs = card::filter::CostMode::EachFace;
            f.types = vec!["instant".into()];
            (f.mana_min, f.mana_max) = (Some(2), Some(2));
        },
        cx,
    );
    let (shown, ours, goal) = counts(cx);
    assert_eq!((shown, ours), (1, 1));
    let stomp = view.read_with(cx, |view, _| view.comparison().unwrap().ours[0].cost.clone());
    assert_eq!(stomp, "{1}{R}");
    // The row's pill: Card's mana cost only, in the shared filter.
    change(&crate::filter_bar::row::toggle_costs, cx);
    let costs = workspace.read_with(cx, |this, cx| this.filters.read(cx).filter().costs);
    assert_eq!(costs, card::filter::CostMode::Card);
    let (shown_card, ours_card, goal_card) = counts(cx);
    assert_eq!((shown_card, ours_card), (0, 0), "Bonecrusher Giant is a creature at MV 3");
    assert!(goal_card <= goal, "{goal_card} of {goal}");
    // Creature, MV 3 counts the giant once by its own cost.
    change(
        &|f| {
            f.types = vec!["creature".into()];
            (f.mana_min, f.mana_max) = (Some(3), Some(3));
        },
        cx,
    );
    assert_eq!(counts(cx).0, 1);
}

#[gpui_kit::test]
fn show_flagged_and_a_skeleton_cell_open_cards_filtered(cx: &mut TestAppContext) {
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("alpha", ALPHA), ("beta", BETA)]);
    let (workspace, cx) = open_on(dir.path(), cx);
    workspace.update_in(cx, |this, window, cx| this.show_flagged_cards(window, cx));
    cx.run_until_parked();
    let cards = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |this, cx| {
            let view = this.all_items().find_map(|tab| match tab {
                TabItem::Cards(view) => Some(view.clone()),
                _ => None,
            });
            view.map(|view| view.read(cx).counts(cx))
        })
    };
    assert_eq!(cards(cx), Some((1, 2)), "only Beta, of two");
    // The green common cell: Alpha.
    workspace.update_in(cx, |this, window, cx| {
        this.open_cards(CardsFocus::Cell { group: 4, rarity: 0, kind: None }, window, cx)
    });
    cx.run_until_parked();
    assert_eq!(cards(cx), Some((1, 2)));
    let flagged = workspace.read_with(cx, |this, cx| this.filters.read(cx).filter().flagged);
    assert!(!flagged, "a cell's filter replaces the rest");
    assert_eq!(tabs(&workspace, cx), ["cards"]);
}

#[gpui_kit::test]
fn goals_move_to_goals_toml_and_its_preview_edits_them(cx: &mut TestAppContext) {
    let set = "name = \"Test\"\ncode = \"TST\"\n\n[targets]\nsize = 60 # small\n\n[[archetypes]]\npair = \"WU\"\nname = \"Fliers\"\n";
    let dir = set_folder(set, &[("alpha", ALPHA)]);
    let root = dir.path().to_path_buf();
    let (workspace, cx) = open_on(&root, cx);
    // Moved when the set opened, in a history commit of its own.
    let goals = std::fs::read_to_string(root.join("goals.toml")).expect("goals.toml");
    assert!(goals.contains("size = 60 # small"), "{goals}");
    let set_now = std::fs::read_to_string(root.join("set.toml")).unwrap();
    assert!(!set_now.contains("targets") && set_now.contains("[[archetypes]]"), "{set_now}");
    let notice = workspace.read_with(cx, |this, _| this.notice.clone().map(|n| n.to_string()));
    assert!(notice.as_deref().is_some_and(|n| n.contains("Moved the goals from set.toml to goals.toml")), "{notice:?}");
    let messages: Vec<String> = workspace.read_with(cx, |this, _| {
        let history = this.history.as_ref().unwrap().lock().unwrap();
        history.log(0, 10).unwrap().into_iter().map(|c| c.entry.message).collect()
    });
    assert!(messages.iter().any(|m| m == "Move the set's goals to goals.toml"), "{messages:?}");
    let size = workspace.read_with(cx, |this, cx| this.project.read(cx).set.targets.as_ref().and_then(|t| t.size));
    assert_eq!(size, Some(60));
    // Edit Goals opens it on its Preview, the goal settings.
    workspace.update_in(cx, |this, window, cx| this.open_goals(window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    let tab = workspace.read_with(cx, |this, _| this.active_card_tab().cloned()).expect("goals.toml's tab");
    let kind = tab.read_with(cx, |tab, _| (tab.kind(), tab.view()));
    assert_eq!(kind, (crate::card_tab::TabKind::Goals, crate::card_tab::CardView::Preview));
    let view = tab.read_with(cx, |tab, _| tab.goals().cloned()).expect("the goal settings");
    view.update(cx, |view, cx| view.edit_goal(card::targets_edit::GoalEdit::Rarity(3, 2), cx));
    cx.run_until_parked();
    tab.update(cx, |tab, cx| tab.write_now(cx));
    let goals = std::fs::read_to_string(root.join("goals.toml")).unwrap();
    assert!(goals.contains("size = 60 # small") && goals.contains("rarities = { mythic = 2 }"), "{goals}");
    assert!(goals.starts_with(card::goals::HEADER), "{goals}");
}

#[gpui_kit::test]
fn edit_goals_makes_goals_toml_in_a_set_without_one(cx: &mut TestAppContext) {
    let dir = set_folder("name = \"Test\"\n", &[]);
    let root = dir.path().to_path_buf();
    let (workspace, cx) = open_on(&root, cx);
    assert!(!root.join("goals.toml").exists(), "no goals: the default's, no file made on opening");
    workspace.update_in(cx, |this, window, cx| this.open_goals(window, cx));
    assert_eq!(std::fs::read_to_string(root.join("goals.toml")).unwrap(), card::goals::template());
    assert_eq!(tabs(&workspace, cx), ["goals.toml"]);
}

#[gpui_kit::test]
fn issues_one_click_fixes_apply_without_the_agent_in_one_history_commit(cx: &mut TestAppContext) {
    let creature = |name: &str, cost: &str, rules: &str| {
        format!(
            "name = \"{name}\"\ntype_line = \"Creature — Elf\"\nrarity = \"common\"\nmana_cost = \"{cost}\"\n\
             power = \"1\"\ntoughness = \"1\"\nrules_text = \"{rules}\"\n"
        )
    };
    let etb = "When this creature enters the battlefield, draw a card.";
    let alpha = creature("Alpha", "1G", etb);
    // "x" outside braces: a mana-cost-syntax lint with no fix.
    let beta = creature("Beta", "{G}x", "Flying");
    let gamma = creature("Gamma", "{G}", etb);
    let delta =
        "name = \"Delta\"\ntype_line = \"Creature — Elf\"\nrarity = \"common\"\nmana_cost = \"{G}\"\npower = \"1\"\n";
    let dir = set_folder(
        "name = \"Test\"\ncode = \"TST\"\n",
        &[("alpha", &alpha), ("beta", &beta), ("gamma", &gamma), ("delta", delta)],
    );
    let (workspace, cx) = open_on(dir.path(), cx);
    // The cards as the lints name them, from the set's resolved folder: a
    // row's Fix names its card by that path.
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let path = |name: &str| root.join("card").join(format!("{name}.toml"));
    workspace.update_in(cx, |this, window, cx| this.open_issues(window, cx));
    // Gamma open in a tab: its fix goes through the tab.
    workspace.update_in(cx, |this, window, cx| this.open_path(path("gamma"), window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    let issues = workspace.read_with(cx, |this, _| {
        this.all_items()
            .find_map(|tab| match tab {
                TabItem::Issues(view) => Some(view.clone()),
                _ => None,
            })
            .unwrap()
    });
    // (one-click fixes, fixable by the agent) by kind.
    let kinds = |cx: &mut VisualTestContext| {
        issues.read_with(cx, |view, _| {
            view.groups().iter().map(|g| (g.id, g.quick_fixes(), g.fixable())).collect::<Vec<_>>()
        })
    };
    let before = kinds(cx);
    assert!(before.contains(&("etb-wording", 2, true)), "{before:?}");
    assert!(before.contains(&("mana-cost-syntax", 1, true)), "{before:?}");
    assert!(before.contains(&("pt-missing", 0, true)), "{before:?}");
    let history = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        workspace.read_with(cx, |this, _| {
            let history = this.history.as_ref().unwrap().lock().unwrap();
            history
                .log(0, 50)
                .unwrap()
                .into_iter()
                .map(|c| (c.entry.message, c.files.into_iter().map(|(_, file)| file).collect::<Vec<_>>()))
                .collect::<Vec<_>>()
        })
    };
    let commits = history(cx).len();
    workspace.update(cx, |this, _| this.right_open = false);

    // "Fix all (2)": both cards, one commit, no agent.
    workspace.update_in(cx, |this, window, cx| {
        this.set_view_event(&crate::set_overview::OverviewEvent::QuickFix("etb-wording", None), window, cx)
    });
    let log = history(cx);
    assert_eq!(log.len(), commits + 1, "{log:?}");
    let (message, mut files) = log[0].clone();
    files.sort();
    assert_eq!(message, "Fix etb-wording on 2 cards");
    assert_eq!(files, ["card/alpha.toml", "card/gamma.toml"]);
    for name in ["alpha", "gamma"] {
        let text = std::fs::read_to_string(path(name)).unwrap();
        assert!(text.contains("When this creature enters, draw a card."), "{text}");
    }
    let message = issues.read_with(cx, |view, _| view.message().map(|m| m.to_string()));
    assert_eq!(message.as_deref(), Some("Fixed 2 cards (etb-wording)"));
    let notice = workspace.read_with(cx, |this, _| this.notice.clone().map(|n| n.to_string()));
    assert_eq!(notice.as_deref(), Some("Fixed 2 cards (etb-wording)"));
    assert!(!workspace.read_with(cx, |this, _| this.right_open), "the agent isn't asked");

    // A row's "Fix": that card only; the kind's row without a fix stays.
    workspace.update_in(cx, |this, window, cx| {
        let event = crate::set_overview::OverviewEvent::QuickFix("mana-cost-syntax", Some(path("alpha")));
        this.set_view_event(&event, window, cx)
    });
    let log = history(cx);
    assert_eq!(log[0].0, "Fix mana-cost-syntax on Alpha");
    assert!(std::fs::read_to_string(path("alpha")).unwrap().contains("mana_cost = \"{1}{G}\""));
    // Unnumbered still: renumbering waits for the test's clock, which
    // stands still.
    assert_eq!(std::fs::read_to_string(path("beta")).unwrap(), beta, "a lint without a fix is left as it is");
    // The lints checked again: etb-wording gone, Beta still listed, now
    // only the agent's.
    let after = kinds(cx);
    assert!(!after.iter().any(|(id, ..)| *id == "etb-wording"), "{after:?}");
    assert!(after.contains(&("mana-cost-syntax", 0, true)), "{after:?}");
    // Nothing to fix this time: no commit.
    let commits = log.len();
    let summary =
        workspace.update_in(cx, |this, window, cx| this.quick_fix_lints("mana-cost-syntax", None, window, cx));
    assert_eq!(summary, "No card's mana-cost-syntax has a one-click fix now");
    assert_eq!(history(cx).len(), commits);

    // A kind without a fix still goes to the agent, writing nothing.
    workspace.update_in(cx, |this, window, cx| {
        this.set_view_event(&crate::set_overview::OverviewEvent::FixLints("pt-missing"), window, cx)
    });
    cx.run_until_parked();
    assert!(workspace.read_with(cx, |this, _| this.right_open), "the agent panel opens");
    assert_eq!(std::fs::read_to_string(path("delta")).unwrap(), delta);
}

#[gpui_kit::test]
fn shared_terminology_has_one_fix_at_the_source(cx: &mut TestAppContext) {
    let card = "name = 'Year Walker'\nrules_text = 'Augur sorcery.'\n[lang.sv]\nname = 'Årsgångare'\nrules_text = 'Sia trolldom.'\n";
    let other = card.replace("Year Walker", "Seer").replace("Årsgångare", "Spåman");
    let dir = set_folder("name = 'Test'\ncode = 'TST'\nlanguage = 'sv'\n", &[("walker", card), ("seer", &other)]);
    let root = dir.path();
    std::fs::create_dir(root.join("keywords")).unwrap();
    let keyword = root.join("keywords/augur.toml");
    let original = "name = 'Augur'\npattern = 'Augur {text}.'\nreminder = 'Its Adventure.'\n[lang.sv]\nname = 'Sia'\npattern = 'Sia {text}.'\nreminder = 'Dess sägenfärd.'\n";
    std::fs::write(&keyword, original).unwrap();
    let (workspace, cx) = open_on(root, cx);
    workspace.update_in(cx, |this, window, cx| this.open_issues(window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    let cards = workspace.update_in(cx, |this, _, cx| this.set_cards(cx));
    let warnings = |cx: &mut VisualTestContext| {
        cards.read_with(cx, |cards, _| {
            cards.issues().iter().filter(|issue| issue.lint.id == card::lang::terms::OLD).cloned().collect::<Vec<_>>()
        })
    };
    let issues = warnings(cx);
    assert_eq!(issues.len(), 1);
    let issue = &issues[0];
    assert!(issue.path.ends_with("keywords/augur.toml"));
    assert!(issue.lint.message.contains("Årsgångare") && issue.lint.message.contains("Spåman"));
    cards.update(cx, |cards, cx| cards.ignore_term(issue.path.clone(), issue.lint.message.clone(), cx));
    assert!(warnings(cx).is_empty());
    cards.update(cx, |cards, cx| cards.restore_terms(cx));
    assert_eq!(warnings(cx).len(), 1);
    let fix = issue.lint.fix.as_ref().unwrap();
    let changed = original.replace("Dess", "Min");
    std::fs::write(&keyword, &changed).unwrap();
    workspace.update_in(cx, |this, window, cx| this.fix_term(&issue.path, fix, window, cx));
    assert_eq!(std::fs::read_to_string(&keyword).unwrap(), changed);
    std::fs::write(&keyword, original).unwrap();
    workspace.update_in(cx, |this, window, cx| this.fix_term(&issue.path, fix, window, cx));
    cx.run_until_parked();
    assert!(std::fs::read_to_string(&keyword).unwrap().contains("Dess äventyr."));
    assert!(warnings(cx).is_empty());
    assert_eq!(std::fs::read_to_string(root.join("card/walker.toml")).unwrap(), card);
    assert_eq!(std::fs::read_to_string(root.join("card/seer.toml")).unwrap(), other);
}

#[gpui_kit::test]
fn a_set_in_swedish_lints_missing_translations_and_set_toml_picks_the_language(cx: &mut TestAppContext) {
    let translated = format!(
        "{ALPHA}\n[lang.sv]\nname = \"Alfa\"\nrules_text = \"När denna varelse kommer in drar du ett kort.\"\n"
    );
    let set_toml = "name = \"Test\"\ncode = \"TST\"\nlanguage = \"sv\"   # Swedish\n";
    let dir = set_folder(set_toml, &[("alpha", &translated), ("beta", BETA)]);
    let (workspace, cx) = open_on(dir.path(), cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    workspace.update_in(cx, |this, window, cx| this.open_issues(window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    let issues = workspace.read_with(cx, |this, _| {
        this.all_items().find_map(|tab| match tab {
            TabItem::Issues(view) => Some(view.clone()),
            _ => None,
        })
    });
    let groups = issues.unwrap().read_with(cx, |view, _| view.groups().to_vec());
    let missing = groups.iter().find(|group| group.id == "translation-missing").expect("the lint's group");
    // Only Beta: Alpha has its name and rules text (and no flavor).
    assert_eq!(missing.severity, card::lint::Severity::Info);
    let cards: Vec<String> = missing.issues.iter().map(|issue| issue.lint.message.clone()).collect();
    assert_eq!(cards, ["No Swedish name and rules text ([lang.sv])."]);
    assert!(missing.issues[0].path.ends_with("card/beta.toml"));

    // set.toml's Preview picks English: the line goes, its comment with it.
    workspace.update_in(cx, |this, window, cx| this.open_path(root.join("set.toml"), window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    cx.run_until_parked();
    let tab = workspace.read_with(cx, |this, _| this.active_card_tab().cloned()).expect("set.toml's tab");
    let view = tab.read_with(cx, |tab, _| tab.set_view_for_test()).expect("its Preview drew");
    view.update(cx, |view, cx| view.pick_language("en", cx));
    assert_eq!(tab.read_with(cx, |tab, cx| tab.shown_text(cx)), "name = \"Test\"\ncode = \"TST\"\n");
    view.update(cx, |view, cx| view.pick_language("sv", cx));
    assert_eq!(tab.read_with(cx, |tab, cx| tab.shown_text(cx)), "name = \"Test\"\ncode = \"TST\"\nlanguage = \"sv\"\n");
}

#[gpui_kit::test]
fn the_rules_text_filter_narrows_cards_and_shows_its_chip(cx: &mut TestAppContext) {
    let bears = "name = \"Bears\"\ntype_line = \"Creature — Bear\"\nrarity = \"common\"\nmana_cost = \"{1}{G}\"\n\
                 power = \"2\"\ntoughness = \"2\"\nflavor_text = \"Grr.\"\n";
    let hawk = "name = \"Hawk\"\ntype_line = \"Creature — Bird\"\nrarity = \"common\"\nmana_cost = \"{W}\"\n\
                power = \"1\"\ntoughness = \"1\"\nrules_text = \"Flying\"\n";
    let dir = set_folder("name = \"Test\"\ncode = \"TST\"\n", &[("alpha", ALPHA), ("bears", bears), ("hawk", hawk)]);
    let (workspace, cx) = open_on(dir.path(), cx);
    workspace.update_in(cx, |this, window, cx| this.open_cards(CardsFocus::Filter, window, cx));
    cx.run_until_parked();
    let cards = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |this, cx| {
            let view = this.all_items().find_map(|tab| match tab {
                TabItem::Cards(view) => Some(view.clone()),
                _ => None,
            });
            view.map(|view| view.read(cx).counts(cx))
        })
    };
    assert_eq!(cards(cx), Some((3, 3)));
    workspace.update_in(cx, |this, window, cx| this.open_filters(window, cx));
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    // The section is below the fold: scroll the page to it.
    let page = cx.debug_bounds("filters-rules-0").expect("the Rules text section");
    cx.simulate_event(gpui_kit::ScrollWheelEvent {
        position: gpui_kit::point(page.center().x, gpui_kit::px(500.)),
        delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(-600.))),
        ..Default::default()
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    let click = |selector: &'static str, cx: &mut VisualTestContext| {
        let bounds = cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} isn't drawn"));
        cx.simulate_click(bounds.center(), gpui_kit::Modifiers::default());
        cx.run_until_parked();
        cx.update(|window, cx| window.render_frame(cx));
    };
    let chips =
        |cx: &mut VisualTestContext| workspace.read_with(cx, |this, cx| this.filters.read(cx).filter().active_groups());
    // Vanilla: Bears, with flavor text only.
    click("filters-rules-2", cx);
    assert_eq!(chips(cx), ["Rules text: Vanilla"]);
    assert_eq!(cards(cx), Some((1, 3)));
    // French vanilla: Hawk's Flying.
    click("filters-rules-3", cx);
    assert_eq!(chips(cx), ["Rules text: French vanilla"]);
    assert_eq!(cards(cx), Some((1, 3)));
    // Has rules text: Alpha and Hawk; kept for the set.
    click("filters-rules-1", cx);
    assert_eq!(cards(cx), Some((2, 3)));
    let session = std::fs::read_to_string(dir.path().join(".mtg/session.toml")).unwrap();
    assert!(session.contains("rules_text = \"has\""), "{session}");
    click("filters-rules-0", cx);
    assert!(chips(cx).is_empty());
    assert_eq!(cards(cx), Some((3, 3)));
}

#[gpui_kit::test]
fn ai_filter_is_shared_only_with_compatible_overviews(cx: &mut TestAppContext) {
    use crate::compare_view::Kind;
    let dir = set_folder(
        "name='Test'\ncode='TST'",
        &[
            (
                "shock",
                "name='Shock'\nmana_cost='{R}'\ntype_line='Instant'\nrules_text='Shock deals 2 damage to any target.'",
            ),
            ("bear", "name='Bear'\nmana_cost='{1}{G}'\ntype_line='Creature — Bear'\npower='2'\ntoughness='2'"),
            ("kill", "name='Bolt'\ntype_line='Sorcery'\nrules_text='Bolt deals 2 damage to target creature.'"),
        ],
    );
    std::fs::write(dir.path().join("goals.toml"), "preset='zendikar'\nsize=60").unwrap();
    let (ws, cx) = open_on(dir.path(), cx);
    let ask = |message: &str, cx: &mut VisualTestContext| {
        ws.update_in(cx, |this, window, cx| this.agent.update(cx, |agent, cx| agent.ask(message, window, cx)));
        for _ in 0..3 {
            cx.run_until_parked();
            cx.update(|window, cx| window.render_frame(cx));
        }
    };
    ask("Show all burn spells", cx);
    let shown = |cx: &mut VisualTestContext| ws.update(cx, |this, cx| this.shown_cards(cx).read(cx).counts());
    assert_eq!(shown(cx), (1, 3), "{:?}", ws.read_with(cx, |w, cx| w.agent.read(cx).chat_text()));
    assert!(cx.debug_bounds("ai-filter-chip").is_some());
    let compare = |kind, cx: &mut VisualTestContext| {
        ws.update_in(cx, |this, window, cx| this.open_compare(kind, window, cx));
        cx.run_until_parked();
        ws.read_with(cx, |this, cx| {
            let Some(TabItem::Compare(v)) = this.active_item() else { panic!("comparison tab") };
            let v = v.read(cx);
            (v.counts().0, v.comparison().unwrap().unfiltered.clone())
        })
    };
    assert_eq!(compare(Kind::Creatures, cx), (3, vec![]));
    assert_eq!(compare(Kind::ManaCosts, cx), (1, vec!["the AI filter".to_owned()]));
    ask("Show me all creatures", cx);
    assert_eq!(compare(Kind::Creatures, cx), (1, vec!["the AI filter".to_owned()]));
    ws.update(cx, |w, cx| w.filters.update(cx, |s, cx| s.change(|f| f.colors = "R".into(), cx)));
    cx.run_until_parked();
    assert_eq!(shown(cx), (0, 3));
    ws.update(cx, |w, cx| w.filters.update(cx, |s, cx| s.clear_ai(cx)));
    cx.run_until_parked();
    assert_eq!(shown(cx), (1, 3), "clearing the AI filter keeps the red filter");
    ask("Show all burn spells", cx);
    let path = ws.read_with(cx, |w, cx| w.root(cx).join("card/shock.toml"));
    std::fs::write(&path, "name='Shock'\nmana_cost='{R}'\ntype_line='Instant'\nrules_text='Draw a card.'").unwrap();
    ws.update(cx, |w, cx| {
        w.set_cards(cx).update(cx, |cards, cx| cards.files_changed(&[path].into_iter().collect(), cx))
    });
    cx.run_until_parked();
    assert_eq!(shown(cx), (0, 3));
    assert!(ws.read_with(cx, |w, cx| !w.filters.read(cx).ai.as_ref().unwrap().stale.is_empty()));
    ask("/refresh-filter burn spells", cx);
    assert_eq!(shown(cx), (0, 3));
    assert!(ws.read_with(cx, |w, cx| w.filters.read(cx).ai.as_ref().unwrap().stale.is_empty()));
}

#[gpui_kit::test]
fn replacing_a_set_filter_waits_for_success_and_respects_newer_edits(cx: &mut TestAppContext) {
    use crate::agent::models::{Choice, Engine};
    use crate::filters::cache::Store;

    let dir = set_folder("name='Test'\ncode='TST'", &[("alpha", ALPHA), ("beta", BETA)]);
    let (ws, cx) = open_on(dir.path(), cx);
    let filters = ws.read_with(cx, |w, _| w.card_filters());
    let start = |cx: &mut VisualTestContext| {
        ws.update(cx, |w, cx| w.begin_filter("Show me another filter with all burn spells", cx).unwrap())
    };
    let search = |text: &str, cx: &mut VisualTestContext| {
        ws.update_in(cx, |w, window, cx| {
            w.filter.update(cx, |input, cx| input.set_value(text, window, cx));
            w.search_changed(cx);
        });
        cx.run_until_parked();
    };
    filters.update(cx, |s, cx| s.change(|f| f.colors = "G".into(), cx));
    search("flag: alpha", cx);
    let (request, first) = start(cx);
    let context = ws.read_with(cx, |w, cx| w.agent_context_without_cards(cx));
    let (found, _) = futures::executor::block_on(Store(None).search(
        &context,
        request,
        &Choice::new(Engine::Stub, ""),
        futures::channel::mpsc::unbounded().0,
    ))
    .unwrap()
    .unwrap();
    let apply = |ticket, cx: &mut VisualTestContext| {
        ws.update_in(cx, |w, window, cx| w.show_filter(ticket, found.clone(), window, cx))
    };
    assert_eq!(filters.read_with(cx, |s, _| s.filter().colors.clone()), "G");
    search("flag: Alpha", cx); // A newer edit, even though the parsed words are unchanged.
    assert!(!apply(first, cx));
    let (_, second) = start(cx);
    filters.update(cx, |s, cx| s.change(|f| f.types.push("creature".into()), cx));
    assert!(!apply(second, cx));
    filters.read_with(cx, |s, _| {
        assert!(s.ai.is_none());
        assert_eq!(s.with_search().text, "alpha");
        assert!(s.with_search().flagged);
        assert_eq!(s.filter().types, ["creature"]);
    });

    let (_, current) = start(cx);
    assert!(apply(current, cx));
    cx.run_until_parked();
    assert!(filters.read_with(cx, |s, _| s.with_search().is_empty()));
    assert!(ws.read_with(cx, |w, cx| w.filter.read(cx).value().is_empty()));
    assert_eq!(ws.update(cx, |w, cx| w.shown_cards(cx).read(cx).counts()), (1, 2));
}

#[path = "navigation_tests.rs"]
mod navigation_tests;
