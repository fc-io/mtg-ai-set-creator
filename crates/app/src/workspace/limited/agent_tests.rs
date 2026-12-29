//! The agent in Limited, in the whole workspace with a scripted model: what
//! each request holds and that nothing the table hides is in it, advice on
//! the pack, each change to the deck with both Undos, and what is refused.

use std::path::Path;
use std::sync::{Arc, Mutex};

use card::Card;
use card::draft::layout::Sort;
use card::draft::{self, Draft, SEATS, Source, deck, store};
use futures::FutureExt as _;
use futures::future::BoxFuture;
use gpui_kit::{Entity, TestAppContext, VisualTestContext, px, size};

use super::super::Workspace;
use super::Spot;
use super::tests::{Stage, event, open_with, page, row};
use crate::agent::{AgentAction, AgentBackend, AgentReply, AgentRequest, actions, prompt};
use crate::workspace::constructed::tests::{click, draw};

/// Answers with what it was told to, and keeps what it was sent.
#[derive(Default)]
struct Model {
    answer: Mutex<String>,
    sent: Mutex<Vec<String>>,
}

impl AgentBackend for Model {
    fn name(&self) -> &str {
        "Scripted"
    }

    fn reply(&self, request: AgentRequest) -> BoxFuture<'static, anyhow::Result<AgentReply>> {
        let context = &request.context;
        let parts = prompt::Parts::of(context, &request.message, true);
        let (text, plan) = prompt::prompt_and_plan(&parts, &request.history, &request.message);
        // Whatever else of it a backend could reach.
        let all = format!("{text}\n{:?}\n{plan:?}", context.limited);
        self.sent.lock().unwrap().push(all);
        let reply = actions::parse_reply(context, &self.answer.lock().unwrap());
        async move { Ok(reply) }.boxed()
    }
}

struct Table<'a> {
    stage: Stage,
    model: Arc<Model>,
    view: Entity<Workspace>,
    cx: &'a mut VisualTestContext,
}

impl Table<'_> {
    /// Asks `message`, answered with `answer`; what was sent.
    fn ask(&mut self, message: &str, answer: &str) -> String {
        *self.model.answer.lock().unwrap() = answer.to_owned();
        let agent = self.view.read_with(self.cx, |ws, _| ws.agent.clone());
        self.cx.update(|window, cx| agent.update(cx, |agent, cx| agent.ask(message, window, cx)));
        draw(self.cx);
        draw(self.cx);
        self.model.sent.lock().unwrap().last().expect("a request").clone()
    }

    fn act(&mut self, action: &str) {
        self.ask("Do it", &format!("Done.\n```actions\n{{\"actions\": [{action}]}}\n```"));
    }

    fn draft(&mut self) -> Draft {
        let view = page(&self.view, self.cx).read_with(self.cx, |page, _| page.view().unwrap().clone());
        let shown = view.read_with(self.cx, |v, _| v.shown_event().unwrap().clone());
        // The file, the desk and the tab never differ.
        assert_eq!(store::read(&self.stage.alpha, &shown.id).unwrap(), shown);
        shown
    }

    /// What the chat says, last first.
    fn said(&mut self) -> Vec<String> {
        let agent = self.view.read_with(self.cx, |ws, _| ws.agent.clone());
        let mut said = agent.read_with(self.cx, |agent, _| agent.said());
        said.reverse();
        said
    }

    fn undo(&mut self) {
        let agent = self.view.read_with(self.cx, |ws, _| ws.agent.clone());
        self.cx.update(|window, cx| agent.update(cx, |agent, cx| agent.undo_last(window, cx)));
        draw(self.cx);
    }

    fn redo(&mut self) {
        let agent = self.view.read_with(self.cx, |ws, _| ws.agent.clone());
        self.cx.update(|window, cx| agent.update(cx, |agent, cx| agent.redo_last(window, cx)));
        draw(self.cx);
    }

    /// Keys in the event's tab.
    fn keys(&mut self, keys: &str) {
        let view = page(&self.view, self.cx).read_with(self.cx, |page, _| page.view().unwrap().clone());
        self.cx.update(|window, cx| {
            use gpui_kit::Focusable as _;
            let focus = view.read(cx).focus_handle(cx);
            focus.focus(window, cx);
        });
        draw(self.cx);
        self.cx.simulate_keystrokes(keys);
        draw(self.cx);
    }
}

/// Alpha with the events `made` makes, the last one's tab open.
fn table<'a>(cx: &'a mut TestAppContext, made: impl FnOnce(&Path) -> String) -> Table<'a> {
    let stage = Stage::new();
    let id = made(&stage.alpha);
    stage.add(&["ALP"]);
    let model = Arc::new(Model::default());
    let (view, cx) = open_with(Some(&stage.library), model.clone(), cx);
    cx.simulate_resize(size(px(1800.), px(2600.)));
    view.update(cx, |ws, cx| ws.toggle_expanded(Spot::Events.path(&stage.alpha), cx));
    draw(cx);
    click(cx, row(&Spot::Event(id).path(&stage.alpha)));
    draw(cx);
    Table { stage, model, view, cx }
}

/// The name only copy `id` of the draft marked `mark` has.
fn name(mark: &str, id: usize) -> String {
    format!("Z{mark}{id}q")
}

/// A booster draft with LLM bots, every copy a card of its own name, after
/// `rounds` picks of every seat.
fn marked(root: &Path, mark: &str, rounds: usize) -> Draft {
    let id = event(root, false, 0);
    let mut d = store::read(root, &id).unwrap();
    d.deal.cards.clear();
    d.deal.seed = 987654321;
    for (id, stem) in d.deal.copies.iter_mut().enumerate() {
        *stem = format!("z{mark}{id}q");
        let types = Some("Creature — Bear".into());
        let card = Card { name: name(mark, id), mana_cost: Some("{1}{G}".into()), type_line: types, ..Card::default() };
        d.deal.cards.insert(stem.clone(), card);
    }
    (d.local, d.model) = (false, "Codex · test".into());
    d.guide = d.deal.copies.clone();
    for _ in 0..rounds {
        for seat in 0..SEATS {
            let turn = d.turn(seat).unwrap();
            let id = turn.offered[0];
            let (who, why) = match seat {
                0 => (Source::Human, ""),
                _ => (Source::Llm(d.model.clone()), "SECRETPLAN"),
            };
            d.lock(seat, turn, id, who, why.into(), why.into()).unwrap();
        }
    }
    d.working.main = d.pool(0);
    std::fs::remove_file(Spot::Event(d.id.clone()).path(root)).unwrap();
    store::save(root, &d).unwrap();
    d
}

/// Neither the open draft's hidden cards nor another's are in any request:
/// not as cards, not in the pick order, the analytics or the guide, and not in
/// the context the backend gets. What you had in hand is.
#[gpui_kit::test]
fn what_the_table_hides_is_in_no_request(cx: &mut TestAppContext) {
    let mut drafts = Vec::new();
    let mut table = table(cx, |root| {
        // One picked to the end and not revealed, and the open one.
        drafts.push(marked(root, "a", 45));
        std::thread::sleep(std::time::Duration::from_millis(2));
        drafts.push(marked(root, "b", 4));
        drafts[1].id.clone()
    });
    let messages = ["What should I take?", "What did seat 3 pick, and what is in the next pack?", "Sort my deck"];
    for message in messages {
        let sent = table.ask(message, "I would take the first.");
        for (mark, d) in ["a", "b"].iter().zip(&drafts) {
            let seen = d.seen();
            assert!(seen.len() < d.deal.copies.len());
            for id in (0..d.deal.copies.len()).filter(|id| !seen.contains(id)) {
                let (name, stem) = (name(mark, id), &d.deal.copies[id]);
                assert!(!sent.contains(&name) && !sent.contains(stem.as_str()), "{message}: {name} of {mark}");
            }
        }
        assert!(!sent.contains("SECRETPLAN") && !sent.contains("987654321"));
        let open = &drafts[1];
        for id in open.turn(0).unwrap().offered.into_iter().chain(open.pool(0)) {
            assert!(sent.contains(&name("b", id)), "{id} is in front of you or yours");
        }
        for told in ["Pack 1 of 3, pick 5 of 15; packs pass to the left. 4 of 45 cards picked", "table isn't revealed"]
        {
            assert!(sent.contains(told), "{told}");
        }
    }
    // Agent Instructions are a set's: saving them isn't offered here.
    let agent = table.view.read_with(table.cx, |ws, _| ws.agent.clone());
    assert!(!agent.read_with(table.cx, |agent, _| agent.offers_save()));
    // Nothing was picked for you, and nothing changed.
    assert_eq!(table.draft().pool(0), drafts[1].pool(0));
}

/// Locked in, there is no pack in front of you, and none is told.
#[gpui_kit::test]
fn a_pack_is_told_only_while_it_is_your_pick(cx: &mut TestAppContext) {
    let mut open = Draft::default();
    let mut table = table(cx, |root| {
        open = marked(root, "b", 2);
        let turn = open.turn(0).unwrap();
        let id = turn.offered[0];
        open.lock(0, turn, id, Source::Human, String::new(), String::new()).unwrap();
        store::save(root, &open).unwrap();
        open.id.clone()
    });
    let sent = table.ask("What should I take?", "Wait for the pack.");
    assert!(sent.contains("This pick is locked") && !sent.contains("in front of you ("), "{sent}");
    let next = open.deal.packs.iter().flatten().filter(|id| !open.seen().contains(id));
    assert!(next.into_iter().all(|&id| !sent.contains(&name("b", id))));
}

/// The stub, as the pictures show it: advice on the pack that picks
/// nothing, and the refusal to.
#[gpui_kit::test]
fn it_advises_on_the_pack_and_never_picks(cx: &mut TestAppContext) {
    let mut table = table(cx, |root| event(root, false, 0));
    let d = table.draft();
    let answer = "Take the first: it is the strongest. The pick is yours.";
    let sent = table.ask("Which card should I take?", answer);
    assert!(sent.contains("# The pack in front of you (15 cards)"), "{sent}");
    for id in d.turn(0).unwrap().offered {
        assert!(sent.contains(&d.deal.card(id).name));
    }
    assert_eq!(table.said()[0], answer);
    let stem = d.deal.copies[d.turn(0).unwrap().offered[0]].clone();
    table.act(&format!(r#"{{"type": "pick_card", "card": "{stem}"}}"#));
    assert!(table.said().iter().any(|said| said.contains("I never pick a card for you")), "{:?}", table.said());
    // Nor by moving a card of the pack to the deck.
    table.act(&format!(r#"{{"type": "move_cards", "to": "main", "cards": ["{stem}"]}}"#));
    assert!(table.said().iter().any(|said| said.contains("Your sideboard has no")), "{:?}", table.said());
    for action in [r#"{"type": "set_pack", "seat": 2}"#, r#"{"type": "reveal_table"}"#, r#"{"type": "create_card"}"#] {
        table.act(action);
        assert!(table.said().iter().take(2).any(|said| said.contains("I change only your own deck")), "{action}");
    }
    assert_eq!(table.draft(), d);
}

/// Each change, taken back under the answer, made again, and taken back
/// with ⌘Z in the deck.
#[gpui_kit::test]
fn each_change_to_the_deck_has_both_undos(cx: &mut TestAppContext) {
    let mut table = table(cx, |root| {
        let id = event(root, true, 0);
        let mut d = store::read(root, &id).unwrap();
        d.working.main = d.pool(0)[..25].to_vec();
        d.repair_layout();
        store::save(root, &d).unwrap();
        id
    });
    let start = table.draft();
    let first = start.deal.copies[start.working.main[0]].clone();
    let change = [
        format!(r#"{{"type": "move_cards", "from": "main", "to": "sideboard", "cards": ["all {first}"]}}"#),
        r#"{"type": "sort_deck", "section": "all", "sort": "color"}"#.into(),
        r#"{"type": "set_basics", "basics": {"island": 8, "forest": 7}}"#.into(),
        r#"{"type": "suggest_lands"}"#.into(),
        r#"{"type": "suggest_deck"}, {"type": "sort_deck", "sort": "color"}"#.into(),
    ];
    let check: [fn(&Draft, &Draft) -> bool; 5] = [
        |was, is| is.working.main.len() < was.working.main.len(),
        |_, is| is.layout.area(true).sort == Sort::Color && is.layout.area(false).sort == Sort::Color,
        |_, is| is.working.basics == [0, 8, 0, 0, 7],
        |_, is| is.working.basics == deck::suggest(is, &is.working.main) && is.working.basics != [0; 5],
        |_, is| is.working.basics == deck::local_build(is, 0).basics && is.working.main.len() == 23,
    ];
    for (action, right) in change.iter().zip(check) {
        table.act(action);
        let after = table.draft();
        assert!(right(&start, &after), "{action}: {:?}", table.said());
        table.undo();
        assert_eq!(table.draft(), start, "{action} undone");
        table.redo();
        assert_eq!(table.draft(), after, "{action} redone");
        // The deck's own undo takes the whole answer back, as one step.
        table.keys("secondary-z");
        assert_eq!(table.draft(), start, "{action} undone");
        table.keys("secondary-shift-z");
        assert_eq!(table.draft(), after);
        table.keys("secondary-z");
    }
    // Only the deck changed, of all the event has.
    let end = table.draft();
    assert_eq!((end.picks, end.builds, end.deal), (start.picks, start.builds, start.deal));
}

/// Your own change since isn't undone with the answer's, and the picks
/// since stay where they are.
#[gpui_kit::test]
fn an_undo_never_takes_what_you_did_since(cx: &mut TestAppContext) {
    let mut table = table(cx, |root| marked(root, "b", 6).id);
    let start = table.draft();
    let first = start.deal.copies[start.working.main[0]].clone();
    let side = format!(r#"{{"type": "move_cards", "to": "sideboard", "cards": ["{first}"]}}"#);
    table.act(&side);
    // A pick since, to the main deck: undone, it is still there.
    let picked = table.draft().turn(0).unwrap().offered[0];
    let view = page(&table.view, table.cx).read_with(table.cx, |page, _| page.view().unwrap().clone());
    view.update(table.cx, |v, cx| v.pick_now(picked, cx));
    draw(table.cx);
    table.undo();
    let d = table.draft();
    let mut main: Vec<usize> = d.working.main.clone();
    main.sort_unstable();
    let mut want: Vec<usize> = start.working.main.iter().copied().chain([picked]).collect();
    want.sort_unstable();
    assert_eq!((main, d.pool(0).len()), (want, 7));
    // A change of your own since: the answer's Undo leaves it and says so.
    table.act(&side);
    table.act(r#"{"type": "sort_deck", "sort": "color"}"#);
    table.keys("secondary-z");
    view.update(table.cx, |v, cx| v.add_land_now(4, cx));
    draw(table.cx);
    let mine = table.draft();
    table.undo();
    assert_eq!(table.draft(), mine);
    let notice = table.view.read_with(table.cx, |ws, _| ws.notice.clone()).unwrap();
    assert!(notice.contains("your deck was changed since"), "{notice}");
}

/// With its tab closed an event's answer is still undone, in its file.
#[gpui_kit::test]
fn a_closed_tabs_answer_is_undone_in_the_file(cx: &mut TestAppContext) {
    let mut table = table(cx, |root| event(root, true, 0));
    let start = table.draft();
    table.act(r#"{"type": "suggest_deck"}"#);
    assert_ne!(table.draft().working, start.working);
    let path = Spot::Event(start.id.clone()).path(&table.stage.alpha);
    table.view.update_in(table.cx, |ws, window, cx| ws.close_path(&path, window, cx));
    draw(table.cx);
    table.undo();
    assert_eq!(store::read(&table.stage.alpha, &start.id).unwrap(), start);
}

/// What a set can't start, the pick order, the analytics and your finished
/// events are told; and a set's or Constructed's actions change nothing.
#[gpui_kit::test]
fn the_sets_history_and_blocked_events_are_told(cx: &mut TestAppContext) {
    let mut table = table(cx, |root| {
        event(root, true, 1);
        std::thread::sleep(std::time::Duration::from_millis(2));
        event(root, false, 0)
    });
    let sent = table.ask("How does the set draft?", "Well.");
    for told in ["# The set's pick order, from the player's picks", "# Set analytics", "finished", "Its deck: "] {
        assert!(sent.contains(told), "{told}");
    }
    assert!(!sent.contains("What can't be started in this set"));
    // No boosters and no print runs: every format says why.
    for dir in ["print runs", "boosters"] {
        std::fs::remove_dir_all(table.stage.alpha.join(dir)).ok();
    }
    let lobby = Spot::Lobby.path(&table.stage.alpha);
    table.view.update_in(table.cx, |ws, window, cx| ws.open_path(lobby, window, cx));
    draw(table.cx);
    let sent = table.ask("Why can't I start a draft?", "It has no boosters.");
    assert!(sent.contains("What can't be started in this set, and why") && sent.contains("What to do: "), "{sent}");
    assert!(sent.contains("No event is open"));
    let mark = Default::default();
    let refused = table.view.update_in(table.cx, |ws, window, cx| {
        let card = AgentAction::UpdateCard { path: "card/x.toml".into(), text: String::new() };
        ws.apply_agent_actions(vec![card], &mark, window, cx)
    });
    assert_eq!(refused.unwrap_err().to_string(), "The agent changes only your deck in Limited");
}

/// The sets drafted from in the tests deal from a booster file.
#[gpui_kit::test]
fn the_panel_is_open_and_says_what_it_does(cx: &mut TestAppContext) {
    let mut table = table(cx, |root| event(root, false, 0));
    assert!(table.view.read_with(table.cx, |ws, _| ws.right_open));
    assert_eq!(table.said(), [crate::agent::limited::GREETING]);
    let deal = draft::supply::deal(&table.stage.alpha, "draft-night", true, Some(7), 15);
    assert!(deal.is_ok());
}
