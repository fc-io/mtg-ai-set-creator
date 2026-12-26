//! Selectable text in the panel: messages, diffs, a balance check's cards
//! and errors are read-only text views (`gpui_kit::base::text::TextView`)
//! in the window's text selection, so they can be selected with the mouse
//! (drag, double-click a word, triple-click a paragraph) and copied with
//! ⌘C or the right-click menu. Mana symbols are inline images that copy
//! as `{W}` ([`crate::agent::mana_text::to_markdown`]). Each message also
//! has Copy, for the whole message as text ([`message_text`]).

use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;

use gpui_kit::base::text::{
    InlineElement, InlineRenderContext, MarkdownExtensions, MarkdownNode, MarkdownParseContext, MarkdownPlugin,
    TextView, TextViewStyle, markdown_ast,
};
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{AgentPanel, Message};
use crate::agent::review::{ReviewKind, ReviewStatus};
use crate::agent::{card_links, mana_text};
use crate::theme;
use crate::workspace::Workspace;

/// How long a message's Copy says "Copied".
const COPIED_FOR: Duration = Duration::from_millis(1500);

/// Draws `![{W}](<mana:W>)` as the symbol; copies it as `{W}`.
struct ManaPlugin;

impl MarkdownPlugin for ManaPlugin {
    fn name(&self) -> &str {
        "mana"
    }

    fn parse(&self, node: &markdown_ast::Node, _: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        let markdown_ast::Node::Image(image) = node else { return None };
        let symbol = image.url.strip_prefix("mana:")?;
        let text = format!("{{{symbol}}}");
        Some(MarkdownNode::new("mana", ()).text(text.clone()).markdown(text))
    }

    fn render_inline(
        &self,
        node: &MarkdownNode,
        context: &InlineRenderContext,
        _: &mut Window,
        _: &mut App,
    ) -> Option<InlineElement> {
        let image = mana_text::symbol_img(node.as_text())?;
        let size = context.font_size();
        let el = img(image).w(size * (108. / 110.)).h(size).mx(px(0.5));
        Some(InlineElement::new(el).with_baseline(size * 0.85))
    }
}

/// One set of extensions for every view, so a frame doesn't parse anew.
static EXTENSIONS: LazyLock<MarkdownExtensions> =
    LazyLock::new(|| MarkdownExtensions::default().plugin(ManaPlugin).parser_revision(1));

/// `text` (Markdown from [`mana_text::to_markdown`]) as a selectable view
/// in `color`; its size is the parent's.
pub(super) fn view(id: impl Into<ElementId>, markdown: String, color: Hsla, cx: &App) -> TextView {
    let style = TextViewStyle::from_theme(&gpui_kit::base::Theme::global(cx))
        .with_foreground(color)
        .with_link(theme::colors(cx).border_focused)
        .with_paragraph_gap(rems(0.5));
    TextView::markdown(id, markdown).markdown_extensions(EXTENSIONS.clone()).style(style).selectable(true)
}

/// [`view`] whose card links ([`card_links::SCHEME`]) open the set's file
/// in `workspace` on a left click; other links open as the view's would.
pub(super) fn linked_view(
    id: impl Into<ElementId>,
    markdown: String,
    color: Hsla,
    workspace: WeakEntity<Workspace>,
    cx: &App,
) -> TextView {
    view(id, markdown, color, cx).on_link_click(link_handler(workspace))
}

/// What a click on a link in an answer does.
pub(super) fn link_handler(
    workspace: WeakEntity<Workspace>,
) -> impl Fn(&SharedString, &ClickEvent, &mut Window, &mut App) + Send + Sync + 'static {
    move |url, event, window, cx| {
        let opens = match event {
            ClickEvent::Mouse(click) => matches!(click.up.button, MouseButton::Left | MouseButton::Middle),
            ClickEvent::Keyboard(_) => true,
            ClickEvent::Touch(click) => !click.long_press,
        };
        if !opens {
            return;
        }
        match card_links::target(url) {
            Some(rel) => {
                let rel = rel.to_string();
                workspace.update(cx, |workspace, cx| workspace.open_set_file(&rel, window, cx)).ok();
            }
            None => cx.open_url(url),
        }
    }
}

/// Literal `text` (no Markdown in it) as a selectable view.
pub(super) fn literal(id: impl Into<ElementId>, text: &str, color: Hsla, cx: &App) -> TextView {
    view(id, mana_text::to_markdown(text, true), color, cx)
}

/// Literal `text`, struck through, as a selectable view.
pub(super) fn struck(id: impl Into<ElementId>, text: &str, color: Hsla, cx: &App) -> TextView {
    view(id, format!("~~{}~~", mana_text::to_markdown(text, true)), color, cx)
}

/// The whole message as plain text, as Copy copies it: its text (an
/// agent's as the Markdown it wrote, `[[Card]]` without its brackets;
/// symbols as `{W}`), a balance check's cards, the review list and the
/// chips with their changes.
pub(super) fn message_text(message: &Message, root: Option<&Path>) -> String {
    let mut parts = Vec::new();
    if !message.text.is_empty() {
        // An answer's `[[Card]]` as the chat shows it.
        parts.push(match message.role {
            super::Role::Agent => card_links::linkify(&message.text, &Default::default()),
            _ => message.text.to_string(),
        });
    }
    if !message.similar.is_empty() {
        let cards: Vec<_> = message
            .similar
            .iter()
            .map(|real| {
                let details = [real.type_line.clone(), real.stats(), real.rarity.clone(), real.set_name.clone()]
                    .into_iter()
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · ");
                let name = [real.name.as_str(), real.mana_cost.as_str()].join(" ");
                format!("- {} — {details}\n  {}", name.trim(), real.oracle_text.replace('\n', " / "))
            })
            .collect();
        parts.push(cards.join("\n"));
    }
    if !message.review.is_empty() {
        let items: Vec<_> = message
            .review
            .iter()
            .map(|item| {
                let what = item.what();
                let status = match item.status {
                    ReviewStatus::Pending => " (not written)",
                    ReviewStatus::Accepted if message.undone => " (undone)",
                    ReviewStatus::Accepted => "",
                    ReviewStatus::Rejected => " (rejected)",
                };
                let file = match (item.rename(), item.file.is_empty()) {
                    (Some((from, to)), _) => format!(" ({from} → {to})"),
                    (None, true) => String::new(),
                    (None, false) => format!(" ({})", item.file),
                };
                let mut lines = vec![format!("{what}: {}{file}{status}", item.title)];
                for change in &item.changes {
                    let value = |text: &Option<String>| text.clone().unwrap_or_else(|| "—".into()).replace('\n', " / ");
                    let label = match item.kind {
                        ReviewKind::Lore | ReviewKind::Print => change.field.clone(),
                        _ => format!("{}:", change.field),
                    };
                    lines.push(match (&change.before, item.kind) {
                        (Some(_), kind) if kind != ReviewKind::Create => {
                            format!("  {label} {} → {}", value(&change.before), value(&change.after))
                        }
                        _ => format!("  {label} {}", value(&change.after)),
                    });
                }
                if item.art > 0 {
                    lines.push(format!("  Generate {} art image{}", item.art, if item.art == 1 { "" } else { "s" }));
                }
                lines.join("\n")
            })
            .collect();
        parts.push(items.join("\n"));
    }
    if !message.applied.is_empty() {
        let chips: Vec<_> = message
            .applied
            .iter()
            .map(|applied| {
                let path = match root {
                    Some(root) => applied.path.strip_prefix(root).unwrap_or(&applied.path),
                    None => &applied.path,
                };
                let mut lines = vec![format!("{} {}", applied.verb, path.display())];
                lines.extend(applied.changes.iter().map(|change| format!("  {change}")));
                lines.join("\n")
            })
            .collect();
        parts.push(chips.join("\n"));
    }
    parts.join("\n\n")
}

impl AgentPanel {
    /// Tests: the shown chat as text, the notes under its answers too.
    #[cfg(test)]
    pub fn chat_text(&self) -> String {
        let text = |message: &Message| {
            let note = message.note.as_deref().unwrap_or_default();
            format!("{}\n{note}\n", message_text(message, self.root.as_deref()))
        };
        self.chat.messages.iter().map(text).collect()
    }

    /// Copies message `ix` of the shown chat as text.
    pub(super) fn copy_message(&mut self, ix: usize, cx: &mut Context<Self>) {
        let Some(message) = self.chat.messages.get(ix) else { return };
        cx.write_to_clipboard(ClipboardItem::new_string(message_text(message, self.root.as_deref())));
        self.copied = Some(ix);
        self._copied_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPIED_FOR).await;
            this.update(cx, |this, cx| {
                this.copied = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// The hover action beside a message's label: Copy, then "Copied".
    pub(super) fn render_copy(&self, ix: usize, group: SharedString, cx: &mut Context<Self>) -> Stateful<Div> {
        let colors = theme::colors(cx);
        let copied = self.copied == Some(ix);
        div()
            .id(("message-copy", ix))
            .px_1()
            .rounded(px(3.))
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(colors.text_placeholder)
            .cursor_pointer()
            .when(!copied, |el| el.invisible().group_hover(group, |style| style.visible()))
            .hover(|el| el.bg(colors.ghost_element_hover).text_color(colors.text))
            .child(if copied { "Copied" } else { "Copy" })
            .on_click(cx.listener(move |this, _, _, cx| this.copy_message(ix, cx)))
    }
}

/// The right-click menu on message `ix`: Copy (the selection, or the whole
/// message when nothing is selected) and Copy Message.
pub(super) fn with_menu(el: Stateful<Div>, ix: usize, cx: &mut Context<AgentPanel>) -> AnyElement {
    let panel = cx.entity().downgrade();
    el.context_menu(move |menu: PopupMenu, _, _| {
        let selection = panel.clone();
        let whole = panel.clone();
        menu.item(PopupMenuItem::new("Copy").on_click(move |_, window, cx| {
            let text = gpui_kit::base::TextSelection::selected_text(window, cx);
            if text.trim().is_empty() {
                selection.update(cx, |panel, cx| panel.copy_message(ix, cx)).ok();
            } else {
                cx.write_to_clipboard(ClipboardItem::new_string(text.trim().to_string()));
            }
        }))
        .item(PopupMenuItem::new("Copy Message").on_click(move |_, _, cx| {
            whole.update(cx, |panel, cx| panel.copy_message(ix, cx)).ok();
        }))
    })
    .into_any_element()
}
