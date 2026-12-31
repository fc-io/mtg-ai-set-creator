//! The art batch's progress as the set page and a style file's Preview
//! draw it: a strip with the batch's title, a
//! filling bar, its count and the card drawing, a tick per card, the
//! failed count with Retry failed, Cancel all and Details; and the button
//! that started it as a spinner, its state and Cancel. [`ArtProgress`] is
//! read from the workspace's batch (`Workspace::art_progress`), the one
//! the status bar and the batch panel draw, so every page shows it however
//! the batch was started, and it survives switching tabs. The controls ask
//! for a [`ProgressAction`], which the workspace runs.

use std::time::Duration;

use crate::zoom::pt;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::art::batch::{Batch, Status};
use crate::set_overview::ProgressAction;
use crate::theme;

/// A done tick: the set page's "on target" green.
const DONE: u32 = 0x98c379;
/// Cancel next to a spinner: the set page's "under target" red.
const STOP: u32 = 0xe06c75;

/// One card of the batch, as a tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    Pending,
    Running,
    Done,
    Failed,
    Cancelled,
}

/// The art batch as a page draws it.
#[derive(Clone, Debug, PartialEq)]
pub struct ArtProgress {
    /// A style batch's style id; `None` for the cards without art.
    pub style: Option<String>,
    /// The style's name, as its page shows it.
    pub style_name: String,
    /// "3/12 · Counterspell…" while drawing, then "11 done, 1 failed".
    pub line: String,
    pub fraction: f32,
    pub running: bool,
    /// Waiting for the agent's art prompts before drawing.
    pub waiting: bool,
    pub failed: usize,
    pub ticks: Vec<Tick>,
}

impl ArtProgress {
    /// `style`: a style batch's id and name.
    pub fn new(batch: &Batch, waiting: bool, style: Option<(String, String)>) -> Self {
        let (style, style_name) = style.map_or((None, String::new()), |(id, name)| (Some(id), name));
        let ticks = batch
            .items
            .iter()
            .map(|item| match item.status {
                Status::Pending => Tick::Pending,
                Status::Running => Tick::Running,
                Status::Done(_) => Tick::Done,
                Status::Failed(_) => Tick::Failed,
                Status::Cancelled => Tick::Cancelled,
            })
            .collect();
        Self {
            style,
            style_name,
            line: if waiting { "asking the agent for art prompts first…".into() } else { batch.count_line() },
            fraction: batch.fraction(),
            running: waiting || !batch.is_finished(),
            waiting,
            failed: batch.counts().failed,
            ticks,
        }
    }

    /// Whether it is drawing in style `id` now: a style Preview's
    /// "Draw all art in this style…" turns into its spinner and Cancel.
    pub fn draws_in(&self, id: &str) -> bool {
        self.running && self.style.as_deref() == Some(id)
    }

    /// The strip's title: "Drawing art in Ink wash", or "Art for cards
    /// without art". On a style's page (`here`), a batch in another style
    /// says so.
    pub fn title(&self, here: Option<&str>) -> String {
        let name = &self.style_name;
        match &self.style {
            None => "Art for cards without art".into(),
            Some(style) if here.is_none_or(|here| here == style) => format!("Drawing art in {name}"),
            Some(_) => format!("Drawing art in {name} (another style)"),
        }
    }
}

/// A pulsing dot: work on its way.
pub fn spinner(id: &'static str, color: Hsla) -> AnimationElement<Div> {
    div().flex_none().size(pt(8.)).rounded_full().bg(color).with_animation(
        SharedString::from(format!("{id}-spinner")),
        Animation::new(Duration::from_millis(900)).repeat().with_easing(pulsating_between(0.25, 1.0)),
        |dot, delta| dot.opacity(delta),
    )
}

/// A button while its action runs: a spinner, `state` and `stop`.
pub fn running_button(id: &'static str, state: &'static str, stop: &'static str, cx: &App) -> Stateful<Div> {
    let colors = theme::colors(cx);
    div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .gap_1p5()
        .px_2()
        .py_0p5()
        .rounded(pt(4.))
        .border_1()
        .border_color(colors.border_focused)
        .bg(colors.ghost_element_selected)
        .text_size(theme::TEXT_UI_SM_SIZE)
        .text_color(colors.text)
        .hover(|el| el.bg(colors.ghost_element_hover))
        .cursor_pointer()
        .child(spinner(id, colors.border_focused))
        .child(state)
        .child(div().text_color(colors.text_muted).child("·"))
        .child(div().text_color(rgb(STOP)).child(stop))
}

/// The box the strip's rows sit in.
pub fn strip(cx: &App) -> Div {
    let colors = theme::colors(cx);
    div()
        .flex()
        .flex_col()
        .gap_2()
        .px_3()
        .py_2()
        .rounded(pt(6.))
        .bg(colors.panel_background)
        .border_1()
        .border_color(colors.border_variant)
}

/// One row of the strip.
pub fn row() -> Div {
    div().flex().flex_row().items_center().gap_3().text_size(theme::TEXT_UI_SM_SIZE)
}

/// A link of the strip, asking for `action`.
pub fn link<V: 'static>(
    id: &'static str,
    label: &'static str,
    action: ProgressAction,
    on: impl Fn(ProgressAction, &mut Context<V>) + 'static,
    cx: &mut Context<V>,
) -> Stateful<Div> {
    let colors = theme::colors(cx);
    let link = div()
        .id(id)
        .flex_none()
        .text_color(colors.border_focused)
        .cursor_pointer()
        .hover(|el| el.underline())
        .child(label);
    let click = cx.listener(move |_, _, _, cx| on(action, cx));
    if matches!(action, ProgressAction::RetryArt) {
        crate::ai_gate::gate(link, crate::ai_gate::Need::Image, cx, click)
    } else {
        link.on_click(click)
    }
}

/// The art batch's rows: `title`, the bar and the line, the failed count
/// with Retry failed, Cancel all, Details (✕ once it ended), and a tick
/// per card under them. `stacked` (a narrow page): the title and the line
/// on one row, the bar and the links under them. `on` runs what they ask
/// for.
pub fn art_rows<V: 'static>(
    art: &ArtProgress,
    title: String,
    stacked: bool,
    on: impl Fn(ProgressAction, &mut Context<V>) + Clone + 'static,
    cx: &mut Context<V>,
) -> Div {
    let colors = theme::colors(cx);
    let ticks = div().flex().flex_row().flex_wrap().gap(pt(2.)).max_w(pt(360.)).children(
        art.ticks.iter().enumerate().map(|(ix, tick)| {
            let (color, opacity) = match tick {
                Tick::Pending => (colors.text_placeholder, 0.35),
                Tick::Running => (colors.border_focused, 1.),
                Tick::Done => (rgb(DONE).into(), 1.),
                Tick::Failed => (colors.error, 1.),
                Tick::Cancelled => (colors.text_placeholder, 0.15),
            };
            let square = div().size(pt(7.)).rounded(pt(1.5)).bg(color).opacity(opacity);
            if matches!(tick, Tick::Running) {
                square
                    .with_animation(
                        SharedString::from(format!("art-tick-{ix}")),
                        Animation::new(Duration::from_millis(900)).repeat().with_easing(pulsating_between(0.3, 1.0)),
                        |square, delta| square.opacity(delta),
                    )
                    .into_any_element()
            } else {
                square.into_any_element()
            }
        }),
    );
    let title = div().flex_none().whitespace_nowrap().text_color(colors.text_muted).child(title);
    let line = div()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .text_color(colors.text)
        .child(art.line.clone());
    let bar = if art.waiting { indeterminate("art-bar", &colors) } else { bar(art.fraction, &colors) };
    let links =
        |row: Div, cx: &mut Context<V>| {
            row.when(art.failed > 0, |el| {
                el.child(div().flex_none().text_color(colors.error).child(format!("{} failed", art.failed)))
                    .child(link("art-retry", "Retry failed", ProgressAction::RetryArt, on.clone(), cx))
            })
            .when(art.running, |el| {
                el.child(link("art-cancel", "Cancel all", ProgressAction::CancelArt, on.clone(), cx))
            })
            .child(link("art-panel", "Details", ProgressAction::OpenArtPanel, on.clone(), cx))
            .when(!art.running, |el| el.child(link("art-dismiss", "✕", ProgressAction::DismissArt, on.clone(), cx)))
        };
    if stacked {
        return div()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(row().gap_2().child(title).child(line))
            .child(links(row().child(bar).child(div().flex_1()), cx))
            .child(ticks);
    }
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(links(row().child(title.min_w(pt(150.))).child(bar).child(line), cx))
        .child(div().pl(pt(162.)).child(ticks))
}

const BAR_WIDTH: f32 = 160.;

fn track(colors: &theme::ThemeColors) -> Div {
    div().relative().flex_none().w(pt(BAR_WIDTH)).h(pt(6.)).rounded(pt(3.)).overflow_hidden().bg(colors.border)
}

/// A bar `fraction` full.
pub fn bar(fraction: f32, colors: &theme::ThemeColors) -> Div {
    track(colors).child(div().h_full().w(relative(fraction.clamp(0., 1.))).bg(colors.border_focused))
}

/// A bar with a segment sliding across: waiting, with no way to tell how
/// long.
pub fn indeterminate(id: &'static str, colors: &theme::ThemeColors) -> Div {
    track(colors).child(
        div().absolute().top_0().h_full().w(relative(0.3)).rounded(pt(3.)).bg(colors.border_focused).with_animation(
            id,
            Animation::new(Duration::from_millis(1400)).repeat().with_easing(bounce(ease_in_out)),
            |segment, delta| segment.left(relative(delta * 0.7)),
        ),
    )
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use card::art_missing::MissingArt;

    use super::{ArtProgress, Batch, Tick};

    fn batch(names: &[&str]) -> Batch {
        let missing = names.iter().map(|name| MissingArt {
            path: PathBuf::from(format!("card/{name}.toml")),
            name: name.to_string(),
            face: 0,
            has_prompt: true,
        });
        Batch::new(missing, 1)
    }

    #[test]
    fn a_style_batch_is_titled_by_its_style_and_drawn_in_it() {
        let mut batch = batch(&["Bolt", "Ox", "Elf"]);
        batch.start_next();
        batch.finish(0, Ok("art/bolt.png".into()));
        batch.start_next();
        let art = ArtProgress::new(&batch, false, Some(("ink".into(), "Ink wash".into())));
        assert_eq!(art.line, "2/3 · Ox…");
        assert_eq!(art.ticks, [Tick::Done, Tick::Running, Tick::Pending]);
        assert!(art.running);
        assert!(art.draws_in("ink"));
        assert!(!art.draws_in("pencil"));
        assert_eq!(art.title(None), "Drawing art in Ink wash");
        assert_eq!(art.title(Some("ink")), "Drawing art in Ink wash");
        assert_eq!(art.title(Some("pencil")), "Drawing art in Ink wash (another style)");
    }

    #[test]
    fn the_missing_art_batch_is_labelled_on_a_styles_page() {
        let mut batch = batch(&["Bolt", "Ox"]);
        batch.start_next();
        let art = ArtProgress::new(&batch, false, None);
        assert!(art.running);
        assert!(!art.draws_in("ink"), "no style's button spins for it");
        assert_eq!(art.title(Some("ink")), "Art for cards without art");
        assert_eq!(art.title(None), "Art for cards without art");
        let waiting = ArtProgress::new(&batch, true, None);
        assert_eq!(waiting.line, "asking the agent for art prompts first…");
    }

    #[test]
    fn a_finished_batch_stops_spinning_and_counts_its_failures() {
        let mut batch = batch(&["Bolt", "Ox"]);
        batch.start_next();
        batch.finish(0, Err("refused".into()));
        batch.start_next();
        batch.finish(1, Ok("art/ox.png".into()));
        let art = ArtProgress::new(&batch, false, Some(("ink".into(), "Ink wash".into())));
        assert!(!art.running);
        assert!(!art.draws_in("ink"));
        assert_eq!(art.failed, 1);
        assert_eq!(art.fraction, 1.);
        assert_eq!(art.line, "1 done, 1 failed");
    }
}
