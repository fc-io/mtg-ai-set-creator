//! The card filter's sets, of a deck collection's cards: Set ▾ in the bar
//! by mouse and by keys, the Filters tab's Set section, and that the two
//! follow each other, are kept, and forget a set the format lost.
use std::fs;

use card::play::{Candidate, Library};
use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::tests::{at, click, draw, library, open, overview, settle, window};
use crate::workspace::{OpenFilters, TabItem, Workspace};

const SET: &str = "format-cards-filter-set";

fn drawn(selector: &str, cx: &mut VisualTestContext) -> bool {
    draw(cx);
    cx.debug_bounds(Box::leak(selector.to_owned().into_boxed_str())).is_some()
}

/// The cards the overview of `folder` shows, and (shown, all) as told.
fn shown(view: &Entity<Workspace>, folder: &str, cx: &mut VisualTestContext) -> (Vec<String>, (usize, usize)) {
    settle(cx);
    overview(view, folder, cx).read_with(cx, |o, cx| (o.shown_keys(), o.filters.read(cx).counts()))
}

fn chosen(view: &Entity<Workspace>, folder: &str, cx: &mut VisualTestContext) -> Vec<String> {
    overview(view, folder, cx).read_with(cx, |o, cx| o.filters.read(cx).filter().sets.clone())
}

fn open_cards(view: &Entity<Workspace>, folder: &str, cx: &mut VisualTestContext) {
    view.update_in(cx, |this, window, cx| this.open_format_cards(folder, window, cx));
    settle(cx);
}

/// `n` more sets, S01 on, a card each, known to `library`.
fn more_sets(dir: &std::path::Path, library: &Library, n: usize) -> Vec<String> {
    let set = |ix: usize| {
        let (name, code) = (format!("Set Number {ix:02}"), format!("S{ix:02}"));
        let path = dir.join(&name);
        fs::create_dir_all(path.join("card")).unwrap();
        fs::write(path.join("set.toml"), format!("name = '{name}'\ncode = '{code}'\n")).unwrap();
        fs::write(path.join("card/one.toml"), "name='One'\ntype_line='Instant'").unwrap();
        Candidate { path, name, code }
    };
    let sets: Vec<_> = (1..=n).map(set).collect();
    library.register(&sets).unwrap();
    sets.into_iter().map(|set| set.code).collect()
}

#[gpui_kit::test]
fn the_bars_dropdown_picks_sets_and_the_filters_tab_follows(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    library.new_collection(&["BET".into(), "ALP".into()], Some("Both")).unwrap();
    let (view, cx) = window(cx, &library);
    open_cards(&view, "Both", cx);
    assert_eq!(shown(&view, "Both", cx), (vec!["BET:owl".into(), "ALP:bolt".into(), "ALP:bear".into()], (3, 3)));

    // It stays open for a second pick.
    click(cx, SET.into());
    assert!(drawn(&format!("{SET}-all"), cx));
    click(cx, format!("{SET}-ALP"));
    assert_eq!(shown(&view, "Both", cx), (vec!["ALP:bolt".into(), "ALP:bear".into()], (2, 3)));
    click(cx, format!("{SET}-BET"));
    assert_eq!(chosen(&view, "Both", cx), ["ALP", "BET"]);
    assert_eq!(shown(&view, "Both", cx).1, (3, 3));
    click(cx, format!("{SET}-ALP"));
    assert_eq!(shown(&view, "Both", cx), (vec!["BET:owl".into()], (1, 3)));
    cx.simulate_keystrokes("escape");
    assert!(!drawn(&format!("{SET}-ALP"), cx), "Escape closes it");

    // The Filters tab has the pick, and changes it.
    cx.dispatch_action(OpenFilters);
    settle(cx);
    view.read_with(cx, |this, cx| match this.active_item() {
        Some(TabItem::Filters(tab)) => assert_eq!(tab.read(cx).title(), "Both · Filters"),
        _ => panic!("the Filters tab isn't active"),
    });
    click(cx, "filters-set-BET".into());
    click(cx, "filters-set-ALP".into());
    assert_eq!(chosen(&view, "Both", cx), ["ALP"]);

    // And back: the dropdown has it, and adds to it.
    open_cards(&view, "Both", cx);
    assert_eq!(shown(&view, "Both", cx).1, (2, 3));
    click(cx, SET.into());
    click(cx, format!("{SET}-BET"));
    assert_eq!(chosen(&view, "Both", cx), ["ALP", "BET"]);
    click(cx, format!("{SET}-all"));
    assert_eq!(chosen(&view, "Both", cx), Vec::<String>::new());

    // Clear all clears it, also in the list.
    click(cx, format!("{SET}-ALP"));
    cx.simulate_keystrokes("escape");
    click(cx, "format-cards-filter-clear".into());
    assert_eq!(shown(&view, "Both", cx).1, (3, 3));
    click(cx, SET.into());
    click(cx, format!("{SET}-BET"));
    assert_eq!(chosen(&view, "Both", cx), ["BET"], "not ALP too");
}

#[gpui_kit::test]
fn the_dropdown_works_by_keys_and_a_long_one_by_typing(cx: &mut TestAppContext) {
    let (dir, library) = library();
    let mut codes = more_sets(dir.path(), &library, 30);
    codes.push("ALP".into());
    library.new_collection(&codes, Some("Many")).unwrap();
    let (view, cx) = window(cx, &library);
    open_cards(&view, "Many", cx);
    click(cx, SET.into());
    // It scrolls: the last ones aren't drawn, or are outside the list.
    assert!(drawn(&format!("{SET}-S01"), cx) && !drawn(&format!("{SET}-ALP"), cx));
    cx.simulate_input("alpha");
    settle(cx);
    assert!(drawn(&format!("{SET}-ALP"), cx) && !drawn(&format!("{SET}-S01"), cx), "by name");
    click(cx, format!("{SET}-ALP"));
    assert_eq!(chosen(&view, "Many", cx), ["ALP"]);
    assert!(!drawn(&format!("{SET}-S01"), cx), "what is typed stays after a pick");
    // By code, picked with the arrows and Enter; the first pick stays.
    cx.simulate_keystrokes(if cfg!(target_os = "macos") { "cmd-a" } else { "ctrl-a" });
    cx.simulate_input("s07");
    settle(cx);
    cx.simulate_keystrokes("down enter");
    settle(cx);
    assert_eq!(chosen(&view, "Many", cx), ["ALP", "S07"]);
    // Of three cards: the thirty sets' One is one card, shown once.
    assert_eq!(shown(&view, "Many", cx), (vec!["S07:one".into(), "ALP:bolt".into(), "ALP:bear".into()], (3, 3)));
    // Escape closes it and Enter opens it again.
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(!drawn(&format!("{SET}-S01"), cx) && !drawn(&format!("{SET}-S07"), cx));
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(drawn(&format!("{SET}-all"), cx), "opened by Enter, with every set again");
    // Tab reaches it from Type ▾, as it does the others.
    cx.simulate_keystrokes("escape shift-tab tab enter");
    settle(cx);
    assert!(drawn(&format!("{SET}-all"), cx), "opened from the keyboard alone");
}

#[gpui_kit::test]
fn the_sets_chosen_come_back_and_one_the_format_loses_is_let_go(cx: &mut TestAppContext) {
    let (dir, library) = library();
    let more = more_sets(dir.path(), &library, 1);
    library.new_collection(&["ALP".into(), "BET".into(), more[0].clone()], Some("Three")).unwrap();
    {
        let (view, cx) = window(cx, &library);
        open_cards(&view, "Three", cx);
        cx.dispatch_action(OpenFilters);
        settle(cx);
        click(cx, "filters-set-ALP".into());
        click(cx, "filters-set-BET".into());
        assert!(view.update(cx, |this, cx| this.may_close(cx)));
        cx.update(|window, _| window.remove_window());
        cx.run_until_parked();
    }
    let (view, cx) = open(cx, &library);
    view.read_with(cx, |this, _| assert!(matches!(this.active_item(), Some(TabItem::Filters(_))), "the tab is back"));
    assert_eq!(chosen(&view, "Three", cx), ["ALP", "BET"]);
    let pick = |sets: &[&str]| {
        let mut format = library.collection("Three").unwrap().format;
        format.sets = sets.iter().map(|s| s.to_string()).collect();
        fs::write(
            library.collection_dir("Three").join("format.toml"),
            format!("sets = [{}]\n", sets.iter().map(|s| format!("'{s}'")).collect::<Vec<_>>().join(", ")),
        )
        .unwrap();
    };
    pick(&["ALP", "S01"]);
    view.update(cx, |this, cx| this.library_edited(cx));
    settle(cx);
    assert_eq!(chosen(&view, "Three", cx), ["ALP"]);
    assert_eq!(shown(&view, "Three", cx).1, (2, 3));
    assert!(drawn("filters-set-S01", cx) && !drawn("filters-set-BET", cx));
    // Of one set there is nothing to choose, and nothing stays chosen.
    pick(&["S01"]);
    view.update(cx, |this, cx| this.library_edited(cx));
    settle(cx);
    assert_eq!(shown(&view, "Three", cx).1, (1, 1));
    assert!(!drawn("filters-section-set", cx));
    open_cards(&view, "Three", cx);
    assert!(!drawn(SET, cx));
}

#[gpui_kit::test]
fn a_renamed_collections_filters_tab_follows_it(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    library.new_collection(&["ALP".into(), "BET".into()], Some("Old")).unwrap();
    let (view, cx) = window(cx, &library);
    open_cards(&view, "Old", cx);
    cx.dispatch_action(OpenFilters);
    settle(cx);
    click(cx, "filters-set-BET".into());
    view.update_in(cx, |this, window, cx| this.rename_collection("Old", "New", window, cx)).unwrap();
    settle(cx);
    view.read_with(cx, |this, cx| {
        let Some(TabItem::Filters(tab)) = this.active_item() else { panic!("the Filters tab isn't active") };
        assert_eq!(tab.read(cx).title(), "New · Filters");
        assert_eq!(tab.read(cx).path(), library.collection_dir("New").join(".mtg/filters"));
    });
    assert_eq!(shown(&view, "New", cx), (vec!["BET:owl".into()], (1, 3)));
    // One tab for it: the command shows this one.
    cx.dispatch_action(OpenFilters);
    settle(cx);
    let tabs = view.read_with(cx, |this, _| this.all_items().filter(|tab| matches!(tab, TabItem::Filters(_))).count());
    assert_eq!(tabs, 1);
    at(cx, "filters-set-ALP".into());
}

#[gpui_kit::test]
fn ai_filter_searches_the_active_collection_and_composes_with_sets(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    library.new_collection(&["ALP".into(), "BET".into()], Some("Both")).unwrap();
    let (view, cx) = window(cx, &library);
    open_cards(&view, "Both", cx);
    view.update_in(cx, |w, window, cx| w.agent.update(cx, |agent, cx| agent.ask("Show all creatures", window, cx)));
    settle(cx);
    assert_eq!(
        shown(&view, "Both", cx),
        (vec!["ALP:bear".into(), "BET:owl".into()], (2, 3)),
        "{:?}",
        view.read_with(cx, |w, cx| w.agent.read(cx).chat_text())
    );
    view.update(cx, |w, cx| {
        w.collection_filters("Both", cx).unwrap().update(cx, |s, cx| s.change(|f| f.toggle_set("BET"), cx))
    });
    assert_eq!(shown(&view, "Both", cx), (vec!["BET:owl".into()], (1, 3)));
    assert!(drawn("ai-filter-chip", cx));
}

#[gpui_kit::test]
fn another_filter_replaces_green_but_a_refinement_keeps_it(cx: &mut TestAppContext) {
    let (dir, library) = library();
    fs::write(
        dir.path().join("Alpha/card/bolt.toml"),
        "name='Bolt'\nmana_cost='{R}'\ntype_line='Instant'\nrules_text='Bolt deals 3 damage to any target.'",
    )
    .unwrap();
    library.new_collection(&["ALP".into(), "BET".into()], Some("Both")).unwrap();
    let (view, cx) = window(cx, &library);
    open_cards(&view, "Both", cx);
    let (filters, input) =
        overview(&view, "Both", cx).read_with(cx, |o, _| (o.filters.clone(), o.search.clone().unwrap()));
    let ask = |message: &str, cx: &mut VisualTestContext| {
        view.update_in(cx, |w, window, cx| w.agent.update(cx, |agent, cx| agent.ask(message, window, cx)));
        settle(cx);
    };
    click(cx, "format-cards-filter-pip-G".into());
    input.update_in(cx, |input, window, cx| input.focus(window, cx));
    draw(cx);
    cx.simulate_input("Bear");
    settle(cx);
    ask("Show all creatures", cx);
    ask("Only green", cx);
    assert_eq!(shown(&view, "Both", cx), (vec!["ALP:bear".into()], (1, 3)));
    filters.read_with(cx, |s, _| {
        assert_eq!(s.ai.as_ref().unwrap().query, "creatures; only green");
        assert_eq!(s.filter().colors, "G");
        assert_eq!(s.with_search().text, "Bear");
    });
    super::tests::search(&view, "decks", cx);
    ask("Show me another filter with all burn spells", cx);
    assert_eq!(shown(&view, "Both", cx), (vec!["ALP:bolt".into()], (1, 3)));
    assert!(filters.read_with(cx, |s, _| s.with_search().is_empty()));
    assert!(input.read_with(cx, |input, _| input.value().is_empty()));
    assert!(crate::workspace::load_card_filter(&library.collection_dir("Both")).is_empty());
    assert_eq!(view.read_with(cx, |w, cx| w.filter.read(cx).value().to_string()), "decks");
}

#[gpui_kit::test]
fn recent_filters_follow_the_whole_format_even_before_opening_cards(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    let cache = tempfile::tempdir().unwrap();
    library.new_collection(&["BET".into(), "ALP".into()], Some("Both")).unwrap();
    let (view, cx) = window(cx, &library);
    let filters = view.update(cx, |w, cx| {
        let context = w.agent_context_without_cards(cx);
        let filters = w.collection_filters("Both", cx).unwrap();
        filters.update(cx, |s, cx| {
            s.seed_history(cache.path(), &context, "creatures");
            s.change(|f| f.toggle_set("BET"), cx);
        });
        filters
    });
    cx.dispatch_action(OpenFilters);
    settle(cx);
    assert!(!drawn("recent-filter-pin-0", cx));
    assert!(!drawn("recent-filter-unpin-0", cx));
    assert!(drawn("recent-filter-0-Ready · 2 matches", cx), "not just the matching card from BET");
    click(cx, "recent-filter-pick-0".into());
    assert_eq!(shown(&view, "Both", cx).1, (2, 3));
    assert!(filters.read_with(cx, |s, _| s.with_search().is_empty()));
    assert!(!drawn("ai-filter-refresh", cx));
    assert!(!drawn("ai-filter-save", cx));
    click(cx, "recent-filters".into());
    settle(cx);
    assert!(drawn("recent-filter-0-Ready · 2 matches", cx));
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(!drawn("recent-filter-list", cx));
    cx.dispatch_action(OpenFilters);
    settle(cx);
    let format = library.collection_dir("Both").join("format.toml");
    fs::write(&format, "sets = ['ALP']\n").unwrap();
    view.update(cx, |w, cx| w.library_edited(cx));
    settle(cx);
    assert!(drawn("recent-filter-0-Ready · 1 match", cx));
    fs::write(&format, "sets = ['ALP', 'GONE']\n").unwrap();
    view.update(cx, |w, cx| w.library_edited(cx));
    settle(cx);
    assert!(drawn("recent-filter-0-Needs refresh", cx));
    assert!(!drawn("recent-filter-0-Ready · 1 match", cx));
    assert!(drawn("ai-filter-refresh-reason", cx));
    assert!(!drawn("ai-filter-refresh", cx), "relink first");
    fs::write(&format, "sets = ['ALP', 'BET']\n").unwrap();
    view.update(cx, |w, cx| w.library_edited(cx));
    settle(cx);
    assert!(drawn("ai-filter-refresh-reason", cx));
    assert!(drawn("ai-filter-refresh", cx));
    click(cx, "ai-filter-refresh".into());
    settle(cx);
    assert_eq!(shown(&view, "Both", cx).1, (2, 3));
    assert!(!drawn("ai-filter-refresh", cx));
}

#[gpui_kit::test]
fn agent_collection_follows_the_active_tab_before_the_search(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    let first = library.new_collection(&["ALP".into()], Some("First")).unwrap();
    let second = library.new_collection(&["BET".into()], Some("Second")).unwrap();
    let deck = library.new_deck(&second.folder, "Birds").unwrap();
    let (view, cx) = window(cx, &library);
    let check = |name: &str, cx: &mut VisualTestContext| {
        assert!(drawn(&format!("agent-collection-{name}"), cx));
        assert!(!drawn("agent-no-collection", cx));
        view.read_with(cx, |w, cx| {
            let play = w.agent_context_without_cards(cx).play.unwrap();
            assert_eq!(play.collection.as_deref(), Some(name));
        });
    };
    assert!(drawn("agent-no-collection", cx));
    open_cards(&view, &first.folder, cx);
    check("First", cx);
    view.update_in(cx, |w, window, cx| w.open_deck(&deck, window, cx));
    settle(cx);
    check("Second", cx);
    assert!(!drawn("agent-collection-First", cx));
    cx.dispatch_action(OpenFilters);
    settle(cx);
    check("Second", cx);
    open_cards(&view, &first.folder, cx);
    check("First", cx);
    assert!(!drawn("agent-collection-Second", cx));
    view.update_in(cx, |w, window, cx| w.agent.update(cx, |agent, cx| agent.ask("Show all creatures", window, cx)));
    assert_eq!(shown(&view, &first.folder, cx).0, ["ALP:bear"]);
    check("First", cx);
}

#[gpui_kit::test]
fn agent_collection_shows_the_only_collection_and_fits_a_narrow_dock(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    let name = "Long collection name for the winter league and its side events";
    library.new_collection(&["ALP".into()], Some(name)).unwrap();
    let (view, cx) = window(cx, &library);
    for width in [160., 360., 600.] {
        view.update(cx, |w, cx| {
            w.widths.right = width;
            cx.notify();
        });
        settle(cx);
        assert!(drawn(&format!("agent-collection-{name}"), cx));
        let dock = cx.debug_bounds("agent-panel").unwrap();
        let scope = cx.debug_bounds("agent-collection").unwrap();
        let header = cx.debug_bounds("agent-header").unwrap();
        assert!(scope.left() >= dock.left() && scope.right() <= dock.right());
        assert!(scope.size.height > gpui_kit::px(0.) && scope.bottom() <= header.top());
        assert!(drawn("agent-send", cx));
    }
}

#[gpui_kit::test]
fn agent_collection_has_a_hint_in_an_empty_library(cx: &mut TestAppContext) {
    let (_dir, library) = library();
    let (_view, cx) = window(cx, &library);
    assert!(drawn("agent-no-collection", cx));
    assert!(drawn("agent-header", cx));
}

#[gpui_kit::test]
fn swedish_hexproof_in_chat_opens_the_collections_filtered_cards(cx: &mut TestAppContext) {
    let (dir, library) = library();
    let folder = dir.path().join("Alpha/card");
    for (id, cost, rules) in [
        ("pine", "{G}", "Hexproof"),
        ("mist", "{G}{U}", "Flying, hexproof"),
        ("wave", "{U}", "Hexproof"),
        ("gift", "{G}", "Target creature gains hexproof until end of turn."),
    ] {
        fs::write(
            folder.join(format!("{id}.toml")),
            format!("name='{id}'\ntype_line='Creature — Scout'\nmana_cost='{cost}'\nrules_text='{rules}'"),
        )
        .unwrap();
    }
    let collection = library.new_collection(&["ALP".into()], Some("Forest")).unwrap();
    library.new_collection(&["BET".into()], Some("Birds")).unwrap();
    let deck = library.new_deck(&collection.folder, "Scouts").unwrap();
    let (view, cx) = window(cx, &library);
    view.update_in(cx, |w, window, cx| w.open_deck(&deck, window, cx));
    settle(cx);
    view.update_in(cx, |w, window, cx| w.agent.update(cx, |agent, cx| agent.focus(window, cx)));
    draw(cx);
    cx.simulate_input("visa gröna hexproof");
    cx.simulate_keystrokes("enter");
    settle(cx);
    view.read_with(cx, |w, cx| {
        assert!(matches!(w.active_item(), Some(TabItem::FormatCards(cards)) if cards.read(cx).folder() == collection.folder), "the request should open this deck's Cards overview");
    });
    assert!(drawn("ai-filter-chip", cx));
    assert!(!drawn("agent-filter-approval", cx));
    let (mut cards, counts) = shown(&view, &collection.folder, cx);
    cards.sort();
    assert_eq!(cards, ["ALP:mist", "ALP:pine"]);
    assert_eq!(counts, (2, 6));
}

#[gpui_kit::test]
fn swedish_with_i_filter_opens_cards_instead_of_answering_in_chat(cx: &mut TestAppContext) {
    let (dir, library) = library();
    fs::write(
        dir.path().join("Alpha/card/bear.toml"),
        "name='Bear'\ntype_line='Creature — Bear'\nmana_cost='{G}'\nrules_text='Hexproof'",
    )
    .unwrap();
    let collection = library.new_collection(&["ALP".into(), "BET".into()], Some("Both")).unwrap();
    let (view, cx) = window(cx, &library);
    super::agent_read_tests::say(&view, "visa gröna hexproof i filter", cx);
    view.read_with(cx, |w, cx| {
        assert!(
            matches!(w.active_item(), Some(TabItem::FormatCards(cards)) if cards.read(cx).folder() == collection.folder)
        );
    });
    assert!(drawn("ai-filter-chip", cx));
    assert_eq!(shown(&view, &collection.folder, cx), (vec!["ALP:bear".to_owned()], (1, 3)));
}

/// The ordinary conversation backend, not a local-parser test. It can
/// approve an exact shortcut, replace it, refuse it or fail entirely.
#[derive(Default)]
struct ReviewingAgent(std::sync::Mutex<Vec<(String, bool, Option<String>)>>);

impl crate::agent::AgentBackend for ReviewingAgent {
    fn name(&self) -> &str {
        "Reviewing agent"
    }
    fn reply(
        &self,
        request: crate::agent::AgentRequest,
    ) -> futures::future::BoxFuture<'static, anyhow::Result<crate::agent::AgentReply>> {
        let review = request.context.navigation.as_ref().expect("ordinary chat has view controls");
        self.0.lock().unwrap().push((request.message.clone(), review.proposal.is_some(), review.previous.clone()));
        Box::pin(async move {
            let action = match request.message.as_str() {
                "show green hexproof" | "visa gröna hexproof i filter" => serde_json::json!({"type":"use_shortcut"}),
                "Montre-moi les cartes vertes avec la défense talismanique" => {
                    serde_json::json!({"type":"show_view","view":"cards","query":"green cards with hexproof"})
                }
                "show all creatures" => serde_json::json!({"type":"show_view","view":"filters"}),
                "show red hexproof" => anyhow::bail!("Agent unavailable"),
                "Ta bort filtret" => serde_json::json!({"type":"show_view","view":"cards","clear":true}),
                _ => return Ok(crate::agent::AgentReply::text("No action requested.")),
            };
            let answer = format!("Reviewed.\n```actions\n{}\n```", serde_json::json!({"actions":[action]}));
            Ok(crate::agent::actions::parse_reply(&request.context, &answer))
        })
    }
}

#[gpui_kit::test]
fn reviewed_navigation_never_runs_a_suggestion_before_the_agent_or_instead_of_it(cx: &mut TestAppContext) {
    use super::agent_read_tests::say;
    let (dir, library) = library();
    fs::write(
        dir.path().join("Alpha/card/bear.toml"),
        "name='Bear'\ntype_line='Creature — Bear'\nmana_cost='{G}'\nrules_text='Hexproof'",
    )
    .unwrap();
    let collection = library.new_collection(&["ALP".into(), "BET".into()], Some("Both")).unwrap();
    library.new_collection(&["BET".into()], Some("Other")).unwrap();
    let (view, cx) = window(cx, &library);
    let backend = std::sync::Arc::new(ReviewingAgent::default());
    view.update_in(cx, |w, window, cx| {
        w.open_decks_overview(&collection.folder, window, cx);
        w.agent.update(cx, |a, cx| a.set_backend(backend.clone(), None, cx));
    });
    settle(cx);
    for (i, message) in [
        "show green hexproof",
        "show green hexproof",
        "visa gröna hexproof i filter",
        "Montre-moi les cartes vertes avec la défense talismanique",
    ]
    .iter()
    .enumerate()
    {
        say(&view, message, cx);
        let calls = backend.0.lock().unwrap();
        assert_eq!(calls.len(), i + 1, "every message, even a cache hit, is reviewed");
        assert_eq!(calls[i].0, *message);
        assert_eq!(calls[i].1, i != 3);
        assert_eq!(calls[i].2.is_some(), i > 0);
        assert!(view.read_with(
            cx,
            |w, cx| matches!(w.active_item(),Some(TabItem::FormatCards(v)) if v.read(cx).folder()==collection.folder)
        ));
        assert_eq!(shown(&view, &collection.folder, cx), (vec!["ALP:bear".to_owned()], (1, 3)));
    }
    say(&view, "show all creatures", cx);
    assert!(view.read_with(cx, |w, _| matches!(w.active_item(), Some(TabItem::Filters(_)))));
    for message in ["show all burn spells", "show red hexproof", "what does hexproof mean?"] {
        say(&view, message, cx);
        assert!(view.read_with(cx, |w, _| matches!(w.active_item(), Some(TabItem::Filters(_)))));
        assert_eq!(shown(&view, &collection.folder, cx).1, (1, 3));
    }
    say(&view, "Ta bort filtret", cx);
    assert_eq!(shown(&view, &collection.folder, cx).1, (3, 3));
    assert_eq!(backend.0.lock().unwrap().len(), 9);
}

#[gpui_kit::test]
fn fresh_saved_replay_skips_chat_but_a_new_request_and_stale_replay_are_reviewed(cx: &mut TestAppContext) {
    use super::agent_read_tests::say;
    let (dir, library) = library();
    let bolt = dir.path().join("Alpha/card/bolt.toml");
    fs::write(
        &bolt,
        "name='Bolt'\nmana_cost='{R}'\ntype_line='Instant'\nrules_text='Bolt deals 3 damage to any target.'",
    )
    .unwrap();
    let group = library.new_collection(&["ALP".into(), "BET".into()], Some("Both")).unwrap();
    let (view, cx) = window(cx, &library);
    // Tests have no global recent file. Give this collection its own real
    // store so the first search has somewhere to save its answers.
    let cache = tempfile::tempdir().unwrap();
    view.update(cx, |w, cx| {
        w.collection_filters(&group.folder, cx).unwrap().update(cx, |state, _| {
            state.store = crate::filters::cache::Store(Some(cache.path().into()));
        })
    });
    say(&view, "/filter red burn spells", cx);
    assert_eq!(shown(&view, &group.folder, cx).0, ["ALP:bolt"]);
    say(&view, "clear filters", cx);
    let backend = std::sync::Arc::new(ReviewingAgent::default());
    view.update_in(cx, |w, window, cx| {
        w.open_decks_overview(&group.folder, window, cx);
        w.agent.update(cx, |agent, cx| agent.set_backend(backend.clone(), None, cx));
    });
    settle(cx);
    say(&view, "/recent-filter red burn spells", cx);
    assert!(backend.0.lock().unwrap().is_empty(), "a fresh saved result must not ask the chat agent");
    assert!(view.read_with(
        cx,
        |w, cx| matches!(w.active_item(),Some(TabItem::FormatCards(v)) if v.read(cx).folder()==group.folder)
    ));
    assert_eq!(shown(&view, &group.folder, cx).0, ["ALP:bolt"]);
    say(&view, "show red burn spells", cx);
    assert_eq!(backend.0.lock().unwrap().len(), 1);
    fs::write(&bolt, "name='Bolt'\nmana_cost='{R}'\ntype_line='Instant'\nrules_text='Draw a card.'").unwrap();
    say(&view, "/recent-filter red burn spells", cx);
    assert_eq!(backend.0.lock().unwrap().len(), 2, "a stale result isn't a shortcut");
}
