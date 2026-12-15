//! `art-prompt-style`: an art prompt with style words in it. An art prompt
//! says what is in the picture; how it looks (medium, technique, palette,
//! lighting, rendering, artists) is the card's art style, which the app
//! adds after it (`docs/art.md`). A curated list of phrases ([`PHRASES`]),
//! matched as whole words outside quotes and the card's names, kept to
//! words that are style rather than content: "a red cloak" and "moonlight
//! on the water" are content, "red ochre palette" and "moonlit palette"
//! are style (by "palette").

use super::art_prompt::{names, unquoted, written};
use super::{Lint, Severity};
use crate::Card;

/// Style words and phrases, lowercase, words split as [`words`] splits
/// them ("cel-shaded" is "cel shaded"). A longer phrase wins over a
/// shorter one inside it ("sepia ink" over "sepia").
pub const PHRASES: &[&str] = &[
    // Media and technique.
    "watercolour",
    "watercolours",
    "watercolor",
    "watercolors",
    "oil painting",
    "oil on canvas",
    "in oils",
    "gouache",
    "acrylic painting",
    "acrylics",
    "tempera",
    "ink wash",
    "pen and ink",
    "sepia ink",
    "india ink",
    "ink drawing",
    "in ink",
    "sepia",
    "charcoal drawing",
    "charcoal sketch",
    "in charcoal",
    "pencil sketch",
    "linocut",
    "woodcut",
    "woodblock",
    "woodblock print",
    "wood engraving",
    "copperplate etching",
    "lithograph",
    "pastel drawing",
    "in pastel",
    "pastels",
    "digital painting",
    "digital art",
    "3d render",
    "3d rendering",
    "rendered in",
    "octane render",
    "unreal engine",
    "photorealistic",
    "photorealism",
    "photo realistic",
    "photographic",
    "photography",
    "hyperrealistic",
    "hyper realistic",
    "cel shaded",
    "cel shading",
    "pixel art",
    "impasto",
    "brushstroke",
    "brushstrokes",
    "brush strokes",
    "brushwork",
    "painterly",
    "painted in a",
    "painted in the",
    "painted by",
    "hand painted",
    "illustration",
    "illustrative",
    "concept art",
    "fantasy art",
    "line art",
    // Palette and lighting as a look.
    "palette",
    "muted tones",
    "muted colours",
    "muted colors",
    "earthy tones",
    "earth tones",
    "warm tones",
    "cool tones",
    "sepia tones",
    "warm light",
    "warm lighting",
    "cool light",
    "golden hour",
    "chiaroscuro",
    "moody",
    "cinematic",
    "dramatic lighting",
    "dramatic light",
    "studio lighting",
    "rim light",
    "rim lighting",
    "volumetric light",
    "volumetric lighting",
    "god rays",
    "atmospheric lighting",
    "soft focus",
    "bokeh",
    "depth of field",
    "lens flare",
    "high contrast",
    "desaturated",
    "monochrome",
    "monochromatic",
    "duotone",
    "vibrant colours",
    "vibrant colors",
    "colour grading",
    "color grading",
    // Texture, film and camera.
    "textured paper",
    "paper texture",
    "canvas texture",
    "buff paper",
    "film grain",
    "film still",
    "35mm",
    "50mm",
    "wide angle lens",
    "telephoto",
    "fisheye",
    "tilt shift",
    "long exposure",
    "polaroid",
    "highly detailed",
    "hyperdetailed",
    "4k",
    "8k",
    "masterpiece",
    // Styles and artists.
    "style",
    "styled",
    "in the style of",
    "artstation",
    "deviantart",
    "art nouveau",
    "ukiyo e",
    "magic art",
    "rutkowski",
    "greg rutkowski",
    "mucha",
    "alphonse mucha",
    "john bauer",
    "frazetta",
    "frank frazetta",
    "kittelsen",
    "carl larsson",
    "rackham",
    "arthur rackham",
    "moebius",
    "giger",
    "ghibli",
    "rembrandt",
    "vermeer",
    "van gogh",
    "caravaggio",
];

/// `text` lowercase, split into words at anything but letters and digits.
fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect()
}

/// The style phrases in `prompt`, in the order they come, each once;
/// quoted text and `names` (the card's, which may be quoted as they are)
/// left out.
pub fn style_words(prompt: &str, names: &[&str]) -> Vec<&'static str> {
    let mut text = unquoted(prompt);
    for name in names.iter().map(|name| name.trim()).filter(|name| !name.is_empty()) {
        text = text.replace(name, " ");
    }
    let text = words(&text);
    let mut phrases: Vec<(&'static str, Vec<String>)> = PHRASES.iter().map(|p| (*p, words(p))).collect();
    phrases.sort_by_key(|(_, words)| std::cmp::Reverse(words.len()));
    let mut taken = vec![false; text.len()];
    let mut found: Vec<(usize, &'static str)> = Vec::new();
    for (phrase, words) in &phrases {
        let n = words.len();
        for start in 0..text.len().saturating_sub(n - 1) {
            let span = start..start + n;
            if text[span.clone()] == words[..] && !taken[span.clone()].iter().any(|&t| t) {
                taken[span].iter_mut().for_each(|t| *t = true);
                found.push((start, phrase));
            }
        }
    }
    found.sort();
    let mut out: Vec<&'static str> = Vec::new();
    for (_, phrase) in found {
        if !out.contains(&phrase) {
            out.push(phrase);
        }
    }
    out
}

/// One lint for each art prompt with style words in it.
pub(super) fn check(card: &Card, lints: &mut Vec<Lint>) {
    for (which, prompt) in written(card) {
        let found = style_words(prompt, &names(card));
        if found.is_empty() {
            continue;
        }
        let quoted: Vec<String> = found.iter().map(|word| format!("\"{word}\"")).collect();
        lints.push(Lint {
            id: "art-prompt-style",
            severity: Severity::Warn,
            message: format!(
                "{which} has style words ({}): an art prompt says only what is in the picture; the look comes \
                 from the card's art style, which the app adds. Rewrite it to describe only the content.",
                quoted.join(", ")
            ),
            fix: None,
        });
    }
}
