//! A stand-in for an LLM: it creates cards from a sentence ("create a red
//! creature named Ember Hound with haste, 3/2"), edits the active card
//! ("make it blue", "set power to 5", "add flying", "rename it to X",
//! "flavor: …", "back flavor: …" for a back face), lists and reviews cards, makes print runs and
//! boosters ([`super::print::stub`]), makes "30 test cards" (up to 400) a round at a
//! time (to try big jobs), and otherwise says what it can do. New cards get placeholder
//! art. Tests script a big job's rounds with [`super::stub_script`].

use card::{Card, Frame, mana, project};
use futures::FutureExt as _;
use futures::future::BoxFuture;

use super::{AgentAction, AgentBackend, AgentContext, AgentReply, AgentRequest};

/// Its name, in the panel's header; the app knows no AI is connected by it.
pub const NAME: &str = "Stub agent";

pub struct StubBackend;

impl AgentBackend for StubBackend {
    fn name(&self) -> &str {
        NAME
    }

    fn greeting(&self) -> &str {
        "Hi! I can create and edit cards in this set. Say “help” to see what I understand."
    }

    fn reply(&self, request: AgentRequest) -> BoxFuture<'static, anyhow::Result<AgentReply>> {
        async move {
            if let Some(play) = &request.context.play {
                let mut reply = super::play::stub::reply(&request.context, play, &request.message);
                reply.plan = super::session::plan_of(&request.context, &request.history, &request.message, None);
                return Ok(reply);
            }
            if let Some(limited) = &request.context.limited {
                let mut reply = super::limited::stub::reply(&request.context, limited, &request.message);
                reply.plan = super::session::plan_of(&request.context, &request.history, &request.message, None);
                return Ok(reply);
            }
            // "wait 5": answers after that long, to try a chat that runs in
            // the background (blocking: the reply runs on a thread of its own).
            if let Some(seconds) = wait_seconds(&request.message) {
                std::thread::sleep(std::time::Duration::from_secs(seconds));
                return Ok(AgentReply::text(format!("Waited {seconds} seconds.")));
            }
            // A moment's wait for "Fill skeleton gaps", so the set page's
            // progress shows as it would with a real agent.
            if request.message.starts_with("Fill skeleton gaps:") {
                std::thread::sleep(std::time::Duration::from_millis(2500));
            }
            // And for a follow-up round, a repair or a review, so its status shows.
            if request.message.starts_with(super::prompt::FOLLOW_UP_REQUEST)
                || request.message.starts_with(super::check::REPAIR_REQUEST)
                || request.message.starts_with(super::self_review::REVIEW_REQUEST)
            {
                std::thread::sleep(std::time::Duration::from_millis(2500));
            }
            // "Save this chat's decisions as Agent Instructions": the user's decisions in the chat.
            let mut reply = match request.message.starts_with(super::memory::notes::SAVE_DECISIONS_SHOWN) {
                true => super::memory::notes::stub_answer(&request.context, &request.history),
                false => answer(&request.context, &request.message),
            };
            // What a model would have been sent, for the context inspector.
            reply.plan = super::session::plan_of(&request.context, &request.history, &request.message, None);
            Ok(reply)
        }
        .boxed()
    }
}

const HELP: &str = "I'm a stub agent (no LLM yet). Try:\n\
• create a red creature named Ember Hound with haste, 3/2\n\
• make a blue instant called Mana Leak\n\
• make it green / set power to 5 / set toughness to 2\n\
• add flying / rename it to Storm Hound / rarity mythic\n\
• flavor: The hound never sleeps. (back flavor: … for a back face)\n\
• list cards / open shivan / review this card\n\
• generate art / generate 3 arts (for the open card), or “… with art” on a new card\n\
• create print runs for 24 draft boosters / make a sealed event for 8 players\n\
• add a 4x proxies run / regenerate draft-night / check draft-night\n\
• show the comments / which cards have comments / reply: Agreed, one more mana (in the open card's review)\n\
• compare the set with Zendikar and Bloomburrow\n\
• aim for 101 commons / base the goals on Bloomburrow / set the description to … / add the archetype UR Spells\n\
• archive Shock and Bear / archive it (more than ten wait for your yes)\n\
• what changed here / what changed in the set / restore the previous version / restore version 3f2a1b9c0d\n\
• list the lints / fix the lints / fix etb-wording on this card\n\
• several at once, separated by ; (set power to 5; create a …)\n\
• make 30 test cards (up to 400, 12 a round: the app asks for the rest by itself)\n\
• create a sloppy (or wordy) red creature named Ash Hound (mistakes for the app's check to find)\n\
• wait 5 (answers after 5 seconds: try another chat meanwhile)";

/// How many test cards one answer of the stub makes; the rest are its
/// "remaining" and "more", for the panel's next round.
const TEST_BATCH: usize = 12;
/// The most test cards one request makes: a job of 34 rounds.
const MAX_TEST_CARDS: usize = 400;

/// The seconds in "wait 5" (at most a minute).
fn wait_seconds(message: &str) -> Option<u64> {
    let seconds: u64 = message.trim().to_lowercase().strip_prefix("wait ")?.trim().parse().ok()?;
    Some(seconds.min(60))
}

const KEYWORDS: [&str; 12] = [
    "flying",
    "first strike",
    "double strike",
    "deathtouch",
    "haste",
    "hexproof",
    "lifelink",
    "menace",
    "reach",
    "trample",
    "vigilance",
    "flash",
];

const COLORS: [(&str, &str); 5] = [("white", "W"), ("blue", "U"), ("black", "B"), ("red", "R"), ("green", "G")];

const TYPES: [&str; 7] = ["creature", "instant", "sorcery", "artifact", "enchantment", "planeswalker", "land"];

const FLAVOR: [&str; 5] = [
    "Some legends are written. Others are drafted.",
    "It was designed in an afternoon and banned by evening.",
    "\"Every set needs one of these,\" said the designer, and no one argued.",
    "Its first playtest ended in silence, then applause.",
    "The ink was still wet when it entered the battlefield.",
];

/// The stub's answer to `message`.
pub fn answer(context: &AgentContext, message: &str) -> AgentReply {
    if message.starts_with(sync::ai::MERGE_REQUEST) {
        return merge(message);
    }
    let lower = message.trim().to_lowercase();
    let has = |word: &str| lower.contains(word);
    if lower.is_empty() || lower == "help" || has("what can you do") {
        return AgentReply::text(HELP);
    }
    if let Some(request) = context.fresh {
        return fresh_value(context, request);
    }
    if let Some(reply) = super::stub_set::answer(context, message) {
        return reply;
    }
    if message.starts_with(super::prompt::MISSING_FIELDS_REQUEST) {
        return fill_missing(context);
    }
    if message.starts_with(super::prompt::FOLLOW_UP_REQUEST) {
        return more_test_cards(context, message);
    }
    if message.starts_with(super::check::REPAIR_REQUEST) {
        return super::stub_repair::repair(context, message);
    }
    // Reviewing its own answer: the stub finds it right.
    if message.starts_with(super::self_review::REVIEW_REQUEST) {
        return AgentReply::text(super::self_review::NO_CHANGES);
    }
    if let Some(n) = test_card_count(&lower) {
        return test_cards(context, 1, n, TEST_BATCH);
    }
    if !message.contains('\n') && message.contains("; ") {
        return several(context, message);
    }
    if (has("generate") || has("draw")) && (has(" art") || has("image") || has("picture")) {
        return generate_art(context, &lower);
    }
    if let Some(reply) = super::print::stub::answer(context, message) {
        return reply;
    }
    if has("card") && ["create", "make", "new", "add", "design", "generate"].iter().any(|w| has(w))
        || has(" named ")
        || has(" called ")
    {
        return create(context, message);
    }
    if has("list") && has("card") || has("what cards") {
        return list(context);
    }
    if let Some(name) = lower.strip_prefix("open ").or_else(|| lower.strip_prefix("show ")) {
        let name = name.trim().trim_matches('"');
        if let Some((path, card)) = context.cards.iter().find(|(_, card)| card.name.to_lowercase().contains(name)) {
            return AgentReply {
                text: format!("Opened {}.", card.name),
                actions: vec![AgentAction::Open(path.clone())],
                ..Default::default()
            };
        }
    }
    if has("review") || has("critique") || has("balance") {
        return review(context);
    }
    if let Some(reply) = edit(context, message) {
        return reply;
    }
    AgentReply::text(format!("I didn't catch that, and I'm only a stub for now.\n\n{HELP}"))
}

/// The N in "make N test cards" (or "create…"), 1 to [`MAX_TEST_CARDS`].
fn test_card_count(lower: &str) -> Option<usize> {
    let rest = lower.strip_prefix("make ").or_else(|| lower.strip_prefix("create "))?;
    let (n, what) = rest.split_once(' ')?;
    let n: usize = n.parse().ok().filter(|n| (1..=MAX_TEST_CARDS).contains(n))?;
    (what.trim_end_matches('.') == "test cards").then_some(n)
}

/// Test Card `from` to Test Card `to`, as a model would make a request
/// bigger than it can make at once: `batch` of them as actions and the
/// rest as the answer's "remaining" and "more".
pub(super) fn test_cards(context: &AgentContext, from: usize, to: usize, batch: usize) -> AgentReply {
    let last = to.min(from + batch.max(1) - 1);
    let mut reply = AgentReply::text(format!("Made Test Card {from} to Test Card {last} (I'm the stub agent)."));
    reply.actions = (from..=last).filter_map(|i| test_card(context, i)).collect();
    if last < to {
        reply.more = Some(format!("{} more test cards: Test Card {} to Test Card {to}", to - last, last + 1));
        reply.remaining = Some((to - last) as u32);
    }
    reply
}

/// Test Card `i`, a new card.
fn test_card(context: &AgentContext, i: usize) -> Option<AgentAction> {
    let (color, _) = COLORS[i % COLORS.len()];
    let sentence = format!("create a {color} creature named Test Card {i}, {}/{}", 1 + i % 4, 1 + i % 3);
    create(context, &sentence).actions.into_iter().find_map(|action| match action {
        AgentAction::CreateCard { mut card, art, folder, from } => {
            // By its number in the request: a later round's cards follow
            // the earlier ones' (the context may not show them yet).
            card.collector_number = Some(format!("{:03}", context.cards.len() + i));
            Some(AgentAction::CreateCard { card, art, folder, from })
        }
        _ => None,
    })
}

/// The most items a follow-up round's `message` asks for, after an answer
/// was cut off ("Do at most 6 items").
pub(super) fn at_most(message: &str) -> Option<usize> {
    let (_, rest) = message.split_once(super::prompt::FOLLOW_UP_AT_MOST)?;
    rest.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}

/// A follow-up round's message: the test cards its "what is left" line
/// names, at most as many as it asks for.
fn more_test_cards(context: &AgentContext, message: &str) -> AgentReply {
    let left = message.lines().find_map(|line| line.strip_prefix(super::prompt::FOLLOW_UP_LEFT)).unwrap_or_default();
    let number = |text: &str| text.trim().split(|c: char| !c.is_ascii_digit()).next()?.parse::<usize>().ok();
    let range = left.split_once("Test Card ").and_then(|(_, range)| {
        let (from, to) = range.split_once(" to Test Card ")?;
        Some((number(from)?, number(to)?))
    });
    let batch = at_most(message).unwrap_or(TEST_BATCH).min(TEST_BATCH);
    match range {
        Some((from, to)) if from <= to && to - from < MAX_TEST_CARDS => test_cards(context, from, to, batch),
        _ => AgentReply::text("I'm only a stub: I can carry on “make 30 test cards”, nothing else."),
    }
}

/// A one-line message of requests separated by `;`, each answered in
/// turn, as one answer: each on the cards as those before it leave them,
/// and one update a card.
fn several(context: &AgentContext, message: &str) -> AgentReply {
    let mut context = context.clone();
    let mut reply = AgentReply::default();
    for part in message.split("; ").map(str::trim).filter(|part| !part.is_empty()) {
        let answer = answer(&context, part);
        for action in &answer.actions {
            let AgentAction::UpdateCard { path, text } = action else { continue };
            if let Some((_, active)) = context.active.as_mut().filter(|(active, _)| active == path) {
                active.clone_from(text);
            }
            if let Ok(card) = context.set.parse_card(text)
                && let Some((_, known)) = context.cards.iter_mut().find(|(known, _)| known == path)
            {
                *known = card;
            }
        }
        if !reply.text.is_empty() {
            reply.text.push('\n');
        }
        reply.text.push_str(&answer.text);
        for action in answer.actions {
            if !super::actions::merge_into_earlier(&mut reply.actions, &action) {
                reply.actions.push(action);
            }
        }
        reply.errors.extend(answer.errors);
    }
    reply
}

/// The Resolve page's "Let AI merge" (`sync::ai`): every one-sided
/// change, and the longer text where both changed a field.
fn merge(message: &str) -> AgentReply {
    let merged = sync::ai::parse_request(message)
        .ok_or_else(|| anyhow::anyhow!("no versions in the request"))
        .and_then(|(base, mine, theirs)| sync::ai::stub_merge(base.as_deref(), &mine, &theirs));
    match merged {
        Ok(merged) => AgentReply::text(format!(
            "I kept every change only one of you made, and the longer text where you both changed a field \
             (I'm the stub agent).\n\n```toml\n{merged}```"
        )),
        Err(err) => AgentReply::text(format!("I couldn't merge these: {err:#}")),
    }
}

/// Asks for new versions of the open card's art: one, or the number in
/// the message (up to four).
fn generate_art(context: &AgentContext, lower: &str) -> AgentReply {
    let Some((path, card)) = context.active_card() else {
        return AgentReply::text("Open a card first, then ask me to generate its art.");
    };
    let n = lower
        .split_whitespace()
        .find_map(|word| word.parse::<u32>().ok())
        .unwrap_or(1)
        .clamp(1, super::actions::MAX_ART_PER_CARD);
    AgentReply {
        text: format!("Generating {n} new version{} of {}'s art.", if n == 1 { "" } else { "s" }, card.name),
        actions: vec![AgentAction::GenerateArt { path, n }],
        ..Default::default()
    }
}

/// The text after `marker` (`named`, `called`), up to a comma, a full stop
/// or ` with`/` that`, or in quotes if it is quoted.
fn name_after(message: &str, marker: &str) -> Option<String> {
    let lower = message.to_lowercase();
    let start = lower.find(marker)? + marker.len();
    let rest = message[start..].trim_start();
    if let Some(quoted) = rest.strip_prefix(['"', '“', '\'']) {
        let end = quoted.find(['"', '”', '\'']).unwrap_or(quoted.len());
        return Some(quoted[..end].trim().to_string()).filter(|n| !n.is_empty());
    }
    let lower_rest = rest.to_lowercase();
    let end = [",", ".", " with ", " that ", " which ", " costing ", " for "]
        .iter()
        .filter_map(|stop| lower_rest.find(stop))
        .min()
        .unwrap_or(rest.len());
    let name = rest[..end].trim();
    (!name.is_empty()).then(|| title_case(name))
}

fn title_case(name: &str) -> String {
    name.split(' ')
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) if !["of", "the", "and", "to"].contains(&word) => {
                    first.to_uppercase().collect::<String>() + chars.as_str()
                }
                _ => word.to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `3/2` in `message`, as power and toughness.
fn power_toughness(message: &str) -> Option<(String, String)> {
    message.split(|c: char| c.is_whitespace() || c == ',').find_map(|word| {
        let (p, t) = word.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '/' && c != '*').split_once('/')?;
        let ok = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit() || c == '*');
        (ok(p) && ok(t)).then(|| (p.to_string(), t.to_string()))
    })
}

fn create(context: &AgentContext, message: &str) -> AgentReply {
    let lower = message.to_lowercase();
    let colors: Vec<(&str, &str)> = COLORS.iter().copied().filter(|(word, _)| lower.contains(word)).collect();
    let card_type = TYPES.iter().copied().find(|t| lower.contains(t)).unwrap_or("creature");
    let name = name_after(message, "named ").or_else(|| name_after(message, "called ")).unwrap_or_else(|| {
        let color = colors.first().map(|c| c.0).unwrap_or("colorless");
        title_case(&format!("untitled {color} {card_type}"))
    });

    let mut card = Card::named(&name);
    let pt = power_toughness(message);
    let keywords: Vec<&str> = KEYWORDS.iter().copied().filter(|k| lower.contains(k)).collect();
    let rarity = ["mythic", "rare", "uncommon", "common"]
        .into_iter()
        .find(|r| lower.contains(r))
        .unwrap_or(if colors.len() > 1 { "uncommon" } else { "common" });

    // Mana cost: given in braces, or one symbol per color plus generic
    // mana that follows the creature's size and keywords.
    let given = mana::symbols(message);
    card.mana_cost = if !given.is_empty() {
        Some(given.iter().map(|s| format!("{{{}}}", s.0)).collect())
    } else if card_type == "land" {
        None
    } else {
        let size =
            pt.as_ref().and_then(|(p, t)| Some((p.parse::<u32>().ok()? + t.parse::<u32>().ok()?) / 2)).unwrap_or(2);
        let total = (size + keywords.len() as u32 / 2).max(colors.len() as u32).max(1);
        let generic = total.saturating_sub(colors.len().max(1) as u32);
        let mut cost = String::new();
        if generic > 0 || colors.is_empty() {
            cost.push_str(&format!("{{{}}}", generic.max(1)));
        }
        for (_, letter) in &colors {
            cost.push_str(&format!("{{{letter}}}"));
        }
        Some(cost)
    };
    let mut type_line = title_case(card_type);
    if card_type == "creature" {
        type_line.push_str(" — ");
        type_line.push_str(name.split(' ').next_back().unwrap_or("Spirit"));
        let (p, t) = pt.clone().unwrap_or(("2".into(), "2".into()));
        card.power = Some(p);
        card.toughness = Some(t);
    }
    if card_type == "planeswalker" {
        type_line = format!("Legendary Planeswalker — {}", name.split([' ', ',']).next().unwrap_or("Walker"));
        card.loyalty = Some("4".into());
        card.rules_text = Some("+1: Draw a card.\n−3: Destroy target creature.".into());
    }
    card.type_line = Some(type_line);
    card.rarity = Some(rarity.into());
    if card.rules_text.is_none() {
        let mut rules: Vec<String> = keywords.iter().map(|k| title_case(k)).collect();
        match card_type {
            "instant" | "sorcery" => rules.push(format!("{name} deals 3 damage to any target.")),
            "enchantment" => rules.push("Creatures you control get +1/+1.".into()),
            "artifact" => rules.push("{T}: Add one mana of any color.".into()),
            "land" => rules.push("{T}: Add {C}.".into()),
            _ => {}
        }
        if !rules.is_empty() {
            card.rules_text = Some(rules.join("\n"));
        }
    }
    let flavor = FLAVOR[name.len() % FLAVOR.len()];
    card.flavor_text = Some(flavor.into());
    card.border = Some("black".into());
    card.artist = Some("AI Placeholder".into());
    card.collector_number = Some(format!("{:03}", context.cards.len() + 1));
    let frame_word = match colors.len() {
        0 => match card_type {
            "land" => "land",
            "artifact" => "artifact",
            _ => "colorless",
        },
        1 => colors[0].0,
        _ => "multicolor",
    };
    card.color = Some(frame_word.into());
    // Only the content: the look comes from the card's art style.
    card.art_prompt = Some(format!("{name}, a {frame_word} {card_type}, seen in the middle of its work").into());
    super::stub_repair::with_flaws(&mut card, &lower);
    let art_path = format!("{}/{}.png", card::folders::art_dir_name(&context.root), project::slug(&name));
    let target = context.root.join(&art_path);
    let art_note = if target.exists() { String::new() } else { format!(" with placeholder art in `{art_path}`") };
    card.art = Some(art_path);
    // "… with art": one generated version too.
    let art = match lower.contains("with art") || lower.contains("and art") {
        true => vec![1],
        false => Vec::new(),
    };
    let art_note = match art.is_empty() {
        true => art_note,
        false => format!("{art_note}, and generating its art"),
    };
    let summary = format!(
        "Created **{name}** ({}, {}){art_note}. It's open in a new tab; edit the TOML or ask me to change it.",
        card.type_line.clone().unwrap_or_default(),
        card.mana_cost.clone().unwrap_or_else(|| "no cost".into()),
    );
    AgentReply {
        text: summary,
        actions: vec![AgentAction::CreateCard { card: Box::new(card), art, folder: String::new(), from: None }],
        ..Default::default()
    }
}

fn list(context: &AgentContext) -> AgentReply {
    if context.cards.is_empty() {
        return AgentReply::text("The set has no cards yet. Ask me to create one!");
    }
    let lines: Vec<String> = context
        .cards
        .iter()
        .map(|(_, card)| {
            format!(
                "• {} {} — {}",
                card.name,
                card.mana_cost.clone().unwrap_or_default(),
                card.type_line.clone().unwrap_or_default()
            )
        })
        .collect();
    AgentReply::text(format!(
        "{} ({}) has {} cards:\n{}",
        context.set.name,
        context.set.code,
        context.cards.len(),
        lines.join("\n")
    ))
}

fn review(context: &AgentContext) -> AgentReply {
    let Some((_, card)) = context.active_card() else {
        return AgentReply::text("Open a card first, and I'll review it.");
    };
    let value = mana::mana_value(card.mana_cost.as_deref().unwrap_or(""));
    let mut notes = vec![format!("**{}** has mana value {value}.", card.name)];
    if let (Some(p), Some(t)) = (
        card.power.as_deref().and_then(|p| p.parse::<u32>().ok()),
        card.toughness.as_deref().and_then(|t| t.parse::<u32>().ok()),
    ) {
        let stats = p + t;
        let par = value * 2;
        notes.push(match stats.cmp(&par) {
            std::cmp::Ordering::Greater => format!(
                "{p}/{t} is above the curve for {value} mana (about {par} total stats is typical) — consider a drawback."
            ),
            std::cmp::Ordering::Less => format!(
                "{p}/{t} is below the curve for {value} mana; its abilities should make up for it."
            ),
            std::cmp::Ordering::Equal => format!("{p}/{t} is right on the curve for {value} mana."),
        });
    }
    if card.flavor_text.is_none() && card.rules_text.as_deref().unwrap_or("").len() < 80 {
        notes.push("There's room in the text box for flavor text.".into());
    }
    if card.art.is_none() {
        notes.push("It has no art yet; set `art` and `art_prompt`.".into());
    }
    AgentReply::text(notes.join("\n"))
}

/// Edits of the active card, or `None` if `message` asks for none.
fn edit(context: &AgentContext, message: &str) -> Option<AgentReply> {
    let lower = message.trim().to_lowercase();
    let (path, mut card) = context.active_card()?;
    let mut changes = Vec::new();

    if let Some(name) = name_after(message, "rename it to ").or_else(|| name_after(message, "rename to ")) {
        card.name = name.clone();
        changes.push(format!("renamed it to {name}"));
    }
    if (lower.starts_with("make it") || lower.contains("color to") || lower.contains("colour to"))
        && let Some(frame) = Frame::ALL.iter().find(|f| lower.contains(f.name()))
    {
        card.color = Some(frame.name().into());
        changes.push(format!("made the frame {}", frame.name()));
    }
    for (field, label) in [("power", "power"), ("toughness", "toughness"), ("loyalty", "loyalty")] {
        if let Some(value) = number_after(&lower, &format!("{field} to ")) {
            match field {
                "power" => card.power = Some(value.clone()),
                "toughness" => card.toughness = Some(value.clone()),
                _ => card.loyalty = Some(value.clone()),
            }
            changes.push(format!("set {label} to {value}"));
        }
    }
    if (lower.starts_with("make it") || lower.starts_with("set"))
        && changes.is_empty()
        && let Some((p, t)) = power_toughness(&lower)
    {
        changes.push(format!("made it {p}/{t}"));
        card.power = Some(p);
        card.toughness = Some(t);
    }
    if let Some(rarity) = ["mythic", "rare", "uncommon", "common"]
        .into_iter()
        .find(|r| lower.contains(&format!("rarity {r}")) || lower.contains(&format!("rarity to {r}")))
    {
        card.rarity = Some(rarity.into());
        changes.push(format!("set rarity to {rarity}"));
    }
    if let Some(cost) = lower.find("cost").map(|_| mana::symbols(message)).filter(|s| !s.is_empty()) {
        let cost: String = cost.iter().map(|s| format!("{{{}}}", s.0)).collect();
        changes.push(format!("set the mana cost to {cost}"));
        card.mana_cost = Some(cost);
    }
    if lower.starts_with("add ") || lower.starts_with("give it ") {
        for keyword in KEYWORDS.iter().filter(|k| lower.contains(*k)) {
            let rules = card.rules_text.get_or_insert_with(String::new);
            if !rules.to_lowercase().contains(keyword) {
                let line = title_case(keyword);
                *rules = if rules.is_empty() { line } else { format!("{line}\n{rules}") };
                changes.push(format!("added {keyword}"));
            }
        }
    }
    for marker in ["flavor:", "flavour:", "flavor text:", "flavour text:"] {
        if let Some(start) = lower.find(marker) {
            let text = message[start + marker.len()..].trim().to_string();
            // "back flavor: …" writes the back face's (the first [[faces]]).
            match card.faces.first_mut().filter(|_| lower[..start].contains("back")) {
                Some(back) => {
                    back.flavor_text = Some(text);
                    changes.push(format!("rewrote {}'s flavor text", back.name));
                }
                None => {
                    card.flavor_text = Some(text);
                    changes.push("rewrote the flavor text".into());
                }
            }
            break;
        }
    }
    if changes.is_empty() {
        return None;
    }
    // Asked for what it is already.
    if context.active_card().is_some_and(|(_, now)| now == card) {
        return Some(AgentReply::text(super::plain_words::SO_ALREADY));
    }
    Some(AgentReply {
        text: format!("Done: {}.", changes.join(", ")),
        actions: vec![AgentAction::UpdateCard { path, text: card.to_toml() }],
        ..Default::default()
    })
}

/// The card tab's "Suggest text for missing fields": placeholder text
/// for each field [`card::missing::missing_fields`] lists, as set_fields
/// actions per face, read as an LLM's answer would be.
fn fill_missing(context: &AgentContext) -> AgentReply {
    let Some((path, card)) = context.active_card() else {
        return AgentReply::text("Open a card first.");
    };
    let missing = card::missing::missing_fields(&card);
    if missing.is_empty() {
        return AgentReply::text(format!("{} has no missing fields.", card.name));
    }
    let filename = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let mut faces: Vec<usize> = missing.iter().map(|m| m.face).collect();
    faces.dedup();
    let actions: Vec<serde_json::Value> = faces
        .iter()
        .map(|&face| {
            let name = card::face_edit::label(&card, face);
            let fields: serde_json::Map<String, serde_json::Value> = missing
                .iter()
                .filter(|m| m.face == face)
                .map(|m| (m.field.to_string(), placeholder(&card, face, &m.field, &name).into()))
                .collect();
            serde_json::json!({"type": "set_fields", "filename": filename, "face": face + 1, "fields": fields})
        })
        .collect();
    let answer = format!(
        "Filled in {} missing field{} with placeholder text (I'm only a stub).\n```actions\n{}\n```",
        missing.len(),
        if missing.len() == 1 { "" } else { "s" },
        serde_json::json!({ "actions": actions }),
    );
    super::actions::parse_reply(context, &answer)
}

/// The stub's text for `field` of face `face`, named `name`.
fn placeholder(card: &Card, face: usize, field: &str, name: &str) -> String {
    if let Some(c) = card.counter(face)
        && c.accepts(field)
    {
        return c.minimum.to_string();
    }
    let line = card.face(face).and_then(|face| face.type_line).unwrap_or_default();
    match field {
        "name" => format!("{} Reborn", card.name),
        "mana_cost" => "{2}".into(),
        "type_line" if line.trim().is_empty() => "Creature — Spirit".into(),
        "type_line" => format!("{} — Spirit", line.trim()),
        "rules_text" if line.contains("Saga") => "I — Draw a card.\nII — Scry 2.\nIII — Draw a card.".into(),
        "rules_text" if line.contains("Planeswalker") => "+1: Draw a card.\n−2: Scry 2.".into(),
        "rules_text" => "When this enters, draw a card.".into(),
        "power" | "toughness" | "loyalty" | "defense" => "3".into(),
        "flavor_text" => FLAVOR[name.len() % FLAVOR.len()].into(),
        "art_prompt" => format!("{name}, dramatic fantasy illustration in the style of Magic art"),
        _ => String::new(),
    }
}

/// The sidebar's "Suggest name", …: a made-up value for the field, other
/// than the one it has, as one set_fields action, read as an LLM's answer
/// would be.
fn fresh_value(context: &AgentContext, request: card::fresh::FreshRequest) -> AgentReply {
    use card::fresh::FreshField;
    let Some((_, card)) = context.active_card() else {
        return AgentReply::text("Open a card first.");
    };
    let face = card.face(request.face).unwrap_or_else(|| card.clone());
    let line = face.type_line.clone().unwrap_or_default();
    let subtype = line.split('—').nth(1).and_then(|s| s.split_whitespace().last()).unwrap_or("Wanderer");
    let place = match card.frame() {
        Frame::White => "Dawn",
        Frame::Blue => "Tides",
        Frame::Black => "Night",
        Frame::Red => "Embers",
        Frame::Green => "Wilds",
        _ => "Ages",
    };
    let cost = match card.frame() {
        Frame::White => "{2}{W}",
        Frame::Blue => "{2}{U}",
        Frame::Black => "{2}{B}",
        Frame::Red => "{2}{R}",
        Frame::Green => "{2}{G}",
        _ => "{3}",
    };
    let old = card::fresh::current_values(&card, request);
    let pick = |options: &[&str]| -> String {
        let fresh = options.iter().find(|option| !old.iter().any(|old| old == *option));
        fresh.unwrap_or(&options[0]).to_string()
    };
    let lines = face.rules_text.as_deref().map_or(0, |text| text.lines().count());
    let values: Vec<(&str, String)> = match request.field {
        FreshField::Name => {
            vec![("name", pick(&[&format!("{subtype} of the {place}"), &format!("{place} {subtype}")]))]
        }
        FreshField::TypeLine if line.contains("Creature") || line.is_empty() => {
            vec![("type_line", pick(&["Creature — Spirit", "Creature — Elemental"]))]
        }
        FreshField::TypeLine => vec![("type_line", line.split('—').next().unwrap_or("").trim().to_string())],
        FreshField::RulesText => {
            vec![("rules_text", pick(&["When this enters, draw a card.", "When this enters, scry 2."]))]
        }
        FreshField::FlavorText => vec![("flavor_text", pick(&FLAVOR))],
        FreshField::Rarity => {
            let by_lines = ["common", "common", "uncommon", "rare"][lines.min(3)];
            vec![("rarity", pick(&[by_lines, "uncommon", "rare"]))]
        }
        FreshField::ManaCost => vec![("mana_cost", pick(&[cost, "{1}{C}"]))],
        FreshField::PowerToughness => {
            let pt = pick(&["2/2", "3/3"]);
            let (power, toughness) = pt.split_once('/').unwrap_or(("2", "2"));
            vec![("power", power.to_string()), ("toughness", toughness.to_string())]
        }
        FreshField::Loyalty => vec![("loyalty", pick(&["4", "5"]))],
        FreshField::Defense => vec![("defense", pick(&["4", "5"]))],
        FreshField::Counter => {
            let Some(c) = card.counter(request.face) else {
                return AgentReply::text("No custom counter on this face.");
            };
            vec![(
                card.counter_key(request.face).unwrap_or(&c.field),
                pick(&[&c.minimum.to_string(), &c.minimum.saturating_add(1).to_string()]),
            )]
        }
    };
    let fields: serde_json::Map<String, serde_json::Value> =
        values.into_iter().map(|(key, value)| (key.to_string(), value.into())).collect();
    let mut action =
        serde_json::json!({"type": "set_fields", "filename": super::fresh::OPEN_CARD_FILE, "fields": fields});
    if request.face > 0 {
        action["face"] = (request.face + 1).into();
    }
    let answer = format!(
        "Here's a new {} (I'm only a stub).\n```actions\n{}\n```",
        request.field.label(),
        serde_json::json!({ "actions": [action] }),
    );
    super::actions::parse_reply(context, &answer)
}

/// The number or `*` after `marker` in `text`.
fn number_after(text: &str, marker: &str) -> Option<String> {
    let start = text.find(marker)? + marker.len();
    let value: String = text[start..].chars().take_while(|c| c.is_ascii_digit() || *c == '*').collect();
    (!value.is_empty()).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context(root: &std::path::Path) -> AgentContext {
        AgentContext { root: root.to_path_buf(), ..Default::default() }
    }

    #[test]
    fn creates_a_card_from_a_sentence() {
        let dir = tempfile::tempdir().unwrap();
        let reply = answer(&context(dir.path()), "Create a red creature named ember hound with haste, 3/2");
        let [AgentAction::CreateCard { card, art, .. }] = reply.actions.as_slice() else {
            panic!("{reply:?}");
        };
        assert!(art.is_empty());
        assert_eq!(card.name, "Ember Hound");
        assert_eq!(card.frame(), Frame::Red);
        assert_eq!(card.power.as_deref(), Some("3"));
        assert_eq!(card.toughness.as_deref(), Some("2"));
        assert_eq!(card.rules_text.as_deref(), Some("Haste"));
        assert_eq!(card.type_line.as_deref(), Some("Creature — Hound"));
        assert_eq!(card.art.as_deref(), Some("card art/ember_hound.png"));
        // "… with art" asks for a version of its art too.
        let reply = answer(&context(dir.path()), "Create a blue creature named Sky Kite with flying and art");
        let [AgentAction::CreateCard { card, art, .. }] = reply.actions.as_slice() else {
            panic!("{reply:?}");
        };
        assert_eq!((card.name.as_str(), art.as_slice()), ("Sky Kite", &[1][..]));
    }

    #[test]
    fn edits_the_active_card() {
        let dir = tempfile::tempdir().unwrap();
        let mut context = context(dir.path());
        let path = dir.path().join("cards/bear.toml");
        context.active = Some((path.clone(), "name = \"Bear\"\npower = \"2\"\nmood = \"grumpy\"\n".into()));
        let reply = answer(&context, "make it blue");
        let [AgentAction::UpdateCard { text, .. }] = reply.actions.as_slice() else {
            panic!("{reply:?}");
        };
        assert!(text.contains("color = \"blue\""));
        assert!(text.contains("mood = \"grumpy\""), "keeps unknown fields");
        let reply = answer(&context, "set power to 5");
        let [AgentAction::UpdateCard { text, .. }] = reply.actions.as_slice() else {
            panic!("{reply:?}");
        };
        assert!(text.contains("power = \"5\""));
        assert!(answer(&context, "add flying").text.contains("flying"));
    }

    /// Every part of a message builds on those before it, in one update of
    /// the card.
    #[test]
    fn several_edits_of_one_card_all_take_effect() {
        let dir = tempfile::tempdir().unwrap();
        let mut context = context(dir.path());
        let path = dir.path().join("card/bear.toml");
        let text = "name = \"Bear\"\ntype_line = \"Creature\"\npower = \"2\"\ntoughness = \"2\"\nmood = \"grumpy\"\n";
        context.active = Some((path, text.into()));
        let reply = answer(&context, "set power to 7; set toughness to 6; make it blue; flavor: More.");
        let [AgentAction::UpdateCard { text, .. }] = reply.actions.as_slice() else { panic!("{reply:?}") };
        for field in
            ["power = \"7\"", "toughness = \"6\"", "color = \"blue\"", "flavor_text = \"More.\"", "mood = \"grumpy\""]
        {
            assert!(text.contains(field), "{field} in\n{text}");
        }
        assert_eq!(reply.text.lines().count(), 4, "{}", reply.text);
    }

    #[test]
    fn writes_a_back_faces_flavor_text() {
        let dir = tempfile::tempdir().unwrap();
        let mut context = context(dir.path());
        let path = dir.path().join("cards/delver.toml");
        let text = "name = \"Delver\"\nlayout = \"transform\"\n\n[[faces]]\nname = \"Aberration\"\n";
        context.active = Some((path, text.into()));
        let reply = answer(&context, "back flavor: Bzzt.");
        let [AgentAction::UpdateCard { text: new, .. }] = reply.actions.as_slice() else {
            panic!("{reply:?}");
        };
        assert_eq!(reply.text, "Done: rewrote Aberration's flavor text.");
        assert_eq!(super::super::actions::field_changes(text, new), ["Aberration: flavor_text: — → Bzzt."]);
    }

    #[test]
    fn fills_exactly_the_missing_fields() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("cards")).unwrap();
        let path = dir.path().join("cards/delver.toml");
        let text = "name = \"Delver\"\nlayout = \"transform\"\nmana_cost = \"{U}\"\ntype_line = \"Creature — Human\"\n\
                    power = 1\ntoughness = 1\nart_prompt = \"a\"\n\n[[faces]]\nname = \"Aberration\"\n\
                    type_line = \"Creature — Insect\"\npower = 3\ntoughness = 2\nart_prompt = \"b\"\n";
        std::fs::write(&path, text).unwrap();
        let mut context = context(dir.path());
        context.active = Some((path.clone(), text.into()));
        let card = Card::from_toml(text).unwrap();
        let request = super::super::prompt::missing_fields_request("delver.toml", &card, &[]);
        let reply = answer(&context, &request);
        let [AgentAction::UpdateCard { text: new, .. }] = reply.actions.as_slice() else {
            panic!("{reply:?}");
        };
        let changes = super::super::actions::field_changes(text, new);
        assert_eq!(changes.len(), 2, "{changes:?}");
        assert!(changes[0].starts_with("flavor_text: — →"), "{changes:?}");
        assert!(changes[1].starts_with("Aberration: flavor_text: — →"), "{changes:?}");
    }

    #[test]
    fn makes_test_cards_a_round_at_a_time_with_what_is_left() {
        let dir = tempfile::tempdir().unwrap();
        let context = context(dir.path());
        let reply = answer(&context, "Make 30 test cards");
        let names = |actions: &[AgentAction]| -> Vec<String> {
            actions
                .iter()
                .map(|action| match action {
                    AgentAction::CreateCard { card, .. } => card.name.clone(),
                    other => panic!("{other:?}"),
                })
                .collect()
        };
        assert_eq!(names(&reply.actions), (1..=12).map(|i| format!("Test Card {i}")).collect::<Vec<_>>());
        assert_eq!(reply.more.as_deref(), Some("18 more test cards: Test Card 13 to Test Card 30"));
        assert_eq!(reply.remaining, Some(18));
        assert!(reply.errors.is_empty(), "{:?}", reply.errors);
        // A follow-up round's message names what is left; the stub makes that.
        use super::super::prompt::{FollowUp, follow_up_request};
        fn next(reply: &AgentReply, batch: Option<u32>) -> String {
            let more = reply.more.as_deref().unwrap_or("");
            follow_up_request("x", &FollowUp { remaining: reply.remaining, more, batch, ..Default::default() })
        }
        let reply = answer(&context, &next(&reply, None));
        assert_eq!(names(&reply.actions), (13..=24).map(|i| format!("Test Card {i}")).collect::<Vec<_>>());
        assert_eq!(reply.remaining, Some(6));
        // At most as many as a round asks for.
        let fewer = answer(&context, &next(&reply, Some(4)));
        assert_eq!(names(&fewer.actions), (25..=28).map(|i| format!("Test Card {i}")).collect::<Vec<_>>());
        let reply = answer(&context, &next(&reply, None));
        assert_eq!(names(&reply.actions), (25..=30).map(|i| format!("Test Card {i}")).collect::<Vec<_>>());
        assert!(reply.more.is_none() && reply.remaining.is_none() && reply.errors.is_empty(), "{reply:?}");
        assert_eq!(answer(&context, "make 380 test cards").remaining, Some(368), "a job of 32 rounds");
        assert!(answer(&context, "make 500 test cards").actions.len() <= 1, "too many isn't a test request");
    }

    #[test]
    fn unknown_messages_get_help() {
        let reply = answer(&AgentContext::default(), "hello there");
        assert!(reply.actions.is_empty());
        assert!(reply.text.contains("stub"));
    }
}
