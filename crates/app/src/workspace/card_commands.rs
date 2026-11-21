//! Carrying out what a card tab's sidebar asks for ([`CardCommand`]), with
//! the same code as the keys, the file tree and the menus.

use card::Card;
use gpui_kit::*;

use super::{ToggleCardSidebar, ToggleCardView, Workspace};
use crate::card_tab::{CardCommand, CardTab, sidebar, zoom};

impl Workspace {
    pub(super) fn run_card_command(
        &mut self,
        tab: Entity<CardTab>,
        command: &CardCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = tab.read(cx).path().to_path_buf();
        match command {
            CardCommand::ToggleView => self.toggle_card_view(&ToggleCardView, window, cx),
            CardCommand::ZoomIn => self.zoom_preview(zoom::zoomed_in, cx),
            CardCommand::ZoomOut => self.zoom_preview(zoom::zoomed_out, cx),
            CardCommand::ResetZoom => self.zoom_preview(|_| 1., cx),
            CardCommand::ToggleSidebar => self.toggle_card_sidebar(&ToggleCardSidebar, window, cx),
            CardCommand::Duplicate => self.duplicate_card(path, window, cx),
            CardCommand::Rename => {
                self.left_open = true;
                self.start_rename(path, window, cx);
            }
            CardCommand::Delete => self.delete_card(path, window, cx),
            CardCommand::ExportImage => self.export_card_image(&tab, cx),
            CardCommand::OpenOverview => self.open_overview(window, cx),
            CardCommand::Ask(prompt) => {
                self.right_open = true;
                self.agent
                    .update(cx, |agent, cx| agent.ask(prompt, window, cx));
                cx.notify();
            }
        }
    }

    pub(super) fn toggle_card_sidebar(
        &mut self,
        _: &ToggleCardSidebar,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        sidebar::toggle(cx);
        if let Some(tab) = self.active_card_tab() {
            tab.update(cx, |_, cx| cx.notify());
        }
        cx.notify();
    }

    /// Renders the tab's card to `export/images/<card>.png`, as Export Card
    /// Images does for the whole set.
    fn export_card_image(&mut self, tab: &Entity<CardTab>, cx: &mut Context<Self>) {
        tab.update(cx, |tab, cx| tab.write_now(cx));
        let Ok(card) = Card::from_toml(&tab.read(cx).text(cx)) else {
            self.notice = Some("Fix the card's TOML before exporting it".into());
            cx.notify();
            return;
        };
        let root = self.root(cx);
        self.notice = Some(format!("Rendering {}…", card.name).into());
        cx.notify();
        let task = crate::render::render_cards(root.clone(), vec![card], cx);
        cx.spawn(async move |this, cx| {
            let notice: SharedString = match task.await {
                Ok(images) => match images.first() {
                    Some(path) => {
                        let shown = path.strip_prefix(&root).unwrap_or(path);
                        format!("Exported {}", shown.display()).into()
                    }
                    None => "Nothing to export".into(),
                },
                Err(err) => format!("Card image failed: {err:#}").into(),
            };
            this.update(cx, |this, cx| {
                this.notice = Some(notice);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
