//! A stand-in for an LLM: it creates cards from a sentence ("create a red
//! creature named Ember Hound with haste, 3/2"), edits the active card
//! ("make it blue", "set power to 5", "add flying", "rename it to X",
//! "flavor: …", "back flavor: …" for a back face), lists and reviews cards, and otherwise says what it can
//! do. New cards get placeholder art.

use card::{Card, Frame, art, mana, project};
use futures::FutureExt as _;
use futures::future::BoxFuture;

use super::{AgentAction, AgentBackend, AgentContext, AgentReply, AgentRequest};

pub struct StubBackend;

impl AgentBackend for StubBackend {
    fn name(&self) -> &str {
        "Stub agent"
    }

    fn greeting(&self) -> &str {
        "Hi! I can create and edit cards in this set. Say “help” to see what I understand."
    }

    fn reply(&self, request: AgentRequest) -> BoxFuture<'static, anyhow::Result<AgentReply>> {
        async move { Ok(answer(&request.context, &request.message)) }.boxed()
    }
}

const HELP: &str = "I'm a stub agent (no LLM yet). Try:\n\
• create a red creature named Ember Hound with haste, 3/2\n\
• make a blue instant called Mana Leak\n\
• make it green / set power to 5 / set toughness to 2\n\
• add flying / rename it to Storm Hound / rarity mythic\n\
• flavor: The hound never sleeps. (back flavor: … for a back face)\n\
• list cards / open shivan / review this card\n\
• generate art / generate 3 arts (for the open card)";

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
    let lower = message.trim().to_lowercase();
    let has = |word: &str| lower.contains(word);
    if lower.is_empty() || lower == "help" || has("what can you do") {
        return AgentReply::text(HELP);
    }
    if (has("generate") || has("draw")) && (has(" art") || has("image") || has("picture")) {
        return generate_art(context, &lower);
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

    // Mana cost: given in braces, or one symbol per colour plus generic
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
    card.art_prompt =
        Some(format!("{name}, a {frame_word} {card_type} — epic fantasy oil painting, dramatic lighting"));
    let art_path = format!("{}/{}.png", project::ART_DIR, project::slug(&name));
    let frame = Frame::parse(frame_word).unwrap_or(Frame::Colorless);
    let target = context.root.join(&art_path);
    let art_note = if target.exists() {
        String::new()
    } else {
        match art::write_placeholder(&target, &name, frame) {
            Ok(()) => format!(" and placeholder art in `{art_path}`"),
            Err(err) => format!(" (placeholder art failed: {err})"),
        }
    };
    card.art = Some(art_path);
    let summary = format!(
        "Created **{name}** ({}, {}){art_note}. It's open in a new tab; edit the TOML or ask me to change it.",
        card.type_line.clone().unwrap_or_default(),
        card.mana_cost.clone().unwrap_or_else(|| "no cost".into()),
    );
    AgentReply { text: summary, actions: vec![AgentAction::CreateCard(card)], ..Default::default() }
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
    if lower.starts_with("make it") || lower.contains("color to") || lower.contains("colour to") {
        if let Some(frame) = Frame::ALL.iter().find(|f| lower.contains(f.name())) {
            card.color = Some(frame.name().into());
            changes.push(format!("made the frame {}", frame.name()));
        }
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
    if (lower.starts_with("make it") || lower.starts_with("set")) && changes.is_empty() {
        if let Some((p, t)) = power_toughness(&lower) {
            changes.push(format!("made it {p}/{t}"));
            card.power = Some(p);
            card.toughness = Some(t);
        }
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
    Some(AgentReply {
        text: format!("Done: {}.", changes.join(", ")),
        actions: vec![AgentAction::UpdateCard { path, text: card.to_toml() }],
        ..Default::default()
    })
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
        let [AgentAction::CreateCard(card)] = reply.actions.as_slice() else {
            panic!("{reply:?}");
        };
        assert_eq!(card.name, "Ember Hound");
        assert_eq!(card.frame(), Frame::Red);
        assert_eq!(card.power.as_deref(), Some("3"));
        assert_eq!(card.toughness.as_deref(), Some("2"));
        assert_eq!(card.rules_text.as_deref(), Some("Haste"));
        assert_eq!(card.type_line.as_deref(), Some("Creature — Hound"));
        assert!(dir.path().join("art/ember_hound.png").exists());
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
    fn unknown_messages_get_help() {
        let reply = answer(&AgentContext::default(), "hello there");
        assert!(reply.actions.is_empty());
        assert!(reply.text.contains("stub"));
    }
}
