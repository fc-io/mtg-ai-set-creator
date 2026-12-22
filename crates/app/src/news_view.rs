//! Set News (View ▸ Set News, or Set News in the tree): the cards, lore pages,
//! keywords, art styles, print runs, boosters and card template added, changed,
//! archived and restored, day by day, newest first ([`card::news`]), each
//! kind under its own heading ("Art styles · 2") with its own groups. Each
//! shows once a day, a card named as the app lists it
//! ([`crate::card_names`]), the others by their title or name with a tag
//! of their kind, with what changed (the fields or lines, when the history
//! is local; the template's files), who and when last. Clicking a line
//! opens its file on its History view at the day's last version (the
//! template its `template.toml`); an archived one opens the Archive. The workspace loads the
//! days in the background ([`NewsView::set_news`]), again after each
//! commit, and 10 more on "Show 10 more days" ([`NewsEvent::More`]). A
//! kind's group of more than 10 lines shows 5 until "Show all" expands it,
//! so 40 card changes never push a style's change out of view.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use card::news::{Day, Group, ItemKind, KindNews, NewsItem, Who};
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
    /// Open this file (relative to the set), on its History view at this
    /// commit if there is one.
    Open { file: String, id: Option<String> },
    /// Open the Archive, for an archived line.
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

/// A line's name and whether its file is in the set, for its kind and
/// title (beside its file, which it's kept by).
struct LineName {
    kind: ItemKind,
    title: Option<String>,
    name: String,
    exists: bool,
}

pub struct NewsView {
    path: PathBuf,
    set_cards: Entity<SetCards>,
    news: News,
    /// How many days back the tab lists.
    pub span: i64,
    loaded: bool,
    /// The kinds' groups expanded past their first few lines, by day
    /// number, kind and group, while the tab is open.
    expanded: HashSet<(i64, ItemKind, Group)>,
    /// Each line's name and whether its file is in the set ([`Self::name`]),
    /// by its file, then its kind and title: worked out when the news or
    /// the cards change, not on every draw (it checks the disk).
    names: HashMap<String, Vec<LineName>>,
    scroll: ScrollHandle,
    _subscription: Subscription,
}

impl EventEmitter<NewsEvent> for NewsView {}

/// The local offset from UTC at `time` (Unix seconds), in seconds.
pub fn local_offset(time: i64) -> i64 {
    use chrono::{Local, Offset as _, TimeZone as _};
    Local.timestamp_opt(time, 0).single().map_or(0, |at| i64::from(at.offset().fix().local_minus_utc()))
}

/// A Changed line's detail: its renaming, else its fields or lines (when
/// read) or how often it was edited; the template's files in any group.
pub fn change_detail(news: &NewsItem, group: Group) -> Option<String> {
    if let Some(from) = &news.renamed_from {
        let name = from.rsplit('/').next().unwrap_or(from);
        return Some(format!("renamed from {name}"));
    }
    if news.kind == ItemKind::Template && !news.fields.is_empty() {
        return Some(news.fields.join("; "));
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

/// The version a line opens at: the day's last, except the template's,
/// whose commits needn't touch its main file.
fn open_at(news: &NewsItem) -> Option<String> {
    (news.kind != ItemKind::Template).then(|| news.last_id.clone())
}

/// What a day's heading says after the date: "3 cards, 1 lore page,
/// template", or ", no updates" (joined to it, "Wed 9 Dec, no updates")
/// for a day whose commits changed nothing News lists.
pub fn day_note(kinds: impl IntoIterator<Item = ItemKind>) -> String {
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for kind in kinds {
        let one = match kind {
            ItemKind::Card => "card",
            ItemKind::Lore | ItemKind::CreatureType => "lore page",
            ItemKind::Keyword => "keyword",
            ItemKind::ArtStyle => "art style",
            ItemKind::PrintRun => "print run",
            ItemKind::Booster => "booster",
            ItemKind::Template => "template",
        };
        match counts.iter_mut().find(|(o, _)| *o == one) {
            Some((_, n)) => *n += 1,
            None => counts.push((one, 1)),
        }
    }
    if counts.is_empty() {
        return ", no updates".to_string();
    }
    let parts: Vec<String> = counts
        .into_iter()
        .map(|(one, n)| match (one, n) {
            ("template", _) => one.to_string(),
            (_, 1) => format!("1 {one}"),
            _ => format!("{n} {one}s"),
        })
        .collect();
    parts.join(", ")
}

/// The line under the tab's title.
pub fn subtitle(span: i64, partial: bool) -> String {
    format!(
        "Cards, lore, keywords, art styles, print runs and the template, day by day: the last {span} days{}",
        if partial { " (what changed in each shows in sets with their whole history)" } else { "" }
    )
}

/// "@anna-b, You via Agent (Codex gpt-5.2-codex · high)".
pub fn authors(who: &[Who]) -> String {
    who.iter().map(Who::label).collect::<Vec<_>>().join(", ")
}

/// A line's tooltip `tip`, then each agent change's who asked, AI and
/// request ([`Who::detail`]).
pub fn tooltip(tip: String, who: &[Who]) -> String {
    who.iter().filter_map(Who::detail).fold(tip, |tip, detail| format!("{tip}\n\n{detail}"))
}

/// A day's "also" line: "Also 3 art files".
pub fn also_line(also: card::news::Also) -> Option<String> {
    match also.art {
        0 => None,
        1 => Some("Also 1 art file".to_string()),
        n => Some(format!("Also {n} art files")),
    }
}

impl NewsView {
    pub fn new(set_cards: Entity<SetCards>, cx: &mut Context<Self>) -> Self {
        let root = set_cards.read(cx).project().read(cx).root.clone();
        // Names follow the cards.
        let subscription = cx.observe(&set_cards, |this: &mut Self, _, cx| {
            this.refresh_names(cx);
            cx.notify();
        });
        Self {
            path: root.join(TAB_FILE),
            set_cards,
            news: News::default(),
            span: card::news::DAYS,
            loaded: false,
            expanded: HashSet::new(),
            names: HashMap::new(),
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

    /// Each line's file and what it shows: its name, and whether its file
    /// is in the set.
    #[cfg(test)]
    pub fn line_names(&self, cx: &App) -> Vec<(String, (String, bool))> {
        let items = self.news.days.iter().flat_map(|day| day.items().map(|(_, news)| news));
        items.map(|news| (news.file.clone(), self.name(news, cx))).collect()
    }

    /// How many of the `len` lines in `day`'s `kind`'s `group` show.
    pub fn shown(&self, day: i64, kind: ItemKind, group: Group, len: usize) -> usize {
        card::news::shown(len, self.expanded.contains(&(day, kind, group)))
    }

    /// Expands or collapses `day`'s `kind`'s `group`.
    pub fn toggle(&mut self, day: i64, kind: ItemKind, group: Group, cx: &mut Context<Self>) {
        if !self.expanded.remove(&(day, kind, group)) {
            self.expanded.insert((day, kind, group));
        }
        cx.notify();
    }

    /// Lists [`card::news::DAYS`] more days back.
    pub fn show_more(&mut self, cx: &mut Context<Self>) {
        self.span += card::news::DAYS;
        cx.emit(NewsEvent::More);
    }

    /// Opens a line in `group`, as clicking it does: its file at the
    /// day's last version, or the Archive when it was archived.
    pub fn open(&mut self, group: Group, news: &NewsItem, cx: &mut Context<Self>) {
        match group {
            Group::Archived => cx.emit(NewsEvent::OpenArchive),
            _ => cx.emit(NewsEvent::Open { file: news.file.clone(), id: open_at(news) }),
        }
    }

    pub fn set_news(&mut self, news: News, cx: &mut Context<Self>) {
        self.news = news;
        self.loaded = true;
        self.refresh_names(cx);
        cx.notify();
    }

    /// Works out every line's name and whether its file is there.
    fn refresh_names(&mut self, cx: &App) {
        let mut names: HashMap<String, Vec<LineName>> = HashMap::new();
        for day in &self.news.days {
            for (_, news) in day.items() {
                let lines = names.entry(news.file.clone()).or_default();
                if !lines.iter().any(|line| line.kind == news.kind && line.title == news.title) {
                    let (name, exists) = self.look_up_name(news, cx);
                    lines.push(LineName { kind: news.kind, title: news.title.clone(), name, exists });
                }
            }
        }
        self.names = names;
    }

    /// The line's name and whether its file is in the set, as last worked out.
    fn name(&self, news: &NewsItem, cx: &App) -> (String, bool) {
        let mut lines = self.names.get(news.file.as_str()).into_iter().flatten();
        match lines.find(|line| line.kind == news.kind && line.title == news.title) {
            Some(line) => (line.name.clone(), line.exists),
            None => self.look_up_name(news, cx),
        }
    }

    /// The line's name and whether its file is in the set: a card's as
    /// the app lists it (from the set's cards, the archive), another's
    /// title or name; else its file name.
    fn look_up_name(&self, news: &NewsItem, cx: &App) -> (String, bool) {
        let file = news.file.as_str();
        let set_cards = self.set_cards.read(cx);
        let project = set_cards.project().read(cx);
        let exists = project.root.join(file).is_file();
        if news.kind == ItemKind::Template {
            return ("Card template".to_string(), true);
        }
        if news.kind == ItemKind::Card
            && let Some(cached) = set_cards.get(&project.root.join(file))
        {
            return (crate::card_names::locale(&project.set).full_name(&cached.card), true);
        }
        let stem = file.rsplit('/').next().unwrap_or(file);
        let stem = stem.strip_suffix(".toml").or_else(|| stem.strip_suffix(".md")).unwrap_or(stem);
        let name = news.title.clone().or_else(|| self.news.archived.get(file).cloned());
        (name.unwrap_or_else(|| stem.to_string()), exists)
    }

    fn render_card(&self, key: String, group: Group, news: &NewsItem, cx: &mut Context<Self>) -> Stateful<Div> {
        let colors = theme::colors(cx);
        let (name, exists) = self.name(news, cx);
        let gone = group == Group::Archived || !exists;
        let detail =
            [change_detail(news, group), Some(authors(&news.who)), Some(card::news::clock(news.last, &local_offset))]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · ");
        let file = news.file.clone();
        let id = open_at(news);
        let tip = match gone {
            true if group == Group::Archived => "In the Archive".to_string(),
            true => format!("{file} isn't in the set now"),
            false if id.is_none() => format!("{file}: open it"),
            false => format!("{file}: open its History"),
        };
        let tip: SharedString = tooltip(tip, &news.who).into();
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
            .on_click({
                let news = news.clone();
                cx.listener(move |this, _, _, cx| this.open(group, &news, cx))
            })
            // Its kind's heading names it, but for a creature type among
            // the lore.
            .when(news.kind != news.kind.family(), |el| {
                el.child(
                    div()
                        .flex_none()
                        .px_1()
                        .rounded(pt(3.))
                        .border_1()
                        .border_color(colors.border)
                        .text_size(theme::TEXT_UI_SM_SIZE)
                        .text_color(colors.text_muted)
                        .child(news.kind.label()),
                )
            })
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
        let kinds: Vec<ItemKind> = day.items().map(|(_, news)| news.kind).collect();
        let count = kinds.len();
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
                    div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(day_note(kinds)),
                ),
        );
        for kind in &day.kinds {
            el = el.child(
                div()
                    .pt_3()
                    .flex()
                    .flex_row()
                    .items_baseline()
                    .gap_1p5()
                    .child(
                        div()
                            .text_size(theme::TEXT_UI_SIZE)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(kind.kind.section_label()),
                    )
                    .child(
                        div()
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .text_color(colors.text_placeholder)
                            .child(format!("\u{b7} {}", kind.len())),
                    ),
            );
            el = self.render_groups(el, dx, day.day, kind, cx);
        }
        el.when_some(also_line(day.also), |el, line| {
            el.child(
                div().pt_1().pl_4().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_placeholder).child(line),
            )
        })
    }

    /// A kind's groups under its heading, each collapsed on its own.
    fn render_groups(&self, mut el: Div, dx: usize, day: i64, kind: &KindNews, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let section = kind.kind;
        for (group, list) in &kind.groups {
            let color: Hsla = match group {
                Group::Added => rgb(0xa1c181).into(),
                Group::Changed => colors.text_accent,
                Group::Archived => rgb(0xd07277).into(),
                Group::Restored => rgb(0xdec184).into(),
            };
            el = el.child(
                div()
                    .pt_1()
                    .pl_2()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1p5()
                    .text_size(theme::TEXT_UI_SM_SIZE)
                    .child(div().size(pt(7.)).rounded_full().bg(color))
                    .child(div().text_color(color).child(group.label().to_uppercase()))
                    .child(div().text_color(colors.text_placeholder).child(list.len().to_string())),
            );
            let shown = self.shown(day, section, *group, list.len());
            for (cx_ix, news) in list.iter().take(shown).enumerate() {
                let key = format!("news-{dx}-{}-{}-{cx_ix}", section.label(), group.label());
                el = el.child(self.render_card(key, *group, news, cx));
            }
            if list.len() > card::news::COLLAPSE_OVER {
                let label =
                    if shown < list.len() { format!("Show all {}", list.len()) } else { "Show fewer".to_string() };
                let group = *group;
                el = el.child(
                    div().pl_4().py_0p5().flex().child(
                        div()
                            .id(SharedString::from(format!("news-expand-{dx}-{}-{}", section.label(), group.label())))
                            .px_1()
                            .rounded(pt(4.))
                            .text_size(theme::TEXT_UI_SM_SIZE)
                            .text_color(colors.text_accent)
                            .cursor_pointer()
                            .hover(|el| el.bg(colors.ghost_element_hover))
                            .on_click(cx.listener(move |this, _, _, cx| this.toggle(day, section, group, cx)))
                            .child(label),
                    ),
                );
            }
        }
        el
    }
}

impl Render for NewsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let name = self.set_cards.read(cx).project().read(cx).display_name();
        let now = card::archive::now();
        let today = card::news::local_day(now, &local_offset);
        let this = &*self;
        let rendered: Vec<Div> =
            this.news.days.iter().enumerate().map(|(dx, day)| this.render_day(dx, day, today, cx)).collect();
        let span = self.span;
        let note = match (self.loaded, self.news.days.is_empty()) {
            (false, _) => Some("Reading the history…".to_string()),
            (true, true) => Some(format!("Nothing changed in the last {span} days.")),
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
                            .child(div().pr_2().text_size(pt(22.)).font_weight(FontWeight::SEMIBOLD).child("Set News"))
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
    use super::{Group, ItemKind, NewsItem, Who, also_line, authors, change_detail, day_note};

    fn news(edits: usize, fields: &[&str], renamed_from: Option<&str>) -> NewsItem {
        NewsItem {
            kind: ItemKind::Card,
            file: "card/a.toml".into(),
            renamed_from: renamed_from.map(String::from),
            edits,
            who: vec![Who::Person("@anna-b".into()), Who::Agent],
            last: 0,
            first_id: "1".into(),
            last_id: "2".into(),
            fields: fields.iter().map(|f| f.to_string()).collect(),
            title: None,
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
        let mark = card::attribution::AgentMark::new("codex", "gpt-5.2-codex", "Me").with_prompt("A flyer");
        let mine = Who::ViaAgent { by: Box::new(Who::You), mark };
        let who = [mine, Who::Person("@anna-b".into()), Who::Agent];
        assert_eq!(authors(&who), "You via Agent (Codex gpt-5.2-codex), @anna-b, Agent");
        assert_eq!(
            super::tooltip("card/a.toml: open its History".into(), &who),
            "card/a.toml: open its History\n\nAsked by Me\nAI: Codex · gpt-5.2-codex\nAsked: \u{201c}A flyer\u{201d}"
        );
        assert_eq!(also_line(card::news::Also { art: 3 }).as_deref(), Some("Also 3 art files"));
        assert_eq!(also_line(card::news::Also::default()), None);
        assert_eq!(format!("Wed 9 Dec{}", day_note([])), "Wed 9 Dec, no updates");
        use ItemKind::*;
        assert_eq!((day_note([Card]).as_str(), day_note([Card; 3]).as_str()), ("1 card", "3 cards"));
        assert_eq!(day_note([CreatureType]), "1 lore page", "a day with only lore has news");
        assert_eq!(
            day_note([Card, Card, Lore, CreatureType, Keyword, ArtStyle, ArtStyle, PrintRun, Template]),
            "2 cards, 2 lore pages, 1 keyword, 2 art styles, 1 print run, template"
        );
        assert_eq!(day_note([ArtStyle]), "1 art style", "a day with only a style change has news");
        let lore = NewsItem { kind: Lore, fields: vec!["+12 \u{2212}3 lines".into()], ..news(2, &[], None) };
        assert_eq!(change_detail(&lore, Group::Changed).as_deref(), Some("+12 \u{2212}3 lines"));
        let template = NewsItem {
            kind: Template,
            fields: vec!["frame.png, m15.toml changed".into(), "back.png added".into()],
            ..news(1, &[], None)
        };
        assert_eq!(
            change_detail(&template, Group::Changed).as_deref(),
            Some("frame.png, m15.toml changed; back.png added")
        );
        assert_eq!(
            change_detail(&template, Group::Added).as_deref(),
            Some("frame.png, m15.toml changed; back.png added")
        );
    }
}
