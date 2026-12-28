//! The Keyboard Shortcuts window: one for the app, the same from every
//! window, opened at the section of the one it came from.
use gpui_kit::component::Sizable as _;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{Group, Part, Row, SECTIONS, Section, System};
use crate::theme;
use crate::workspace::{CloseActiveTab, MinimizeWindow, OpenShortcuts, ResetZoom, ZoomIn, ZoomOut, ZoomWindow};
use crate::zoom::{self, pt};

/// The window, while it is open.
struct Shown(AnyWindowHandle, WeakEntity<ShortcutsPage>);
impl Global for Shown {}

/// Opens the page at `part`, or brings it to the front there.
pub fn open(part: Part, cx: &mut App) {
    if let Some(Shown(window, page)) = cx.try_global::<Shown>()
        && let (window, Some(page)) = (*window, page.upgrade())
        && window
            .update(cx, |_, window, cx| {
                window.activate_window();
                page.update(cx, |page, cx| {
                    page.clear(window, cx);
                    page.go_to(part, cx);
                });
            })
            .is_ok()
    {
        return;
    }
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::centered(size(px(860.), px(760.)), cx)),
        window_min_size: Some(size(px(560.), px(360.))),
        titlebar: Some(TitlebarOptions { title: Some("Keyboard Shortcuts".into()), ..Default::default() }),
        ..Default::default()
    };
    match gpui_kit::open_window(options, cx, |window, cx| cx.new(|cx| ShortcutsPage::new(part, window, cx))) {
        Ok((window, page)) => cx.set_global(Shown(window, page.downgrade())),
        Err(err) => eprintln!("Keyboard Shortcuts: {err:#}"),
    }
}

/// The page's window, for a screenshot of it.
#[cfg(feature = "screenshot")]
pub fn window(cx: &App) -> Option<AnyWindowHandle> {
    cx.try_global::<Shown>().map(|Shown(window, _)| *window)
}

/// The section the open page is at.
#[cfg(test)]
pub fn shown_at(cx: &App) -> Option<Part> {
    ShortcutsPage::shown(cx).map(|(_, page)| page.read(cx).at)
}

pub struct ShortcutsPage {
    search: Entity<InputState>,
    /// The sections with a row to show, in the scroll area.
    scroll: ScrollHandle,
    /// The section the list on the left has marked.
    at: Part,
    _subscription: Subscription,
}

impl ShortcutsPage {
    fn new(part: Part, window: &mut Window, cx: &mut Context<Self>) -> Self {
        window.set_window_title("Keyboard Shortcuts");
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search shortcuts"));
        search.update(cx, |search, cx| search.focus(window, cx));
        let subscription = cx.subscribe(&search, |this, _, event: &InputEvent, cx| {
            if let InputEvent::Change = event {
                this.scroll.set_offset(Point::default());
                this.at = this.found(cx).first().map_or(Part::Common, |(section, _)| section.part);
                cx.notify();
            }
        });
        // Once it is drawn: the list doesn't know where it is before.
        cx.defer_in(window, move |this: &mut Self, _, cx| this.go_to(part, cx));
        Self { search, scroll: ScrollHandle::new(), at: part, _subscription: subscription }
    }

    fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |search, cx| {
            search.set_value("", window, cx);
            search.focus(window, cx);
        });
    }

    fn go_to(&mut self, part: Part, cx: &mut Context<Self>) {
        self.at = part;
        if let Some(ix) = self.found(cx).iter().position(|(section, _)| section.part == part) {
            self.scroll.scroll_to_top_of_item(ix);
        }
        cx.notify();
    }

    /// What the search finds: all of it without one.
    #[allow(clippy::type_complexity)]
    fn found(&self, cx: &App) -> Vec<(&'static Section, Vec<(&'static Group, Vec<&'static Row>)>)> {
        let query = self.search.read(cx).value().trim().to_lowercase();
        let groups = |section: &'static Section| {
            let rows = |group: &'static Group| {
                let shown = |row: &&Row| {
                    !row.labels(System::HERE).is_empty() && row.matches(&query, section, group, System::HERE)
                };
                (group, group.rows.iter().filter(shown).collect::<Vec<_>>())
            };
            section.groups.iter().map(rows).filter(|(_, rows)| !rows.is_empty()).collect::<Vec<_>>()
        };
        SECTIONS.iter().map(|section| (section, groups(section))).filter(|(_, groups)| !groups.is_empty()).collect()
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key != "escape" {
            return;
        }
        cx.stop_propagation();
        match self.search.read(cx).value().is_empty() {
            true => window.remove_window(),
            false => self.clear(window, cx),
        }
    }

    /// The sections, those the search leaves out grayed.
    fn contents(&self, found: &[Part], cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let mut list = div().flex().flex_col().flex_none().w(pt(150.)).p_2().gap_0p5();
        for section in &SECTIONS {
            let (part, there) = (section.part, found.contains(&section.part));
            list = list.child(
                div()
                    .id(section.title)
                    .debug_selector(|| format!("shortcuts-{}", section.title))
                    .px_2()
                    .py_1()
                    .rounded(pt(4.))
                    .text_color(if there { colors.text } else { colors.text_placeholder })
                    .when(there && self.at == part, |el| el.bg(colors.ghost_element_selected))
                    .when(there, |el| el.cursor_pointer().hover(|el| el.bg(colors.ghost_element_hover)))
                    .on_click(cx.listener(move |this, _, _, cx| this.go_to(part, cx)))
                    .child(section.title),
            );
        }
        list
    }

    fn row(row: &Row, cx: &App) -> Div {
        let colors = theme::colors(cx);
        let mut labels = row.labels(System::HERE);
        // The same keys may be bound in two contexts.
        let mut seen = Vec::new();
        labels.retain(|label| !seen.contains(label) && (seen.push(label.clone()), true).1);
        let keys = labels.into_iter().map(|label| {
            div()
                .px_1p5()
                .rounded(pt(4.))
                .border_1()
                .border_color(colors.border)
                .bg(colors.element_background)
                .whitespace_nowrap()
                .child(label)
        });
        div()
            .flex()
            .flex_row()
            .items_start()
            .gap_3()
            .py_1()
            .border_b_1()
            .border_color(colors.border_variant)
            .child(div().flex_1().min_w_0().child(row.what).when(!row.note.is_empty(), |el| {
                let note = div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted);
                el.child(note.child(row.note))
            }))
            .child(div().flex().flex_row().flex_wrap().justify_end().gap_1().w(pt(270.)).flex_none().children(keys))
    }

    fn page(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let colors = theme::colors(cx);
        let found = self.found(cx);
        let parts: Vec<Part> = found.iter().map(|(section, _)| section.part).collect();
        // Room under the last one, so that it too can go to the top.
        let room = window.viewport_size().height / zoom::get(cx) * 0.6;
        let last = found.len().saturating_sub(1);
        let sections = found.iter().enumerate().map(|(ix, (section, groups))| {
            let groups = groups.iter().map(|(group, rows)| {
                div()
                    .pt_3()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(group.title))
                    .when(!group.note.is_empty(), |el| {
                        let note = div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted);
                        el.child(note.child(group.note))
                    })
                    .children(rows.iter().map(|row| Self::row(row, cx)))
            });
            div()
                .debug_selector(|| format!("shortcuts-section-{}", section.title))
                .pt_4()
                .child(div().text_size(pt(20.)).font_weight(FontWeight::SEMIBOLD).child(section.title))
                .children(groups.collect::<Vec<_>>())
                .when(ix == last, |el| el.pb(room))
        });
        let sections: Vec<_> = sections.collect();
        let nothing = sections.is_empty();
        div()
            .size_full()
            .flex()
            .flex_col()
            .text_size(theme::TEXT_UI_SIZE)
            .child(
                div()
                    .flex_none()
                    .p_3()
                    .border_b_1()
                    .border_color(colors.border)
                    .child(Input::new(&self.search).small()),
            )
            .child(
                div().flex_1().min_h_0().flex().flex_row().child(self.contents(&parts, cx)).child(
                    div()
                        .id("shortcuts-list")
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .px_4()
                        .border_l_1()
                        .border_color(colors.border)
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll)
                        .on_scroll_wheel(cx.listener(move |this, _, _, cx| {
                            if let Some(part) = parts.get(this.scroll.top_item()) {
                                this.at = *part;
                                cx.notify();
                            }
                        }))
                        .when(nothing, |el| {
                            el.child(div().pt_4().text_color(colors.text_muted).child("No shortcut has that."))
                        })
                        .children(sections),
                ),
            )
    }
}

impl Render for ShortcutsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let page = self.page(window, cx);
        div()
            .id("shortcuts")
            .key_context("Shortcuts")
            .size_full()
            .overflow_hidden()
            .bg(colors.editor_background)
            .text_color(colors.text)
            .font_family(theme::UI_FONT_FAMILY)
            .capture_key_down(cx.listener(Self::on_key))
            // It shows already, where it is.
            .on_action(|_: &OpenShortcuts, _, _| {})
            .on_action(|_: &CloseActiveTab, window, _| window.remove_window())
            .on_action(|_: &MinimizeWindow, window, _| window.minimize_window())
            .on_action(|_: &ZoomWindow, window, _| window.zoom_window())
            .on_action(|_: &ZoomIn, _, cx| zoom::step(zoom::Step::In, cx))
            .on_action(|_: &ZoomOut, _, cx| zoom::step(zoom::Step::Out, cx))
            .on_action(|_: &ResetZoom, _, cx| zoom::step(zoom::Step::Reset, cx))
            .child(zoom::zoomed(page, zoom::get(cx)))
    }
}

#[cfg(test)]
impl ShortcutsPage {
    pub(super) fn at(&self) -> Part {
        self.at
    }

    /// The names of the rows shown, and the section each is in.
    pub(super) fn rows(&self, cx: &App) -> Vec<(Part, &'static str)> {
        let found = self.found(cx).into_iter();
        let rows = found.flat_map(|(section, groups)| {
            groups.into_iter().flat_map(|(_, rows)| rows).map(move |row| (section.part, row.what))
        });
        rows.collect()
    }

    pub(super) fn shown(cx: &App) -> Option<(AnyWindowHandle, Entity<Self>)> {
        cx.try_global::<Shown>().and_then(|Shown(window, page)| Some((*window, page.upgrade()?)))
    }
}
