//! The art versions section's style menu (`docs/art-styles.md`): "Style ▾"
//! sets the sidebar face's `art_style` (Set default, or one of the set's
//! styles). Beside it, for a face with several art prompts
//! ([`card::art_prompts`]), "Prompt: 1 · A knight… ▾" picks the one
//! Generate art and Generate 4 draw; the first by default, and no menu for
//! one prompt.

use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::Button;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::*;

use super::CardTab;
use super::sidebar::CardCommand;
use crate::{dropdown, theme};

/// The set's styles for the menus, kept on the window's
/// [`Project`](crate::project::Project) from `art styles/` and the
/// built-ins (`card::art_styles::list`); not a global, as two windows
/// can be on two sets. The menus
/// offer only the styles with a file in the set's `art styles/` (copies
/// of the built-ins too); a built-in whose file was removed is on the Art
/// Styles tab, for starting a new style.
#[derive(Clone, Debug, Default)]
pub struct ArtStyleChoices {
    /// Id and name, in menu order.
    pub styles: Vec<(SharedString, SharedString)>,
    /// Every style's id and name, built-ins too, for naming a style a card
    /// already uses.
    names: Vec<(SharedString, SharedString)>,
    /// What the set's `art_style` resolves to, for "Set default (…)".
    pub set_default: SharedString,
}

impl ArtStyleChoices {
    pub fn read(root: &std::path::Path) -> Self {
        let set = card::project::load_set(root).unwrap_or_default();
        let set_default = match card::art_styles::resolve(root, &set.art_style, &[]) {
            card::art_styles::Resolved::Style(entry) => entry.label().to_string(),
            card::art_styles::Resolved::Inline(_) => "set.toml's text".into(),
        };
        let all = card::art_styles::list(root);
        let pair = |entry: &card::art_styles::StyleEntry| -> (SharedString, SharedString) {
            (entry.id.clone().into(), entry.label().to_string().into())
        };
        let styles = all.iter().filter(|entry| entry.path.is_some()).map(pair).collect();
        let names = all.iter().map(pair).collect();
        Self { styles, names, set_default: set_default.into() }
    }

    fn label(&self, id: &str) -> SharedString {
        self.names.iter().find(|(style, _)| style == id).map_or_else(|| id.to_string().into(), |(_, name)| name.clone())
    }
}

/// The words of a prompt a picker label keeps.
const LABEL_WORDS: usize = 6;

/// The picker's labels for `card`'s (one face's) art prompts: empty for
/// fewer than two, which shows no picker.
pub fn prompt_choices(card: &card::Card) -> Vec<String> {
    match &card.art_prompt {
        Some(prompts) if prompts.count() > 1 => (0..prompts.count()).map(|ix| prompts.label(ix, LABEL_WORDS)).collect(),
        _ => Vec::new(),
    }
}

impl CardTab {
    /// The art prompt Generate art draws for the sidebar face: the one
    /// picked for it, else the first (0).
    pub fn picked_art_prompt(&self) -> usize {
        let (face, ix) = self.art_prompt_pick;
        let count = self.sidebar_card().and_then(|card| card.art_prompt).map_or(0, |prompts| prompts.count());
        if face == self.sidebar_face() && ix < count { ix } else { 0 }
    }

    /// Picks art prompt `ix` (0 the first) of the sidebar face.
    pub fn pick_art_prompt(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.art_prompt_pick = (self.sidebar_face(), ix);
        cx.notify();
    }

    /// "Prompt: 2 · …", when the sidebar face has several art prompts.
    fn render_prompt_menu(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let choices = prompt_choices(&self.sidebar_card()?);
        if choices.is_empty() {
            return None;
        }
        let picked = self.picked_art_prompt();
        let mut label = format!("Prompt: {}", choices[picked]);
        if picked == 0 {
            label.push_str(" (default)");
        }
        let this = cx.entity().downgrade();
        Some(Button::new("card-art-prompt").label(label).outline().small().dropdown_caret(true).dropdown_menu(
            move |mut menu, _, _| {
                for (ix, choice) in choices.iter().enumerate() {
                    let this = this.clone();
                    let label = if ix == 0 { format!("{choice} (default)") } else { choice.clone() };
                    menu = menu.item(dropdown::choice(label, ix == picked).on_click(
                        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                            this.update(cx, |tab, cx| tab.pick_art_prompt(ix, cx)).ok();
                        },
                    ));
                }
                menu
            },
        ))
    }

    /// The sidebar face's own `art_style`, if it has one.
    fn face_art_style(&self) -> Option<String> {
        let card = self.card.as_ref()?;
        let style = match self.sidebar_face() {
            0 => card.art_style.clone(),
            face => card.faces.get(face - 1)?.art_style.clone(),
        };
        style.filter(|style| !style.trim().is_empty())
    }

    pub(super) fn render_art_style_menus(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = theme::colors(cx);
        let choices = self.art_style_choices(cx);
        let current = self.face_art_style();
        let label: SharedString = match &current {
            Some(id) => format!("Style: {}", choices.label(id)).into(),
            None => format!("Style: Set default ({})", choices.set_default).into(),
        };
        let this = cx.entity().downgrade();
        let emit = move |command: CardCommand| {
            let this = this.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                this.update(cx, |_, cx| cx.emit(command.clone())).ok();
            }
        };
        let styles = choices.styles.clone();
        let set_default = choices.set_default.clone();
        let picked = current.clone();
        let pick = emit.clone();
        let style_menu =
            Button::new("card-art-style").label(label).outline().small().dropdown_caret(true).dropdown_menu(
                move |menu, _, _| {
                    let mut menu = menu.item(
                        dropdown::choice(format!("Set default ({set_default})"), picked.is_none())
                            .on_click(pick(CardCommand::SetArtStyle(None))),
                    );
                    menu = menu.item(PopupMenuItem::separator());
                    for (id, name) in &styles {
                        let checked = picked.as_deref() == Some(id.as_ref());
                        menu = menu.item(
                            dropdown::choice(name.clone(), checked)
                                .on_click(pick(CardCommand::SetArtStyle(Some(id.to_string())))),
                        );
                    }
                    menu
                },
            );
        div()
            .flex()
            .flex_col()
            .gap_1()
            .px_2()
            .pb_1()
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(colors.text_muted)
            .child(style_menu)
            .children(self.render_prompt_menu(cx))
    }

    /// The styles the menus offer: this window's set's.
    pub(crate) fn art_style_choices(&self, cx: &App) -> ArtStyleChoices {
        self.project.read(cx).art_styles.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::{ArtStyleChoices, prompt_choices};

    #[test]
    fn only_a_face_with_several_prompts_gets_a_picker() {
        let card = |prompt: &str| card::Card::from_toml(&format!("name = \"A\"\n{prompt}")).unwrap();
        assert!(prompt_choices(&card("")).is_empty());
        assert!(prompt_choices(&card("art_prompt = \"A knight\"\n")).is_empty());
        assert_eq!(
            prompt_choices(&card(
                "art_prompt = [\"A knight holds the gate at dawn as raiders climb\", \"The gate\"]\n"
            )),
            ["1 · A knight holds the gate at…", "2 · The gate"]
        );
    }

    fn ids(choices: &ArtStyleChoices) -> Vec<String> {
        choices.styles.iter().map(|(id, _)| id.to_string()).collect()
    }

    #[test]
    fn the_menus_offer_the_styles_in_the_folder_not_removed_built_ins() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("set.toml"), "name = \"T\"\ncode = \"TST\"\n").unwrap();
        let styles = card::folders::art_styles_dir(root);
        // No files: nothing to pick (Set default stays, as its own item).
        assert!(ids(&ArtStyleChoices::read(root)).is_empty());
        // Copies of every built-in, as new sets get, and one of our own:
        // all of them, in the folder.
        card::art_styles::copy_default(root).unwrap();
        std::fs::write(styles.join("sea-ink.toml"), "name = \"Sea Ink\"\nprompt = \"ink\"\n").unwrap();
        let all = ids(&ArtStyleChoices::read(root));
        assert!(all.contains(&"noir".to_string()) && all.contains(&"sea-ink".to_string()), "{all:?}");
        // A built-in's file removed: off the menus.
        std::fs::remove_file(styles.join("noir.toml")).unwrap();
        assert!(!ids(&ArtStyleChoices::read(root)).contains(&"noir".to_string()));
        // A built-in a card uses is still named.
        assert_eq!(ArtStyleChoices::read(root).label("noir"), card::art_styles::find(root, "noir").unwrap().label());
    }
}
