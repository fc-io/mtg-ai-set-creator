//! Real Magic cards as worked examples for a request that designs or
//! reworks cards ([`super::request_kind::Setup::examples`]): 3 cards
//! of the same colors, card type, rarity and about the same mana value
//! from Scryfall, most played first, each as its name, cost, type, stats
//! and Oracle text. They show the model how such a card is costed and
//! worded; it is told not to copy them.
//!
//! What is looked for ([`wanted`]) comes from the message (its colors,
//! rarity, card type and mana value: "a red common 2-drop creature") or,
//! for a rework, from the card it is about (a card the message names, or
//! the open card). A request that says too little (no color and no card)
//! looks nothing up. The lookup ([`collect`]) runs off the main thread
//! with the balance check's search (`scryfall::search`: its cache, rate
//! limit and User-Agent) and gives up after [`TIMEOUT`]; offline, with
//! nothing cached, the request goes without. The Look up real cards as
//! examples setting turns it off.

use std::fmt::Write as _;
use std::time::Duration;

use super::AgentContext;
use super::scryfall::RealCard;

/// How many real cards go in, at most (5 measured no better than 3 in
/// the evals, `docs/agent-evals.md`).
pub const EXAMPLES: usize = 3;
/// The fewest worth sending: fewer found, none go.
pub const MIN_EXAMPLES: usize = 3;
/// How long the lookup may take before the request goes without it.
pub const TIMEOUT: Duration = Duration::from_secs(4);
/// An Oracle text longer than this is cut.
const ORACLE_MAX: usize = 240;

/// What a request's examples are looked for by.
#[derive(Clone, Debug, PartialEq)]
pub struct Wanted {
    /// Scryfall color letters, `wu`; `c` for colorless.
    pub colors: String,
    /// creature, instant, sorcery, enchantment, artifact, planeswalker,
    /// land or battle.
    pub main_type: &'static str,
    pub rarity: Option<String>,
    pub mana_value: Option<u32>,
    /// A card to leave out (the one being reworked).
    pub not_named: Option<String>,
}

const COLOR_WORDS: [(&str, char); 5] = [("white", 'w'), ("blue", 'u'), ("black", 'b'), ("red", 'r'), ("green", 'g')];
const TYPES: [&str; 8] =
    ["creature", "planeswalker", "battle", "instant", "sorcery", "enchantment", "artifact", "land"];
const RARITIES: [&str; 4] = ["common", "uncommon", "rare", "mythic"];
/// Words that make a request about an existing card rather than a new one.
const REWORK: [&str; 9] =
    ["rework", "redesign", "rebalance", "this card", "overcosted", "undercosted", "fix", "tweak", "balance"];
/// Number words a request may cost a card in ("a three-drop").
const NUMBERS: [&str; 9] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight"];

/// What `message` asks examples for, in `context`: the reworked card's
/// colors, type, rarity and mana value; else the message's colors (or an
/// archetype's pair it names), card type (creature by default), rarity
/// and mana value. `None` when it names no color and no card.
pub fn wanted(context: &AgentContext, message: &str) -> Option<Wanted> {
    let lower = message.to_lowercase();
    let mentions = |word: &str| card::lore::mentions(&lower, word);
    let named = super::relevance::top_cards(context, message)
        .into_iter()
        .find(|ranked| ranked.why.contains(&"named in the message"))
        .and_then(|ranked| context.cards.iter().find(|(path, _)| *path == ranked.path).map(|(_, card)| card.clone()));
    let reworks = REWORK.iter().any(|word| lower.contains(word));
    let target = match (named, reworks) {
        (Some(card), true) => Some(card),
        (None, true) => context.active_card().map(|(_, card)| card),
        _ => None,
    };
    if let Some(card) = target {
        let found = super::scryfall::Wanted::of(&card);
        return Some(Wanted {
            colors: found.colors,
            main_type: found.main_type,
            rarity: Some(found.rarity).filter(|rarity| !rarity.is_empty()),
            mana_value: Some(found.mana_value),
            not_named: Some(card.name.clone()),
        });
    }
    let mut colors: String = COLOR_WORDS.iter().filter(|(word, _)| mentions(word)).map(|(_, c)| *c).collect();
    if colors.is_empty() {
        // An archetype's pair, named by its letters or its name.
        for archetype in &context.set.archetypes {
            let pair = archetype.pair.trim();
            let by_letters = message.split(|c: char| !c.is_alphanumeric()).any(|word| word == pair);
            if by_letters || (!archetype.name.trim().is_empty() && mentions(&archetype.name.to_lowercase())) {
                colors = pair.to_lowercase();
                break;
            }
        }
    }
    if colors.is_empty() && mentions("colorless") {
        colors.push('c');
    }
    if colors.is_empty() {
        return None;
    }
    let plural = |word: &str| {
        let ies = word.strip_suffix('y').map(|stem| format!("{stem}ies"));
        mentions(word) || mentions(&format!("{word}s")) || ies.is_some_and(|ies| mentions(&ies))
    };
    let main_type = TYPES.into_iter().find(|word| plural(word)).unwrap_or("creature");
    let rarity =
        RARITIES.iter().find(|word| mentions(word) || mentions(&format!("{word}s"))).map(|word| word.to_string());
    Some(Wanted { colors, main_type, rarity, mana_value: mana_value(&lower), not_named: None })
}

/// The mana value a request names: "2-drop", "two-drop", "mana value 3",
/// "3 mana", "cmc 4", "costs {2}{R}".
fn mana_value(lower: &str) -> Option<u32> {
    let words: Vec<&str> = lower.split(|c: char| c.is_whitespace() || c == ',' || c == '.').collect();
    let number =
        |word: &str| word.parse::<u32>().ok().or_else(|| NUMBERS.iter().position(|n| *n == word).map(|n| n as u32));
    for (ix, word) in words.iter().enumerate() {
        if let Some(head) = word.strip_suffix("-drop").or_else(|| word.strip_suffix("drop"))
            && let Some(n) = number(head.trim_end_matches('-'))
        {
            return Some(n);
        }
        let next = words.get(ix + 1).copied().unwrap_or("");
        if matches!(next, "mana" | "drop")
            && let Some(n) = number(word)
        {
            return Some(n);
        }
        if (*word == "cmc" || (*word == "value" && ix > 0 && words[ix - 1] == "mana"))
            && let Some(n) = number(next)
        {
            return Some(n);
        }
        if word.starts_with('{') && word.ends_with('}') && word.len() > 2 {
            let card = card::Card { mana_cost: Some(word.to_uppercase()), ..card::Card::named("x") };
            return Some(card.mana_value());
        }
    }
    None
}

/// The Scryfall search for `wanted`: its colors exactly, its main type,
/// its rarity (any when none), its mana value ±0 (any when none), paper
/// cards only, no tokens or joke cards.
pub fn query(wanted: &Wanted) -> String {
    let mut q = format!("c={} t:{}", wanted.colors, wanted.main_type);
    if let Some(rarity) = &wanted.rarity {
        let _ = write!(q, " r:{rarity}");
    }
    if let Some(mv) = wanted.mana_value {
        let _ = write!(q, " mv={mv}");
    }
    q.push_str(" game:paper -is:funny -t:token");
    q
}

/// The real cards for `message`, when its kind wants them, the setting
/// is on and Scryfall (or its cache) answers within [`TIMEOUT`]; else
/// none. Blocks up to [`TIMEOUT`]: call it off the main thread.
pub fn collect(context: &AgentContext, message: &str) -> Vec<RealCard> {
    let kind = super::request_kind::of(context, message);
    if !super::request_kind::setup(kind).examples || !crate::settings::get_bool(crate::settings::Key::AgentExamples) {
        return Vec::new();
    }
    let Some(wanted) = wanted(context, message) else { return Vec::new() };
    let query = self::query(&wanted);
    let (send, receive) = std::sync::mpsc::channel();
    // The search goes on after a timeout, and caches what it finds.
    std::thread::spawn(move || {
        let _ = send.send(super::scryfall::search(&query));
    });
    match receive.recv_timeout(TIMEOUT) {
        Ok(Ok(cards)) => pick(&wanted, cards),
        Ok(Err(err)) => {
            eprintln!("no real cards as examples: {err:#}");
            Vec::new()
        }
        Err(_) => {
            eprintln!("no real cards as examples: Scryfall took longer than {} s", TIMEOUT.as_secs());
            Vec::new()
        }
    }
}

/// Up to [`EXAMPLES`] of `cards` (most played first, as Scryfall orders
/// them), without the reworked card; none when fewer than
/// [`MIN_EXAMPLES`] are left.
pub fn pick(wanted: &Wanted, cards: Vec<RealCard>) -> Vec<RealCard> {
    let mut out: Vec<RealCard> = Vec::new();
    for card in cards {
        let same = wanted.not_named.as_deref().is_some_and(|name| card.name.eq_ignore_ascii_case(name));
        if !same && !out.iter().any(|other| other.name == card.name) {
            out.push(card);
        }
        if out.len() == EXAMPLES {
            break;
        }
    }
    if out.len() < MIN_EXAMPLES {
        out.clear();
    }
    out
}

/// The part's text: a line per real card, "name cost — type — P/T —
/// rarity — Oracle text"; nothing for none.
pub fn section(examples: &[RealCard]) -> String {
    if examples.is_empty() {
        return String::new();
    }
    let mut out = String::from(
        "\n# Real Magic cards like the one asked for (from Scryfall, most played first: worked examples of cost, \
         stats and Oracle templating at this rarity; design an original card, don't copy them)\n",
    );
    for real in examples {
        let stats = real.stats();
        let stats = if stats.is_empty() { String::new() } else { format!(" — {stats}") };
        let mut oracle = real.oracle_text.replace('\n', " / ");
        if oracle.chars().count() > ORACLE_MAX {
            oracle = format!("{}…", oracle.chars().take(ORACLE_MAX).collect::<String>());
        }
        let _ = writeln!(
            out,
            "- {} {} — {}{stats} — {} — {oracle}",
            real.name, real.mana_cost, real.type_line, real.rarity
        );
    }
    out
}
