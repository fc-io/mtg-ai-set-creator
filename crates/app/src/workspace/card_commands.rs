//! Carrying out what a card tab's sidebar asks for ([`CardCommand`]), with
//! the same code as the keys, the file tree and the menus.

use std::path::PathBuf;

use card::card_parts::{self, PartIndex};
use card::{art, art_versions};
use gpui_kit::*;

use super::{FlipCard, RotateClockwise, RotateCounterclockwise, ToggleCardSidebar, Workspace};
use crate::card_tab::{CardCommand, CardTab, sidebar};

impl Workspace {
    pub(super) fn run_card_command(
        &mut self,
        tab: Entity<CardTab>,
        command: &CardCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = tab.read(cx).path().to_path_buf();
        if self.project.read(cx).original
            && !matches!(
                command,
                CardCommand::RotateClockwise
                    | CardCommand::RotateCounterclockwise
                    | CardCommand::Flip
                    | CardCommand::ExportImage
                    | CardCommand::Open(_)
                    | CardCommand::Review(_)
                    | CardCommand::OpenReview
            )
        {
            self.notice = Some(card::magic_set::managed::LOCKED.into());
            cx.notify();
            return;
        }
        // Art and part commands work on the face the sidebar is on.
        let face = tab.read(cx).sidebar_face();
        match command {
            CardCommand::RotateClockwise => tab.update(cx, |tab, cx| tab.rotate(true, cx)),
            CardCommand::RotateCounterclockwise => tab.update(cx, |tab, cx| tab.rotate(false, cx)),
            CardCommand::Flip => tab.update(cx, |tab, cx| tab.flip(cx)),
            CardCommand::Review(action) => self.review_action(path, action, window, cx),
            CardCommand::OpenReview => tab.update(cx, |tab, cx| tab.show_review(window, cx)),
            CardCommand::Duplicate => self.duplicate_card(path, window, cx),
            CardCommand::Rename => {
                self.left_open = true;
                self.start_rename(path, window, cx);
            }
            CardCommand::Delete => self.delete_card(path, window, cx),
            CardCommand::ExportImage => self.export_card_image(path, window, cx),
            CardCommand::UseArt(art) => self.use_art(&tab, face, art, window, cx),
            CardCommand::TogglePrintedArt(number) => self.toggle_printed_art(&tab, face, *number, window, cx),
            CardCommand::AddArtVersion => self.add_art_version(&tab, face, window, cx),
            CardCommand::GenerateArt => {
                let prompt = tab.read(cx).picked_art_prompt();
                if let Err(err) = self.generate_face_art(&path, face, prompt, 1, window, cx) {
                    self.notice = Some(format!("{err:#}").into());
                }
                cx.notify();
            }
            CardCommand::GenerateWithReference => {
                let prompt = tab.read(cx).picked_art_prompt();
                self.pick_photo(path, face, prompt, window, cx);
            }
            CardCommand::SetArtStyle(style) => {
                let Some(text) = self.tab_file_text(&tab, cx) else { return };
                match card::art_styles::set_card_style(&text, face, style.as_deref()) {
                    Ok(text) => tab.update(cx, |tab, cx| tab.set_text(&text, window, cx)),
                    Err(err) => self.notice = Some(format!("Couldn't set the style: {err:#}").into()),
                }
                cx.notify();
            }
            CardCommand::UsePart(part, number) => self.use_part(&tab, face, part, *number, window, cx),
            CardCommand::OverridePart(part) => self.override_part(&tab, face, part, window, cx),
            CardCommand::DropArtJob(id) => self.drop_art_job(*id, window, cx),
            CardCommand::DeleteFile(file) => {
                let file = self.root(cx).join(file);
                self.delete_project_file(file, window, cx)
            }
            CardCommand::RevealFile(file) => {
                let file = self.root(cx).join(file);
                crate::reveal::reveal(&file, cx)
            }
            CardCommand::Open(card) => self.open_path(card.clone(), window, cx),
            CardCommand::ArtStyle(event) => self.run_art_styles_event(event, window, cx),
            CardCommand::Keyword(event) => self.run_keywords_event(event, window, cx),
            CardCommand::PickCard(pick) => self.pick_card_for(&tab, *pick, window, cx),
            CardCommand::SizeRuns(n) => self.size_runs(&tab, *n, window, cx),
            CardCommand::SimulateDraft => self.simulate_draft(&path, window, cx),
            CardCommand::RestoreVersion(id) => self.restore_version(&path, id, window, cx),
            CardCommand::LoadVersion(id) => self.load_version(tab.clone(), id, cx),
            CardCommand::MoreHistory => self.sync_history(cx),
            CardCommand::Edited => self.mirror_card_text(&tab, window, cx),
            CardCommand::Flag => self.flag_for_review(vec![path], window, cx),
            CardCommand::ClearFlag => self.set_flags(&[path], None, window, cx),
            CardCommand::SuggestMissing => {
                let card = tab.read(cx).card().cloned();
                let missing = card.as_ref().map(card::missing::missing_fields).unwrap_or_default();
                let Some(card) = card.filter(|_| !missing.is_empty()) else {
                    self.notice = Some("No missing fields".into());
                    cx.notify();
                    return;
                };
                let filename = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
                // AI prompt: suggest-missing
                let prompt = crate::agent::prompt::missing_fields_request(&filename, &card, &missing);
                self.right_open = true;
                self.agent.update(cx, |agent, cx| agent.ask(&prompt, window, cx));
                cx.notify();
            }
            CardCommand::SuggestFresh(field) => {
                let Some(card) = tab.read(cx).card().cloned() else {
                    self.notice = Some("Fix the card's TOML first".into());
                    cx.notify();
                    return;
                };
                if let Err(why) = field.state(&card, face) {
                    self.notice = Some(why.into());
                    cx.notify();
                    return;
                }
                let request = card::fresh::FreshRequest::new(*field, face);
                // AI prompt: suggest-field
                let prompt = crate::agent::fresh::request(&card, request);
                self.right_open = true;
                self.agent.update(cx, |agent, cx| agent.ask_fresh(&prompt, request, window, cx));
                cx.notify();
            }
            CardCommand::BalanceCheck => {
                let Some(card) = tab.read(cx).sidebar_card() else {
                    self.notice = Some("Fix the card's TOML first".into());
                    cx.notify();
                    return;
                };
                self.right_open = true;
                self.agent.update(cx, |agent, cx| agent.balance_check(path.clone(), card, window, cx));
                cx.notify();
            }
            CardCommand::ToggleAlwaysForAgent => tab.update(cx, |tab, cx| tab.toggle_always_for_agent(window, cx)),
            CardCommand::FixLint { id, message } => {
                if crate::ai_gate::hint(crate::ai_gate::Need::Text, cx).is_some() {
                    return;
                }
                let Some(text) = self.tab_file_text(&tab, cx) else { return };
                let card = tab.read(cx);
                let Some(current) = card.card() else { return };
                if card.is_deleted()
                    || card.parse_error().is_some()
                    || !card
                        .lints(cx)
                        .iter()
                        .any(|lint| lint.id == *id && lint.message == *message && lint.fix.is_none())
                {
                    return;
                }
                // AI prompt: fix-lints. The finding names its own face, which
                // need not be the one currently shown in the preview.
                let shown = format!("Fix {id} on {}", current.name);
                let item = (path, current.name.clone(), message.clone());
                let prompt = crate::agent::lint_texts::fix_lints_request_with(id, &[item], |_| Some(text.clone()));
                self.right_open = true;
                self.agent.update(cx, |agent, cx| agent.ask_shown(&prompt, shown, window, cx));
                cx.notify();
            }
            CardCommand::Ask(prompt) => {
                self.right_open = true;
                // AI prompt: card-quick-actions. On a back face, the quick
                // actions are about that face.
                let face_name = (face > 0).then(|| tab.read(cx).sidebar_card()).flatten().map(|card| card.name);
                let prompt = match face_name {
                    Some(name) => format!("{prompt} Work on face {} of the card, {name}.", face + 1),
                    None => prompt.to_string(),
                };
                self.agent.update(cx, |agent, cx| agent.ask(&prompt, window, cx));
                cx.notify();
            }
        }
    }

    pub(super) fn toggle_card_sidebar(&mut self, _: &ToggleCardSidebar, window: &mut Window, cx: &mut Context<Self>) {
        // A tab in a pane too narrow for it shows it there only.
        match (self.active_card_tab(), self.active_event(cx)) {
            (Some(tab), _) => tab.update(cx, |tab, cx| tab.toggle_sidebar(cx)),
            (None, Some(event)) => event.update(cx, |event, cx| event.toggle_commands(cx)),
            (None, None) => sidebar::toggle(cx),
        }
        window.refresh();
        cx.notify();
    }

    /// Shows the other side of the active card tab's double-faced card.
    pub(super) fn flip_card(&mut self, _: &FlipCard, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.active_card_tab() {
            tab.update(cx, |tab, cx| tab.flip(cx));
        }
    }

    /// Turns the active card tab's preview a quarter clockwise.
    pub(super) fn rotate_clockwise(&mut self, _: &RotateClockwise, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.active_card_tab() {
            tab.update(cx, |tab, cx| tab.rotate(true, cx));
        }
    }

    /// Turns the active card tab's preview a quarter counterclockwise.
    pub(super) fn rotate_counterclockwise(
        &mut self,
        _: &RotateCounterclockwise,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(tab) = self.active_card_tab() {
            tab.update(cx, |tab, cx| tab.rotate(false, cx));
        }
    }

    /// The text of `tab`'s file for a command that changes it
    /// ([`CardTab::file_text`]); none, said, when the tab couldn't read it.
    fn tab_file_text(&mut self, tab: &Entity<CardTab>, cx: &mut Context<Self>) -> Option<String> {
        let text = tab.read(cx).file_text(cx);
        if text.is_none() {
            let name = tab.read(cx).path().file_name().map(|name| name.to_string_lossy().into_owned());
            let why = tab.read(cx).unreadable().unwrap_or_default();
            self.notice = Some(format!("Nothing changed: {} {why}", name.unwrap_or_default()).into());
            cx.notify();
        }
        text
    }

    /// Makes `art` the art face `face` of the tab's card shows, changing
    /// only its `art` line (removing it when `art` is the face's art by
    /// name anyway).
    fn use_art(&mut self, tab: &Entity<CardTab>, face: usize, art: &str, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.root(cx);
        let Some(text) = self.tab_file_text(tab, cx) else { return };
        match art_versions::use_art_text(&root, &text, face, art) {
            Ok(text) => tab.update(cx, |tab, cx| tab.set_text(&text, window, cx)),
            Err(err) => {
                self.notice = Some(format!("Fix the card's TOML first: {err}").into());
                cx.notify();
            }
        }
    }

    /// Prints version `number` of face `face`'s art, or stops printing it,
    /// changing only its `printed_art` line.
    fn toggle_printed_art(
        &mut self,
        tab: &Entity<CardTab>,
        face: usize,
        number: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let root = self.root(cx);
        let Some(text) = self.tab_file_text(tab, cx) else { return };
        match art_versions::toggle_printed_text(&root, &text, face, number) {
            Ok(Some(text)) => tab.update(cx, |tab, cx| tab.set_text(&text, window, cx)),
            Ok(None) => self.notice = Some("A card prints at least one version of its art".into()),
            Err(err) => self.notice = Some(format!("Fix the card's TOML first: {err}").into()),
        }
        cx.notify();
    }

    /// Copies face `face`'s art to its next version (named so it matches
    /// the face: `card::art_versions::version_base`) and makes that the
    /// face's art; without art, draws a placeholder.
    fn add_art_version(&mut self, tab: &Entity<CardTab>, face: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = self.tab_file_text(tab, cx) else { return };
        let Some(card) = self.project.read(cx).set.parse_card(&text).ok().and_then(|card| card.face(face)) else {
            self.notice = Some("Fix the card's TOML before adding art".into());
            cx.notify();
            return;
        };
        let root = self.root(cx);
        let file = tab.read(cx).path().to_path_buf();
        // Never a copy of art behind a link out of the set nobody allowed.
        if let Some(link) = art_versions::art_link(&root, &card) {
            self.notice = Some(format!("No version added: {}", link.refusal()).into());
            cx.notify();
            return;
        }
        // Art the card shows that isn't an image inside the set: nothing to
        // copy, and the card isn't switched to a placeholder.
        if let Some(art) = art_versions::primary_art(&root, &card)
            && root.join(&art).exists()
            && art_versions::copyable_art(&root, &card).is_none()
        {
            let why = match card::paths::device_part(&art) {
                Some(name) => {
                    format!("is named {name}, a name Windows keeps for a device, so it isn't copied: rename the file")
                }
                None if card::paths::is_inside(&art) => "isn't an image, so it isn't copied".into(),
                None => "is outside this set, so it isn't copied".into(),
            };
            self.notice = Some(format!("No version added: the card's art {art} {why}").into());
            cx.notify();
            return;
        }
        let number = art_versions::next_card_version_at(&root, &card, Some(&file));
        // Never a file outside the set, or one that isn't an image.
        let from = art_versions::copyable_art(&root, &card).map(|art| root.join(art));
        let next = art_versions::copy_version_path_at(&root, &card, number, from.as_deref(), Some(&file));
        let to = root.join(&next);
        let result = match from {
            // Never through a link at the new version's name.
            Some(from) => std::fs::read(&from)
                .and_then(|bytes| card::project::atomic_write_bytes(&to, &bytes))
                .map_err(anyhow::Error::from),
            None => art::write_placeholder_version(&to, &card.name, card.frame(), number),
        };
        match result {
            Ok(()) => {
                self.notice = Some(format!("Added {next}").into());
                self.use_art(tab, face, &next, window, cx);
            }
            Err(err) => self.notice = Some(format!("Couldn't add a version: {err:#}").into()),
        }
        cx.notify();
    }

    /// Shows version `number` of face `face`'s override of `part`,
    /// changing only its `[parts]` table.
    fn use_part(
        &mut self,
        tab: &Entity<CardTab>,
        face: usize,
        part: &str,
        number: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let index = PartIndex::scan(&self.root(cx));
        let Some(text) = self.tab_file_text(tab, cx) else { return };
        match card_parts::use_part_text(&index, &text, face, part, number) {
            Ok(text) => tab.update(cx, |tab, cx| tab.set_text(&text, window, cx)),
            Err(err) => {
                self.notice = Some(format!("Fix the card's TOML first: {err}").into());
                cx.notify();
            }
        }
    }

    /// Copies `part` as face `face` shows it (its override, else the set's
    /// template file, else the default's) to the face's next version of
    /// it, `template/cards/<part>-<Face Name>[-N].<ext>`, and shows that.
    fn override_part(
        &mut self,
        tab: &Entity<CardTab>,
        face: usize,
        part: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(text) = self.tab_file_text(tab, cx) else { return };
        let Some(card) = self.project.read(cx).set.parse_card(&text).ok().and_then(|card| card.face(face)) else {
            self.notice = Some("Fix the card's TOML before overriding a part".into());
            cx.notify();
            return;
        };
        let root = self.root(cx);
        let set = self.project.read(cx).set.clone();
        let Some((bytes, ext)) = card_render::parts::source(&card, &set, &root, part) else {
            self.notice = Some(match card_render::parts::source_link(&card, &set, &root, part) {
                Some(link) => format!("No {part} copied: {}", link.refusal()).into(),
                None => format!("No {part} to copy for {}", card.name).into(),
            });
            cx.notify();
            return;
        };
        let rel = card_parts::new_part_path(&PartIndex::scan(&root), &card, part, &ext);
        let to = root.join(&rel);
        let written = card::project::atomic_write_bytes(&to, &bytes);
        match written {
            Ok(()) => {
                card_render::invalidate_template(&root);
                self.notice = Some(format!("Added {rel}: edit it to change this card's {part}").into());
                let number = PartIndex::scan(&root).files.iter().find(|file| file.path == rel).map(|file| file.number);
                if let Some(number) = number {
                    self.use_part(tab, face, part, number, window, cx);
                }
                tab.update(cx, |tab, cx| tab.refresh_art_versions(cx));
            }
            Err(err) => self.notice = Some(format!("Couldn't add {rel}: {err}").into()),
        }
        cx.notify();
    }

    /// Renders the tab's card to `export/images/<card>.png`, as Export Card
    /// Images does for the whole set.
    /// Draws the card file at `path` to `export/images/<card>.png` (open
    /// tabs written first), as Export Card Images does.
    pub(super) fn export_card_image(&mut self, path: PathBuf, _: &mut Window, cx: &mut Context<Self>) {
        self.write_all(cx);
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let Ok(card) = self.project.read(cx).set.parse_card(&text) else {
            self.notice = Some("Fix the card's TOML before exporting it".into());
            cx.notify();
            return;
        };
        let root = self.root(cx);
        self.notice = Some(format!("Rendering {}…", card.name).into());
        cx.notify();
        let task = cx.background_spawn({
            let root = root.clone();
            async move {
                // Named as an export of the whole set names them.
                let (cards, _) = card::cockatrice::load_cards(&root);
                let paths = card::cockatrice::ImagePaths::new(&root, &cards);
                crate::render::render_cards(&root, &[card], &paths, crate::card_image::store::disk_dir().as_deref())
            }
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
