//! Similar real cards from Scryfall, for the balance check: what a card
//! looks for ([`Wanted`]: mana value, colors, main type, rarity,
//! keywords, power and toughness), the search ([`query`]: same colors,
//! the mana value ±1, the main type, the rarity and the ones beside it,
//! in paper, most played first), a simple similarity score ([`score`])
//! and the top few ([`most_similar`]).
//!
//! Searches go through `curl` (as the GitHub API does) with a
//! User-Agent, at most 10 a second, and their answers are cached in the
//! app's cache folder (`scryfall/`) for a day; offline, a stale answer is
//! used, else the check says Scryfall is unreachable. Text only: no
//! images are fetched. Tests never touch the network.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use card::Card;
use serde::{Deserialize, Serialize};

/// How many similar cards are shown and sent.
pub const SHOWN: usize = 8;
/// How long a cached answer is used without asking again.
const CACHE_FOR: Duration = Duration::from_secs(24 * 60 * 60);
/// Scryfall asks for at most 10 requests a second.
const MIN_GAP: Duration = Duration::from_millis(100);
const API: &str = "https://api.scryfall.com/cards/search";

/// A real card, as much as the balance check shows of it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RealCard {
    pub name: String,
    #[serde(default)]
    pub mana_cost: String,
    #[serde(default)]
    pub cmc: f32,
    #[serde(default)]
    pub type_line: String,
    #[serde(default)]
    pub oracle_text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toughness: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loyalty: Option<String>,
    #[serde(default)]
    pub rarity: String,
    #[serde(default)]
    pub set_name: String,
    #[serde(default)]
    pub keywords: Vec<String>,
    /// Its page on Scryfall.
    #[serde(default)]
    pub scryfall_uri: String,
}

impl RealCard {
    /// "2/2", "loyalty 3" or "".
    pub fn stats(&self) -> String {
        match (&self.power, &self.toughness, &self.loyalty) {
            (Some(p), Some(t), _) => format!("{p}/{t}"),
            (_, _, Some(l)) => format!("loyalty {l}"),
            _ => String::new(),
        }
    }
}

/// What a card is compared on.
#[derive(Clone, Debug, PartialEq)]
pub struct Wanted {
    pub name: String,
    pub mana_value: u32,
    /// Its colors as Scryfall letters (`wu`), `c` for colorless.
    pub colors: String,
    /// creature, planeswalker, instant, sorcery, enchantment, artifact,
    /// land or battle.
    pub main_type: &'static str,
    pub subtypes: Vec<String>,
    /// common, uncommon, rare or mythic.
    pub rarity: String,
    /// Keywords it has, lower case (flying, trample, …).
    pub keywords: Vec<String>,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    pub text_len: usize,
}

/// The keywords looked for in rules text.
const KEYWORDS: &[&str] = &[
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
    "flash",
    "ward",
    "prowess",
    "convoke",
    "flashback",
    "cycling",
    "kicker",
    "landfall",
    "scry",
    "surveil",
    "mill",
];

const TYPES: &[&str] = &["creature", "planeswalker", "battle", "instant", "sorcery", "enchantment", "artifact", "land"];

const RARITIES: &[&str] = &["common", "uncommon", "rare", "mythic"];

impl Wanted {
    /// What `card` (its front face) is compared on.
    pub fn of(card: &Card) -> Self {
        let cost = card.mana_cost.clone().unwrap_or_default();
        let mut colors: String =
            card::mana::colors(&cost).into_iter().map(|color| color.letter().to_ascii_lowercase()).collect();
        if colors.is_empty() {
            colors.push('c');
        }
        let type_line = card.type_line.clone().unwrap_or_default();
        let (types, subtypes) = match type_line.split_once('—').or_else(|| type_line.split_once(" - ")) {
            Some((types, subtypes)) => {
                (types.to_lowercase(), subtypes.split_whitespace().map(str::to_string).collect())
            }
            None => (type_line.to_lowercase(), Vec::new()),
        };
        let main_type = TYPES.iter().copied().find(|t| types.contains(t)).unwrap_or("creature");
        let rules = card.rules_text.clone().unwrap_or_default();
        let lower = rules.to_lowercase();
        let keywords = KEYWORDS.iter().filter(|k| has_word(&lower, k)).map(|k| k.to_string()).collect();
        let rarity = card.rarity.as_deref().unwrap_or("common").trim().to_lowercase();
        let rarity = if RARITIES.contains(&rarity.as_str()) { rarity } else { "rare".to_string() };
        let number = |value: &Option<String>| value.as_deref().and_then(|v| v.trim().parse::<i32>().ok());
        Self {
            name: card.name.clone(),
            mana_value: card::mana::mana_value(&cost),
            colors,
            main_type,
            subtypes,
            rarity,
            keywords,
            power: number(&card.power),
            toughness: number(&card.toughness),
            text_len: rules.len(),
        }
    }

    /// "mana value 4–6, white, creature, uncommon to mythic".
    pub fn describe(&self) -> String {
        let (low, high) = rarity_range(&self.rarity);
        let colors = match self.colors.as_str() {
            "c" => "colorless".to_string(),
            letters => letters
                .chars()
                .map(|c| match c {
                    'w' => "white",
                    'u' => "blue",
                    'b' => "black",
                    'r' => "red",
                    _ => "green",
                })
                .collect::<Vec<_>>()
                .join("-"),
        };
        format!(
            "mana value {}–{}, {colors}, {}, {low} to {high}",
            self.mana_value.saturating_sub(1),
            self.mana_value + 1,
            self.main_type
        )
    }
}

/// Whether `word` is in `text` as a whole word.
fn has_word(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(at, _)| {
        let before = text[..at].chars().next_back().is_none_or(|c| !c.is_alphanumeric());
        let after = text[at + word.len()..].chars().next().is_none_or(|c| !c.is_alphanumeric());
        before && after
    })
}

/// The rarity and the ones beside it.
fn rarity_range(rarity: &str) -> (&'static str, &'static str) {
    match rarity {
        "common" => ("common", "uncommon"),
        "uncommon" => ("common", "rare"),
        "rare" => ("uncommon", "mythic"),
        _ => ("rare", "mythic"),
    }
}

/// The Scryfall search for cards like `wanted`; with `keywords`, only
/// those that share one of its keywords.
pub fn query(wanted: &Wanted, keywords: bool) -> String {
    let (low, high) = rarity_range(&wanted.rarity);
    let mut q = format!(
        "c={} t:{} mv>={} mv<={} r>={low} r<={high} game:paper -is:funny -t:token",
        wanted.colors,
        wanted.main_type,
        wanted.mana_value.saturating_sub(1),
        wanted.mana_value + 1,
    );
    let words: Vec<_> = wanted.keywords.iter().filter(|k| !k.contains(' ') || keywords).collect();
    if keywords && !words.is_empty() {
        let any: Vec<_> = words.iter().map(|k| format!("keyword:\"{k}\"")).collect();
        q.push_str(&format!(" ({})", any.join(" or ")));
    }
    q
}

/// The search's URL: the most played first (EDHREC rank), one per card.
pub fn search_url(query: &str) -> String {
    format!("{API}?q={}&order=edhrec&unique=cards", encode(query))
}

fn encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(byte as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

#[derive(Deserialize)]
struct SearchPage {
    #[serde(default)]
    object: String,
    #[serde(default)]
    code: String,
    #[serde(default)]
    details: String,
    #[serde(default)]
    data: Vec<ScryfallCard>,
}

#[derive(Deserialize)]
struct ScryfallCard {
    #[serde(flatten)]
    card: RealCard,
    #[serde(default)]
    card_faces: Vec<RealCard>,
}

/// The cards in a search's answer; "no cards found" is none. A card with
/// faces (no cost or text of its own) takes its front face's.
pub fn parse_search(json: &str) -> anyhow::Result<Vec<RealCard>> {
    let page: SearchPage = serde_json::from_str(json)?;
    if page.object == "error" {
        if page.code == "not_found" {
            return Ok(Vec::new());
        }
        anyhow::bail!("Scryfall: {}", page.details);
    }
    Ok(page
        .data
        .into_iter()
        .map(|found| {
            let mut card = found.card;
            if let Some(front) = found.card_faces.into_iter().next() {
                let take = |mine: &mut String, theirs: String| {
                    if mine.is_empty() {
                        *mine = theirs;
                    }
                };
                take(&mut card.mana_cost, front.mana_cost);
                take(&mut card.oracle_text, front.oracle_text);
                card.power = card.power.or(front.power);
                card.toughness = card.toughness.or(front.toughness);
                card.loyalty = card.loyalty.or(front.loyalty);
            }
            card
        })
        .collect())
}

/// How alike `real` is to `wanted`: higher is closer.
pub fn score(wanted: &Wanted, real: &RealCard) -> f32 {
    let mut score = 0.0;
    let mv_gap = (real.cmc - wanted.mana_value as f32).abs();
    score += 3.0 - 1.5 * mv_gap.min(3.0);
    let rank = |rarity: &str| RARITIES.iter().position(|r| *r == rarity).unwrap_or(2) as i32;
    score += match (rank(&real.rarity) - rank(&wanted.rarity)).abs() {
        0 => 2.0,
        1 => 1.0,
        _ => 0.0,
    };
    let theirs: Vec<String> = real.keywords.iter().map(|k| k.to_lowercase()).collect();
    let shared = wanted.keywords.iter().filter(|k| theirs.contains(k)).count() as f32;
    let all = (wanted.keywords.len() + theirs.len()) as f32 - shared;
    if all > 0.0 {
        score += 4.0 * shared / all;
    }
    let number = |value: &Option<String>| value.as_deref().and_then(|v| v.parse::<i32>().ok());
    if let (Some(p), Some(t), Some(rp), Some(rt)) =
        (wanted.power, wanted.toughness, number(&real.power), number(&real.toughness))
    {
        score += (3.0 - 0.75 * ((p - rp).abs() + (t - rt).abs()) as f32).max(-1.0);
    }
    let subtypes = real.type_line.split_once('—').map_or("", |(_, subtypes)| subtypes);
    if wanted.subtypes.iter().any(|subtype| subtypes.split_whitespace().any(|s| s == subtype)) {
        score += 1.0;
    }
    score -= (real.oracle_text.len() as f32 - wanted.text_len as f32).abs() / 200.0;
    score
}

/// The `n` cards most like `wanted`, closest first (by name on a tie),
/// without a card of its name.
pub fn most_similar(wanted: &Wanted, cards: Vec<RealCard>, n: usize) -> Vec<RealCard> {
    let mut scored: Vec<(f32, RealCard)> = cards
        .into_iter()
        .filter(|card| !card.name.eq_ignore_ascii_case(&wanted.name))
        .map(|card| (score(wanted, &card), card))
        .collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
    scored.dedup_by(|a, b| a.1.name == b.1.name);
    scored.into_iter().take(n).map(|(_, card)| card).collect()
}

/// What a balance check found.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub cards: Vec<RealCard>,
    /// What was searched for, in words.
    pub looked_for: String,
    /// Every answer came from the cache.
    pub cached: bool,
    /// Scryfall couldn't be reached and an answer older than a day was used.
    pub stale: bool,
}

/// Finds the cards most like `card` (a request or two, or the cache).
pub fn find_similar(card: &Card) -> anyhow::Result<Found> {
    let wanted = Wanted::of(card);
    let mut found = Found { cards: Vec::new(), looked_for: wanted.describe(), cached: true, stale: false };
    let mut pool = Vec::new();
    // With the keywords first; without them when that finds too few.
    let searches = if wanted.keywords.is_empty() { vec![false] } else { vec![true, false] };
    for keywords in searches {
        let answer = fetch_cached(&search_url(&query(&wanted, keywords)))?;
        found.cached &= answer.cached;
        found.stale |= answer.stale;
        pool.extend(parse_search(&answer.text)?);
        if pool.len() >= SHOWN * 2 {
            break;
        }
    }
    found.cards = most_similar(&wanted, pool, SHOWN);
    Ok(found)
}

/// The cards a Scryfall `query` finds (its first page, most played first),
/// with the cache, rate limit and User-Agent every search here has: the
/// agent's `scryfall_search` tool ([`super::tools`]).
pub fn search(query: &str) -> anyhow::Result<Vec<RealCard>> {
    parse_search(&fetch_cached(&search_url(query))?.text)
}

struct Answer {
    text: String,
    cached: bool,
    stale: bool,
}

/// The cache folder for Scryfall's answers.
fn cache_dir() -> Option<PathBuf> {
    Some(dirs::cache_dir()?.join("mtg-ai-set-creator").join("scryfall"))
}

fn cache_path(dir: &Path, url: &str) -> PathBuf {
    dir.join(format!("{}.json", &blake3::hash(url.as_bytes()).to_hex()[..32]))
}

fn fetch_cached(url: &str) -> anyhow::Result<Answer> {
    let file = cache_dir().map(|dir| cache_path(&dir, url));
    let cached = file.as_ref().and_then(|file| {
        let age = std::fs::metadata(file).ok()?.modified().ok()?.elapsed().unwrap_or_default();
        Some((std::fs::read_to_string(file).ok()?, age))
    });
    if let Some((text, age)) = &cached
        && *age < CACHE_FOR
    {
        return Ok(Answer { text: text.clone(), cached: true, stale: false });
    }
    match get(url) {
        Ok(text) => {
            if let Some(file) = &file {
                let _ = std::fs::create_dir_all(file.parent().unwrap_or(Path::new(".")));
                let _ = std::fs::write(file, &text);
            }
            Ok(Answer { text, cached: false, stale: false })
        }
        Err(err) => match cached {
            Some((text, _)) => Ok(Answer { text, cached: true, stale: true }),
            None => Err(err.context("Scryfall unreachable")),
        },
    }
}

/// When the last request went out, to keep to Scryfall's rate.
static LAST: Mutex<Option<Instant>> = Mutex::new(None);

fn get(url: &str) -> anyhow::Result<String> {
    {
        let mut last = LAST.lock().unwrap_or_else(|poison| poison.into_inner());
        if let Some(wait) = last.map(|at| MIN_GAP.saturating_sub(at.elapsed())) {
            std::thread::sleep(wait);
        }
        *last = Some(Instant::now());
    }
    let agent = format!("MTGAISetCreator/{} (desktop app)", env!("CARGO_PKG_VERSION"));
    let output = card::platform::command("curl")
        .args(["-sS", "--max-time", "15", "-H"])
        .arg(format!("User-Agent: {agent}"))
        .args(["-H", "Accept: application/json", url])
        .output()?;
    if !output.status.success() {
        anyhow::bail!("{}", String::from_utf8_lossy(&output.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The request to the agent: the card and the real cards, a short
/// verdict, and changes as `set_fields` (offered in the review list).
/// AI prompt: balance-verdict
pub fn verdict_request(filename: &str, card: &Card, found: &Found) -> String {
    let mut out = format!(
        "Balance check of {filename} ({}), the open card, against similar real Magic cards from Scryfall \
         ({}):\n",
        card.full_name(),
        found.looked_for
    );
    for real in &found.cards {
        let stats = real.stats();
        out.push_str(&format!(
            "- {} {} — {}{} — {} ({}) — {}\n",
            real.name,
            real.mana_cost,
            real.type_line,
            if stats.is_empty() { String::new() } else { format!(" — {stats}") },
            real.rarity,
            real.set_name,
            real.oracle_text.replace('\n', " / "),
        ));
    }
    out.push_str(
        "Give a short verdict (two to four sentences) on its power level for its rarity and cost, starting \
         with one line such as \"Above curve for common: compare Wind Drake (2/2 flier for 3)\", naming the \
         real cards you compare with. If it should change, suggest concrete changes as one set_fields action on ",
    );
    out.push_str(filename);
    out.push_str(
        " (cost, stats or rules text; at most three fields); the user accepts or rejects them. Leave out the \
         actions block if it is fine as it is.",
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn angel() -> Card {
        Card::from_toml(
            "name = \"Serra Angel\"\nmana_cost = \"{3}{W}{W}\"\ntype_line = \"Creature — Angel\"\nrarity = \"uncommon\"\n\
             rules_text = \"Flying, vigilance\"\npower = \"4\"\ntoughness = \"4\"\n",
        )
        .unwrap()
    }

    #[test]
    fn wanted_reads_the_card() {
        let wanted = Wanted::of(&angel());
        assert_eq!(wanted.mana_value, 5);
        assert_eq!(wanted.colors, "w");
        assert_eq!(wanted.main_type, "creature");
        assert_eq!(wanted.subtypes, ["Angel"]);
        assert_eq!(wanted.keywords, ["flying", "vigilance"]);
        assert_eq!((wanted.power, wanted.toughness), (Some(4), Some(4)));
        assert_eq!(wanted.describe(), "mana value 4–6, white, creature, common to rare");
        let bolt = Card::from_toml(
            "name = \"Bolt\"\nmana_cost = \"{R}\"\ntype_line = \"Instant\"\nrules_text = \"Deal 3 damage. Scryer\"\n",
        )
        .unwrap();
        let wanted = Wanted::of(&bolt);
        assert_eq!((wanted.main_type, wanted.rarity.as_str(), wanted.colors.as_str()), ("instant", "common", "r"));
        assert!(wanted.keywords.is_empty(), "scry isn't in scryer");
        let ring = Card::from_toml("name = \"Ring\"\nmana_cost = \"{1}\"\ntype_line = \"Artifact\"\n").unwrap();
        assert_eq!(Wanted::of(&ring).colors, "c");
    }

    #[test]
    fn builds_the_query_and_url() {
        let wanted = Wanted::of(&angel());
        assert_eq!(
            query(&wanted, true),
            "c=w t:creature mv>=4 mv<=6 r>=common r<=rare game:paper -is:funny -t:token \
             (keyword:\"flying\" or keyword:\"vigilance\")"
        );
        assert_eq!(query(&wanted, false), "c=w t:creature mv>=4 mv<=6 r>=common r<=rare game:paper -is:funny -t:token");
        let url = search_url("c=w t:creature mv>=4");
        assert_eq!(
            url,
            "https://api.scryfall.com/cards/search?q=c%3Dw+t%3Acreature+mv%3E%3D4&order=edhrec&unique=cards"
        );
    }

    const FIXTURE: &str = r#"{"object":"list","total_cards":4,"has_more":false,"data":[
      {"object":"card","name":"Serra Angel","mana_cost":"{3}{W}{W}","cmc":5.0,"type_line":"Creature — Angel","oracle_text":"Flying, vigilance","power":"4","toughness":"4","rarity":"uncommon","set_name":"Dominaria","keywords":["Flying","Vigilance"],"scryfall_uri":"https://scryfall.com/card/dom/33/serra-angel"},
      {"object":"card","name":"Baneslayer Angel","mana_cost":"{3}{W}{W}","cmc":5.0,"type_line":"Creature — Angel","oracle_text":"Flying, first strike, lifelink, protection from Demons and from Dragons","power":"5","toughness":"5","rarity":"mythic","set_name":"Magic 2010","keywords":["Flying","First strike","Lifelink","Protection"],"scryfall_uri":"https://scryfall.com/card/m10/1/baneslayer-angel"},
      {"object":"card","name":"Wing Shards","mana_cost":"{1}{W}{W}","cmc":3.0,"type_line":"Instant","oracle_text":"Target attacking creature's controller sacrifices it.","rarity":"uncommon","set_name":"Scourge","keywords":["Storm"],"scryfall_uri":"https://scryfall.com/card/scg/27/wing-shards"},
      {"object":"card","name":"Shepherd of the Flock // Usher to Safety","mana_cost":"{1}{W} // {W}","cmc":2.0,"type_line":"Creature — Human Peasant // Instant — Adventure","card_faces":[{"name":"Shepherd of the Flock","mana_cost":"{1}{W}","type_line":"Creature — Human Peasant","oracle_text":"","power":"3","toughness":"1"}],"rarity":"uncommon","set_name":"Throne of Eldraine","keywords":[],"scryfall_uri":"https://scryfall.com/card/eld/28/shepherd"},
      {"object":"card","name":"Air Elemental","mana_cost":"{3}{U}{U}","cmc":5.0,"type_line":"Creature — Elemental","oracle_text":"Flying","power":"4","toughness":"4","rarity":"uncommon","set_name":"Tenth Edition","keywords":["Flying"],"scryfall_uri":"https://scryfall.com/card/10e/71/air-elemental"}
    ]}"#;

    #[test]
    fn parses_a_search_and_faces() {
        let cards = parse_search(FIXTURE).unwrap();
        assert_eq!(cards.len(), 5);
        assert_eq!(cards[1].stats(), "5/5");
        assert_eq!(cards[3].power.as_deref(), Some("3"), "the front face's stats");
        assert_eq!(cards[3].mana_cost, "{1}{W} // {W}");
        assert!(parse_search(r#"{"object":"error","code":"not_found","details":"No cards"}"#).unwrap().is_empty());
        assert!(parse_search(r#"{"object":"error","code":"bad_request","details":"Bad query"}"#).is_err());
    }

    #[test]
    fn scores_the_closest_cards_first() {
        let wanted = Wanted::of(&angel());
        let cards = parse_search(FIXTURE).unwrap();
        let by_name = |name: &str| score(&wanted, cards.iter().find(|card| card.name == name).unwrap());
        // Same cost, rarity, P/T and keywords beat a mythic with more of them,
        // which beats a cheaper instant.
        assert!(by_name("Air Elemental") > by_name("Baneslayer Angel"));
        assert!(by_name("Baneslayer Angel") > by_name("Wing Shards"));
        let top = most_similar(&wanted, cards, 3);
        let names: Vec<_> = top.iter().map(|card| card.name.as_str()).collect();
        assert_eq!(names, ["Air Elemental", "Baneslayer Angel", "Wing Shards"]);
        assert!(!names.contains(&"Serra Angel"), "not itself");
    }

    #[test]
    fn the_request_lists_the_cards_and_asks_for_set_fields() {
        let cards = most_similar(&Wanted::of(&angel()), parse_search(FIXTURE).unwrap(), 2);
        let found = Found { cards, looked_for: "x".into(), cached: false, stale: false };
        let request = verdict_request("serra_angel.toml", &angel(), &found);
        assert!(
            request
                .contains("- Air Elemental {3}{U}{U} — Creature — Elemental — 4/4 — uncommon (Tenth Edition) — Flying")
        );
        assert!(request.contains("set_fields action on serra_angel.toml"));
    }

    #[test]
    fn cache_files_are_named_by_url() {
        let dir = Path::new("/tmp/x");
        assert_eq!(cache_path(dir, "a"), cache_path(dir, "a"));
        assert_ne!(cache_path(dir, "a"), cache_path(dir, "b"));
    }
}
