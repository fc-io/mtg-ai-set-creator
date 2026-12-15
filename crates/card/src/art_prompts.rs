//! A card's (or face's) `art_prompt`: what an image generator should draw.
//! One prompt is text, `art_prompt = "…"`; several are a list,
//! `art_prompt = ["…", "…"]`, whose first is the default: the one batches,
//! the CLI (without `--prompt`), exports and the card's placeholder use,
//! and what "Generate art" draws unless another is picked. A list of one
//! is written back as text. `docs/card-format.md`, "Art prompts".

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// The prompts, in the file's order; the first is the default.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ArtPrompts(Vec<String>);

impl ArtPrompts {
    pub fn new(prompts: Vec<String>) -> Self {
        Self(prompts)
    }

    /// Every prompt, the default first.
    pub fn all(&self) -> &[String] {
        &self.0
    }

    /// How many there are.
    pub fn count(&self) -> usize {
        self.0.len()
    }

    /// The default: the first, as written (it may be blank).
    pub fn first(&self) -> Option<&str> {
        self.get(0)
    }

    /// Prompt `ix` (0 the first).
    pub fn get(&self, ix: usize) -> Option<&str> {
        self.0.get(ix).map(String::as_str)
    }

    /// Prompt `ix` alone, as an `art_prompt` of one; `None` when there is
    /// no such prompt.
    pub fn only(&self, ix: usize) -> Option<ArtPrompts> {
        self.get(ix).map(|prompt| prompt.into())
    }

    /// How prompt `ix` is named in a message, when there are several
    /// ("prompt 2"); `None` for a single prompt.
    pub fn which(&self, ix: usize) -> Option<String> {
        (self.count() > 1).then(|| format!("prompt {}", ix + 1))
    }

    /// Prompt `ix` (0 the first) for a picker: "2 · A knight holds the…",
    /// its first line cut at `words` words.
    pub fn label(&self, ix: usize, words: usize) -> String {
        let text = self.get(ix).unwrap_or_default();
        let line = text.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or("(empty)");
        let all: Vec<&str> = line.split_whitespace().collect();
        let more = if all.len() > words { "…" } else { "" };
        format!("{} · {}{more}", ix + 1, all[..all.len().min(words)].join(" "))
    }
}

impl From<String> for ArtPrompts {
    fn from(prompt: String) -> Self {
        Self(vec![prompt])
    }
}

impl From<&str> for ArtPrompts {
    fn from(prompt: &str) -> Self {
        Self(vec![prompt.to_string()])
    }
}

impl From<Vec<String>> for ArtPrompts {
    fn from(prompts: Vec<String>) -> Self {
        Self(prompts)
    }
}

impl Serialize for ArtPrompts {
    fn serialize<S: Serializer>(&self, ser: S) -> Result<S::Ok, S::Error> {
        match self.0.as_slice() {
            [one] => ser.serialize_str(one),
            many => many.serialize(ser),
        }
    }
}

impl<'de> Deserialize<'de> for ArtPrompts {
    fn deserialize<D: Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Value {
            One(String),
            Many(Vec<String>),
        }
        Ok(match Value::deserialize(de)? {
            Value::One(one) => Self(vec![one]),
            Value::Many(many) => Self(many),
        })
    }
}

/// The default prompt of `prompts`, trimmed, when it says anything.
pub fn default_of(prompts: &Option<ArtPrompts>) -> Option<&str> {
    prompts.as_ref().and_then(ArtPrompts::first).map(str::trim).filter(|prompt| !prompt.is_empty())
}

#[cfg(test)]
mod tests {
    use super::ArtPrompts;
    use crate::Card;

    #[test]
    fn one_prompt_is_text_and_several_a_list_whose_first_is_the_default() {
        let one = Card::from_toml("name = \"A\"\nart_prompt = \"An angel\"\n").unwrap();
        assert_eq!(one.art_prompt, Some("An angel".into()));
        assert_eq!(one.to_toml(), "name = \"A\"\nart_prompt = \"An angel\"\n");

        let text = "name = \"A\"\nart_prompt = [\"An angel\", \"A choir\"]\n";
        let many = Card::from_toml(text).unwrap();
        let prompts = many.art_prompt.clone().unwrap();
        assert_eq!(prompts.all(), ["An angel", "A choir"]);
        assert_eq!((prompts.first(), prompts.get(1), prompts.count()), (Some("An angel"), Some("A choir"), 2));
        assert_eq!(Card::from_toml(&many.to_toml()).unwrap(), many);
        assert_eq!(many.default_art_prompt(), Some("An angel"));

        // A list of one reads as that one and is written as text.
        let single = Card::from_toml("name = \"A\"\nart_prompt = [\"An angel\"]\n").unwrap();
        assert_eq!(single.to_toml(), one.to_toml());
    }

    #[test]
    fn faces_have_their_own_list() {
        let text = "name = \"Front\"\nart_prompt = \"A\"\n\n[[faces]]\nname = \"Back\"\n\
                    art_prompt = [\"B one\", \"B two\"]\n";
        let card = Card::from_toml(text).unwrap();
        let back = card.face(1).unwrap();
        assert_eq!(back.art_prompt.as_ref().map(ArtPrompts::count), Some(2));
        assert_eq!(back.default_art_prompt(), Some("B one"));
        assert_eq!(card.default_art_prompt(), Some("A"));
    }

    #[test]
    fn a_picked_prompt_becomes_the_cards_only_one() {
        let card = Card::from_toml("name = \"A\"\nart_prompt = [\"One\", \"Two\"]\n").unwrap();
        assert_eq!(card.with_art_prompt(1).unwrap().art_prompt, Some("Two".into()));
        assert_eq!(card.with_art_prompt(0).unwrap().art_prompt, Some("One".into()));
        assert!(card.with_art_prompt(2).is_none());
        // Without prompts, only the first (none) is there to pick.
        assert_eq!(Card::named("B").with_art_prompt(0), Some(Card::named("B")));
    }

    #[test]
    fn labels_number_the_prompts_and_cut_their_first_line() {
        let prompts = ArtPrompts::new(vec!["A knight holds the gate at dawn".into(), "\n Ruins\nmore".into()]);
        assert_eq!(prompts.label(0, 4), "1 · A knight holds the…");
        assert_eq!(prompts.label(1, 4), "2 · Ruins");
        assert_eq!((prompts.which(1).as_deref(), ArtPrompts::from("x").which(0)), (Some("prompt 2"), None));
    }
}
