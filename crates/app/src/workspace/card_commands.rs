//! Carrying out what a card tab's sidebar asks for ([`CardCommand`]), with
//! the same code as the keys, the file tree and the menus.

use card::{Card, art, art_versions, project as files};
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
            CardCommand::UseArt(art) => self.use_art(&tab, art, window, cx),
            CardCommand::AddArtVersion => self.add_art_version(&tab, window, cx),
            CardCommand::GenerateArt(n) => {
                if let Err(err) = self.generate_art(&path, *n, window, cx) {
                    self.notice = Some(format!("{err:#}").into());
                }
                cx.notify();
            }
            CardCommand::DropArtJob(id) => self.drop_art_job(*id, cx),
            CardCommand::Open(card) => self.open_path(card.clone(), window, cx),
            CardCommand::Print => self.print(&super::Print, window, cx),
            CardCommand::RestoreVersion(id) => self.restore_version(&path, id, window, cx),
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

    /// Makes `art` the tab's card's art, changing only its `art` line.
    fn use_art(&mut self, tab: &Entity<CardTab>, art: &str, window: &mut Window, cx: &mut Context<Self>) {
        let text = files::set_string_field(&tab.read(cx).text(cx), "art", art);
        tab.update(cx, |tab, cx| tab.set_text(&text, window, cx));
    }

    /// Copies the card's art to its next version (`<name>-<n>.<ext>`) and
    /// makes that the card's art; without art, draws a placeholder. This is
    /// where a generated image will go.
    fn add_art_version(&mut self, tab: &Entity<CardTab>, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(card) = Card::from_toml(&tab.read(cx).text(cx)) else {
            self.notice = Some("Fix the card's TOML before adding art".into());
            cx.notify();
            return;
        };
        let root = self.root(cx);
        let current = art_versions::card_art_path(&card);
        let next = art_versions::next_version_path(&root, &current);
        let (from, to) = (root.join(&current), root.join(&next));
        let result = if from.is_file() {
            std::fs::copy(&from, &to).map(drop).map_err(anyhow::Error::from)
        } else {
            let (_, number) = art_versions::split_version(
                to.file_stem().and_then(|stem| stem.to_str()).unwrap_or_default(),
            );
            art::write_placeholder_version(&to, &card.name, card.frame(), number)
        };
        match result {
            Ok(()) => {
                self.notice = Some(format!("Added {next}").into());
                self.use_art(tab, &next, window, cx);
            }
            Err(err) => self.notice = Some(format!("Couldn't add a version: {err:#}").into()),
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
        let task = cx.background_spawn({
            let root = root.clone();
            async move { crate::render::render_cards(&root, &[card]) }
        });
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
