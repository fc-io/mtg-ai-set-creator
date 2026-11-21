//! The whole set's History tab ([`crate::history_timeline`]): opening it,
//! loading its commits in the background (again after each commit), and
//! opening a file at a version from it.

use gpui_kit::*;

use super::*;
use crate::history_timeline::{HistoryTimeline, TimelineEvent};

actions!(workspace, [OpenHistory]);

impl Workspace {
    /// Shows the History tab, opening it if it isn't open.
    pub(super) fn open_timeline(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ix) = self.tabs.iter().position(|tab| matches!(tab, TabItem::Timeline(_))) {
            self.activate(ix, window, cx);
            self.load_timeline(cx);
            return;
        }
        let root = self.root(cx);
        let view = cx.new(|_| HistoryTimeline::new(&root));
        self._subscriptions.push(cx.subscribe_in(
            &view,
            window,
            |this, _, event: &TimelineEvent, window, cx| match event {
                TimelineEvent::More => this.load_timeline(cx),
                TimelineEvent::Open { file, id } => {
                    let path = this.root(cx).join(file);
                    if !path.is_file() {
                        this.notice = Some(format!("{file} isn't in the set now").into());
                        cx.notify();
                        return;
                    }
                    this.open_path(path.clone(), window, cx);
                    if let Some(tab) = this.card_tab_for(&path, cx) {
                        tab.update(cx, |tab, cx| tab.show_version(id.clone(), window, cx));
                    }
                }
            },
        ));
        let at = if self.tabs.is_empty() { 0 } else { self.active + 1 };
        self.tabs.insert(at, TabItem::Timeline(view));
        self.activate(at, window, cx);
        self.load_timeline(cx);
    }

    /// Lists the set's commits in the History tab, if it is open.
    pub(super) fn load_timeline(&mut self, cx: &mut Context<Self>) {
        let Some(history) = self.history.clone() else { return };
        let Some(view) = self.tabs.iter().find_map(|tab| match tab {
            TabItem::Timeline(view) => Some(view.clone()),
            _ => None,
        }) else {
            return;
        };
        let limit = view.read(cx).limit;
        let task = cx.background_spawn(async move {
            let history = history.lock().ok()?;
            history.log(0, limit + 1).ok()
        });
        cx.spawn(async move |_, cx| {
            let Some(mut commits) = task.await else { return };
            let more = commits.len() > limit;
            commits.truncate(limit);
            view.update(cx, |view, cx| view.set_commits(commits, more, cx));
        })
        .detach();
    }
}
