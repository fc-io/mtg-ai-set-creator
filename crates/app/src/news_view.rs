//! News (View ▸ News, or News in the tree): the cards added, changed,
//! archived and restored, day by day, newest first ([`card::news`]). Each
//! card shows once a day, named as the app lists it ([`crate::card_names`]),
//! with what changed (the fields, when the history is local), who and when
//! last. Clicking a card opens it on its History view at the day's last
//! version; an archived one opens the Archive. The workspace loads the
//! days in the background ([`NewsView::set_news`]), again after each
//! commit, and 10 more on "Show 10 more days" ([`NewsEvent::More`]). A
//! day's group of more than 10 cards shows 5 until "Show all" expands it.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use card::news::{CardNews, Day, Group, Who};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::set_cards::SetCards;
use crate::theme;
use crate::zoom::pt;

/// The tab's path: no file, a name of its own in `.mtg/`.
pub const TAB_FILE: &str = ".mtg/news";

pub enum NewsEvent {
    /// List older days (the tab's span went up).
    More,
    /// Open this card (relative to the set) on its History view at this
    /// commit.
    Open { file: String, id: String },
    /// Open the Archive, for an archived card.
    OpenArchive,
}

/// What the workspace loads for the tab.
#[derive(Clone, Default)]
pub struct News {
    pub days: Vec<Day>,
    /// Archived cards' names by their file (relative to the set).
    pub archived: HashMap<String, String>,
    /// Whether the history goes back further than the days listed.
    pub older: bool,
    /// Whether the set is a partial clone (no field lists then).
    pub partial: bool,
}

pub struct NewsView {
    path: PathBuf,
    set_cards: Entity<SetCards>,
    news: News,
    /// How many days back the tab lists.
    pub span: i64,
    loaded: bool,
    /// The day groups expanded past their first few cards, by day number,
    /// while the tab is open.
    expanded: HashSet<(i64, Group)>,
    scroll: ScrollHandle,
    _subscription: Subscription,
}

impl EventEmitter<NewsEvent> for NewsView {}

/// The local offset from UTC at `time` (Unix seconds), in seconds.
pub fn local_offset(time: i64) -> i64 {
    use chrono::{Local, Offset as _, TimeZone as _};
    Local.timestamp_opt(time, 0).single().map_or(0, |at| i64::from(at.offset().fix().local_minus_utc()))
}

/// A Changed card's detail: its renaming, else its fields (when read) or
/// how often it was edited.
pub fn change_detail(news: &CardNews, group: Group) -> Option<String> {
    if let Some(from) = &news.renamed_from {
        let name = from.rsplit('/').next().unwrap_or(from);
        return Some(format!("renamed from {name}"));
    }
    if group != Group::Changed {
        return (news.edits > 1).then(|| format!("{} edits", news.edits));
    }
    Some(match (news.fields.as_slice(), news.edits) {
        ([], 1) => "edited".to_string(),
        ([], n) => format!("{n} edits"),
        (fields, _) if fields.len() > 4 => format!("{} +{}", fields[..3].join(", "), fields.len() - 3),
        (fields, _) => fields.join(", "),
    })
}

/// What a day's heading says after the date: "3 cards", or ", no updates"
/// (joined to it, "Wed 9 Dec, no updates") for a day whose commits changed
/// no card.
pub fn day_note(count: usize) -> String {
    match count {
        0 => ", no updates".to_string(),
        1 => "1 card".to_string(),
        n => format!("{n} cards"),
    }
}

/// The line under the tab's title.
pub fn subtitle(span: i64, partial: bool) -> String {
    format!(
        "Cards added, changed and archived, day by day: the last {span} days{}",
        if partial { " (which fields changed shows in sets with their whole history)" } else { "" }
    )
}

/// "@anna-b, Agent".
pub fn authors(who: &[Who]) -> String {
    who.iter().map(Who::label).collect::<Vec<_>>().join(", ")
}

/// A day's "also" line: "Also 3 art files, 1 lore page".
pub fn also_line(also: card::news::Also) -> Option<String> {
    let plural = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
    let parts: Vec<String> = [(also.art, "art file"), (also.lore, "lore page")]
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, one)| plural(n, one))
        .collect();
    (!parts.is_empty()).then(|| format!("Also {}", parts.join(", ")))
}

impl NewsView {
    pub fn new(set_cards: Entity<SetCards>, cx: &mut Context<Self>) -> Self {
        let root = set_cards.read(cx).project().read(cx).root.clone();
        // Names follow the cards.
        let subscription = cx.observe(&set_cards, |_, _, cx| cx.notify());
        Self {
            path: root.join(TAB_FILE),
            set_cards,
            news: News::default(),
            span: card::news::DAYS,
            loaded: false,
            expanded: HashSet::new(),
            scroll: ScrollHandle::new(),
            _subscription: subscription,
        }
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    #[cfg(test)]
    pub fn days(&self) -> &[Day] {
        &self.news.days
    }

    /// How many of the `len` cards in `day`'s `group` show.
    pub fn shown(&self, day: i64, group: Group, len: usize) -> usize {
        card::news::shown(len, self.expanded.contains(&(day, group)))
    }

    /// Expands or collapses `day`'s `group`.
    pub fn toggle(&mut self, day: i64, group: Group, cx: &mut Context<Self>) {
        if !self.expanded.remove(&(day, group)) {
            self.expanded.insert((day, group));
        }
        cx.notify();
    }

    /// Lists [`card::news::DAYS`] more days back.
    pub fn show_more(&mut self, cx: &mut Context<Self>) {
        self.span += card::news::DAYS;
        cx.emit(NewsEvent::More);
    }

    pub fn set_news(&mut self, news: News, cx: &mut Context<Self>) {
        self.news = news;
        self.loaded = true;
        cx.notify();
    }

    /// The card's name as the app lists it: from the set's cards, the
    /// archive, else its file name.
    fn name(&self, file: &str, cx: &App) -> (String, bool) {
        let set_cards = self.set_cards.read(cx);
        let project = set_cards.project().read(cx);
        if let Some(cached) = set_cards.get(&project.root.join(file)) {
            return (crate::card_names::locale(&project.set).full_name(&cached.card), true);
        }
        let stem = file.rsplit('/').next().unwrap_or(file).trim_end_matches(".toml");
        (self.news.archived.get(file).cloned().unwrap_or_else(|| stem.to_string()), false)
    }

    fn render_card(&self, key: String, group: Group, news: &CardNews, cx: &mut Context<Self>) -> Stateful<Div> {
        let colors = theme::colors(cx);
        let (name, exists) = self.name(&news.file, cx);
        let gone = group == Group::Archived || !exists;
        let detail =
            [change_detail(news, group), Some(authors(&news.who)), Some(card::news::clock(news.last, &local_offset))]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · ");
        let (file, id) = (news.file.clone(), news.last_id.clone());
        let tip: SharedString = match gone {
            true if group == Group::Archived => "In the Archive".into(),
            true => format!("{file} isn't in the set now").into(),
            false => format!("{file}: open its History").into(),
        };
        div()
            .id(SharedString::from(key))
            .flex()
            .flex_row()
            .items_baseline()
            .gap_2()
            .pl_4()
            .py_0p5()
            .rounded(pt(4.))
            .cursor_pointer()
            .hover(|el| el.bg(colors.ghost_element_hover))
            .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(window, cx))
            .on_click(cx.listener(move |_, _, _, cx| match group {
                Group::Archived => cx.emit(NewsEvent::OpenArchive),
                _ => cx.emit(NewsEvent::Open { file: file.clone(), id: id.clone() }),
            }))
            .child(
                div()
                    .flex_none()
                    .text_size(theme::TEXT_UI_SIZE)
                    .text_color(if gone { colors.text_placeholder } else { colors.text })
                    .when(gone, |el| el.line_through())
                    .child(name),
            )
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .text_color(colors.text_muted)
                    .child(detail),
            )
    }

    fn render_day(&self, dx: usize, day: &Day, today: i64, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let count: usize = day.groups.iter().map(|(_, list)| list.len()).sum();
        let mut el = div().flex().flex_col().child(
            div()
                .pt_5()
                .pb_1()
                .mb_1()
                .flex()
                .flex_row()
                .items_baseline()
                .when(count > 0, |el| el.gap_2())
                .border_b_1()
                .border_color(colors.border)
                .child(
                    div()
                        .text_size(theme::TEXT_UI_SIZE)
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(card::news::day_label(day.day, today)),
                )
                .child(
                    div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(day_note(count)),
                ),
        );
        for (group, list) in &day.groups {
            let color: Hsla = match group {
                Group::Added => rgb(0xa1c181).into(),
                Group::Changed => colors.text_accent,
                Group::Archived => rgb(0xd07277).into(),
                Group::Restored => rgb(0xdec184).into(),
            };
            el = el.child(
                div()
                    .pt_1p5()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1p5()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .child(div().size(pt(7.)).rounded_full().bg(color))
                    .child(div().text_color(color).child(group.label().to_uppercase()))
                    .child(div().text_color(colors.text_placeholder).child(list.len().to_string())),
            );
            let shown = self.shown(day.day, *group, list.len());
            for (cx_ix, news) in list.iter().take(shown).enumerate() {
                let key = format!("news-{dx}-{}-{cx_ix}", group.label());
                el = el.child(self.render_card(key, *group, news, cx));
            }
            if list.len() > card::news::COLLAPSE_OVER {
                let label =
                    if shown < list.len() { format!("Show all {}", list.len()) } else { "Show fewer".to_string() };
                let (day, group) = (day.day, *group);
                el = el.child(
                    div().pl_4().py_0p5().flex().child(
                        div()
                            .id(SharedString::from(format!("news-expand-{dx}-{}", group.label())))
                            .px_1()
                            .rounded(pt(4.))
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .text_color(colors.text_accent)
                            .cursor_pointer()
                            .hover(|el| el.bg(colors.ghost_element_hover))
                            .on_click(cx.listener(move |this, _, _, cx| this.toggle(day, group, cx)))
                            .child(label),
                    ),
                );
            }
        }
        el.when_some(also_line(day.also), |el, line| {
            el.child(
                div().pt_1().pl_4().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(line),
            )
        })
    }
}

impl Render for NewsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let name = self.set_cards.read(cx).project().read(cx).display_name();
        let now = card::archive::now();
        let today = card::news::local_day(now, &local_offset);
        let days: Vec<Day> = self.news.days.clone();
        let rendered: Vec<Div> = days.iter().enumerate().map(|(dx, day)| self.render_day(dx, day, today, cx)).collect();
        let span = self.span;
        let note = match (self.loaded, days.is_empty()) {
            (false, _) => Some("Reading the history…".to_string()),
            (true, true) => Some(format!("No card changed in the last {span} days.")),
            _ => None,
        };
        let subtitle = subtitle(span, self.news.partial);
        div()
            .id("news-view")
            .size_full()
            .bg(colors.editor_background)
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .px_6()
                    .py_5()
                    .text_color(colors.text)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(div().pr_2().text_size(pt(22.)).font_weight(FontWeight::SEMIBOLD).child("News"))
                            .child(div().text_color(colors.text_muted).child(name)),
                    )
                    .child(
                        div()
                            .pt_1()
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .text_color(colors.text_placeholder)
                            .child(subtitle),
                    )
                    .children(note.map(|note| {
                        div().pt_5().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(note)
                    }))
                    .children(rendered)
                    .when(self.news.older, |el| {
                        el.child(
                            div().pt_4().flex().child(
                                div()
                                    .id("news-older")
                                    .px_2()
                                    .py_0p5()
                                    .rounded(pt(4.))
                                    .border_1()
                                    .border_color(colors.border)
                                    .bg(colors.element_background)
                                    .text_size(theme::TEXT_UI_SM_SIZE)
                                    .hover(|el| el.bg(colors.ghost_element_hover))
                                    .cursor_pointer()
                                    .child(format!("Show {} more days", card::news::DAYS))
                                    .on_click(cx.listener(|this, _, _, cx| this.show_more(cx))),
                            ),
                        )
                    })
                    .child(div().h(pt(40.))),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{CardNews, Group, Who, also_line, authors, change_detail, day_note};

    fn news(edits: usize, fields: &[&str], renamed_from: Option<&str>) -> CardNews {
        CardNews {
            file: "card/a.toml".into(),
            renamed_from: renamed_from.map(String::from),
            edits,
            who: vec![Who::Person("@anna-b".into()), Who::Agent],
            last: 0,
            first_id: "1".into(),
            last_id: "2".into(),
            fields: fields.iter().map(|f| f.to_string()).collect(),
        }
    }

    #[test]
    fn details_read_well() {
        assert_eq!(change_detail(&news(1, &[], None), Group::Changed).as_deref(), Some("edited"));
        assert_eq!(change_detail(&news(3, &[], None), Group::Changed).as_deref(), Some("3 edits"));
        assert_eq!(change_detail(&news(3, &["rules", "power"], None), Group::Changed).as_deref(), Some("rules, power"));
        let many = news(1, &["a", "b", "c", "d", "e"], None);
        assert_eq!(change_detail(&many, Group::Changed).as_deref(), Some("a, b, c +2"));
        let renamed = news(1, &[], Some("card/old_name.toml"));
        assert_eq!(change_detail(&renamed, Group::Changed).as_deref(), Some("renamed from old_name.toml"));
        assert_eq!(change_detail(&news(1, &[], None), Group::Added), None);
        assert_eq!(change_detail(&news(2, &[], None), Group::Added).as_deref(), Some("2 edits"));
        assert_eq!(authors(&news(1, &[], None).who), "@anna-b, Agent");
        assert_eq!(also_line(card::news::Also { art: 3, lore: 1 }).as_deref(), Some("Also 3 art files, 1 lore page"));
        assert_eq!(also_line(card::news::Also::default()), None);
        assert_eq!(format!("Wed 9 Dec{}", day_note(0)), "Wed 9 Dec, no updates");
        assert_eq!((day_note(1).as_str(), day_note(3).as_str()), ("1 card", "3 cards"));
    }
}
