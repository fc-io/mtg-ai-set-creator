//! Selectable read-only text outside the agent panel: the History view's
//! diff, the set History's commits, the Archive's entries, the Resolve
//! changes page's values and a card's lints. The text is in the window's
//! text selection (`gpui_kit::base::SelectableText`): drag across lines,
//! double-click a word, triple-click a line. A [`Pane`] holds the focus a
//! click in it takes, so ⌘C (Ctrl+C) copies what is selected there, and
//! gives it a right-click menu with Copy.
//!
//! A pane of lines ([`Pane::lines`], a diff or plain text) has a gutter of
//! line numbers and `+`/`−` signs that isn't selectable and isn't copied;
//! its menu adds Copy All, Copy as Diff (the selected lines with their
//! signs) and Select All (also ⌘A / Ctrl+A in the pane).

use std::cell::Cell;
use std::rc::Rc;

use card::diff::{DiffLine, LineKind};
use gpui_kit::base::{SelectableText, TextSelection};
use gpui_kit::component::input::{Copy, SelectAll};
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::theme;
use crate::zoom::pt;

/// Added and removed lines' colours.
pub const ADDED: u32 = 0xa1c181;
pub const REMOVED: u32 = 0xd07277;
/// The key context of a pane, for its ⌘C and ⌘A.
const CONTEXT: &str = "Selectable";

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("secondary-c", Copy, Some(CONTEXT)),
        KeyBinding::new("secondary-a", SelectAll, Some(CONTEXT)),
    ]);
}

/// `text` as selectable text in its parent's style; put it in a
/// [`Pane::region`] for ⌘C and the menu.
pub fn text(id: impl Into<ElementId>, text: impl Into<SharedString>) -> SelectableText {
    SelectableText::new(id, text)
}

/// A line as copied: a gap as "…".
fn plain_line(line: &DiffLine) -> &str {
    if line.kind == LineKind::Gap { "…" } else { &line.text }
}

/// `lines` as plain text, without the gutter.
pub fn plain_text(lines: &[DiffLine]) -> String {
    lines.iter().map(plain_line).collect::<Vec<_>>().join("\n")
}

/// `lines` as a diff: `+`, `-` or a space before each, a gap as `@@ … @@`.
pub fn diff_text(lines: &[DiffLine]) -> String {
    let line = |line: &DiffLine| match line.kind {
        LineKind::Same => format!(" {}", line.text),
        LineKind::Added => format!("+{}", line.text),
        LineKind::Removed => format!("-{}", line.text),
        LineKind::Gap => format!("@@ {} @@", line.text),
    };
    lines.iter().map(line).collect::<Vec<_>>().join("\n")
}

/// What the window's selection takes in of a pane's lines.
#[derive(Debug, PartialEq)]
pub struct Selected {
    /// The first and last line it touches.
    pub first: usize,
    pub last: usize,
    /// The selected text, with the blank lines in it.
    pub text: String,
}

/// Finds `selected` (the window's selected text: each line's selected
/// part, the blank ones left out, joined by line breaks) in `lines`, and
/// puts back the blank lines and gaps between. `None` when it isn't from
/// these lines. Text that is on several lines matches the first.
pub fn selection(lines: &[DiffLine], selected: &str) -> Option<Selected> {
    let runs: Vec<usize> =
        (0..lines.len()).filter(|&ix| lines[ix].kind != LineKind::Gap && !lines[ix].text.trim().is_empty()).collect();
    let pieces: Vec<&str> = selected.split('\n').collect();
    let count = pieces.len();
    if count > runs.len() {
        return None;
    }
    let text = |ix: usize| lines[ix].text.as_str();
    (0..=runs.len() - count).find_map(|start| {
        let span = &runs[start..start + count];
        let (first, last) = (span[0], span[count - 1]);
        let fits = if count == 1 {
            text(first).contains(pieces[0])
        } else {
            text(first).ends_with(pieces[0])
                && text(last).starts_with(pieces[count - 1])
                && (1..count - 1).all(|piece| text(span[piece]) == pieces[piece])
        };
        fits.then(|| {
            let text = if count == 1 {
                pieces[0].to_string()
            } else {
                let mut parts = vec![pieces[0]];
                parts.extend(lines[first + 1..last].iter().map(plain_line));
                parts.push(pieces[count - 1]);
                parts.join("\n")
            };
            Selected { first, last, text }
        })
    })
}

/// A view's selectable text: the focus a click in it takes, and whether
/// its lines are all selected (Select All).
#[derive(Clone)]
pub struct Pane {
    focus: FocusHandle,
    all: Rc<Cell<bool>>,
}

impl Pane {
    pub fn new(cx: &mut App) -> Self {
        Self { focus: cx.focus_handle(), all: Rc::default() }
    }

    /// What Copy (or Copy as Diff) copies: everything after Select All,
    /// else what is selected, else nothing.
    pub(crate) fn copied(
        &self,
        lines: Option<&[DiffLine]>,
        as_diff: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<String> {
        let whole = |lines: &[DiffLine]| if as_diff { diff_text(lines) } else { plain_text(lines) };
        if let Some(lines) = lines.filter(|_| self.all.get()) {
            return Some(whole(lines));
        }
        let selected = TextSelection::selected_text(window, cx);
        if selected.trim().is_empty() {
            return None;
        }
        Some(match lines.and_then(|lines| Some((lines, selection(lines, &selected)?))) {
            Some((lines, found)) if as_diff => diff_text(&lines[found.first..=found.last]),
            Some((_, found)) => found.text,
            None => selected.trim().to_string(),
        })
    }

    fn select_all(&self, window: &mut Window, cx: &mut App) {
        TextSelection::clear(window, cx);
        self.all.set(true);
        window.focus(&self.focus, cx);
        window.refresh();
    }

    /// `el` with the pane's focus, ⌘C and its menu: Copy.
    pub fn region(&self, el: Stateful<Div>) -> AnyElement {
        self.wrap(el, None)
    }

    /// `lines` (a diff, or plain text as `Same` lines) in the buffer font,
    /// coloured as a diff, with a gutter of numbers and signs when
    /// `gutter`; `name` tells the lines' views apart.
    pub fn lines(
        &self,
        name: &'static str,
        lines: Vec<DiffLine>,
        gutter: bool,
        window: &Window,
        cx: &App,
    ) -> Stateful<Div> {
        let colors = theme::colors(cx);
        let all = self.all.get() && self.focus.contains_focused(window, cx);
        let highlight = gpui_kit::base::Theme::global(cx).tokens.colors.selection;
        let rows: Vec<_> = lines
            .iter()
            .enumerate()
            .map(|(ix, line)| {
                // The version's lines read as "−" (now gone) and the text now's as "+".
                let (sign, color, bg) = match line.kind {
                    LineKind::Same => (" ", colors.text_muted, None),
                    LineKind::Removed => ("−", rgb(REMOVED).into(), Some(rgba(REMOVED << 8 | 0x26))),
                    LineKind::Added => ("+", rgb(ADDED).into(), Some(rgba(ADDED << 8 | 0x26))),
                    LineKind::Gap => ("", colors.text_placeholder, None),
                };
                let number = line.new.or(line.old).map(|n| n.to_string()).unwrap_or_default();
                let shown = if line.text.is_empty() { " ".to_string() } else { line.text.clone() };
                div()
                    .id((name, ix))
                    .flex()
                    .flex_row()
                    .gap_2()
                    .px_3()
                    .when_some(bg, |el, bg| el.bg(bg))
                    .text_color(color)
                    .when(gutter, |el| {
                        el.child(div().w(pt(36.)).flex_none().text_color(colors.text_placeholder).child(number))
                            .child(div().w(pt(12.)).flex_none().child(sign))
                    })
                    .child(if line.kind == LineKind::Gap {
                        div().italic().child(format!("… {}", line.text))
                    } else {
                        div().flex_1().min_w_0().flex().flex_row().child(
                            div().min_w_0().when(all, |el| el.bg(highlight)).child(
                                text(ElementId::named_usize(format!("{name}-text"), ix), shown)
                                    .document_order(ix as u64),
                            ),
                        )
                    })
                    .test_support()
            })
            .collect();
        let lines = Rc::new(lines);
        let el = div().id(name).font_family(theme::BUFFER_FONT_FAMILY).children(rows);
        let pane = self.clone();
        let select = lines.clone();
        let el = el.on_action(move |_: &SelectAll, window, cx| {
            if !select.is_empty() {
                pane.select_all(window, cx)
            }
        });
        // `wrap` gives it the rest; keep the id for tests and the menu.
        div().id(SharedString::from(format!("{name}-pane"))).child(self.wrap(el, Some(lines)))
    }

    fn wrap(&self, el: Stateful<Div>, lines: Option<Rc<Vec<DiffLine>>>) -> AnyElement {
        let pane = self.clone();
        let copy_lines = lines.clone();
        let el = el
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .on_mouse_down(MouseButton::Left, {
                let pane = self.clone();
                // A field in it (the AI merge's editor) keeps the focus it
                // took; its ⌘C comes here when it has nothing selected.
                move |_, window, cx| {
                    pane.all.set(false);
                    if !pane.focus.contains_focused(window, cx) {
                        window.focus(&pane.focus, cx);
                    }
                }
            })
            .on_action(move |_: &Copy, window, cx| {
                match pane.copied(copy_lines.as_deref().map(Vec::as_slice), false, window, cx) {
                    Some(text) => cx.write_to_clipboard(ClipboardItem::new_string(text)),
                    None => cx.propagate(),
                }
            });
        let pane = self.clone();
        el.context_menu(move |menu: PopupMenu, _, _| {
            let lines = lines.clone();
            let (copy, all, diff, select) = (pane.clone(), lines.clone(), pane.clone(), pane.clone());
            let changes = lines.as_ref().is_some_and(|lines| lines.iter().any(|line| line.kind != LineKind::Same));
            let menu = menu.item(PopupMenuItem::new("Copy").on_click({
                let lines = lines.clone();
                move |_, window, cx| {
                    let text = copy
                        .copied(lines.as_deref().map(Vec::as_slice), false, window, cx)
                        .or_else(|| lines.as_deref().map(|lines| plain_text(lines)));
                    if let Some(text) = text {
                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                    }
                }
            }));
            let Some(lines) = lines else { return menu };
            let diff_lines = lines.clone();
            menu.item(PopupMenuItem::new("Copy All").on_click(move |_, _, cx| {
                if let Some(lines) = &all {
                    cx.write_to_clipboard(ClipboardItem::new_string(plain_text(lines)));
                }
            }))
            .when(changes, |menu| {
                menu.item(PopupMenuItem::new("Copy as Diff").on_click(move |_, window, cx| {
                    let text =
                        diff.copied(Some(&diff_lines), true, window, cx).unwrap_or_else(|| diff_text(&diff_lines));
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }))
            })
            .separator()
            .item(PopupMenuItem::new("Select All").on_click(move |_, window, cx| select.select_all(window, cx)))
        })
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{Selected, diff_text, plain_text, selection};
    use card::diff::{DiffLine, LineKind};

    fn line(kind: LineKind, text: &str) -> DiffLine {
        DiffLine { kind, text: text.into(), old: None, new: None }
    }

    fn sample() -> Vec<DiffLine> {
        vec![
            line(LineKind::Same, "name = \"Serra Angel\""),
            line(LineKind::Removed, "mana_cost = \"{3}{W}{W}\""),
            line(LineKind::Added, "mana_cost = \"{2}{W}\""),
            line(LineKind::Same, ""),
            line(LineKind::Gap, "12 unchanged lines"),
            line(LineKind::Same, "power = 4"),
        ]
    }

    #[test]
    fn copies_without_the_gutter() {
        let lines = sample();
        assert_eq!(
            plain_text(&lines),
            "name = \"Serra Angel\"\nmana_cost = \"{3}{W}{W}\"\nmana_cost = \"{2}{W}\"\n\n…\npower = 4"
        );
        // A drag from the middle of the first line to the middle of the
        // last: the window's text leaves out the blank line and the gap.
        let found = selection(&lines, "Angel\"\nmana_cost = \"{3}{W}{W}\"\nmana_cost = \"{2}{W}\"\npower").unwrap();
        assert_eq!(
            found,
            Selected {
                first: 0,
                last: 5,
                text: "Angel\"\nmana_cost = \"{3}{W}{W}\"\nmana_cost = \"{2}{W}\"\n\n…\npower".into()
            }
        );
        let word = selection(&lines, "{2}").unwrap();
        assert_eq!((word.first, word.last, word.text.as_str()), (2, 2, "{2}"));
        assert_eq!(selection(&lines, "not here"), None);
    }

    #[test]
    fn copies_as_a_diff() {
        let lines = sample();
        assert_eq!(
            diff_text(&lines),
            " name = \"Serra Angel\"\n-mana_cost = \"{3}{W}{W}\"\n+mana_cost = \"{2}{W}\"\n \n@@ 12 unchanged lines @@\n power = 4"
        );
        let found = selection(&lines, "{W}\"\nmana_cost").unwrap();
        assert_eq!(diff_text(&lines[found.first..=found.last]), "-mana_cost = \"{3}{W}{W}\"\n+mana_cost = \"{2}{W}\"");
    }
}
