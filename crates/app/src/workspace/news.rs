//! The News tab ([`crate::news_view`]): opening it and loading its days
//! in the background, again after each commit (with the History tab,
//! [`Workspace::load_timeline`]) and on "Show older".

use gpui_kit::*;

use super::*;
use crate::news_view::{News, NewsEvent, NewsView};

actions!(workspace, [OpenNews]);

impl Workspace {
    pub(super) fn open_news(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.root(cx).join(crate::news_view::TAB_FILE);
        self.open_path(path, window, cx);
    }

    pub(super) fn new_news(&mut self, window: &mut Window, cx: &mut Context<Self>) -> TabItem {
        let set_cards = self.set_cards(cx);
        let view = cx.new(|cx| NewsView::new(set_cards, cx));
        self._subscriptions.push(cx.subscribe_in(
            &view,
            window,
            |this, _, event: &NewsEvent, window, cx| match event {
                NewsEvent::More => this.load_news(cx),
                NewsEvent::OpenArchive => this.open_archive(window, cx),
                NewsEvent::Open { file, id } => {
                    let path = this.root(cx).join(file);
                    if !path.is_file() {
                        this.notice = Some(format!("{file} isn't in the set now").into());
                        cx.notify();
                        return;
                    }
                    this.open_path(path.clone(), window, cx);
                    if let Some(id) = id
                        && let Some(tab) = this.card_tab_for(&path, cx)
                    {
                        tab.update(cx, |tab, cx| tab.show_version(id.clone(), window, cx));
                    }
                }
            },
        ));
        cx.defer_in(window, |this, _, cx| this.load_news(cx));
        TabItem::News(view)
    }

    /// Reads the days the open News tabs list, off the main thread.
    pub(super) fn load_news(&mut self, cx: &mut Context<Self>) {
        let Some(history) = self.history.clone() else { return self.history_failed(self.why_no_history(), cx) };
        let views: Vec<_> = self
            .all_items()
            .filter_map(|tab| match tab {
                TabItem::News(view) => Some(view.clone()),
                _ => None,
            })
            .collect();
        let Some(span) = views.iter().map(|view| view.read(cx).span).max() else {
            return;
        };
        let root = self.root(cx);
        let task = cx.background_spawn(async move {
            let offset = crate::news_view::local_offset;
            let now = card::archive::now();
            // From the start of the day `span - 1` days ago, local time.
            let today = card::news::local_day(now, &offset);
            let start = (today - span + 1) * 86_400;
            let since = start - offset(start);
            let history = history.lock().map_err(|_| anyhow::anyhow!("the history is poisoned"))?;
            let commits = card::news::load(&history, since)?;
            let mut days = card::news::days(&commits, offset);
            card::news::fill_fields(&history, &mut days);
            card::news::fill_titles(&history, &mut days);
            let older = card::news::has_older(&history, since);
            let partial = history.is_partial();
            drop(history);
            let archived = card::archive::Archive::new(&root)
                .list()
                .into_iter()
                .filter_map(|entry| Some((entry.original, entry.card?)))
                .collect();
            Ok::<_, anyhow::Error>(News { days, archived, older, partial })
        });
        cx.spawn(async move |_, cx| {
            let news = task.await.map_err(|err| format!("The history can't be read: {err:#}"));
            for view in views {
                view.update(cx, |view, cx| match &news {
                    Ok(news) => view.set_news(news.clone(), cx),
                    Err(why) => view.set_failed(why.clone(), cx),
                });
            }
        })
        .detach();
    }
}
