//! The panel in a headless window, with a backend that answers only when
//! the test says so.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::FutureExt as _;
use futures::channel::oneshot;
use futures::future::BoxFuture;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext, WeakEntity};

use super::AgentPanel;
use super::run::Request;
use crate::agent::review::{FieldChange, ReviewItem, ReviewKind, ReviewStatus};
use crate::agent::threads;
use crate::agent::{AgentBackend, AgentReply, AgentRequest, Role};

/// Answers a message with "answer to <message>" when [`Gate::answer`] lets it.
#[derive(Default)]
struct Gate {
    waiting: Mutex<HashMap<String, oneshot::Sender<()>>>,
}

impl Gate {
    fn answer(&self, message: &str) {
        let sender = self.waiting.lock().unwrap().remove(message).expect("no such message waits");
        sender.send(()).unwrap();
    }

    fn waits(&self, message: &str) -> bool {
        self.waiting.lock().unwrap().get(message).is_some_and(|sender| !sender.is_canceled())
    }
}

impl AgentBackend for Gate {
    fn name(&self) -> &str {
        "gate"
    }

    fn reply(&self, request: AgentRequest) -> BoxFuture<'static, anyhow::Result<AgentReply>> {
        let (sender, receiver) = oneshot::channel();
        self.waiting.lock().unwrap().insert(request.message.clone(), sender);
        let message = request.message;
        async move {
            receiver.await?;
            Ok(AgentReply::text(format!("answer to {message}")))
        }
        .boxed()
    }
}

/// Answers each message at once with the next of its replies (then
/// "Nothing more."), and keeps the messages it got.
#[derive(Default)]
struct Script {
    replies: Mutex<std::collections::VecDeque<AgentReply>>,
    got: Mutex<Vec<String>>,
    /// Each request's referenced files, as attached.
    references: Mutex<Vec<Vec<crate::agent::refs::Attachment>>>,
}

impl AgentBackend for Script {
    fn name(&self) -> &str {
        "script"
    }

    fn reply(&self, request: AgentRequest) -> BoxFuture<'static, anyhow::Result<AgentReply>> {
        self.got.lock().unwrap().push(request.message);
        self.references.lock().unwrap().push(request.context.references);
        let reply = self.replies.lock().unwrap().pop_front().unwrap_or_else(|| AgentReply::text("Nothing more."));
        async move { Ok(reply) }.boxed()
    }
}

/// The panel in a window under gpui-kit's root, as the app has it (the
/// root holds the text selection and ⌘C), with an art gate of its own:
/// tests running at once don't hold the app's ([`crate::art::gate::global`]).
fn panel<'a>(
    gate: &Arc<Gate>,
    root: &Path,
    cx: &'a mut TestAppContext,
) -> (Entity<AgentPanel>, &'a mut VisualTestContext) {
    panel_with(gate.clone(), root, cx)
}

fn panel_with<'a>(
    backend: Arc<dyn AgentBackend>,
    root: &Path,
    cx: &'a mut TestAppContext,
) -> (Entity<AgentPanel>, &'a mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
    });
    let mut panel = None;
    let window = cx.add_window(|window, cx| {
        let view = cx.new(|cx| AgentPanel::new(backend, WeakEntity::new_invalid(), window, cx));
        panel = Some(view.clone());
        gpui_kit::base::Root::new(view, window, cx)
    });
    let panel = panel.unwrap();
    let cx = VisualTestContext::from_window(window.into(), cx).into_mut();
    let root = root.to_path_buf();
    panel.update(cx, |panel, cx| {
        panel.art_gate = Arc::default();
        panel.set_project(root, cx);
    });
    (panel, cx)
}

/// The panel's art gate.
fn art_gate(panel: &Entity<AgentPanel>, cx: &mut VisualTestContext) -> Arc<crate::art::gate::ArtGate> {
    panel.read_with(cx, |panel, _| panel.art_gate.clone())
}

fn send(panel: &Entity<AgentPanel>, message: &str, cx: &mut VisualTestContext) -> String {
    panel.update_in(cx, |panel, window, cx| {
        panel.start(None, Request::new(message), window, cx);
        panel.chat.id.clone().unwrap()
    })
}

fn texts(panel: &Entity<AgentPanel>, cx: &mut VisualTestContext) -> Vec<String> {
    panel.read_with(cx, |panel, _| panel.chat.messages.iter().skip(1).map(|m| m.text.to_string()).collect())
}

fn stored(root: &Path, id: &str) -> Vec<String> {
    threads::load(root, id).unwrap().messages.into_iter().map(|message| message.text).collect()
}

#[gpui_kit::test]
fn switching_chats_keeps_each_answer_running_in_its_chat(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let gate = Arc::new(Gate::default());
    let (panel, cx) = panel(&gate, root, cx);

    let first = send(&panel, "first", cx);
    panel.update(cx, |panel, cx| panel.new_chat(cx));
    let second = send(&panel, "second", cx);
    cx.run_until_parked();
    assert_ne!(first, second);
    // Both run at once: switching didn't cancel the first.
    assert!(gate.waits("first") && gate.waits("second"));
    panel.read_with(cx, |panel, _| {
        assert!(panel.is_running(&first) && panel.is_running(&second));
        assert!(panel.chat.is(&second));
    });

    // The second's answer lands in the chat shown.
    gate.answer("second");
    cx.run_until_parked();
    assert_eq!(texts(&panel, cx), ["second", "answer to second"]);

    // The first's lands in its own chat, on disk, while the second shows.
    gate.answer("first");
    cx.run_until_parked();
    assert_eq!(texts(&panel, cx), ["second", "answer to second"]);
    assert_eq!(stored(root, &first), ["first", "answer to first"]);
    assert_eq!(stored(root, &second), ["second", "answer to second"]);
    panel.read_with(cx, |panel, _| {
        assert!(!panel.is_busy());
        assert!(panel.unread.contains(&first));
        assert!(panel.background.is_empty());
    });

    // Opening it shows the answer and marks it read.
    panel.update(cx, |panel, cx| panel.open_chat(&first, cx));
    assert_eq!(texts(&panel, cx), ["first", "answer to first"]);
    panel.read_with(cx, |panel, _| assert!(panel.unread.is_empty()));
}

#[gpui_kit::test]
fn a_running_chat_shown_again_is_the_one_in_memory_and_stop_cancels_only_it(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let gate = Arc::new(Gate::default());
    let (panel, cx) = panel(&gate, root, cx);

    let first = send(&panel, "first", cx);
    panel.update(cx, |panel, cx| panel.new_chat(cx));
    let second = send(&panel, "second", cx);
    cx.run_until_parked();

    // Back to the first while both wait: it still waits, the second too.
    panel.update(cx, |panel, cx| panel.open_chat(&first, cx));
    panel.read_with(cx, |panel, _| {
        assert!(panel.chat.is(&first) && panel.chat.run.is_some());
        assert!(panel.is_running(&second));
    });

    // Stop cancels the shown chat's answer only.
    panel.update(cx, |panel, cx| panel.stop(cx));
    cx.run_until_parked();
    assert!(!gate.waits("first"));
    assert!(gate.waits("second"));
    assert_eq!(texts(&panel, cx), ["first", "Stopped."]);

    gate.answer("second");
    cx.run_until_parked();
    assert_eq!(stored(root, &second), ["second", "answer to second"]);
    assert_eq!(texts(&panel, cx), ["first", "Stopped."]);
}

#[gpui_kit::test]
fn a_request_in_flight_holds_art_back_until_answered_or_stopped(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let gate = Arc::new(Gate::default());
    let (panel, cx) = panel(&gate, dir.path(), cx);
    let art = art_gate(&panel, cx);
    assert!(!art.is_held());

    send(&panel, "first", cx);
    cx.run_until_parked();
    assert!(art.is_held(), "no new art run while the agent answers");
    gate.answer("first");
    cx.run_until_parked();
    assert_eq!(texts(&panel, cx), ["first", "answer to first"]);
    assert!(!art.is_held(), "art goes on once the answer is in");

    send(&panel, "second", cx);
    cx.run_until_parked();
    assert!(art.is_held());
    panel.update(cx, |panel, cx| panel.stop(cx));
    cx.run_until_parked();
    assert!(!gate.waits("second"));
    assert!(!art.is_held(), "Stop lets art go on");
}

#[gpui_kit::test]
fn the_pending_clock_ticks_while_an_answer_waits_and_stops_after(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let gate = Arc::new(Gate::default());
    let (panel, cx) = panel(&gate, dir.path(), cx);
    let ticking = |panel: &Entity<AgentPanel>, cx: &mut VisualTestContext| {
        panel.read_with(cx, |panel, _| (panel._dots_task.is_some(), panel.dots))
    };
    assert!(!ticking(&panel, cx).0, "no ticker while idle");

    // Nothing streams in, yet the panel is drawn again every tick, the
    // status's clock with it.
    send(&panel, "first", cx);
    cx.run_until_parked();
    let (on, before) = ticking(&panel, cx);
    assert!(on);
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    let (_, after) = ticking(&panel, cx);
    assert!(after >= before + 4, "redrawn at least four times a second: {before} → {after}");

    gate.answer("first");
    cx.run_until_parked();
    assert!(!ticking(&panel, cx).0, "the ticker goes once nothing waits");
    send(&panel, "second", cx);
    cx.run_until_parked();
    assert!(ticking(&panel, cx).0);
    panel.update(cx, |panel, cx| panel.stop(cx));
    assert!(!ticking(&panel, cx).0, "and after Stop");
}

#[gpui_kit::test]
fn switching_sets_stops_every_answer(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let gate = Arc::new(Gate::default());
    let (panel, cx) = panel(&gate, dir.path(), cx);

    let first = send(&panel, "first", cx);
    panel.update(cx, |panel, cx| panel.new_chat(cx));
    send(&panel, "second", cx);
    cx.run_until_parked();
    let root = other.path().to_path_buf();
    panel.update(cx, |panel, cx| panel.set_project(root, cx));
    cx.run_until_parked();
    assert!(!gate.waits("first") && !gate.waits("second"));
    panel.read_with(cx, |panel, _| assert!(!panel.is_busy()));
    assert_eq!(stored(dir.path(), &first), ["first", "Stopped."]);
}

fn review_item(title: &str) -> ReviewItem {
    ReviewItem {
        kind: ReviewKind::Update,
        title: title.into(),
        file: format!("card/{title}.toml"),
        changes: vec![FieldChange { field: "power".into(), before: Some("2".into()), after: Some("3".into()) }],
        art: 0,
        actions: Vec::new(),
        status: ReviewStatus::Pending,
    }
}

#[gpui_kit::test]
fn bulk_review_buttons_head_and_end_a_list_of_several(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let gate = Arc::new(Gate::default());
    let (panel, cx) = panel(&gate, dir.path(), cx);
    let ix = panel.update(cx, |panel, cx| {
        let mut message = super::Message::new(Role::Agent, "Two changes");
        message.review = vec![review_item("a"), review_item("b")];
        panel.chat.messages.push(message);
        cx.notify();
        panel.chat.messages.len() - 1
    });
    cx.update(|window, cx| window.render_frame(cx));
    let top = cx.update(|window, _| window.find(("review-accept-all", ix)));
    let bottom = cx.update(|window, _| window.find(("review-accept-all-bottom", ix)));
    assert!(top.bounds().origin.y < bottom.bounds().origin.y);
    for id in ["review-reject-all", "review-reject-all-bottom"] {
        cx.update(|window, _| window.find((id, ix)));
    }

    // Reject all at the bottom decides both; the buttons go.
    cx.update(|window, cx| window.click(("review-reject-all-bottom", ix), cx));
    cx.update(|window, cx| window.render_frame(cx));
    panel.read_with(cx, |panel, _| {
        assert!(panel.chat.messages[ix].review.iter().all(|item| item.status == ReviewStatus::Rejected));
    });
    assert!(cx.update(|window, _| window.try_find(("review-accept-all-bottom", ix))).is_none());

    // With one pending, neither shows.
    panel.update(cx, |panel, cx| {
        panel.chat.messages[ix].review = vec![review_item("c")];
        cx.notify();
    });
    cx.update(|window, cx| window.render_frame(cx));
    assert!(cx.update(|window, _| window.try_find(("review-accept-all", ix))).is_none());
    assert!(cx.update(|window, _| window.try_find(("review-accept-all-bottom", ix))).is_none());
}

#[test]
fn a_message_copies_as_text_with_its_symbols_cards_diffs_and_chips() {
    let root = Path::new("/sets/demo");
    let mut message = super::Message::new(Role::Agent, "Make it cost **{2}{W}**:\n- flying");
    message.similar = vec![crate::agent::scryfall::RealCard {
        name: "Wind Drake".into(),
        mana_cost: "{2}{U}".into(),
        type_line: "Creature — Drake".into(),
        oracle_text: "Flying".into(),
        power: Some("2".into()),
        toughness: Some("2".into()),
        rarity: "common".into(),
        set_name: "Dominaria".into(),
        ..Default::default()
    }];
    let mut item = review_item("Serra Angel");
    item.changes.push(FieldChange {
        field: "mana_cost".into(),
        before: Some("{3}{W}{W}".into()),
        after: Some("{2}{W}".into()),
    });
    item.status = ReviewStatus::Accepted;
    message.review = vec![item];
    let mut applied = crate::agent::Applied::new("Updated", root.join("card/serra_angel.toml"));
    applied.changes = vec!["mana_cost: {3}{W}{W} → {2}{W}".into()];
    message.applied = vec![applied];
    assert_eq!(
        super::text::message_text(&message, Some(root)),
        "Make it cost **{2}{W}**:\n- flying\n\n\
         - Wind Drake {2}{U} — Creature — Drake · 2/2 · common · Dominaria\n  Flying\n\n\
         Update: Serra Angel (card/Serra Angel.toml) (accepted)\n  power: 2 → 3\n  mana_cost: {3}{W}{W} → {2}{W}\n\n\
         Updated card/serra_angel.toml\n  mana_cost: {3}{W}{W} → {2}{W}"
    );
}

#[gpui_kit::test]
fn dragging_over_messages_selects_them_and_copies_symbols_as_text(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let gate = Arc::new(Gate::default());
    let (panel, cx) = panel(&gate, dir.path(), cx);
    panel.update(cx, |panel, cx| {
        panel.chat.messages.push(super::Message::new(Role::User, "Make it {2}{W}"));
        cx.notify();
    });
    // The composer has the focus, as it usually does: ⌘C must still copy
    // what the mouse selected in the messages.
    panel.update_in(cx, |panel, window, cx| panel.focus(window, cx));
    cx.update(|window, cx| window.render_frame(cx));
    let bubble = cx.update(|window, _| window.find(("message-box", 1usize))).bounds();
    let y = bubble.center().y;
    let from = gpui_kit::point(bubble.right() - gpui_kit::px(3.), y);
    let to = gpui_kit::point(bubble.left() - gpui_kit::px(40.), y);
    cx.update(|window, cx| window.drag(from, to, cx));
    cx.update(|window, cx| window.render_frame(cx));
    let selected = cx.update(|window, cx| gpui_kit::base::TextSelection::selected_text(window, cx));
    assert_eq!(selected.trim(), "Make it {2}{W}");
    cx.update(|window, cx| window.press("secondary-c", cx));
    let copied = cx.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();
    assert_eq!(copied, "Make it {2}{W}");
}

#[gpui_kit::test]
fn the_composer_pastes_several_lines_and_cuts_and_selects_all(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let gate = Arc::new(Gate::default());
    let (panel, cx) = panel(&gate, dir.path(), cx);
    panel.update_in(cx, |panel, window, cx| panel.focus(window, cx));
    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("Two lines:\n{W} and {U}".into()));
    cx.update(|window, cx| window.press("secondary-v", cx));
    let value =
        |cx: &mut VisualTestContext| panel.read_with(cx, |panel, cx| panel.composer.read(cx).value().to_string());
    assert_eq!(value(cx), "Two lines:\n{W} and {U}");
    cx.update(|window, cx| window.press("secondary-a", cx));
    cx.update(|window, cx| window.press("secondary-x", cx));
    assert_eq!(value(cx), "");
    assert_eq!(cx.read_from_clipboard().and_then(|item| item.text()).as_deref(), Some("Two lines:\n{W} and {U}"));
}

#[gpui_kit::test]
fn the_stub_shows_the_set_up_banner_and_links_its_replies(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let gate = Arc::new(Gate::default());
    let (panel, cx) = panel(&gate, dir.path(), cx);
    assert!(!panel.read_with(cx, |panel, _| panel.shows_setup_banner()), "a real backend: no banner");
    cx.update(|window, cx| window.render_frame(cx));
    assert!(cx.update(|window, _| window.try_find("agent-setup-banner").is_none()));

    panel.update(cx, |panel, cx| panel.set_backend(Arc::new(crate::agent::stub::StubBackend), None, cx));
    assert!(panel.read_with(cx, |panel, _| panel.shows_setup_banner()));
    send(&panel, "hello", cx);
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    assert!(cx.update(|window, _| window.try_find("agent-setup-banner").is_some()));
    assert!(cx.update(|window, _| window.try_find(("agent-setup-reply", 2usize)).is_some()), "the stub's reply links");
}

/// `n` new cards named "Card <from>" on.
fn new_cards(from: usize, n: usize) -> Vec<crate::agent::AgentAction> {
    let card = |i| card::Card::named(format!("Card {i}"));
    (from..from + n)
        .map(|i| crate::agent::AgentAction::CreateCard { card: card(i), art: Vec::new(), folder: String::new() })
        .collect()
}

fn titles(panel: &Entity<AgentPanel>, ix: usize, cx: &mut VisualTestContext) -> Vec<String> {
    panel.read_with(cx, |panel, _| panel.chat.messages[ix].review.iter().map(|item| item.title.clone()).collect())
}

/// A reply making `n` cards from "Card <from>", with `remaining` left.
fn round_reply(text: &str, from: usize, n: usize, remaining: Option<u32>) -> AgentReply {
    AgentReply {
        text: text.into(),
        actions: new_cards(from, n),
        remaining,
        more: remaining.map(|left| format!("{left} more cards from the notes: Card {} on", from + n)),
        ..Default::default()
    }
}

#[gpui_kit::test]
fn an_answer_with_something_left_gets_rounds_until_nothing_is(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("card")).unwrap();
    let script = Arc::new(Script::default());
    script.replies.lock().unwrap().extend([
        round_reply("The first twelve.", 1, 12, Some(18)),
        round_reply("Twelve more.", 13, 12, Some(6)),
        round_reply("The last six.", 25, 6, None),
    ]);
    let (panel, cx) = panel_with(script.clone(), root, cx);
    let notes: String = (1..=30).map(|i| format!("{i}. Card {i}: {}\n", "a long design note ".repeat(5))).collect();
    let request = format!("Add all these cards:\n{notes}");

    let id = send(&panel, &request, cx);
    cx.run_until_parked();
    let got = script.got.lock().unwrap().clone();
    assert_eq!(got.len(), 3, "the request and two rounds");
    // One answer, all rounds in it: one review list of 30.
    assert_eq!(texts(&panel, cx), [request.clone(), "The first twelve.\n\nTwelve more.\n\nThe last six.".into()]);
    assert_eq!(titles(&panel, 2, cx), (1..=30).map(|i| format!("Card {i}")).collect::<Vec<_>>());
    // Each round sends the whole request, what is left and what was made.
    let round = &got[2];
    assert!(round.starts_with(crate::agent::prompt::FOLLOW_UP_REQUEST), "{round}");
    assert!(round.contains("What is left, as your last answer said: 6 more cards from the notes: Card 25 on (6 left)"));
    assert!(round.contains("Made for it so far (24):"), "{round}");
    assert!(round.contains("- Card 24 (card/card_24.toml): new card, waiting for review"), "{round}");
    assert!(round.ends_with(&format!("The user's request, in full:\n{}\n", request.trim())), "{round}");
    // The rounds' messages aren't in the chat, nor on disk.
    let stored = threads::load(root, &id).unwrap();
    assert_eq!(stored.messages.len(), 2);
    assert_eq!(stored.messages[1].review.len(), 30);
}

#[gpui_kit::test]
fn rounds_stop_at_the_limit_or_when_one_makes_nothing(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let script = Arc::new(Script::default());
    script.replies.lock().unwrap().extend((0..8).map(|i| round_reply("One more.", i + 1, 1, Some(50))));
    let (panel, cx) = panel_with(script.clone(), dir.path(), cx);
    send(&panel, "Add 58 cards", cx);
    cx.run_until_parked();
    assert_eq!(script.got.lock().unwrap().len(), super::rounds::MAX_ROUNDS as usize);
    assert_eq!(titles(&panel, 2, cx).len(), 5);
    let last = texts(&panel, cx).pop().unwrap();
    assert_eq!(
        last,
        "Stopped after 5 rounds; still left: 50 more cards from the notes: Card 6 on. Say “go on” to make the rest."
    );

    // A round that makes nothing ends them too.
    let script = Arc::new(Script::default());
    script.replies.lock().unwrap().extend([
        round_reply("Two.", 1, 2, Some(3)),
        AgentReply { text: "Hmm.".into(), remaining: Some(3), ..Default::default() },
    ]);
    panel.update(cx, |panel, cx| panel.set_backend(script.clone(), None, cx));
    panel.update(cx, |panel, cx| panel.new_chat(cx));
    send(&panel, "Add 5 cards", cx);
    cx.run_until_parked();
    assert_eq!(script.got.lock().unwrap().len(), 2);
    assert!(texts(&panel, cx).last().unwrap().starts_with("The last round made nothing; still left: 3 more."));
}

/// Answers the first message at once with `first`, and holds the rest
/// until the test drops it.
struct Held {
    first: Mutex<Option<AgentReply>>,
    got: Mutex<Vec<String>>,
    waiting: Mutex<Vec<oneshot::Sender<()>>>,
}

impl AgentBackend for Held {
    fn name(&self) -> &str {
        "held"
    }

    fn reply(&self, request: AgentRequest) -> BoxFuture<'static, anyhow::Result<AgentReply>> {
        self.got.lock().unwrap().push(request.message);
        let first = self.first.lock().unwrap().take();
        let (sender, receiver) = oneshot::channel();
        self.waiting.lock().unwrap().push(sender);
        async move {
            match first {
                Some(reply) => Ok(reply),
                None => {
                    receiver.await?;
                    Ok(AgentReply::text("late"))
                }
            }
        }
        .boxed()
    }
}

#[gpui_kit::test]
fn a_round_shows_its_status_and_stop_ends_the_rounds(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let held = Arc::new(Held {
        first: Mutex::new(Some(round_reply("Twelve.", 1, 12, Some(18)))),
        got: Mutex::default(),
        waiting: Mutex::default(),
    });
    let (panel, cx) = panel_with(held.clone(), dir.path(), cx);
    send(&panel, "Add 30 cards", cx);
    cx.run_until_parked();
    assert_eq!(held.got.lock().unwrap().len(), 2, "round 2 is on its way");
    panel.read_with(cx, |panel, _| {
        let run = panel.chat.run.as_ref().expect("round 2 runs");
        assert_eq!(run.round.as_deref(), Some("Round 2/5 · 12 cards so far"));
    });
    cx.update(|window, cx| window.render_frame(cx));
    panel.update(cx, |panel, cx| panel.stop(cx));
    cx.run_until_parked();
    assert_eq!(held.got.lock().unwrap().len(), 2, "no round after Stop");
    assert_eq!(texts(&panel, cx), ["Add 30 cards", "Twelve.", "Stopped."]);
    assert_eq!(titles(&panel, 2, cx).len(), 12, "round 1's cards stay for review");
}

#[gpui_kit::test]
fn accept_all_writes_a_long_list_a_batch_at_a_time(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("card")).unwrap();
    let script = Arc::new(Script::default());
    // 30 cards in one answer: well over the old cap of 12, all in the list.
    script.replies.lock().unwrap().push_back(round_reply("Thirty.", 1, 30, None));
    let (panel, cx) = panel_with(script.clone(), root, cx);
    send(&panel, "Add 30 cards", cx);
    cx.run_until_parked();
    assert_eq!(titles(&panel, 2, cx).len(), 30);
    assert_eq!(texts(&panel, cx), ["Add 30 cards", "Thirty."], "no note about a cap");

    panel.update_in(cx, |panel, window, cx| panel.accept(2, None, window, cx));
    let status = |panel: &Entity<AgentPanel>, cx: &mut VisualTestContext| {
        panel.read_with(cx, |panel, _| {
            let accepted = panel.chat.messages[2].review.iter().filter(|item| !item.is_pending()).count();
            (accepted, panel.applying_label(2))
        })
    };
    // The first batch at once; the list says how far it is.
    assert_eq!(status(&panel, cx), (12, Some("Applying 12 of 30…".into())));
    cx.run_until_parked();
    assert_eq!(status(&panel, cx), (30, None));
}

#[gpui_kit::test]
fn no_continue_is_left_in_the_panel(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let script = Arc::new(Script::default());
    script.replies.lock().unwrap().push_back(AgentReply { text: "Two.".into(), ..Default::default() });
    let (panel, cx) = panel_with(script.clone(), dir.path(), cx);
    send(&panel, "Add 2 cards", cx);
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    for ix in 0..4usize {
        assert!(cx.update(|window, _| window.try_find(("agent-continue", ix))).is_none());
    }
    // Nor in the code: no button, no state, no prompt.
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/agent");
    let button = ["agent-", "continue"].concat();
    let prompt = ["continue", "_request"].concat();
    for file in ["panel/mod.rs", "panel/run.rs", "panel/chats.rs", "panel/text.rs", "prompt.rs", "threads.rs"] {
        let text = std::fs::read_to_string(dir.join(file)).unwrap();
        assert!(!text.contains(&button) && !text.contains(&prompt) && !text.contains("Continue ▸"), "{file}");
    }
    assert!(!dir.join("panel/more.rs").exists());
}

#[gpui_kit::test]
fn each_chat_remembers_its_model_and_the_header_shows_it(cx: &mut TestAppContext) {
    use crate::agent::models::{Choice, Engine};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let script = Arc::new(Script::default());
    let (panel, cx) = panel_with(script.clone(), root, cx);
    // Without a choice (a test's backend), the header names the backend.
    panel.read_with(cx, |panel, _| assert_eq!(panel.model_label(), "script"));
    panel.update(cx, |panel, cx| panel.set_backend(script.clone(), Some(Choice::new(Engine::Codex, "")), cx));
    panel.read_with(cx, |panel, _| assert!(panel.model_label().starts_with("Codex · ")));

    // A chat with a message picks Claude: saved with it.
    let first = send(&panel, "hello", cx);
    cx.run_until_parked();
    panel.update(cx, |panel, cx| panel.pick_model(Choice::new(Engine::Claude, "opus"), cx));
    panel.read_with(cx, |panel, _| assert_eq!(panel.model_label(), "Claude · opus"));
    assert_eq!(threads::load(root, &first).unwrap().agent.as_deref(), Some("claude:opus"));

    // A new chat starts with the default, now the last pick; another pick
    // there leaves the first chat's alone.
    panel.update(cx, |panel, cx| panel.new_chat(cx));
    panel.read_with(cx, |panel, _| {
        assert_eq!(panel.chat.choice, None);
        assert_eq!(panel.model_label(), "Claude · opus");
    });
    panel.update(cx, |panel, cx| panel.pick_model(Choice::new(Engine::Codex, "gpt-6.2-sol"), cx));
    panel.update(cx, |panel, cx| panel.open_chat(&first, cx));
    panel.read_with(cx, |panel, _| {
        assert_eq!(panel.chat.choice, Some(Choice::new(Engine::Claude, "opus")));
        assert_eq!(panel.model_label(), "Claude · opus");
    });
    // The header's button is drawn.
    cx.update(|window, cx| window.render_frame(cx));
    cx.update(|window, _| window.find("agent-model"));
}

#[gpui_kit::test]
fn at_opens_a_picker_that_inserts_a_file_sent_with_the_message(cx: &mut TestAppContext) {
    use crate::agent::refs::Body;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::create_dir_all(root.join("lore")).unwrap();
    std::fs::write(root.join("card/serra_angel.toml"), "name = \"Serra Angel\"\npower = \"4\"\n").unwrap();
    std::fs::write(root.join("card/shivan_dragon.toml"), "name = \"Shivan Dragon\"\n").unwrap();
    std::fs::write(root.join("lore/world.md"), "# The World\n").unwrap();
    let script = Arc::new(Script::default());
    let (panel, cx) = panel_with(script.clone(), root, cx);
    panel.update_in(cx, |panel, window, cx| panel.focus(window, cx));

    // A part of a card's name after @ lists it first.
    cx.simulate_input("make @shi");
    let rows = |panel: &Entity<AgentPanel>, cx: &mut VisualTestContext| {
        panel.read_with(cx, |panel, _| {
            let mention = panel.mention.as_ref()?;
            let candidates = panel.candidates.as_ref()?;
            Some((mention.rows.iter().map(|&ix| candidates[ix].rel.clone()).collect::<Vec<_>>(), mention.selected))
        })
    };
    let (found, selected) = rows(&panel, cx).expect("the picker shows");
    assert_eq!((found[0].as_str(), selected), ("card/shivan_dragon.toml", 0));
    cx.update(|window, cx| window.render_frame(cx));
    cx.update(|window, _| window.find("agent-mention"));

    // Escape closes it; typing on opens it again.
    cx.simulate_keystrokes("escape");
    assert!(rows(&panel, cx).is_none());
    cx.simulate_input("v");
    assert_eq!(rows(&panel, cx).unwrap().0[0], "card/shivan_dragon.toml");

    // ↓/↑ choose without moving the composer's cursor; Enter inserts.
    let text = |panel: &Entity<AgentPanel>, cx: &mut VisualTestContext| {
        panel.read_with(cx, |panel, cx| panel.composer.read(cx).value().to_string())
    };
    panel.update_in(cx, |panel, window, cx| {
        panel.composer.update(cx, |composer, cx| {
            composer.set_value("make @", window, cx);
            composer.set_selected_range(6..6, cx);
        });
    });
    panel.update(cx, |panel, cx| panel.update_mention(cx));
    // A bare @ lists every file: cards first.
    let (found, _) = rows(&panel, cx).unwrap();
    assert_eq!(found, ["card/serra_angel.toml", "card/shivan_dragon.toml", "lore/world.md"]);
    cx.simulate_keystrokes("down");
    cx.simulate_keystrokes("down");
    assert_eq!(rows(&panel, cx).unwrap().1, 2);
    cx.simulate_keystrokes("up");
    assert_eq!(rows(&panel, cx).unwrap().1, 1);
    assert_eq!(text(&panel, cx), "make @", "the keys were the picker's");
    cx.simulate_input("ser");
    let (found, selected) = rows(&panel, cx).unwrap();
    assert_eq!((found[0].as_str(), selected), ("card/serra_angel.toml", 0), "a new query starts at the top");
    cx.simulate_keystrokes("enter");
    assert!(rows(&panel, cx).is_none());
    assert_eq!(text(&panel, cx), "make @card/serra_angel.toml ");
    panel.read_with(cx, |panel, cx| {
        let tokens = panel.composer.read(cx).tokens().to_vec();
        assert_eq!(tokens.len(), 1);
        assert_eq!(tokens[0].token().id().as_ref(), "card/serra_angel.toml");
        assert_eq!(tokens[0].range(), 5.."make @card/serra_angel.toml".len());
    });
    assert!(script.got.lock().unwrap().is_empty(), "Enter inserted, it didn't send");

    // A path typed out whole counts too (the picker closed with Escape);
    // Enter now sends.
    cx.simulate_input("a variant, see @lore/world.md");
    assert!(rows(&panel, cx).is_some(), "the picker follows the path typed");
    cx.simulate_keystrokes("escape");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let got = script.got.lock().unwrap().clone();
    assert_eq!(got, ["make @card/serra_angel.toml a variant, see @lore/world.md"]);
    let attached = script.references.lock().unwrap()[0].clone();
    let rels: Vec<&str> = attached.iter().map(|a| a.rel.as_str()).collect();
    assert_eq!(rels, ["card/serra_angel.toml", "lore/world.md"]);
    assert_eq!(attached[0].body, Body::Text { text: "name = \"Serra Angel\"\npower = \"4\"\n".into(), cut_from: None });
    // The message shows them as chips, and keeps them on disk.
    panel.read_with(cx, |panel, _| {
        assert_eq!(panel.chat.messages[1].references, ["card/serra_angel.toml", "lore/world.md"]);
    });
    cx.update(|window, cx| window.render_frame(cx));
    cx.update(|window, _| window.find(("reference", 100usize)));
    let id = panel.read_with(cx, |panel, _| panel.chat.id.clone().unwrap());
    assert_eq!(threads::load(root, &id).unwrap().messages[0].references, ["card/serra_angel.toml", "lore/world.md"]);
}

/// A reply making cards `names`, each numbered `number` as a model might.
fn numbered_reply(names: &[&str], number: &str, remaining: Option<u32>) -> AgentReply {
    let actions = names
        .iter()
        .map(|name| {
            let mut card = card::Card::named(*name);
            card.collector_number = Some(number.into());
            crate::agent::AgentAction::CreateCard { card, art: Vec::new(), folder: String::new() }
        })
        .collect();
    AgentReply {
        text: "Cards.".into(),
        actions,
        remaining,
        more: remaining.map(|left| format!("{left} more")),
        ..Default::default()
    }
}

/// The collector number and folder of each new card waiting in `chat`'s messages.
fn waiting_numbers(panel: &Entity<AgentPanel>, cx: &mut VisualTestContext) -> Vec<(String, String)> {
    panel.read_with(cx, |panel, _| {
        let chats = std::iter::once(&panel.chat).chain(&panel.background);
        chats
            .flat_map(|chat| &chat.messages)
            .flat_map(|message| &message.review)
            .flat_map(|item| &item.actions)
            .filter_map(|action| match action {
                crate::agent::review::ReviewAction::Create { toml, folder } => {
                    Some((card::Card::from_toml(toml).ok()?.collector_number?, folder.clone()))
                }
                _ => None,
            })
            .collect()
    })
}

#[gpui_kit::test]
fn cards_waiting_for_review_in_every_round_and_chat_get_their_own_numbers(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("card")).unwrap();
    std::fs::write(root.join("card/old.toml"), "name = \"Old\"\ncollector_number = \"035\"\n").unwrap();
    let script = Arc::new(Script::default());
    // Every answer numbers its cards after the set's highest: 036.
    script.replies.lock().unwrap().extend([
        numbered_reply(&["A", "B"], "036", Some(1)),
        numbered_reply(&["C"], "036", None),
        numbered_reply(&["D"], "036", None),
    ]);
    let (panel, cx) = panel_with(script.clone(), root, cx);
    send(&panel, "Add three cards", cx);
    cx.run_until_parked();
    let numbers = |cx: &mut VisualTestContext| -> Vec<String> {
        waiting_numbers(&panel, cx).into_iter().map(|(number, _)| number).collect()
    };
    assert_eq!(numbers(cx), ["036", "037", "038"], "a later round counts the first's");
    // Another chat counts the first chat's, saved with it.
    panel.update(cx, |panel, cx| panel.new_chat(cx));
    send(&panel, "One more", cx);
    cx.run_until_parked();
    assert_eq!(numbers(cx), ["039"]);
}

#[gpui_kit::test]
fn new_cards_go_in_the_card_subfolder_the_request_names(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("card/red")).unwrap();
    let script = Arc::new(Script::default());
    script.replies.lock().unwrap().extend([
        numbered_reply(&["Goblin"], "001", Some(1)),
        numbered_reply(&["Goblin Chief"], "002", None),
        numbered_reply(&["Angel"], "003", None),
    ]);
    let (panel, cx) = panel_with(script.clone(), root, cx);
    send(&panel, "Two goblins for @card/red/", cx);
    cx.run_until_parked();
    let folders: Vec<String> = waiting_numbers(&panel, cx).into_iter().map(|(_, folder)| folder).collect();
    assert_eq!(folders, ["red", "red"], "the round's cards go there too");
    panel.update(cx, |panel, cx| panel.new_chat(cx));
    send(&panel, "An angel", cx);
    cx.run_until_parked();
    assert_eq!(waiting_numbers(&panel, cx), [("003".to_string(), String::new())]);
}
