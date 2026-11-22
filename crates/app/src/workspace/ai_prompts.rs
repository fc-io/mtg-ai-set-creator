//! The AI Prompts tab ([`crate::ai_prompts`]): Help ▸ AI Prompts, the
//! palette and the links in Settings open it; its examples are for the
//! active card tab, else the first card tab open.

use gpui_kit::*;

use super::*;
use crate::ai_prompts::view::AiPromptsView;

actions!(workspace, [OpenAiPrompts]);

impl Workspace {
    /// Shows the AI Prompts tab, opening it if it isn't open.
    pub(super) fn open_ai_prompts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let card = self.example_card(cx);
        let open = self.all_items().find_map(|tab| match tab {
            TabItem::AiPrompts(view) => Some(view.clone()),
            _ => None,
        });
        if let Some(view) = open {
            view.update(cx, |view, cx| view.set_card(card, cx));
            self.show_existing(|tab, _| matches!(tab, TabItem::AiPrompts(_)), window, cx);
            return;
        }
        let item = self.new_ai_prompts(cx);
        self.add_tab(item, window, cx);
    }

    pub(super) fn new_ai_prompts(&mut self, cx: &mut Context<Self>) -> TabItem {
        let root = self.root(cx);
        let card = self.example_card(cx);
        TabItem::AiPrompts(cx.new(|_| AiPromptsView::new(&root, card)))
    }

    /// The card the examples are for: the active card tab's, else the
    /// first card tab's.
    fn example_card(&self, cx: &App) -> Option<PathBuf> {
        let is_card = |path: &std::path::Path| card::project::is_card_file(path);
        let active = self.active_card_tab().map(|tab| tab.read(cx).path().to_path_buf()).filter(|p| is_card(p));
        active.or_else(|| {
            self.all_items().find_map(|tab| match tab {
                TabItem::Card(tab) => Some(tab.read(cx).path().to_path_buf()).filter(|p| is_card(p)),
                _ => None,
            })
        })
    }
}
