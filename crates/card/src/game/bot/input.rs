//! The JSON each role reads. A seat's input is built from its [`View`]
//! and its own narration of the log, so it can't hold the other hand,
//! either library's order, a hidden card's ID or the other seat's private
//! rulings ([`Action::Ruling`]'s `private`). Cards carry only their
//! gameplay fields, never a whole [`Card`] (art prompts, design notes,
//! unknown fields).
use super::super::*;
use super::parse::{Objection, clip};
use anyhow::Context;
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

/// The recent log: at least this many lines, more back to the turn's start
/// or the seat's last move, within the bounds below.
const MIN_LINES: usize = 12;
const MAX_LINES: usize = 80;
const MAX_LOG_CHARS: usize = 8_000;
const MAX_REVIEW_CHARS: usize = 60_000;
const MAX_BRIEF: usize = 2_000;

pub(super) fn plain(card: &Card) -> String {
    card.name.clone()
}

/// Only gameplay fields, as the draft bots send them.
pub(super) fn card_data(card: &Card) -> Value {
    let mut faces: Vec<Value> = card
        .face_cards()
        .into_iter()
        .map(|face| {
            let mut data = json!({
                "name": face.name, "mana_cost": face.mana_cost, "color": face.color,
                "type": face.type_line, "rules": face.rules_text,
                "power": face.power, "toughness": face.toughness, "loyalty": face.loyalty,
                "defense": face.defense, "counter": face.counter_value(0),
            });
            if let Some(map) = data.as_object_mut() {
                map.retain(|_, value| !value.is_null());
            }
            data
        })
        .collect();
    match faces.len() {
        0 => json!({"name": card.name}),
        1 => faces.remove(0),
        _ => json!({"layout": card.card_layout().rules_name(), "faces": faces}),
    }
}

fn rules_text(card: &Card) -> String {
    let faces = card.faces.iter().filter_map(|f| f.rules_text.as_deref());
    card.rules_text.as_deref().into_iter().chain(faces).collect::<Vec<_>>().join("\n").to_lowercase()
}

fn mentions(rules: &str, name: &str) -> bool {
    let name = name.trim().to_lowercase();
    !name.is_empty()
        && rules.match_indices(&name).any(|(i, _)| {
            !rules[..i].ends_with(char::is_alphanumeric) && !rules[i + name.len()..].starts_with(char::is_alphanumeric)
        })
}

/// The set's keywords these cards' rules text mentions, with reminders.
fn keywords<'a>(game: &Game, cards: impl IntoIterator<Item = &'a Card>) -> Map<String, Value> {
    let rules: String = cards.into_iter().map(rules_text).collect::<Vec<_>>().join("\n");
    game.keywords
        .iter()
        .filter(|(name, _)| mentions(&rules, name))
        .map(|(name, text)| (name.clone(), json!(text)))
        .collect()
}

fn frozen<'a>(game: &'a Game, state: &'a State, stem: &str) -> Option<&'a Card> {
    game.cards.get(stem).or_else(|| state.tokens.get(stem))
}

/// Drop a seen object's default fields and name the card showing.
fn name_seen(value: &mut Value, game: &Game, state: &State, stems: &mut BTreeSet<String>) {
    match value {
        Value::Array(items) => items.iter_mut().for_each(|v| name_seen(v, game, state, stems)),
        Value::Object(map) if map.contains_key("id") && map.contains_key("owner") => {
            map.retain(|key, v| match v {
                Value::Null | Value::Bool(false) => false,
                Value::String(s) => !s.is_empty(),
                Value::Object(o) => !o.is_empty(),
                Value::Number(n) => !(key == "side" && n.as_u64() == Some(0)),
                _ => true,
            });
            let stem = map.get("card").and_then(Value::as_str).map(str::to_owned);
            if let Some((stem, card)) = stem.and_then(|s| Some((s.clone(), frozen(game, state, &s)?))) {
                let side = map.get("side").and_then(Value::as_u64).unwrap_or(0) as usize;
                let name = card.face(side).map_or_else(|| card.name.clone(), |face| face.name);
                map.insert("name".into(), json!(name));
                stems.insert(stem);
            }
        }
        Value::Object(map) => map.values_mut().for_each(|v| name_seen(v, game, state, stems)),
        _ => {}
    }
}

/// Where the current turn's entries start, as of `len` entries.
pub(super) fn turn_start(game: &Game, len: usize) -> usize {
    let log = &game.log[..len.min(game.log.len())];
    let alive = live(log);
    log.iter().enumerate().rposition(|(i, e)| alive[i] && matches!(e.action, Action::Turn)).map_or(0, |i| i + 1)
}

/// The live lines before `len` from `since` on (at least [`MIN_LINES`]),
/// newest kept within the bounds. Takebacks are lines of their own.
fn recent(game: &Game, len: usize, since: usize, lines: &[Line]) -> Vec<String> {
    let alive = live(&game.log[..len.min(game.log.len())]);
    let picked: Vec<&Line> = lines.iter().filter(|l| l.index < len && alive[l.index]).collect();
    let from = picked.iter().position(|l| l.index >= since).unwrap_or(picked.len());
    let from = from.min(picked.len().saturating_sub(MIN_LINES));
    let mut out = Vec::new();
    let mut chars = 0;
    for line in picked[from..].iter().rev().take(MAX_LINES) {
        chars += line.text.chars().count();
        if chars > MAX_LOG_CHARS && !out.is_empty() {
            break;
        }
        out.push(clip(&line.text, MAX_LOG_CHARS, 4 * MAX_LOG_CHARS));
    }
    out.reverse();
    out
}

/// The turn's bookkeeping ([`rules::facts`]) as `seat` reads it, when
/// the log held `len` entries. All of it is public.
fn facts(game: &Game, state: &State, seat: usize, len: usize) -> Value {
    let facts = if len == game.log.len() {
        rules::facts(game, state)
    } else {
        let mut before = game.clone();
        before.log.truncate(len);
        rules::facts(&before, state)
    };
    let side = |s: usize| {
        let f = &facts.seats[s];
        let mana: Map<String, Value> =
            ["W", "U", "B", "R", "G", "C"].iter().zip(f.mana).map(|(k, n)| ((*k).to_owned(), json!(n))).collect();
        let mut out = json!({
            "untapped_lands": f.untapped_lands,
            "untapped_sources_by_color": mana,
            "mana_available": f.mana_total,
            "can_respond": f.can_respond,
            "summoning_sick": f.sick,
            "drawn_this_turn": f.drawn,
            "spells_cast_this_turn": f.cast,
        });
        if let Some(why) = facts.should_lose[s] {
            out["should_lose"] = json!(why);
        }
        out
    };
    let active = if facts.active == seat { "you" } else { "opponent" };
    json!({
        "lands_played_this_turn": {"by": active, "count": facts.lands_played},
        "active_player_untapped_this_turn": facts.untapped,
        "you": side(seat),
        "opponent": side(Game::opponent(seat)),
    })
}

/// The table as `seat` knew it when the log held `len` entries. `lines`
/// is the log narrated for `seat`.
pub(super) fn table(game: &Game, seat: usize, len: usize, since: usize, lines: &[Line]) -> Result<Value> {
    let state = State::replay_to(game, len)?;
    let mut view = serde_json::to_value(state.view(seat))?;
    let mut stems = BTreeSet::new();
    name_seen(&mut view, game, &state, &mut stems);
    let seen: Vec<(&String, &Card)> =
        stems.iter().filter_map(|stem| Some((stem, frozen(game, &state, stem)?))).collect();
    let cards: Map<String, Value> = seen.iter().map(|(stem, card)| ((*stem).clone(), card_data(card))).collect();
    let name = |s: usize| game.players.get(s).map_or("", |p| p.name.as_str());
    let other = Game::opponent(seat);
    Ok(json!({
        "you": {"seat": seat, "name": name(seat)},
        "opponent": {"seat": other, "name": name(other)},
        "turn": state.turn,
        "active": if state.active == seat { "you" } else { "opponent" },
        "phase": state.phase,
        "your_move": state.priority == seat && state.loser.is_none(),
        "view": view,
        "cards": cards,
        "keywords": keywords(game, seen.iter().map(|(_, card)| *card)),
        "facts": facts(game, &state, seat, len),
        "recent": recent(game, len, since, lines),
    }))
}

/// Where a bot's recent log starts: its last entry or the turn's start,
/// whichever is earlier.
pub(super) fn since(game: &Game, seat: usize) -> usize {
    let mine = game.log.iter().rposition(|e| e.seat == seat && matches!(e.source, Source::Llm(_)));
    mine.map_or(0, |i| i + 1).min(turn_start(game, game.log.len()))
}

fn narrated(game: &Game, seat: usize) -> Result<Vec<Line>> {
    narrate(game, Some(seat), &plain)
}

fn brief(game: &Game, seat: usize) -> String {
    clip(game.players.get(seat).map_or("", |p| p.brief.as_str()), MAX_BRIEF, 4 * MAX_BRIEF)
}

pub(super) fn strategist(game: &Game, seat: usize) -> Result<Value> {
    let lines = narrated(game, seat)?;
    let mut input = table(game, seat, game.log.len(), since(game, seat), &lines)?;
    input["task"] = json!("plan");
    input["brief"] = json!(brief(game, seat));
    input["plan"] = json!(clip(game.strategy(seat), MAX_BRIEF, 4 * MAX_BRIEF));
    Ok(input)
}

/// `can_continue`: this batch may end with `continue`. `retry`: the
/// objection to the last proposal and that proposal.
pub(super) fn tactician(
    game: &Game,
    seat: usize,
    plan: &str,
    can_continue: bool,
    retry: Option<(&Objection, &Value)>,
) -> Result<Value> {
    let lines = narrated(game, seat)?;
    let mut input = table(game, seat, game.log.len(), since(game, seat), &lines)?;
    input["task"] = json!("move");
    input["brief"] = json!(brief(game, seat));
    input["plan"] = json!(clip(plan, MAX_BRIEF, 4 * MAX_BRIEF));
    input["can_continue"] = json!(can_continue);
    if let Some((objection, rejected)) = retry {
        input["objection"] = json!({"at": objection.at, "rule": objection.rule, "fix": objection.fix});
        input["rejected"] = rejected.clone();
    }
    Ok(input)
}

/// A batch as the judge reads it: each action with its narration for the
/// acting seat, on the table before the batch.
pub(super) fn judge(game: &Game, seat: usize, actions: &[Action], reason: &str, notes: &[String]) -> Result<Value> {
    let len = game.log.len();
    let mut trial = game.clone();
    let entries = actions.iter().map(|a| Entry::new(seat, Source::Local, a.clone(), 0)).collect();
    trial.record_all(entries)?;
    let lines = narrated(&trial, seat)?;
    let mut input = table(&trial, seat, len, turn_start(game, len), &lines)?;
    let batch: Vec<Value> = actions
        .iter()
        .enumerate()
        .map(|(i, action)| {
            let reads = lines.get(len + i).map_or("", |l| l.text.as_str());
            json!({"action": action, "reads": reads})
        })
        .collect();
    input["task"] = json!("judge");
    input["actor"] = json!("you");
    input["batch"] = json!(batch);
    input["reason"] = json!(reason);
    input["notes"] = json!(notes);
    Ok(input)
}

/// One recorded entry, from `asker`'s view just before it (its actor's,
/// or the other seat's), as `asker` reads it.
pub(super) fn judge_one(game: &Game, index: usize, asker: usize, notes: &[String]) -> Result<Value> {
    let e = game.log.get(index).context("No such action.")?;
    let lines = narrated(game, asker)?;
    let mut input = table(game, asker, index, turn_start(game, index), &lines)?;
    let reads = lines.get(index).map_or("", |l| l.text.as_str());
    input["task"] = json!("judge");
    input["actor"] = json!(if e.seat == asker { "you" } else { "opponent" });
    input["batch"] = json!([{"action": e.action, "reads": reads}]);
    input["reason"] = json!("");
    input["notes"] = json!(notes);
    Ok(input)
}

pub(super) fn coach(game: &Game, seat: usize) -> Result<Value> {
    let lines = narrated(game, seat)?;
    let len = game.log.len();
    let mut input = table(game, seat, len, turn_start(game, len), &lines)?;
    input["task"] = json!("advise");
    Ok(input)
}

/// The whole game, every hidden card included: only for after the game.
pub(super) fn review(game: &Game) -> Result<Value> {
    let state = game.state()?;
    let lines = narrate(game, None, &plain)?;
    let alive = live(&game.log);
    let mut turn = 1;
    let mut log = Vec::with_capacity(lines.len());
    let mut plans = Vec::new();
    for line in &lines {
        let e = &game.log[line.index];
        let mut text = format!("T{turn} · {}", line.text);
        if !alive[line.index] {
            text.push_str(" (taken back)");
        }
        if !e.reason.is_empty() {
            text.push_str(&format!(" Reason: {}", e.reason));
        }
        log.push(text);
        if !e.strategy.is_empty() && alive[line.index] {
            plans.push(json!({"turn": turn, "seat": e.seat, "plan": e.strategy}));
        }
        if alive[line.index] && matches!(e.action, Action::Turn) {
            turn += 1;
        }
    }
    let mut kept = Vec::new();
    let mut chars = 0;
    for text in log.iter().rev() {
        chars += text.chars().count();
        if chars > MAX_REVIEW_CHARS {
            kept.push(format!("({} earlier lines left out)", log.len() - kept.len()));
            break;
        }
        kept.push(text.clone());
    }
    kept.reverse();
    let mut cards = Map::new();
    let mut used = Vec::new();
    let players: Vec<Value> = game
        .players
        .iter()
        .enumerate()
        .map(|(seat, p)| {
            let mut deck: BTreeMap<String, usize> = BTreeMap::new();
            for stem in &p.deck {
                if let Some(card) = game.cards.get(stem) {
                    *deck.entry(card.name.clone()).or_default() += 1;
                    if !cards.contains_key(stem) {
                        cards.insert(stem.clone(), card_data(card));
                        used.push(card);
                    }
                }
            }
            let control = match p.control {
                Control::Human => "human",
                Control::Llm(_) => "AI",
                Control::Local => "scripted",
            };
            json!({"seat": seat, "name": p.name, "control": control, "deck": deck})
        })
        .collect();
    for (stem, card) in &state.tokens {
        cards.insert(stem.clone(), card_data(card));
    }
    let result = match state.loser {
        Some(loser) => format!("{} won.", game.players[Game::opponent(loser)].name),
        None => "Unfinished: nobody conceded.".to_owned(),
    };
    Ok(json!({
        "task": "review",
        "players": players,
        "first": game.first,
        "turns": state.turn,
        "result": result,
        "life": [state.sides[0].life, state.sides[1].life],
        "cards": cards,
        "keywords": keywords(game, used.into_iter().chain(state.tokens.values())),
        "plans": plans,
        "log": kept,
    }))
}
