//! Card names as the app lists them (`docs/languages.md`, "Names in the
//! app"). For a set in another language, a person reads cards by the names
//! they're drawn with, so those names (and type lines) are the ones shown:
//! card tab titles, the Cards overview, Issues, the creature and mana cost
//! overviews, the set page's signposts, the Keywords page, a lore page's
//! cards and the pickers (go to, `@`, a print run's card), which find a
//! card by either name. Settings ▸ Appearance ▸ Card names, or View ▸
//! Show Card Names in English, switches back to English.
//!
//! What's about the files stays as they have it: file names in the tree
//! (a card's row has its shown name as a tooltip), history and commit
//! messages, print run and booster sheets, lints' messages, exports and the
//! agent's prompts and review.

use card::lang::Locale;
use card::{Card, SetMeta};
use gpui_kit::App;

use crate::settings::{self, Key};

/// The setting's value for names in the set's language, the default.
pub const SET_LANGUAGE: &str = "set";

/// The setting's value for English names.
pub const ENGLISH: &str = "english";

/// Whether cards are listed by their English names though the set is in
/// another language.
pub fn in_english() -> bool {
    settings::get(Key::CardNames).trim().eq_ignore_ascii_case(ENGLISH)
}

/// The locale `set`'s cards are listed in: the set's own, or English when
/// the setting says so ([`card::lang::listed`]). Its
/// [`Locale::full_name`], [`Locale::face_name`] and [`Locale::type_line`]
/// are what a list shows.
pub fn locale(set: &SetMeta) -> &Locale {
    card::lang::listed(&set.locale, in_english())
}

/// The English name beside a shown one, for a tooltip: the card's full
/// name when `names` shows it otherwise, else `None`.
pub fn english_hint(names: &Locale, card: &Card) -> Option<String> {
    let english = card.full_name();
    (names.full_name(card) != english).then_some(english)
}

/// Both of the card's names, for a hint where a file name shows (the
/// file tree's tooltip): in `set`'s language whatever the setting, then
/// in English ("Jätten från Hesterslid · Giant of Hesterslid"). `None`
/// when they're the same: a set in English, or a card not translated.
pub fn both_names(set: &SetMeta, card: &Card) -> Option<String> {
    let english = card.full_name();
    let own = set.locale.full_name(card);
    (own != english).then(|| format!("{own} · {english}"))
}

/// Switches card names between the set's language and English, writing
/// `settings.toml`; the windows follow through
/// [`crate::settings::watch::SettingsChanged`].
pub fn toggle(cx: &mut App) -> anyhow::Result<()> {
    settings::set(Key::CardNames, (!in_english()).then_some(ENGLISH))?;
    settings::watch::changed(cx);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn swedish_set() -> SetMeta {
        SetMeta { language: "sv".into(), locale: Locale::built_in("sv"), ..Default::default() }
    }

    fn giant() -> Card {
        Card::from_toml(
            "name = \"Giant of Hesterslid\"\ntype_line = \"Creature — Giant\"\n\n[lang.sv]\nname = \"Jätten från Hesterslid\"\n",
        )
        .unwrap()
    }

    #[test]
    fn a_swedish_set_lists_its_cards_by_their_swedish_names_by_default() {
        // Unit tests read no settings file: the default, the set's language.
        assert!(!in_english());
        let set = swedish_set();
        let names = locale(&set);
        assert_eq!(names.full_name(&giant()), "Jätten från Hesterslid");
        assert_eq!(names.type_line(&giant()), "Varelse — Jätte");
        assert_eq!(english_hint(names, &giant()).as_deref(), Some("Giant of Hesterslid"));

        assert_eq!(both_names(&set, &giant()).as_deref(), Some("Jätten från Hesterslid · Giant of Hesterslid"));

        let english = SetMeta::default();
        assert_eq!(locale(&english).full_name(&giant()), "Giant of Hesterslid");
        assert_eq!(english_hint(locale(&english), &giant()), None);
        assert_eq!(both_names(&english, &giant()), None);
        // Not translated: nothing to add.
        let plain = Card::from_toml("name = \"Bog Imp\"\n").unwrap();
        assert_eq!(both_names(&set, &plain), None);
    }
}
