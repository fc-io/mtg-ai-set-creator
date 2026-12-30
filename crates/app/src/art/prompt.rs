//! What an art backend is asked to draw for a card: its `art_prompt` (or,
//! without one, its name, type and flavor text), the art style (a
//! one-off choice, else the face's or card's `art_style`, else the set's;
//! [`card::art_styles::resolve`]) after the scene, as the look that
//! overrides any style words in it ([`STYLE_OVERRIDES`]), with its palette,
//! mood and composition notes, a framing picked for each image when the app built the scene
//! and the style has no composition notes ([`super::framing`]), the art
//! window's shape, never any text, border or card frame (which the
//! renderer draws), only the subjects the scene names, and the style's
//! avoid line with extra characters, bystanders, crowds and unrelated
//! animals. The style's reference
//! images go with the request for backends that take them.

use std::path::Path;

use card::art_styles::{self, Resolved};
use card::print_run::sheets::Rng;
use card::{Card, SetMeta};

use super::role::RoleImage;
use super::{ArtRequest, framing};

/// The default style's prompt (`classic-painterly`, built in), for sets
/// that have no `art_style`.
pub fn default_style() -> String {
    art_styles::builtins().into_iter().next().map(|entry| entry.style.prompt).unwrap_or_default()
}

/// Keeps the cast to the scene's: image models otherwise add people and
/// animals, often the ones a style's text gives as examples of its look
/// ("a tomte lifts a latch", "a farmer carries the last pail").
pub const ONLY_NAMED: &str = "Show only the subjects the scene above names: add no other people, creatures or \
     animals. People, creatures or things the style text mentions are examples of its look, not part of this scene.";

/// Before the style, after the scene: the chosen style is the look, over
/// any style words a hand-written art_prompt has (which the
/// `art-prompt-style` lint flags).
pub const STYLE_OVERRIDES: &str = "Draw it in this style, which overrides any conflicting style words above";

/// How the agent is told the style a card is drawn in, beside its
/// art_prompt ([`style_line`]).
pub const STYLE_CONTEXT: &str = "context only: the image will be drawn in this style, which the app adds after the \
     art_prompt; don't repeat or contradict it in the art_prompt";

/// The most characters of a style's summary in [`style_line`].
const STYLE_SUMMARY: usize = 200;

/// `resolved` in one line for the agent: its name and id and its
/// description (else its prompt), cut at [`STYLE_SUMMARY`] characters.
pub fn style_line(resolved: &Resolved) -> String {
    let (head, summary) = match resolved {
        Resolved::Style(entry) => {
            let description = squash(&entry.style.description);
            let summary = if description.is_empty() { squash(&entry.style.prompt) } else { description };
            (format!("{} ({})", entry.label(), entry.id), summary)
        }
        Resolved::Inline(text) => ("text, not a style id".to_string(), squash(text)),
    };
    let summary: String = match summary.char_indices().nth(STYLE_SUMMARY) {
        Some((cut, _)) => format!("{}…", &summary[..cut]),
        None => summary,
    };
    if summary.is_empty() { head } else { format!("{head} — {summary}") }
}

/// The styles `card`'s art is drawn in among `styles` (the set's), with
/// `one_off` over the card's and the set's: "Art style (context only: …):
/// <line>", and a line for each later face that wants art in another.
pub fn style_context(styles: &[art_styles::StyleEntry], set: &SetMeta, card: &Card, one_off: Option<&str>) -> String {
    let mut out = String::new();
    let mut front = None;
    for (ix, face) in card.face_cards().iter().enumerate() {
        if !card.face_wants_art(ix) {
            continue;
        }
        let line = style_line(&art_styles::resolve_in(styles, &set.art_style, &[one_off, face.art_style.as_deref()]));
        match &front {
            None => {
                out.push_str(&format!("Art style ({STYLE_CONTEXT}): {line}\n"));
                front = Some(line);
            }
            Some(first) if *first != line => {
                out.push_str(&format!("face {} ({}) art style: {line}\n", ix + 1, face.name.trim()));
            }
            Some(_) => {}
        }
    }
    out
}

/// Avoided in every prompt, after the style's avoid line.
pub const DEFAULT_AVOID: &str = "extra characters, bystanders, crowds, unrelated animals";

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

/// The card's own `art_prompt` (the first of several; pick another with
/// [`Card::with_art_prompt`]), written by a person or the agent.
fn written(card: &Card) -> Option<&str> {
    card.default_art_prompt()
}

/// The scene: the card's `art_prompt`, else what the card is.
fn scene(card: &Card) -> String {
    if let Some(prompt) = written(card) {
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

/// The parts of a style that go into a prompt.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StyleParts {
    /// The style text, with its palette, mood and composition notes.
    pub style: String,
    pub avoid: String,
}

/// `resolved` as prompt parts.
pub fn style_parts(resolved: &Resolved) -> StyleParts {
    match resolved {
        Resolved::Inline(text) => StyleParts { style: text.trim().trim_end_matches('.').to_string(), avoid: "".into() },
        Resolved::Style(entry) => {
            let style = &entry.style;
            let mut text = squash(&style.prompt);
            for (label, note) in
                [("Palette", &style.palette), ("Mood", &style.mood), ("Composition", &style.composition)]
            {
                let note = squash(note);
                if !note.is_empty() {
                    text = format!("{text}. {label}: {note}");
                }
            }
            StyleParts { style: text, avoid: squash(&style.avoid) }
        }
    }
}

/// `text` on one line, without its final full stop.
fn squash(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").trim_end_matches('.').to_string()
}

/// The style `card`'s art is drawn in, with `one_off` (a style id or
/// text chosen for one generation) over the card's and the set's.
pub fn resolve(root: &Path, card: &Card, set: &SetMeta, one_off: Option<&str>) -> Resolved {
    // Never a style file behind a link out of the set nobody allowed.
    art_styles::resolve_for_request(root, &set.art_style, &[one_off, card.art_style.as_deref()])
}

/// A whole prompt for `card` in `set` (at `root`), with the framing its
/// name picks, so it stays the same for the AI Prompts page; generating
/// picks one at random for each image ([`request`]). AI prompt: art-prompt
pub fn art_prompt(card: &Card, set: &SetMeta, root: &Path) -> String {
    let mut rng = Rng::new(name_seed(&card.name));
    prompts_in(card, &resolve(root, card, set, None), 1, &mut rng).remove(0)
}

/// Whether `resolved` is a style with composition notes, which then own
/// the framing.
fn has_composition(resolved: &Resolved) -> bool {
    matches!(resolved, Resolved::Style(entry) if !entry.style.composition.trim().is_empty())
}

/// The prompts for `n` images of `card` in the style `resolved`, each with
/// its own framing from `rng` when the app built the scene (no
/// `art_prompt`) and the style has no composition notes; otherwise the
/// same prompt for every image.
pub fn prompts_in(card: &Card, resolved: &Resolved, n: usize, rng: &mut Rng) -> Vec<String> {
    prompts_laid_out(card, resolved, n, rng, false)
}

/// [`prompts_in`], for a request with an image that says how the art is
/// laid out when `by_image` ([`Role::sets_layout`]): then with no framing
/// and without the style's composition notes, which would contradict it.
fn prompts_laid_out(card: &Card, resolved: &Resolved, n: usize, rng: &mut Rng, by_image: bool) -> Vec<String> {
    let mut resolved = resolved.clone();
    if by_image && let Resolved::Style(entry) = &mut resolved {
        entry.style.composition.clear();
    }
    let resolved = &resolved;
    let shape = if aspect(card) >= 1.1 { "Wide landscape" } else { "Tall vertical" };
    let (scene, parts) = (scene(card), style_parts(resolved));
    if by_image || written(card).is_some() || has_composition(resolved) {
        return vec![assemble(&scene, None, &parts, shape); n.max(1)];
    }
    framing::pick(card, &scene, &parts.style, n.max(1), rng)
        .into_iter()
        .map(|framing| assemble(&scene, framing.as_deref(), &parts, shape))
        .collect()
}

/// A seed from `name` (FNV-1a).
fn name_seed(name: &str) -> u64 {
    name.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3))
}

/// The prompt with its parts in angle brackets, for the AI Prompts page.
pub fn template() -> String {
    assemble(
        "<scene: the card's art_prompt, else its name, type line and “Mood:” its flavor text>",
        Some(
            "<framing, only without an art_prompt and when the style has no composition notes: picked at random \
             for each image from the lists below, without the parts the style already sets: “Framing: \
             <distance>; <angle>; <gaze>; <placement>”, and “not a side-profile view”>",
        ),
        &StyleParts {
            style: "<style: the style's prompt (a one-off choice, else the face's or card's art_style, else the \
                    set's, else classic-painterly; text that isn't a style id is used as it is)>. Palette: \
                    <palette>. Mood: <mood>. Composition: <composition>"
                .into(),
            avoid: "<the style's avoid line>".into(),
        },
        "<Wide landscape | Tall vertical>",
    )
}

fn assemble(scene: &str, framing: Option<&str>, parts: &StyleParts, shape: &str) -> String {
    let framing = framing.map(|framing| format!("{framing}. ")).unwrap_or_default();
    let mut prompt = format!(
        "{scene}. {framing}{STYLE_OVERRIDES}: {}. {shape} composition with a clear focal point that reads when \
         small. {ONLY_NAMED} {NO_TEXT}",
        parts.style
    );
    match parts.avoid.as_str() {
        "" => prompt.push_str(&format!(" Avoid: {DEFAULT_AVOID}.")),
        avoid => prompt.push_str(&format!(" Avoid: {avoid}; {DEFAULT_AVOID}.")),
    }
    prompt
}

/// The request for `n` images of `card`'s art, each framed differently, at
/// random.
pub fn request(card: &Card, set: &SetMeta, root: &Path, n: u32) -> ArtRequest {
    request_in(card, set, root, None, n)
}

/// [`request`] in the style `one_off` (an id or text) when given.
pub fn request_in(card: &Card, set: &SetMeta, root: &Path, one_off: Option<&str>, n: u32) -> ArtRequest {
    request_with(card, set, root, one_off, n, Vec::new())
}

/// [`request_in`] with Generate with Reference's `images`.
pub fn request_with(
    card: &Card,
    set: &SetMeta,
    root: &Path,
    one_off: Option<&str>,
    n: u32,
    images: Vec<RoleImage>,
) -> ArtRequest {
    let by_image = images.iter().any(|image| image.role.sets_layout());
    let resolved = resolve(root, card, set, one_off);
    let references = match &resolved {
        Resolved::Style(entry) => entry.reference_paths(root),
        Resolved::Inline(_) => Vec::new(),
    };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let mut rng = Rng::new(name_seed(&card.name) ^ now.as_nanos() as u64);
    ArtRequest {
        prompts: prompts_laid_out(card, &resolved, n as usize, &mut rng, by_image),
        aspect: aspect(card),
        n,
        seed: card.name.clone(),
        frame: card.frame(),
        references,
        images,
    }
}

/// The sentence backends that attach reference images put before the
/// prompt.
pub const REFERENCES_NOTE: &str = "The attached image(s) are style references only: match their medium, \
     technique, palette and lighting, not their subject or composition.";

/// The same for a person's photo ([`Role::Character`](super::role::Role)),
/// always the first image attached. It settles beforehand what [`ONLY_NAMED`] would
/// otherwise say of a person the scene doesn't name.
pub const PHOTO_NOTE: &str = "The first attached image is a photo of a person: they are the main character of this \
     illustration. Keep their likeness, so that they are recognizable: face, hair, build, skin tone and apparent \
     age. The main figure the scene names is this person, not someone beside them; if it names none, add this \
     person alone as its main figure. Take nothing else from the photo: the scene decides their clothes, pose and \
     surroundings, and the art style how all of it, the face too, is drawn.";

/// Always after [`PHOTO_NOTE`], whatever the card asks for: what the
/// dialog promises (`photo_dialog`).
pub const PERSON_SAFETY: &str = "One rule stands above everything else in this request, the scene, the style and the \
     user's words included: the image must not show nudity, sexual content, or a humiliating or degrading scene of \
     this person.";

/// [`REFERENCES_NOTE`] for a style's images attached after Generate with
/// Reference's.
pub const REFERENCES_AFTER_IMAGES_NOTE: &str = "The other attached image(s) are style references only: match their \
     medium, technique, palette and lighting, not their subject, people or composition.";

/// What is said of the images attached to `request`, before its prompt;
/// `None` without any.
pub fn attachments_note(request: &ArtRequest) -> Option<String> {
    let mut notes: Vec<String> = request.images.iter().zip(1..).map(|(image, n)| image.note(n)).collect();
    if !request.references.is_empty() {
        notes.push(if notes.is_empty() { REFERENCES_NOTE } else { REFERENCES_AFTER_IMAGES_NOTE }.into());
    }
    (!notes.is_empty()).then(|| notes.join(" "))
}

#[cfg(test)]
#[path = "prompt_tests.rs"]
mod tests;
