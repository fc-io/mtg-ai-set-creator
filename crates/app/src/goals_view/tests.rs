use super::GoalsView;
use card::targets_edit::GoalEdit;
use gpui_kit::{AppContext as _, TestAppContext};

#[gpui_kit::test]
fn a_goal_changed_is_the_files_text_with_that_line_changed(cx: &mut TestAppContext) {
    let text = format!("{}preset = \"zendikar\"\n\n# Few lands.\n[types]\nland = 4\n", card::goals::HEADER);
    let view = cx.new(|_| GoalsView::new("Test".into(), &text));
    let written = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    let sink = written.clone();
    cx.update(|cx| {
        cx.subscribe(&view, move |_, event: &super::GoalsEvent, _| match event {
            super::GoalsEvent::Write(text) => sink.borrow_mut().push(text.clone()),
        })
        .detach()
    });
    assert_eq!(view.read_with(cx, |view, _| view.resolved().size), 229);
    view.update(cx, |view, cx| view.edit_goal(GoalEdit::Rarity(3, 2), cx));
    let out = written.borrow().last().cloned().expect("a write");
    assert!(out.starts_with(card::goals::HEADER), "the comments stay: {out}");
    assert!(out.contains("# Few lands.\n[types]\nland = 4"), "{out}");
    assert!(out.contains("rarities = { mythic = 2 }"), "{out}");
    assert_eq!(view.read_with(cx, |view, _| view.resolved().rarities[3]), 2);
    // Reset All to Base: the base's own numbers again.
    view.update(cx, |view, cx| view.edit_goal(GoalEdit::Preset("zendikar".into()), cx));
    let out = written.borrow().last().cloned().unwrap();
    assert!(!out.contains("rarities") && !out.contains("[types]"), "{out}");
    // Text that doesn't parse keeps the last goals and writes nothing.
    let count = written.borrow().len();
    view.update(cx, |view, cx| {
        view.set_text("preset = [");
        view.edit_goal(GoalEdit::Size(60), cx);
    });
    assert!(view.read_with(cx, |view, _| view.error().is_some()));
    assert_eq!(written.borrow().len(), count);
    assert_eq!(view.read_with(cx, |view, _| view.resolved().size), 229);
}
