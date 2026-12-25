//! Right-click menus, attaching, player names and the Statistics page.
use super::menus::{Act, Target};
use super::object::is_land;
use super::tests::sample_copy;
use super::*;
use gpui_kit::{Modifiers, TestAppContext};
use std::path::Path;
// `super::*` brings in gpui's `test` macro; `#[test]` must stay the built-in one.
use std::prelude::v1::test;

fn start(cx: &mut TestAppContext, root: &Path, who: [Who; SEATS]) -> Entity<GameView> {
    let view = cx.new(|cx| GameView::new(root.to_owned(), cx));
    view.update(cx, |v, cx| {
        v.set_transport(std::rc::Rc::new(super::scripted::Scripted::none()));
        v.setup.who = who;
        v.setup.first = Some(0);
        v.start(cx).unwrap();
    });
    view
}

fn last(v: &GameView) -> Action {
    v.game.as_ref().unwrap().log.last().unwrap().action.clone()
}

fn labels(v: &GameView, target: Target) -> Vec<String> {
    v.menu_items(target).into_iter().flatten().map(|i| i.label).collect()
}

/// Put `n` of seat 0's hand cards onto the battlefield: lands if `land`.
fn to_field(v: &mut GameView, land: bool, cx: &mut Context<GameView>) -> Id {
    let game = v.game.clone().unwrap();
    while !v.state.sides[0].hand.iter().any(|&id| is_land(v.state.card(&game, id)) == land) {
        v.act(Action::Draw { count: 1 }, cx).unwrap();
    }
    let id = *v.state.sides[0].hand.iter().find(|&&id| is_land(v.state.card(&game, id)) == land).unwrap();
    v.menu_act(Target::Card(id), Act::To(Zone::Battlefield), cx).unwrap();
    assert_eq!(v.state.objects[id].zone, Some(Zone::Battlefield));
    id
}

#[gpui_kit::test]
fn each_card_menu_item_records_the_entry_it_names(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let view = start(cx, dir.path(), [Who::You, Who::Person]);
    view.update(cx, |v, cx| {
        let hand = v.state.sides[0].hand[0];
        let items = labels(v, Target::Card(hand));
        for label in ["To Battlefield", "To Stack", "To Graveyard", "To Exile", "To Top of Library", "Reveal"] {
            assert!(items.iter().any(|l| l == label), "{label} in {items:?}");
        }
        assert!(!items.iter().any(|l| l == "To Hand" || l == "Tap"), "{items:?}");
        let keyed = v.menu_items(Target::Card(hand)).into_iter().flatten().find(|i| i.label == "To Graveyard").unwrap();
        assert_eq!(keyed.key.as_deref(), Some("G"), "items show their keys");

        let id = to_field(v, false, cx);
        let items = labels(v, Target::Card(id));
        for label in ["Tap", "To Hand", "Give Control to Player 2", "Attach To…", "+1/+1 Counter", "Note…"] {
            assert!(items.iter().any(|l| l == label), "{label} in {items:?}");
        }
        let target = Target::Card(id);
        v.menu_act(target, Act::Tap, cx).unwrap();
        assert_eq!(last(v), Action::Tap { ids: vec![id] });
        assert!(labels(v, target).contains(&"Untap".to_owned()));
        v.menu_act(target, Act::Untap, cx).unwrap();
        assert_eq!(last(v), Action::Untap { ids: vec![id] });
        v.menu_act(target, Act::PlusOne, cx).unwrap();
        assert_eq!(last(v), Action::Counter { id, kind: "+1/+1".into(), delta: 1 });
        v.menu_act(target, Act::MinusOne, cx).unwrap();
        assert_eq!(last(v), Action::Counter { id, kind: "-1/-1".into(), delta: 1 });
        v.menu_act(target, Act::FaceDown, cx).unwrap();
        assert!(matches!(last(v), Action::Face { down: true, .. }));
        v.menu_act(target, Act::FaceUp, cx).unwrap();
        assert!(matches!(last(v), Action::Face { down: false, .. }));
        v.menu_act(target, Act::GiveControl(1), cx).unwrap();
        assert_eq!(v.state.objects[id].controller, 1);
        v.menu_act(target, Act::GiveControl(0), cx).unwrap();
        v.menu_act(target, Act::Attack, cx).unwrap();
        assert!(v.state.objects[id].attacking && v.state.objects[id].tapped);
        v.menu_act(target, Act::Copy, cx).unwrap();
        assert!(matches!(last(v), Action::Token { stem: Some(_), .. }));
        v.menu_act(target, Act::Note, cx).unwrap();
        assert_eq!(v.prompt, Some(Prompt::Note(id)), "Note… asks for the text");
        v.menu_act(target, Act::OtherCounter, cx).unwrap();
        assert_eq!(v.prompt, Some(Prompt::Counter(vec![id])));
        v.menu_act(target, Act::ToBottom, cx).unwrap();
        assert_eq!(v.state.sides[0].library[0], id);

        let basics = v.state.objects.iter().position(|o| o.card.starts_with("~basic/"));
        if let Some(basic) = basics {
            assert!(!labels(v, Target::Card(basic)).contains(&"Edit Card".to_owned()), "a basic has no file");
        }
        let real = v.state.sides[0].hand.iter().copied().find(|&id| menus::editable(&v.state.objects[id].card));
        if let Some(real) = real {
            assert!(labels(v, Target::Card(real)).contains(&"Edit Card".to_owned()));
        }
    });
}

#[gpui_kit::test]
fn the_piles_and_log_entries_have_menus_too(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let view = start(cx, dir.path(), [Who::You, Who::Person]);
    view.update(cx, |v, cx| {
        let library = Target::Pile(0, Zone::Library);
        assert_eq!(labels(v, library), ["Draw", "Shuffle", "Look at Top…", "Reveal Top Card", "Browse"]);
        assert!(!labels(v, Target::Pile(1, Zone::Library)).contains(&"Shuffle".to_owned()));
        v.menu_act(library, Act::Draw, cx).unwrap();
        assert_eq!(last(v), Action::Draw { count: 1 });
        v.menu_act(library, Act::Shuffle, cx).unwrap();
        assert_eq!(last(v), Action::Shuffle);
        let top = *v.state.sides[0].library.last().unwrap();
        v.menu_act(library, Act::RevealTop, cx).unwrap();
        assert_eq!(last(v), Action::Reveal { ids: vec![top] });
        v.menu_act(library, Act::LookAtTop, cx).unwrap();
        assert_eq!(v.prompt, Some(Prompt::Look(0)));
        assert_eq!(labels(v, Target::Pile(0, Zone::Graveyard)), ["Browse"]);
        v.menu_act(Target::Pile(1, Zone::Exile), Act::Browse, cx).unwrap();
        assert_eq!(v.browse, Some((1, Zone::Exile)));

        let len = v.game.as_ref().unwrap().log.len();
        let line = Target::Line(len - 3);
        assert_eq!(labels(v, line), ["Take Back to Here", "Replay from Here"], "no AI: no judge");
        v.menu_act(line, Act::TakeBack, cx).unwrap();
        assert_eq!(last(v), Action::TakeBack { to: len - 3 });
        v.menu_act(Target::Line(len - 3), Act::ReplayFrom, cx).unwrap();
        assert_eq!((v.page, v.pos), (Page::Replay, len - 2));
    });
}

#[gpui_kit::test]
fn a_card_is_attached_by_picking_its_host_or_by_dropping_with_alt_and_unattached(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let view = start(cx, dir.path(), [Who::You, Who::Person]);
    view.update(cx, |v, cx| {
        let host = to_field(v, true, cx);
        let aura = to_field(v, false, cx);
        v.menu_act(Target::Card(aura), Act::AttachTo, cx).unwrap();
        assert_eq!(v.attaching, Some(vec![aura]));
        assert!(v.table_key("escape", None, Modifiers::default(), cx));
        assert!(v.attaching.is_none(), "Escape cancels");
        v.menu_act(Target::Card(aura), Act::AttachTo, cx).unwrap();
        v.click(host, 1, Modifiers::default(), cx);
        assert_eq!(last(v), Action::Attach { id: aura, to: Some(host) });
        assert_eq!(v.state.objects[aura].attached, Some(host));
        assert!(v.attaching.is_none());
        assert!(labels(v, Target::Card(aura)).contains(&"Unattach".to_owned()));
        v.menu_act(Target::Card(aura), Act::Unattach, cx).unwrap();
        assert_eq!(last(v), Action::Attach { id: aura, to: None });
        assert_eq!(v.state.objects[aura].attached, None);

        // A card from hand dropped with Alt goes onto the battlefield and on.
        let card = v.state.sides[0].hand[0];
        let drag = object::Drag { game: v.game.as_ref().unwrap().id.clone(), ids: vec![card], name: String::new() };
        v.attach_drop(&drag, host, cx);
        assert_eq!(v.state.objects[card].zone, Some(Zone::Battlefield));
        assert_eq!(v.state.objects[card].attached, Some(host));
        assert!(v.attach(vec![host], host, cx).is_err(), "nothing attaches to itself");
    });
}

#[gpui_kit::test]
fn players_are_named_on_new_game_with_sensible_defaults(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let view = cx.new(|cx| GameView::new(dir.path().to_owned(), cx));
    view.update(cx, |v, cx| {
        v.setup.who = [Who::You, Who::Local];
        assert_eq!((v.setup.name(0), v.setup.name(1)), ("You".into(), "Non-LLM bot".into()));
        v.setup.who = [Who::You, Who::You];
        assert_eq!(v.setup.name(1), "Player 2");
        v.setup.who = [Who::Llm, Who::Llm];
        assert_eq!(v.setup.name(0), "LLM bot 1");
        v.setup.who = [Who::You, Who::Person];
        v.setup.names = ["  Ann ".into(), String::new()];
        v.start(cx).unwrap();
        let names: Vec<&str> = v.game.as_ref().unwrap().players.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Ann", "Player 2"]);
    });
}

#[gpui_kit::test]
fn the_statistics_page_shows_the_reports_numbers_for_the_folders_games(cx: &mut TestAppContext) {
    let dir = sample_copy();
    let root = dir.path();
    for _ in 0..2 {
        let view = start(cx, root, [Who::You, Who::Person]);
        view.update(cx, |v, cx| {
            to_field(v, false, cx);
            v.answer(Prompt::Concede, "", cx).unwrap();
        });
    }
    let view = start(cx, root, [Who::You, Who::Local]);
    view.update(cx, |v, cx| {
        v.show_home();
        v.show_stats();
        assert_eq!(v.page, Page::Stats);
        let report = v.report.clone().unwrap();
        assert_eq!(report.summary.finished.without_local, 2);
        assert_eq!(report.summary.unfinished.with_local, 1);
        assert!(report.cards.iter().any(|c| c.play.without_local.played > 0));
        assert_eq!(stats::rate(report.summary.on_the_play.without_local), "0–2 (0%) *");
        assert_eq!(stats::control_label(&Control::Local), "Non-LLM bot");
        // A friction moment opens its game in Replay.
        let game = report.games.iter().find(|g| g.finished()).unwrap().game;
        v.show_moment(game, 5, cx).unwrap();
        assert_eq!((v.page, v.pos), (Page::Replay, 6));
    });
}
