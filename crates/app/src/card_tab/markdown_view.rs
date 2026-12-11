//! A Markdown file's Preview ([`card::markdown`] blocks drawn as GPUI
//! elements): headings, paragraphs, lists, quotes, rules, code and
//! images. Links to other pages of the set open them in a tab, web links
//! in the browser; images are the set's files, relative to the page or to
//! the set, drawn with [`crate::live_image::file_img`] so they follow the
//! file.

use crate::zoom::pt;
use std::ops::Range;
use std::path::{Path, PathBuf};

use card::markdown::{Block, Span};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{CardCommand, CardTab};
use crate::theme;

/// The widest the text runs, as in a reader.
const MAX_WIDTH: f32 = 720.;
/// The largest an image shows.
const IMAGE_WIDTH: f32 = 520.;
const IMAGE_HEIGHT: f32 = 420.;

impl CardTab {
    /// The page as rendered Markdown, scrolling, over the editor's background.
    pub(super) fn render_markdown(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let root = self.project.read(cx).root.clone();
        let dir = self.path.parent().map(Path::to_path_buf).unwrap_or_else(|| root.clone());
        let mut text = self.text(cx);
        // A lore page's `Agent: always` and `Creature type:` lines show as
        // badges under its title.
        let page = self.is_lore(cx).then(|| card::lore::Page::new(self.path.clone(), String::new(), text.clone()));
        let always = page.as_ref().is_some_and(|page| page.always_for_agent);
        let types = page.map(|page| page.creature_types).unwrap_or_default();
        if always || !types.is_empty() {
            text = card::lore::without_badge_lines(&text);
        }
        let blocks = card::markdown::parse(&text);
        let mut body: Vec<AnyElement> = if blocks.is_empty() {
            vec![
                div()
                    .text_color(colors.text_placeholder)
                    .child(format!(
                        "This page is empty. Switch to Edit ({}) to write it, or ask the agent.",
                        crate::keys::label("secondary-e")
                    ))
                    .into_any_element(),
            ]
        } else {
            blocks.iter().enumerate().map(|(ix, block)| self.render_block(ix, block, &dir, &root, cx)).collect()
        };
        if always || !types.is_empty() {
            let under_title = matches!(blocks.first(), Some(Block::Heading { level: 1, .. }));
            let badges = div()
                .flex()
                .flex_wrap()
                .gap_2()
                .when(always, |el| el.child(always_badge(cx)))
                .when(!types.is_empty(), |el| el.child(type_badge(&types, cx)));
            body.insert(usize::from(under_title), badges.into_any_element());
        }
        if !types.is_empty() {
            body.push(self.render_cards_of_type(cx));
        }
        div()
            .id("markdown-preview")
            .size_full()
            .overflow_y_scroll()
            .bg(colors.editor_background)
            .child(
                div()
                    .max_w(pt(MAX_WIDTH))
                    .px_8()
                    .py_6()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .text_size(rems(0.9375))
                    .line_height(relative(1.55))
                    .text_color(colors.text)
                    .children(body),
            )
            .into_any_element()
    }

    fn render_block(&self, ix: usize, block: &Block, dir: &Path, root: &Path, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        match block {
            Block::Heading { level, spans } => {
                let size = match level {
                    1 => rems(1.6),
                    2 => rems(1.25),
                    3 => rems(1.05),
                    _ => rems(0.95),
                };
                div()
                    .when(*level <= 2, |el| el.pt_2())
                    .when(*level == 1, |el| el.pb_1().border_b_1().border_color(colors.border_variant))
                    .text_size(size)
                    .line_height(relative(1.25))
                    .font_weight(if *level <= 2 { FontWeight::BOLD } else { FontWeight::SEMIBOLD })
                    .child(self.render_spans(ix, spans, dir, root, cx))
                    .into_any_element()
            }
            Block::Paragraph(spans) => div().child(self.render_spans(ix, spans, dir, root, cx)).into_any_element(),
            Block::Item { depth, number, spans } => div()
                .flex()
                .flex_row()
                .gap_2()
                .pl(pt(4. + *depth as f32 * 20.))
                .child(div().flex_none().min_w(pt(14.)).text_color(colors.text_muted).child(match number {
                    Some(n) => format!("{n}."),
                    None if *depth == 0 => "•".into(),
                    None => "◦".into(),
                }))
                .child(div().flex_1().min_w_0().child(self.render_spans(ix, spans, dir, root, cx)))
                .into_any_element(),
            Block::Quote(spans) => div()
                .pl_3()
                .border_l_2()
                .border_color(colors.border)
                .text_color(colors.text_muted)
                .italic()
                .child(self.render_spans(ix, spans, dir, root, cx))
                .into_any_element(),
            Block::Rule => div().h(px(1.)).my_2().bg(colors.border_variant).into_any_element(),
            Block::Code(code) => div()
                .p_3()
                .rounded(pt(6.))
                .bg(colors.element_background)
                .font_family(theme::BUFFER_FONT_FAMILY)
                .text_size(rems(0.8125))
                .whitespace_normal()
                .children(code.lines().map(|line| div().child(line.to_string())))
                .into_any_element(),
            Block::Image { alt, src } => match image_path(src, dir, root) {
                Some(path) => div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child({
                        let (width, height) = image_size(&path);
                        crate::live_image::file_img(path, cx).w(pt(width)).h(pt(height))
                    })
                    .when(!alt.is_empty(), |el| {
                        el.child(
                            div().text_size(theme::TEXT_UI_SM_SIZE).text_color(colors.text_muted).child(alt.clone()),
                        )
                    })
                    .into_any_element(),
                None => div()
                    .text_color(colors.text_placeholder)
                    .child(format!("[image not found: {src}]"))
                    .into_any_element(),
            },
        }
    }

    /// One block's text, styled, its links clickable.
    fn render_spans(&self, ix: usize, spans: &[Span], dir: &Path, root: &Path, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme::colors(cx);
        let mut text = String::new();
        let mut highlights: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
        let mut links: Vec<(Range<usize>, Link)> = Vec::new();
        for span in spans {
            let start = text.len();
            text.push_str(&span.text);
            let range = start..text.len();
            let mut style = HighlightStyle::default();
            if span.bold {
                style.font_weight = Some(FontWeight::BOLD);
            }
            if span.italic {
                style.font_style = Some(FontStyle::Italic);
            }
            if span.code {
                style.background_color = Some(colors.element_background);
                style.color = Some(colors.text_accent);
            }
            if let Some(target) = &span.link {
                style.color = Some(colors.text_accent);
                style.underline =
                    Some(UnderlineStyle { thickness: px(1.), color: Some(colors.text_accent), wavy: false });
                if let Some(link) = Link::resolve(target, dir, root) {
                    links.push((range.clone(), link));
                }
            }
            if style != HighlightStyle::default() && !range.is_empty() {
                highlights.push((range, style));
            }
        }
        let styled = StyledText::new(text).with_highlights(highlights);
        if links.is_empty() {
            return styled.into_any_element();
        }
        let (ranges, targets): (Vec<_>, Vec<_>) = links.into_iter().unzip();
        let this = cx.entity().downgrade();
        InteractiveText::new(("md-text", ix), styled)
            .on_click(ranges, move |ix, _, cx| match &targets[ix] {
                Link::File(path) => {
                    let path = path.clone();
                    this.update(cx, |_, cx| cx.emit(CardCommand::Open(path))).ok();
                }
                Link::Web(url) => cx.open_url(url),
            })
            .into_any_element()
    }
}

/// Where a link goes.
enum Link {
    File(PathBuf),
    Web(String),
}

impl Link {
    /// A web address, or a file of the set: relative to the page, to
    /// `lore/` or to the set, `.md` added to a page id (`characters/keiga`).
    fn resolve(target: &str, dir: &Path, root: &Path) -> Option<Link> {
        if target.starts_with("http://") || target.starts_with("https://") {
            return Some(Link::Web(target.to_string()));
        }
        let target = target.split('#').next().unwrap_or_default();
        if target.is_empty() || target.contains("..") {
            return None;
        }
        let lore = card::folders::lore_dir(root);
        [dir, lore.as_path(), root]
            .iter()
            .flat_map(|base| [base.join(target), base.join(format!("{target}.md"))])
            .find(|path| path.is_file())
            .map(Link::File)
    }
}

/// How big an image shows: its own size, at most [`IMAGE_WIDTH`] wide
/// and [`IMAGE_HEIGHT`] high, keeping its shape (read from its header).
/// "Always read by the agent", for a lore page marked `Agent: always`.
fn always_badge(cx: &App) -> AnyElement {
    badge(
        "lore-always-badge",
        "Always read by the agent".into(),
        "The line “Agent: always”: the agent gets this page in full with every request",
        cx,
    )
}

/// "Creature type: Dragon", for a lore page with that line.
fn type_badge(types: &[String], cx: &App) -> AnyElement {
    let label = match types.len() {
        1 => "Creature type",
        _ => "Creature types",
    };
    badge(
        "lore-type-badge",
        format!("{label}: {}", types.join(", ")),
        "The line “Creature type:”: the page is about the cards of that type, listed below, and the agent \
         reads it with a request about one of them",
        cx,
    )
}

fn badge(id: &'static str, text: String, tooltip: &'static str, cx: &App) -> AnyElement {
    let colors = theme::colors(cx);
    div()
        .id(id)
        .flex()
        .child(
            div()
                .px_2()
                .py(px(1.))
                .rounded(pt(4.))
                .border_1()
                .border_color(colors.border)
                .bg(colors.element_background)
                .text_size(theme::TEXT_UI_SM_SIZE)
                .text_color(colors.text_muted)
                .child(text),
        )
        .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(tooltip).build(window, cx))
        .into_any_element()
}

fn image_size(path: &Path) -> (f32, f32) {
    let (w, h) = image::ImageReader::open(path)
        .ok()
        .and_then(|reader| reader.with_guessed_format().ok())
        .and_then(|reader| reader.into_dimensions().ok())
        .filter(|(w, h)| *w > 0 && *h > 0)
        .unwrap_or((4, 3));
    let (w, h) = (w as f32, h as f32);
    let scale = (IMAGE_WIDTH / w).min(IMAGE_HEIGHT / h).min(1.);
    let scale = if w < 8. { IMAGE_WIDTH / w } else { scale };
    (w * scale, h * scale)
}

/// An image's file: relative to the page's folder, else to the set.
fn image_path(src: &str, dir: &Path, root: &Path) -> Option<PathBuf> {
    if src.contains("..") || src.starts_with("http") {
        return None;
    }
    [dir.join(src), root.join(src)].into_iter().find(|path| path.is_file())
}
