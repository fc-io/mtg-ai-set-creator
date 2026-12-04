//! The AI on the Resolve page: offered only with an AI connected, and
//! Merge All asks about the right files, two at a time, until cancelled,
//! leaving every answer for review.

use std::sync::{Arc, Mutex};

use futures::channel::oneshot;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext};
use sync::conflict::{FileConflict, Kind, MergeState, Resolution};

use super::{Ai, FileView, ResolveView};

/// The merges asked for: each file's path and where its answer goes.
type Asked = Arc<Mutex<Vec<(String, oneshot::Sender<anyhow::Result<String>>)>>>;

fn file(path: &str, kind: Kind, mine: bool, resolution: Option<Resolution>) -> (FileConflict, FileView) {
    let conflict = FileConflict {
        path: path.into(),
        base: None,
        mine: None,
        theirs: None,
        kind,
        who: "Anna".into(),
        fields: Default::default(),
        resolution,
    };
    let text = |text: &str| matches!(kind, Kind::Fields | Kind::Text).then(|| text.to_string());
    let view = FileView {
        path: path.into(),
        description: path.into(),
        kind,
        who: "Anna".into(),
        base: None,
        mine: text("name = \"Mine\"\n").filter(|_| mine),
        theirs: text("name = \"Theirs\"\n"),
        merge: None,
        images: (None, None),
        ai: Ai::Idle,
    };
    (conflict, view)
}

/// The page in a window, with the AI named `backend` and seven files:
/// four the AI can merge (0, 4, 5, 6), an image, a deletion and one settled.
fn page<'a>(backend: &str, cx: &'a mut TestAppContext) -> (Entity<ResolveView>, Asked, &'a mut VisualTestContext) {
    let backend = backend.to_string();
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        cx.set_global(crate::agent::AgentBackendName(backend.into()));
    });
    let dir = tempfile::tempdir().unwrap();
    let asked: Asked = Arc::default();
    let mut view = None;
    let window = cx.add_window(|window, cx| {
        let resolve = cx.new(|cx| {
            let mut page = ResolveView::new(dir.path().to_path_buf(), cx);
            let (files, views) = [
                file("card/a.toml", Kind::Text, true, None),
                file("art/a.png", Kind::Binary, true, None),
                file("card/b.toml", Kind::DeletedByMe, false, None),
                file("card/c.toml", Kind::Text, true, Some(Resolution::Mine)),
                file("card/d.toml", Kind::Text, true, None),
                file("card/e.toml", Kind::Fields, true, None),
                file("set.toml", Kind::Text, true, None),
            ]
            .into_iter()
            .unzip();
            page.state = Some(MergeState { their_name: "Anna".into(), files, ..Default::default() });
            page.files = views;
            let asked = asked.clone();
            page.merger = Arc::new(move |input| {
                let (send, answer) = oneshot::channel();
                asked.lock().unwrap().push((input.path, send));
                Box::pin(async move { answer.await? })
            });
            page
        });
        view = Some(resolve.clone());
        gpui_kit::base::Root::new(resolve, window, cx)
    });
    let cx = VisualTestContext::from_window(window.into(), cx).into_mut();
    cx.run_until_parked();
    (view.unwrap(), asked, cx)
}

fn shown(cx: &mut VisualTestContext, id: impl Into<gpui_kit::ElementId>) -> bool {
    let id = id.into();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.try_find(id).is_some()
    })
}

fn asked(asked: &Asked) -> Vec<String> {
    asked.lock().unwrap().iter().map(|(path, _)| path.clone()).collect()
}

fn answer(asked: &Asked, path: &str, result: anyhow::Result<String>) {
    let mut asked = asked.lock().unwrap();
    let at = asked.iter().position(|(asked, _)| asked == path).unwrap();
    asked.remove(at).1.send(result).ok();
}

#[gpui_kit::test]
fn no_ai_buttons_with_the_stub(cx: &mut TestAppContext) {
    let (view, _, cx) = page(crate::agent::stub::NAME, cx);
    assert!(view.read_with(cx, |view, cx| !ResolveView::ai_on(cx) && !view.shows_merge_all(cx)));
    assert!(shown(cx, ("resolve-mine", 0usize)));
    assert!(!shown(cx, ("resolve-ai", 0usize)));
    assert!(!shown(cx, "resolve-ai-all"));
}

#[gpui_kit::test]
fn ai_buttons_with_a_connected_ai(cx: &mut TestAppContext) {
    let (_, _, cx) = page("Claude CLI · sonnet", cx);
    assert!(shown(cx, ("resolve-ai", 0usize)));
    assert!(shown(cx, ("resolve-ai", 5usize)));
    assert!(shown(cx, "resolve-ai-all"));
    // Not for an image, a deletion or a file the AI can't read.
    assert!(!shown(cx, ("resolve-ai", 1usize)));
    assert!(!shown(cx, ("resolve-ai", 2usize)));
}

#[gpui_kit::test]
fn merge_all_asks_two_at_a_time_and_leaves_the_answers_to_review(cx: &mut TestAppContext) {
    let (view, merges, cx) = page("Codex CLI · default", cx);
    assert_eq!(view.read_with(cx, |view, _| view.merge_all_queue()), vec![0, 4, 5, 6]);
    view.update_in(cx, |view, window, cx| view.merge_all(window, cx));
    cx.run_until_parked();
    assert_eq!(asked(&merges), ["card/a.toml", "card/d.toml"]);
    assert!(shown(cx, "resolve-ai-all-cancel"));

    answer(&merges, "card/a.toml", Ok("name = \"Merged\"\n".into()));
    cx.run_until_parked();
    assert_eq!(asked(&merges), ["card/d.toml", "card/e.toml"]);
    // A failure shows on its file; the rest go on.
    answer(&merges, "card/d.toml", Err(anyhow::anyhow!("no answer")));
    cx.run_until_parked();
    assert_eq!(asked(&merges), ["card/e.toml", "set.toml"]);

    view.update(cx, |view, cx| view.cancel_merge_all(cx));
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert!(view.merge_all.is_none());
        assert!(matches!(view.files[0].ai, Ai::Preview(_)));
        assert!(matches!(view.files[4].ai, Ai::Failed(_)));
        assert!(matches!(view.files[5].ai, Ai::Idle) && matches!(view.files[6].ai, Ai::Idle));
        // Nothing accepted: only the file settled before is.
        assert_eq!(view.settled(), 1);
        // Asking again skips the one waiting for review.
        assert_eq!(view.merge_all_queue(), vec![4, 5, 6]);
    });
    assert!(shown(cx, ("resolve-ai-accept", 0usize)));
    assert!(!shown(cx, "resolve-ai-all-cancel"));
}
