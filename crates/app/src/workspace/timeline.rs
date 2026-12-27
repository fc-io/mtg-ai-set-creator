//! The whole set's History tab ([`crate::history_timeline`]): opening it,
//! loading its commits in the background (again after each commit), and
//! opening a file at a version from it. News reloads with it
//! ([`super::news`]).

use gpui_kit::*;

use super::*;
use crate::history_timeline::{HistoryTimeline, TimelineEvent};

actions!(workspace, [OpenHistory]);

impl Workspace {
    /// Shows the History tab, opening it if it isn't open.
    pub(super) fn open_timeline(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.show_existing(|tab, _| matches!(tab, TabItem::Timeline(_)), window, cx) {
            self.load_timeline(cx);
            return;
        }
        let item = self.new_timeline(window, cx);
        self.add_tab(item, window, cx);
        self.load_timeline(cx);
    }

    pub(super) fn new_timeline(&mut self, window: &mut Window, cx: &mut Context<Self>) -> TabItem {
        let root = self.root(cx);
        let view = cx.new(|cx| HistoryTimeline::new(&root, cx));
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
        TabItem::Timeline(view)
    }

    /// Lists the set's commits in the History tab, if it is open.
    pub(super) fn load_timeline(&mut self, cx: &mut Context<Self>) {
        // News follows the history too, and the agent's memory of it.
        self.load_news(cx);
        let agent = self.agent.downgrade();
        cx.defer(move |cx| {
            agent.update(cx, |agent, cx| agent.refresh_memory(cx)).ok();
        });
        let Some(history) = self.history.clone() else { return self.history_failed(self.why_no_history(), cx) };
        let views: Vec<_> = self
            .all_items()
            .filter_map(|tab| match tab {
                TabItem::Timeline(view) => Some(view.clone()),
                _ => None,
            })
            .collect();
        let Some(limit) = views.iter().map(|view| view.read(cx).limit).max() else {
            return;
        };
        let task = cx.background_spawn(async move {
            let history = history.lock().map_err(|_| anyhow::anyhow!("the history is poisoned"))?;
            history.log(0, limit + 1)
        });
        cx.spawn(async move |_, cx| {
            let mut commits = match task.await {
                Ok(commits) => commits,
                Err(err) => {
                    let why = format!("The history can't be read: {err:#}");
                    for view in views {
                        view.update(cx, |view, cx| view.set_failed(why.clone(), cx));
                    }
                    return;
                }
            };
            let more = commits.len() > limit;
            commits.truncate(limit);
            for view in views {
                view.update(cx, |view, cx| view.set_commits(commits.clone(), more, cx));
            }
        })
        .detach();
    }
}
