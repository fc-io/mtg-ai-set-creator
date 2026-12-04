//! The art versions section's two style menus (`docs/art-styles.md`):
//! "Style ▾" sets the sidebar face's `art_style` (Set default, or one of
//! the set's styles), and "Generate in style ▾" draws one version in a
//! style for that generation only, without changing the card.

use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::Button;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::*;

use super::CardTab;
use super::sidebar::CardCommand;
use crate::{dropdown, theme};

/// The set's styles for the menus, kept by the workspace from
/// `art styles/` and the built-ins (`card::art_styles::list`). The menus
/// offer the styles with a file in the set's `art styles/` (copies of the
/// built-ins too) and the one its default resolves to, not a built-in
/// whose file was removed: those are for starting a new style on the Art
/// Styles tab.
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

impl Global for ArtStyleChoices {}

impl ArtStyleChoices {
    pub fn read(root: &std::path::Path) -> Self {
        let set = card::project::load_set(root).unwrap_or_default();
        let set_default = match card::art_styles::resolve(root, &set.art_style, &[]) {
            card::art_styles::Resolved::Style(entry) => entry.label().to_string(),
            card::art_styles::Resolved::Inline(_) => "set.toml's text".into(),
        };
        let default_id = match card::art_styles::resolve(root, &set.art_style, &[]) {
            card::art_styles::Resolved::Style(entry) => Some(entry.id),
            card::art_styles::Resolved::Inline(_) => None,
        };
        let all = card::art_styles::list(root);
        let pair = |entry: &card::art_styles::StyleEntry| -> (SharedString, SharedString) {
            (entry.id.clone().into(), entry.label().to_string().into())
        };
        let styles = all
            .iter()
            .filter(|entry| entry.path.is_some() || default_id.as_deref() == Some(entry.id.as_str()))
            .map(pair)
            .collect();
        let names = all.iter().map(pair).collect();
        Self { styles, names, set_default: set_default.into() }
    }

    fn label(&self, id: &str) -> SharedString {
        self.names.iter().find(|(style, _)| style == id).map_or_else(|| id.to_string().into(), |(_, name)| name.clone())
    }
}

impl CardTab {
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
        let choices = cx.try_global::<ArtStyleChoices>().cloned().unwrap_or_default();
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
        let mut styles = choices.styles.clone();
        // The face's own style stays pickable (checked) though it's a built-in.
        if let Some(id) = &current
            && !styles.iter().any(|(style, _)| style == id)
        {
            styles.push((id.clone().into(), choices.label(id)));
        }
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
        let styles = choices.styles;
        let generate = Button::new("generate-in-style")
            .label("Generate in style")
            .outline()
            .small()
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, _| {
                let mut menu = menu.item(PopupMenuItem::label("One version, this time only"));
                for (id, name) in &styles {
                    menu = menu.item(
                        dropdown::choice(name.clone(), false)
                            .on_click(emit(CardCommand::GenerateArtInStyle(id.to_string()))),
                    );
                }
                menu
            });
        div()
            .flex()
            .flex_col()
            .gap_1()
            .px_2()
            .pb_1()
            .text_size(theme::TEXT_UI_SM_SIZE)
            .text_color(colors.text_muted)
            .child(style_menu)
            .child(generate)
    }
}

#[cfg(test)]
mod tests {
    use super::ArtStyleChoices;

    fn ids(choices: &ArtStyleChoices) -> Vec<String> {
        choices.styles.iter().map(|(id, _)| id.to_string()).collect()
    }

    #[test]
    fn the_menus_offer_the_styles_in_the_folder_not_removed_built_ins() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("set.toml"), "name = \"T\"\ncode = \"TST\"\n").unwrap();
        let styles = card::folders::art_styles_dir(root);
        // No files: only the built-in the set's default resolves to.
        assert_eq!(ids(&ArtStyleChoices::read(root)), [card::art_styles::DEFAULT_ID]);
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
