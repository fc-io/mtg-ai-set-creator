//! Reading the models' replies: leniently (Markdown fences, text around
//! the JSON, a bare action list), but every value is checked and every
//! string bounded. Nothing here panics on any reply.
use super::super::*;
use serde_json::Value;

/// The most actions one tactician batch may hold.
pub const MAX_ACTIONS: usize = 40;
/// A longer reply isn't read at all.
const MAX_REPLY: usize = 256 * 1024;

pub(super) const REASON: usize = 300;
pub(super) const PLAN: usize = 600;
pub(super) const RULING: usize = 600;
pub(super) const ADVICE: usize = 1_200;
pub(super) const REVIEW: usize = 6_000;
const SAY: usize = 300;
const NOTE: usize = 200;

/// `text` trimmed and cut at a character boundary to `chars` characters
/// and `bytes` bytes, whichever is shorter.
pub(super) fn clip(text: &str, chars: usize, bytes: usize) -> String {
    let text = text.trim();
    let end = text.char_indices().nth(chars).map_or(text.len(), |(at, _)| at);
    let text = &text[..end];
    text[..text.floor_char_boundary(bytes)].trim_end().to_owned()
}

/// The first JSON object or array in a reply, ignoring fences and prose.
pub(super) fn json(reply: &str) -> Option<Value> {
    if reply.len() > MAX_REPLY {
        return None;
    }
    let mut from = 0;
    while let Some(at) = reply[from..].find(['{', '[']).map(|at| from + at) {
        let mut values = serde_json::Deserializer::from_str(&reply[at..]).into_iter::<Value>();
        if let Some(Ok(value)) = values.next() {
            return Some(value);
        }
        from = at + 1;
    }
    None
}

fn text(value: &Value, key: &str) -> String {
    value.get(key).and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// Why a play was refused: the first bad action and what to do instead.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Objection {
    pub at: usize,
    /// For the bot that proposed it.
    pub rule: String,
    pub fix: String,
    /// For the log, which both seats read: `rule` unless that could name
    /// a hidden card (a table error quotes object IDs).
    pub public: String,
}

impl Objection {
    pub fn new(at: usize, rule: impl Into<String>, fix: impl Into<String>) -> Self {
        let rule = clip(&rule.into(), RULING, MAX_TEXT);
        Self { at, public: rule.clone(), rule, fix: clip(&fix.into(), RULING, MAX_TEXT) }
    }
}

/// A tactician's batch: the actions it could read, and the first it
/// couldn't, if any.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Proposal {
    pub actions: Vec<Action>,
    pub reason: String,
    pub bad: Option<Objection>,
    /// The batch as the model wrote it, for a retry.
    pub raw: Value,
    /// It ends with `continue` instead of a hand-over: the bot keeps the
    /// table to see the result before it goes on. Never with a hand-over.
    pub continues: bool,
}

/// How a batch ends when the bot wants to see its result first: not a
/// table action, so it never reaches the log. Read as `{"do":"continue"}`
/// (any case), a bare `"continue"` in the list, or `"continue": true`
/// beside the list.
const CONTINUE: &str = "continue";

fn is_continue(item: &Value) -> bool {
    let kind = item.get("do").unwrap_or(item).as_str().unwrap_or_default();
    kind.trim().eq_ignore_ascii_case(CONTINUE)
}

pub(super) fn hands_over(action: &Action) -> bool {
    matches!(action, Action::Pass | Action::Turn | Action::Concede)
}

/// Talking or handing over: a batch of only these needs no judge.
pub(super) fn is_talk(action: &Action) -> bool {
    hands_over(action) || matches!(action, Action::Say { .. } | Action::Phase { .. })
}

const FORBIDDEN: [&str; 3] = ["take_back", "ruling", "advice"];
/// Actions with a `seat` field of their own: anything else naming a seat
/// is acting for it.
const TARGETS_SEAT: [&str; 3] = ["life", "player_counter", "look"];

/// `Err`: no batch could be read at all.
pub(super) fn proposal(reply: &str, seat: usize) -> Result<Proposal, String> {
    let value = json(reply).ok_or("Your reply wasn't a JSON object.")?;
    let (list, reason) = match &value {
        Value::Array(list) => (list.clone(), String::new()),
        Value::Object(_) => match value.get("actions") {
            Some(Value::Array(list)) => (list.clone(), text(&value, "reason")),
            _ => return Err("Your reply has no actions list.".into()),
        },
        _ => return Err("Your reply wasn't a JSON object.".into()),
    };
    let mut p = Proposal {
        actions: Vec::new(),
        reason: clip(&reason, REASON, MAX_TEXT),
        bad: None,
        raw: Value::Array(list.clone()),
        continues: value.get(CONTINUE).and_then(Value::as_bool).unwrap_or(false),
    };
    for (at, item) in list.iter().enumerate() {
        if at == MAX_ACTIONS {
            p.bad = Some(Objection::new(at, "A batch holds at most 40 actions.", "Hand over sooner."));
            break;
        }
        if is_continue(item) {
            if at + 1 < list.len() {
                let rule = "Nothing can follow continue in the same batch.";
                p.bad = Some(Objection::new(at + 1, rule, "End the batch with it, and do the rest in the next one."));
                break;
            }
            p.continues = true;
            continue;
        }
        match action(item, seat) {
            Ok(action) => p.actions.push(action),
            Err((rule, fix)) => {
                p.bad = Some(Objection::new(at, rule, fix));
                break;
            }
        }
    }
    if let Some(at) = p.actions.iter().position(hands_over).filter(|at| at + 1 < p.actions.len()) {
        p.actions.truncate(at + 1);
        p.bad = Some(Objection::new(at + 1, "Nothing can follow a hand-over in the same batch.", "End with it."));
    }
    if p.actions.last().is_some_and(hands_over) {
        p.continues = false;
    }
    if p.bad.is_none() && !p.continues && !p.actions.last().is_some_and(hands_over) {
        p.actions.push(Action::Pass);
    }
    Ok(p)
}

fn action(item: &Value, seat: usize) -> Result<Action, (String, String)> {
    let kind = item.get("do").and_then(Value::as_str).ok_or_else(|| {
        ("Each action is an object with a \"do\" key.".to_owned(), "Use the listed action shapes.".to_owned())
    })?;
    if FORBIDDEN.contains(&kind) {
        return Err((format!("A player can't use \"{kind}\"."), "Leave it out.".into()));
    }
    let other = item.get("seat").and_then(Value::as_u64).is_some_and(|s| s != seat as u64);
    if other && !TARGETS_SEAT.contains(&kind) {
        return Err(("You act only for yourself.".into(), "Leave your opponent's choices to them.".into()));
    }
    let mut item = item.clone();
    if let Some(map) = item.as_object_mut() {
        if !TARGETS_SEAT.contains(&kind) {
            map.remove("seat");
        }
        if let Some(Value::String(s)) = map.get_mut("text") {
            *s = clip(s, if kind == "note" { NOTE } else { SAY }, MAX_TEXT);
        }
    }
    serde_json::from_value::<Action>(item).map_err(|e| {
        let why = clip(&e.to_string(), 200, 400);
        (format!("\"{kind}\" isn't an action this table knows: {why}"), "Use the listed action shapes.".into())
    })
}

/// A judge's ruling on a batch.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Verdict {
    pub legal: bool,
    /// The first illegal action: zero when the judge doesn't say.
    pub at: usize,
    pub rule: String,
    pub fix: String,
}

pub(super) fn verdict(reply: &str, len: usize) -> Option<Verdict> {
    let value = json(reply)?;
    let legal = value.get("legal")?.as_bool()?;
    let at = value.get("at").and_then(Value::as_u64).and_then(|at| usize::try_from(at).ok());
    Some(Verdict {
        legal,
        at: at.filter(|at| *at < len).unwrap_or(0),
        rule: clip(&text(&value, "rule"), RULING, MAX_TEXT),
        fix: clip(&text(&value, "fix"), RULING, MAX_TEXT),
    })
}

/// One string answer under `key`, bounded, or `None` when it's missing.
pub(super) fn field(reply: &str, key: &str, chars: usize, bytes: usize) -> Option<String> {
    let value = json(reply)?;
    Some(clip(value.get(key)?.as_str()?, chars, bytes)).filter(|s| !s.is_empty())
}

/// A review's sections as one text.
pub(super) fn review(reply: &str) -> Option<String> {
    let value = json(reply)?;
    if let Some(text) = value.get("review").and_then(Value::as_str) {
        return Some(clip(text, REVIEW, 8 * MAX_TEXT)).filter(|s| !s.is_empty());
    }
    let sections = [
        ("What decided the game", "decided", 1_200),
        ("Key decisions", "decisions", 2_000),
        ("For the designer", "design", 2_500),
    ];
    let text: Vec<String> = sections
        .into_iter()
        .filter_map(|(title, key, max)| {
            let body = clip(value.get(key)?.as_str()?, max, 2 * MAX_TEXT);
            (!body.is_empty()).then(|| format!("{title}\n{body}"))
        })
        .collect();
    Some(clip(&text.join("\n\n"), REVIEW, 8 * MAX_TEXT)).filter(|s| !s.is_empty())
}
