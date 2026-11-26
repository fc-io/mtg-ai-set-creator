//! The panel in a headless window, with a backend that answers only when
//! the test says so.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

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
}

impl AgentBackend for Script {
    fn name(&self) -> &str {
        "script"
    }

    fn reply(&self, request: AgentRequest) -> BoxFuture<'static, anyhow::Result<AgentReply>> {
        self.got.lock().unwrap().push(request.message);
        let reply = self.replies.lock().unwrap().pop_front().unwrap_or_else(|| AgentReply::text("Nothing more."));
        async move { Ok(reply) }.boxed()
    }
}

/// The panel in a window under gpui-kit's root, as the app has it (the
/// root holds the text selection and ⌘C).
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
    panel.update(cx, |panel, cx| panel.set_project(root, cx));
    (panel, cx)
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

    panel.update(cx, |panel, cx| panel.set_backend(Arc::new(crate::agent::stub::StubBackend), cx));
    assert!(panel.read_with(cx, |panel, _| panel.shows_setup_banner()));
    send(&panel, "hello", cx);
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    assert!(cx.update(|window, _| window.try_find("agent-setup-banner").is_some()));
    assert!(cx.update(|window, _| window.try_find(("agent-setup-reply", 2usize)).is_some()), "the stub's reply links");
}

/// `n` new cards named "Card <from>" on.
fn new_cards(from: usize, n: usize) -> Vec<crate::agent::AgentAction> {
    let card = |i| card::Card::named(&format!("Card {i}"));
    (from..from + n).map(|i| crate::agent::AgentAction::CreateCard { card: card(i), art: Vec::new() }).collect()
}

fn titles(panel: &Entity<AgentPanel>, ix: usize, cx: &mut VisualTestContext) -> Vec<String> {
    panel.read_with(cx, |panel, _| panel.chat.messages[ix].review.iter().map(|item| item.title.clone()).collect())
}

fn click_continue(ix: usize, cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.render_frame(cx));
    cx.update(|window, cx| window.click(("agent-continue", ix), cx));
    cx.run_until_parked();
}

fn has_continue(ix: usize, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| window.render_frame(cx));
    cx.update(|window, _| window.try_find(("agent-continue", ix))).is_some()
}

#[gpui_kit::test]
fn continue_brings_the_overflow_then_asks_for_what_is_left_until_nothing_is(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("card")).unwrap();
    let script = Arc::new(Script::default());
    // The first answer asks for 15 cards (3 over the cap) and says 6 are left.
    let mut first = AgentReply { text: "The first cards.".into(), actions: new_cards(1, 15), ..Default::default() };
    crate::agent::actions::hold_overflow(&mut first);
    first.more = Some("6 more cards from the notes: Card 16 to Card 21".into());
    let last = AgentReply { text: "The last six.".into(), actions: new_cards(16, 6), ..Default::default() };
    script.replies.lock().unwrap().extend([first, last]);
    let (panel, cx) = panel_with(script.clone(), root, cx);
    let notes: String = (1..=21).map(|i| format!("{i}. Card {i}: {}\n", "a long design note ".repeat(5))).collect();
    let request = format!("Add all these cards:\n{notes}");

    let id = send(&panel, &request, cx);
    cx.run_until_parked();
    // [greeting, request, answer, the cap's note]
    assert_eq!(titles(&panel, 2, cx).len(), 12);
    assert_eq!(
        texts(&panel, cx)[2],
        "The agent asked for more than 12 card changes in one reply; the other 3 wait for Continue"
    );
    assert!(has_continue(2, cx));

    // The overflow comes without asking the model again.
    click_continue(2, cx);
    assert_eq!(script.got.lock().unwrap().len(), 1);
    assert_eq!(texts(&panel, cx)[3..], ["Continue", "The next batch of my answer above: 3 cards."]);
    assert_eq!(titles(&panel, 5, cx), ["Card 13", "Card 14", "Card 15"]);
    assert!(!has_continue(2, cx) && has_continue(5, cx));

    // It is all on disk: after a restart Continue is still there.
    panel.update(cx, |panel, cx| panel.new_chat(cx));
    panel.update(cx, |panel, cx| panel.open_chat(&id, cx));
    assert!(!has_continue(2, cx) && has_continue(5, cx));

    // Then the model, with the whole request, the note and what was made.
    click_continue(5, cx);
    let got = script.got.lock().unwrap().clone();
    let [_, sent] = got.as_slice() else { panic!("{got:?}") };
    assert!(sent.starts_with(crate::agent::prompt::CONTINUE_REQUEST), "{sent}");
    assert!(sent.contains("What is left, as your last answer said: 6 more cards from the notes: Card 16 to Card 21"));
    assert!(sent.contains("- Card 1 (card/card_1.toml): new card, waiting for review"), "{sent}");
    assert!(sent.contains("- Card 15 (card/card_15.toml): new card, waiting for review"), "{sent}");
    assert!(sent.ends_with(&format!("The user's request, in full:\n{}\n", request.trim())), "{sent}");
    assert_eq!(texts(&panel, cx)[5..], ["Continue", "The last six."]);
    assert_eq!(titles(&panel, 7, cx).len(), 6);
    // Nothing is left: no Continue anywhere, now or after a restart.
    assert!((0..8).all(|ix| !has_continue(ix, cx)));
    let stored = threads::load(root, &id).unwrap();
    assert_eq!(stored.messages.iter().filter(|m| m.continuing).count(), 2);
    assert!(stored.messages.iter().filter_map(|m| m.rest.as_ref()).all(|rest| rest.continued));
}

#[gpui_kit::test]
fn a_message_the_user_writes_ends_continue(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let script = Arc::new(Script::default());
    let first = AgentReply { text: "Twelve.".into(), more: Some("9 more cards".into()), ..Default::default() };
    script.replies.lock().unwrap().push_back(first);
    let (panel, cx) = panel_with(script.clone(), dir.path(), cx);
    send(&panel, "Add 21 cards", cx);
    cx.run_until_parked();
    assert!(has_continue(2, cx));
    send(&panel, "Make them all blue instead", cx);
    cx.run_until_parked();
    assert!(!has_continue(2, cx));
    // The note stays, muted, so what was left isn't lost from sight.
    cx.update(|window, _| window.find(("agent-rest", 2usize)));
    assert_eq!(texts(&panel, cx), ["Add 21 cards", "Twelve.", "Make them all blue instead", "Nothing more."]);
}
