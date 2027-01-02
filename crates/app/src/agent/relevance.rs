//! Which of the set's cards and lore pages a request is most about, so the
//! prompt gives those in full and the rest as one-liners
//! ([`super::prompt`], `docs/agent.md`, "Choosing what goes in full").
//! Deterministic and cheap: words and fields compared, no embeddings.
//!
//! A card scores for being named in the message (its name, a face's,
//! its translation or its file), being open in another tab, being linked
//! to the open card (a token it makes, its meld partner, a lore page they
//! share), and for being like the request or the open card: the colors,
//! rarity and card types the message names (else the open card's), the
//! creature types, keywords (the set's and evergreen ones) and archetypes
//! named or shared, and rules text that shares rare words with the
//! message. The open card and the files referenced with `@` are already
//! whole in the prompt and aren't ranked.
//!
//! What the ranking reads of a card is taken once ([`Facts`]), so a
//! format's thousands of cards can be ranked for every message from facts
//! taken once for them all ([`Corpus`], [`rank_corpus`]).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use card::Card;

use super::AgentContext;

/// A card the request is about, with why (for the prompt's line and the
/// tests).
#[derive(Clone, Debug, PartialEq)]
pub struct Ranked {
    pub path: PathBuf,
    pub score: u32,
    /// The strongest reasons first: "named in the message", "open in a tab".
    pub why: Vec<&'static str>,
}

/// A card of a [`Corpus`] the request is about: its place there, with why.
#[derive(Clone, Debug, PartialEq)]
pub struct Scored {
    pub at: usize,
    pub score: u32,
    pub why: Vec<&'static str>,
}

/// Scores of the signals; a card needs [`MIN_SCORE`] to go in full.
const NAMED: u32 = 100;
const TAB: u32 = 80;
const TOKEN: u32 = 40;
const MELD: u32 = 40;
const SAME_LORE: u32 = 25;
const TYPE_NAMED: u32 = 30;
const KEYWORD_NAMED: u32 = 20;
const ARCHETYPE_NAMED: u32 = 10;
const SAME_COLOR: u32 = 8;
const NEAR_COLOR: u32 = 3;
const SAME_RARITY: u32 = 3;
const SAME_KIND: u32 = 4;
const SHARED_KEYWORD: u32 = 8;
const SHARED_TYPE: u32 = 6;
/// The most the words of the rules text add.
const WORDS_MAX: f64 = 12.0;
/// The least score a card needs to go in full: more than a shared color
/// and rarity alone.
pub const MIN_SCORE: u32 = 12;
/// A card scoring this much (named, in a tab, linked to the open card)
/// goes in full beyond [`top_k`], up to [`super::refs::MAX_FILES`].
const MUST: u32 = TOKEN;

/// Pages whose text shares two or more of the message's rare words: at
/// most this many, each scoring at least [`LORE_WORDS_MIN`] (the words'
/// weights summed).
const LORE_WORD_PAGES: usize = 2;
const LORE_WORDS_MIN: f64 = 3.0;

/// How many cards a request gives in full, by the set's size: 6 for a
/// small set, one more per 12 cards, at most 16.
pub fn top_k(cards: usize) -> usize {
    (cards / 12).clamp(6, 16)
}

/// The cards `context`'s set has for the request `message`, best first
/// (score, then file), each over [`MIN_SCORE`]: at most [`top_k`], and
/// the must-haves beyond it up to [`super::refs::MAX_FILES`].
pub fn top_cards(context: &AgentContext, message: &str) -> Vec<Ranked> {
    top_of(context, rank_cards(context, message))
}

/// [`top_cards`] of the cards `ranked` ([`rank_cards`]) for a request.
pub fn top_of(context: &AgentContext, ranked: Vec<Ranked>) -> Vec<Ranked> {
    top_n(context.cards.len(), ranked, |card| card.score)
}

/// Those of `ranked` (best first) a request of `cards` cards gives in full:
/// at most [`top_k`] over [`MIN_SCORE`], and the must-haves beyond it.
pub fn top_n<T>(cards: usize, ranked: Vec<T>, score: impl Fn(&T) -> u32) -> Vec<T> {
    let k = top_k(cards);
    let mut out: Vec<T> = Vec::new();
    for card in ranked.into_iter().filter(|card| score(card) >= MIN_SCORE) {
        if out.len() < k || (score(&card) >= MUST && out.len() < super::refs::MAX_FILES) {
            out.push(card);
        }
    }
    out
}

/// What a card is as the ranking reads it, taken once: the names a message
/// may call it by, the words of its name, type and rules, its creature
/// types, card types, keywords, colors and rarity.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    names: Vec<String>,
    words: BTreeSet<String>,
    subtypes: BTreeSet<String>,
    kinds: BTreeSet<String>,
    keywords: BTreeSet<String>,
    colors: BTreeSet<char>,
    rarity: Option<String>,
}

impl Facts {
    /// `card`'s facts: its files `stems` (a format's card by its key,
    /// `SWE:shock`) and its `translated` name among its names, the set's
    /// `keywords` (lower case) among its keywords.
    pub fn of(card: &Card, stems: &[&str], translated: Option<String>, keywords: &[String]) -> Facts {
        let faces = || {
            std::iter::once((card.name.as_str(), card.type_line.as_deref(), card.rules_text.as_deref())).chain(
                card.faces
                    .iter()
                    .map(|face| (face.name.as_str(), face.type_line.as_deref(), face.rules_text.as_deref())),
            )
        };
        let mut names: Vec<String> = faces().map(|(name, ..)| name.to_owned()).collect();
        names.push(card.full_name());
        names.extend(translated);
        for stem in stems {
            names.push(format!("{stem}.toml"));
            if stem.contains('_') {
                names.push(stem.to_string());
            }
        }
        names.retain(|name| name.trim().chars().count() >= 3);
        let rules = faces().filter_map(|(_, _, rules)| rules).collect::<Vec<_>>().join("\n").to_lowercase();
        let mut subtypes = BTreeSet::new();
        let mut kinds = BTreeSet::new();
        for (_, line, _) in faces() {
            let line = line.unwrap_or("").to_lowercase();
            if let Some((_, after)) = line.split_once('—') {
                subtypes.extend(after.split_whitespace().map(str::to_string));
            }
            kinds.extend(line.split(|c: char| !c.is_alphanumeric()).filter(|w| KINDS.contains(w)).map(str::to_string));
        }
        if card.layout.as_deref() == Some("adventure") {
            kinds.insert("adventure".into());
        }
        let keywords = EVERGREEN
            .iter()
            .map(|word| word.to_string())
            .chain(keywords.iter().cloned())
            .filter(|word| card::lore::mentions_lower(&rules, word.trim()))
            .collect();
        Facts {
            names,
            words: words(&format!("{}\n{}\n{rules}", card.full_name(), card.type_line.as_deref().unwrap_or(""))),
            subtypes,
            kinds,
            keywords,
            colors: colors_of(card),
            rarity: card.rarity.clone(),
        }
    }

    /// Whether it is of the card type `kind` ([`KINDS`]: `creature`).
    pub fn has_kind(&self, kind: &str) -> bool {
        self.kinds.contains(kind)
    }
}

/// The cards a ranking is over, their [`Facts`] taken once, with how many
/// cards each word is on (for the words' weights) and every creature type.
#[derive(Clone, Debug, Default)]
pub struct Corpus {
    pub facts: Vec<Facts>,
    seen: BTreeMap<String, usize>,
    types: BTreeSet<String>,
}

impl Corpus {
    pub fn of(facts: Vec<Facts>) -> Corpus {
        let mut seen: BTreeMap<String, usize> = BTreeMap::new();
        let mut types = BTreeSet::new();
        for card in &facts {
            for word in &card.words {
                *seen.entry(word.clone()).or_default() += 1;
            }
            types.extend(card.subtypes.iter().cloned());
        }
        Corpus { facts, seen, types }
    }
}

/// What the request asks for, read from the message and the open card.
struct Wants {
    message: String,
    /// Colors as letters (`R`, `UB`): the message's, else the open card's.
    colors: BTreeSet<char>,
    rarity: Option<String>,
    /// Card type words (`creature`, `saga`): the message's, else the open
    /// card's main type.
    kinds: BTreeSet<String>,
    /// Creature types the message names (lower case).
    types_named: BTreeSet<String>,
    /// The open card's creature types, keywords and lore links.
    open_types: BTreeSet<String>,
    open_keywords: BTreeSet<String>,
    open_lore: BTreeSet<String>,
    keywords_named: BTreeSet<String>,
    archetypes_named: BTreeSet<String>,
    /// The message's rare words, with their weight.
    words: BTreeMap<String, f64>,
}

const COLOR_WORDS: [(&str, char); 5] = [("white", 'W'), ("blue", 'U'), ("black", 'B'), ("red", 'R'), ("green", 'G')];
const RARITIES: [&str; 4] = ["common", "uncommon", "rare", "mythic"];
/// Card type words a request names (and the open card's main type).
const KINDS: [&str; 15] = [
    "creature",
    "instant",
    "sorcery",
    "enchantment",
    "artifact",
    "planeswalker",
    "land",
    "battle",
    "saga",
    "class",
    "token",
    "equipment",
    "aura",
    "vehicle",
    "adventure",
];
/// Evergreen keywords, as cards write them.
const EVERGREEN: [&str; 16] = [
    "flying",
    "first strike",
    "double strike",
    "deathtouch",
    "defender",
    "haste",
    "hexproof",
    "indestructible",
    "lifelink",
    "menace",
    "reach",
    "trample",
    "vigilance",
    "ward",
    "flash",
    "prowess",
];
/// Words too common to tell cards apart.
const STOPWORDS: [&str; 40] = [
    "this",
    "that",
    "with",
    "from",
    "into",
    "your",
    "their",
    "they",
    "them",
    "then",
    "each",
    "card",
    "cards",
    "make",
    "more",
    "less",
    "until",
    "turn",
    "when",
    "whenever",
    "target",
    "creature",
    "creatures",
    "control",
    "have",
    "gets",
    "what",
    "about",
    "like",
    "some",
    "other",
    "them",
    "these",
    "those",
    "only",
    "give",
    "existing",
    "would",
    "should",
    "could",
];

fn colors_of(card: &Card) -> BTreeSet<char> {
    card.colors().into_iter().map(|color| color.letter()).collect()
}

/// The card's rules text, every face, lower case.
fn rules_of(card: &Card) -> String {
    let faces = std::iter::once(card.rules_text.as_deref()).chain(card.faces.iter().map(|f| f.rules_text.as_deref()));
    faces.flatten().collect::<Vec<_>>().join("\n").to_lowercase()
}

/// The words of a type line after its dash, lower case.
fn subtypes(card: &Card) -> BTreeSet<String> {
    Facts::of(card, &[], None, &[]).subtypes
}

/// The words of `text` a request is about: lower case, 4 letters or
/// more, not [`STOPWORDS`].
fn words(text: &str) -> BTreeSet<String> {
    card::fold::fold(&text.to_lowercase())
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.chars().count() >= 4 && !STOPWORDS.contains(word))
        .map(|word| word.trim_end_matches('s').to_string())
        .filter(|word| word.len() >= 4)
        .collect()
}

/// What `message` asks of the cards of `corpus`: with the open card `open`
/// (its facts `facts`) for what it doesn't say, and the set's `archetypes`.
fn wants(
    message: &str,
    open: Option<(&Card, &Facts)>,
    archetypes: &[card::targets::Archetype],
    keywords: &[String],
    corpus: &Corpus,
) -> Wants {
    let lower = message.to_lowercase();
    let mentioned = |word: &str| card::lore::mentions_lower(&lower, word);
    let mut colors: BTreeSet<char> =
        COLOR_WORDS.iter().filter(|(word, _)| mentioned(word)).map(|(_, letter)| *letter).collect();
    if colors.is_empty()
        && let Some((_, facts)) = open
    {
        colors = facts.colors.clone();
    }
    let rarity = RARITIES
        .iter()
        .find(|word| mentioned(word))
        .map(|word| word.to_string())
        .or_else(|| open.and_then(|(card, _)| card.rarity.clone()));
    let mut kinds: BTreeSet<String> = KINDS
        .iter()
        .filter(|word| mentioned(word) || mentioned(&format!("{word}s")) || mentioned(&format!("{word}es")))
        .map(|word| word.to_string())
        .collect();
    if kinds.is_empty()
        && let Some((_, facts)) = open
    {
        kinds = facts.kinds.clone();
    }
    let types_named = (corpus.types.iter())
        .filter(|word| !KINDS.contains(&word.as_str()))
        .filter(|word| mentioned(word) || mentioned(&format!("{word}s")) || mentioned(&format!("{word}es")))
        .cloned()
        .collect();
    let keywords_named = EVERGREEN
        .iter()
        .map(|word| word.to_string())
        .chain(keywords.iter().cloned())
        .filter(|word| mentioned(word.trim()))
        .collect();
    let archetypes_named = archetypes
        .iter()
        .filter(|archetype| {
            message.split(|c: char| !c.is_alphanumeric()).any(|word| word == archetype.pair)
                || (!archetype.name.trim().is_empty() && card::lore::mentions(&lower, &archetype.name))
        })
        .map(|archetype| archetype.pair.clone())
        .collect();
    let cards = corpus.facts.len();
    let n = cards.max(1) as f64;
    let words = words(message)
        .into_iter()
        .filter_map(|word| {
            let seen = *corpus.seen.get(&word)?;
            // A word on most cards tells nothing; one on few, much.
            (seen * 4 <= cards.max(4)).then(|| (word, (n / seen as f64).ln().max(0.5)))
        })
        .collect();
    Wants {
        message: lower,
        colors,
        rarity,
        kinds,
        types_named,
        open_types: open.map(|(_, facts)| facts.subtypes.clone()).unwrap_or_default(),
        open_keywords: open.map(|(_, facts)| facts.keywords.clone()).unwrap_or_default(),
        open_lore: open.map(|(card, _)| card.lore.iter().cloned().collect()).unwrap_or_default(),
        keywords_named,
        archetypes_named,
        words,
    }
}

/// A card of a set being ranked, for the signals only a set has: the
/// context, the card's file and the card.
struct InSet<'a> {
    context: &'a AgentContext,
    path: &'a Path,
    card: &'a Card,
    open: Option<&'a Card>,
}

/// The score of the card of `facts` for `wants` (of `message`), with why;
/// `set`, the card of a set, for what only a set has.
fn score(facts: &Facts, wants: &Wants, message: &str, set: Option<InSet>) -> (u32, Vec<&'static str>) {
    let mut score = 0;
    let mut why = Vec::new();
    let mut add = |points: u32, reason: &'static str| {
        score += points;
        if !why.contains(&reason) {
            why.push(reason);
        }
    };
    if facts.names.iter().any(|name| named(message, &wants.message, name)) {
        add(NAMED, "named in the message");
    }
    if let Some(InSet { context, path, card, open }) = &set {
        if context.open_tabs.iter().any(|tab| tab.as_path() == *path) {
            add(TAB, "open in a tab");
        }
        if let Some(open) = open {
            if makes_token(open, card) || makes_token(card, open) {
                add(TOKEN, "a token of the open card's");
            }
            let meld = |a: &Card, b: &Card| a.meld_with.as_deref().is_some_and(|m| m.eq_ignore_ascii_case(&b.name));
            if meld(open, card) || meld(card, open) {
                add(MELD, "the open card's meld partner");
            }
            if card.lore.iter().any(|link| wants.open_lore.contains(link)) {
                add(SAME_LORE, "shares a lore page with the open card");
            }
        }
    }
    if facts.subtypes.iter().any(|word| wants.types_named.contains(word)) {
        add(TYPE_NAMED, "of a creature type the message names");
    }
    if facts.keywords.iter().any(|word| wants.keywords_named.contains(word)) {
        add(KEYWORD_NAMED, "has a keyword the message names");
    }
    if let Some(InSet { card, .. }) = &set
        && wants.archetypes_named.iter().any(|pair| card::design::tagged_for(card, pair))
    {
        add(ARCHETYPE_NAMED, "tagged for the archetype");
    }
    if !wants.colors.is_empty() {
        if facts.colors == wants.colors {
            add(SAME_COLOR, "same color");
        } else if facts.colors.intersection(&wants.colors).next().is_some() {
            add(NEAR_COLOR, "shares a color");
        }
    }
    if (wants.rarity.as_deref())
        .is_some_and(|want| facts.rarity.as_deref().is_some_and(|r| r.eq_ignore_ascii_case(want)))
    {
        add(SAME_RARITY, "same rarity");
    }
    let shared_kinds = facts.kinds.intersection(&wants.kinds).count().min(2) as u32;
    if shared_kinds > 0 {
        add(SAME_KIND * shared_kinds, "same card type");
    }
    let shared = facts.keywords.intersection(&wants.open_keywords).count() as u32;
    if shared > 0 {
        add(SHARED_KEYWORD * shared.min(2), "shares a keyword with the open card");
    }
    if facts.subtypes.iter().any(|word| wants.open_types.contains(word) && !KINDS.contains(&word.as_str())) {
        add(SHARED_TYPE, "shares a creature type with the open card");
    }
    let lexical: f64 =
        wants.words.iter().filter(|(word, _)| facts.words.contains(*word)).map(|(_, weight)| weight).sum();
    if lexical >= 1.0 {
        add((lexical * 2.0).min(WORDS_MAX).round() as u32, "words like the message's");
    }
    (score, why)
}

/// Every card but the open one and those referenced with `@`, scored for
/// `message`, best first (then by file). Cards that score nothing are
/// left out.
pub fn rank_cards(context: &AgentContext, message: &str) -> Vec<Ranked> {
    let set_keywords: Vec<String> =
        context.set.keywords.iter().map(|keyword| keyword.name.trim().to_lowercase()).collect();
    let locale = (!context.set.locale.is_english()).then_some(&context.set.locale.code);
    let facts = |path: &Path, card: &Card| {
        let stem = path.file_stem().map(|stem| stem.to_string_lossy().into_owned());
        let translated = locale.map(|code| card::lang::full_name_in(card, code));
        Facts::of(card, &stem.iter().map(String::as_str).collect::<Vec<_>>(), translated, &set_keywords)
    };
    let corpus = Corpus::of(context.cards.iter().map(|(path, card)| facts(path, card)).collect());
    let open_card = context.active_card().map(|(_, card)| card);
    let open_facts = open_card.as_ref().map(|card| Facts::of(card, &[], None, &set_keywords));
    let open = open_card.as_ref().zip(open_facts.as_ref());
    let wants = wants(message, open, &context.set.archetypes, &set_keywords, &corpus);
    let open_path = context.active.as_ref().map(|(path, _)| path.clone());
    let referenced: BTreeSet<String> = context.references.iter().map(|attachment| attachment.rel.clone()).collect();
    // A big job's round: the cards it did already aren't its items.
    let done = context.round.as_ref().map(|round| round.done_paths(context)).unwrap_or_default();
    let mut out = Vec::new();
    for ((path, card), facts) in context.cards.iter().zip(&corpus.facts) {
        if Some(path) == open_path.as_ref()
            || referenced.contains(&card::paths::rel(&context.root, path))
            || done.contains(path)
        {
            continue;
        }
        let set = InSet { context, path, card, open: open_card.as_ref() };
        let (score, why) = score(facts, &wants, message, Some(set));
        if score > 0 {
            out.push(Ranked { path: path.clone(), score, why });
        }
    }
    out.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.path.cmp(&b.path)));
    out
}

/// The cards of `corpus` scored for `message`, as [`rank_cards`] scores a
/// set's without an open card, archetypes or keywords of its own: best
/// first, then in the corpus's order. Cards that score nothing are left out.
pub fn rank_corpus(corpus: &Corpus, message: &str) -> Vec<Scored> {
    let wants = wants(message, None, &[], &[], corpus);
    let mut out: Vec<Scored> = (corpus.facts.iter().enumerate())
        .filter_map(|(at, facts)| {
            let (score, why) = score(facts, &wants, message, None);
            (score > 0).then_some(Scored { at, score, why })
        })
        .collect();
    out.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.at.cmp(&b.at)));
    out
}

/// Whether `message` (and `lower`, it in lower case) names `name`: a
/// name of several words in any case, a one-word name ("Turn" of Turn //
/// Burn, "Bolt") only as written, so a word of the request isn't taken
/// for a card.
fn named(message: &str, lower: &str, name: &str) -> bool {
    match name.trim().contains([' ', '_']) {
        true => card::lore::mentions(lower, name),
        false => {
            let name = name.trim();
            message.match_indices(name).any(|(at, _)| {
                let before = message[..at].chars().next_back();
                let after = message[at + name.len()..].chars().next();
                before.is_none_or(|c| !c.is_alphanumeric()) && after.is_none_or(|c| !c.is_alphanumeric())
            })
        }
    }
}

/// Whether `maker`'s rules text creates the token `token` (a card whose
/// type line says Token), by its name or a subtype.
fn makes_token(maker: &Card, token: &Card) -> bool {
    let is_token = token.type_line.as_deref().is_some_and(|line| line.to_lowercase().contains("token"));
    let rules = rules_of(maker);
    if !is_token || !rules.contains("token") || !rules.contains("create") {
        return false;
    }
    let mut names = subtypes(token);
    names.insert(token.name.trim().to_lowercase());
    names.iter().any(|name| name.len() >= 3 && card::lore::mentions(&rules, name))
}

/// The lore pages the request is about, by id, best first, for the prompt
/// to give in full after the pages marked `Agent: always`: the pages the
/// message names (a title or an "Also known as" name), those linked to
/// the open card, the referenced cards and those of the `cards` the
/// request is most about (named, in a tab, linked to the open card), the creature-type pages of their types and of the types the
/// message names, then pages whose text shares rare words with the
/// message. Pages marked always aren't in it (they go anyway).
pub fn rank_lore(context: &AgentContext, message: &str, cards: &[Ranked], pages: &[card::lore::Page]) -> Vec<String> {
    let dict = &context.set.locale.dict;
    let mut out: Vec<String> = Vec::new();
    let mut push = |id: &str| {
        if !out.iter().any(|seen| seen == id) {
            out.push(id.to_string());
        }
    };
    let candidates: Vec<&card::lore::Page> =
        pages.iter().filter(|page| !page.is_readme() && !page.always_for_agent).collect();
    for page in &candidates {
        if page.names().iter().any(|name| name.chars().count() >= 3 && card::lore::mentions(message, name)) {
            push(&page.id);
        }
    }
    let about: Vec<Card> = context
        .active_card()
        .map(|(_, card)| card)
        .into_iter()
        .chain(context.references.iter().filter_map(|attachment| {
            context
                .cards
                .iter()
                .find(|(path, _)| card::paths::rel(&context.root, path) == attachment.rel)
                .map(|(_, card)| card.clone())
        }))
        .chain(cards.iter().filter(|ranked| ranked.score >= MUST).filter_map(|ranked| {
            context.cards.iter().find(|(path, _)| *path == ranked.path).map(|(_, card)| card.clone())
        }))
        .collect();
    for card in &about {
        for page in card::lore::linked(card, pages) {
            push(&page.id);
        }
    }
    let lower = message.to_lowercase();
    for page in candidates.iter().filter(|page| page.is_creature_type_page()) {
        let named = page.english_types(dict).iter().chain(&page.creature_types).any(|word| {
            let word = word.to_lowercase();
            card::lore::mentions(&lower, &word) || card::lore::mentions(&lower, &format!("{word}s"))
        });
        if named {
            push(&page.id);
        }
    }
    for card in &about {
        for page in card::lore::by_type(card, pages, dict) {
            push(&page.id);
        }
    }
    // Pages sharing rare words with the message, best first.
    let asked = words(message);
    let texts: Vec<BTreeSet<String>> = candidates.iter().map(|page| words(&page.text)).collect();
    let n = candidates.len().max(1) as f64;
    let mut scored: Vec<(f64, &str)> = candidates
        .iter()
        .zip(&texts)
        .filter_map(|(page, text)| {
            let shared: Vec<&String> = asked.iter().filter(|word| text.contains(*word)).collect();
            let score: f64 = shared
                .iter()
                .map(|word| {
                    let seen = texts.iter().filter(|other| other.contains(*word)).count().max(1);
                    (n / seen as f64).ln()
                })
                .sum();
            (shared.len() >= 2 && score >= LORE_WORDS_MIN).then_some((score, page.id.as_str()))
        })
        .collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(b.1)));
    for (_, id) in scored.into_iter().take(LORE_WORD_PAGES) {
        push(id);
    }
    out
}

#[cfg(test)]
#[path = "relevance_tests.rs"]
mod tests;
