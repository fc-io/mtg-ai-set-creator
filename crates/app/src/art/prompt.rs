//! What an art backend is asked to draw for a card: its `art_prompt` (or,
//! without one, its name, type and flavor text), the set's `art_style`, the
//! art window's shape, and never any text, border or card frame, which the
//! renderer draws.

use card::{Card, SetMeta};

use super::ArtRequest;

/// The style when the set has no `art_style`.
pub const DEFAULT_STYLE: &str =
    "Fantasy illustration in the style of Magic: The Gathering card art, painterly, rich detail, dramatic lighting";

/// What every prompt ends with.
const NO_TEXT: &str = "A single illustration filling the whole image edge to edge. No text, letters, words, numbers, \
     captions, signature or watermark; no border, no frame, no card template, no UI.";

/// The art window's width over its height for `card` (one face) in the
/// default template: the planeswalker frame's is wider than the M15
/// frame's (632 × 400 against 632 × 468), a saga's tall, a battle's very
/// wide.
pub fn aspect(card: &Card) -> f32 {
    let window = card_render::Template::builtin().layout_for(card).art.window;
    window.w / window.h
}

/// The scene: the card's `art_prompt`, else what the card is.
fn scene(card: &Card) -> String {
    if let Some(prompt) = card.art_prompt.as_deref().map(str::trim).filter(|p| !p.is_empty()) {
        return prompt.trim_end_matches('.').to_string();
    }
    let mut scene = card.name.clone();
    if let Some(types) = card.type_line.as_deref().filter(|t| !t.trim().is_empty()) {
        scene = format!("{scene}, a {}", types.trim());
    }
    if let Some(flavor) = card.flavor_text.as_deref().filter(|f| !f.trim().is_empty()) {
        scene = format!("{scene}. Mood: {}", flavor.trim().trim_end_matches('.'));
    }
    scene
}

/// The whole prompt for `card` in `set`. AI prompt: art-prompt
pub fn art_prompt(card: &Card, set: &SetMeta) -> String {
    let style = set.art_style.trim();
    let style = if style.is_empty() { DEFAULT_STYLE } else { style };
    let shape = if aspect(card) >= 1.1 { "Wide landscape" } else { "Tall portrait" };
    assemble(&scene(card), style, shape)
}

/// The prompt with its parts in angle brackets, for the AI Prompts page.
pub fn template() -> String {
    assemble(
        "<scene: the card's art_prompt, else its name, type line and “Mood:” its flavor text>",
        "<style: the set's art_style, else the default style>",
        "<Wide landscape | Tall portrait>",
    )
}

fn assemble(scene: &str, style: &str, shape: &str) -> String {
    format!(
        "{scene}. {}. {shape} composition, the subject clearly readable when small. {NO_TEXT}",
        style.trim_end_matches('.')
    )
}

/// The request for `n` images of `card`'s art.
pub fn request(card: &Card, set: &SetMeta, n: u32) -> ArtRequest {
    ArtRequest { prompt: art_prompt(card, set), aspect: aspect(card), n, seed: card.name.clone(), frame: card.frame() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_the_scene_the_style_and_no_text() {
        let card = Card::from_toml(
            "name = \"Ember Hound\"\ntype_line = \"Creature — Elemental Dog\"\nart_prompt = \"A hound of living embers.\"",
        )
        .unwrap();
        let set = SetMeta { art_style: "Watercolour, muted palette".into(), ..Default::default() };
        let prompt = art_prompt(&card, &set);
        assert!(prompt.starts_with("A hound of living embers. Watercolour, muted palette. Wide landscape"), "{prompt}");
        assert!(prompt.contains("No text"));
        assert!(art_prompt(&card, &SetMeta::default()).contains(DEFAULT_STYLE));
    }

    #[test]
    fn falls_back_to_the_card_and_follows_its_frame() {
        let card = Card::from_toml(
            "name = \"Ajani\"\ntype_line = \"Legendary Planeswalker — Ajani\"\nflavor_text = \"Roar.\"",
        )
        .unwrap();
        assert!(
            art_prompt(&card, &SetMeta::default()).starts_with("Ajani, a Legendary Planeswalker — Ajani. Mood: Roar.")
        );
        let walker = aspect(&card);
        let bolt = aspect(&Card::named("Bolt"));
        assert!((bolt - 632. / 468.).abs() < 0.01, "{bolt}");
        assert!(walker > bolt, "{walker}");
    }
}
