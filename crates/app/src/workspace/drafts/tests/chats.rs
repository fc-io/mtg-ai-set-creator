//! A new Play window restores tabs, not the last conversation.
use super::*;
use crate::agent::threads::{self, StoredChat, StoredMessage};

#[gpui_kit::test]
fn reopening_either_mode_starts_fresh_without_forgetting_its_history(cx: &mut TestAppContext) {
    let _library = library();
    let dir = set_folder("name = 'Test'\n", &[]);
    let (editor, cx) = open_on(dir.path(), cx);
    cx.update(|_, cx| crate::workspace::bind_keys(cx));
    for (mode, greeting) in
        [(Mode::Limited, crate::agent::limited::GREETING), (Mode::Constructed, crate::agent::play::GREETING)]
    {
        let show = |cx: &mut VisualTestContext| {
            editor.update_in(cx, |ws, window, cx| ws.open_drafts_in(mode, window, cx));
            cx.run_until_parked();
            cx.update(|_, cx| {
                let (handle, play) = play_mode(cx).unwrap();
                assert_eq!(play.read(cx).mode(), mode);
                (handle, play.read(cx).shown().clone())
            })
        };
        let (handle, view) = show(cx);
        let root = view.read_with(cx, |ws, cx| ws.root(cx));
        let saved = StoredChat {
            id: threads::new_id(&root),
            title: "Earlier game".into(),
            messages: vec![StoredMessage { role: "agent".into(), text: "Old answer".into(), ..Default::default() }],
            ..Default::default()
        };
        threads::save(&root, &saved).unwrap();
        drop(view);
        let mut sim = VisualTestContext::from_window(handle, cx);
        sim.update(|window, cx| window.render_frame(cx));
        sim.simulate_keystrokes("secondary-w");
        cx.run_until_parked();
        assert!(play_window(cx).is_none());
        let (next, reopened) = show(cx);
        assert_ne!(handle, next);
        assert_eq!(reopened.read_with(cx, |ws, cx| ws.agent.read(cx).said()), [greeting]);
        assert_eq!(threads::list(&root).len(), 1);
        assert_eq!(threads::load(&root, &saved.id).unwrap(), saved);
        next.update(cx, |_, window, _| window.remove_window()).unwrap();
        cx.run_until_parked();
    }
}
