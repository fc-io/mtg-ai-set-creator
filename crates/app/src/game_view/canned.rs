//! Screenshot runs only: a transport with plausible canned answers, so
//! the LLM opponent, the judge, the coach and the review can be looked at
//! without calling a provider. `game:llm-hold` keeps the next requests
//! in flight until `game:llm-release`; `game:llm-fail` fails the next.
use crate::game_llm::Transport;
use anyhow::{Result, anyhow};
use card::game::bot::{Request, Role};
use futures::channel::oneshot;
use futures::future::BoxFuture;
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};

pub(crate) const MODEL: &str = "Scripted model";

#[derive(Default)]
pub(crate) struct Canned {
    pub hold: Cell<bool>,
    pub fail: RefCell<Option<String>>,
    held: RefCell<Vec<(oneshot::Sender<Result<String>>, Request)>>,
}

impl Canned {
    /// Answer every request held so far.
    pub(crate) fn release(&self) {
        self.hold.set(false);
        for (send, request) in self.held.borrow_mut().drain(..) {
            send.send(Ok(answer(&request))).ok();
        }
    }
}

impl Transport for Canned {
    fn model(&self) -> Option<String> {
        Some(MODEL.into())
    }

    fn ask(&self, _: &str, request: Request) -> BoxFuture<'static, Result<String>> {
        if let Some(why) = self.fail.borrow_mut().take() {
            return Box::pin(async move { Err(anyhow!(why)) });
        }
        if self.hold.get() {
            let (send, receive) = oneshot::channel();
            self.held.borrow_mut().push((send, request));
            return Box::pin(async move { receive.await.unwrap_or_else(|_| Err(anyhow!("Dropped."))) });
        }
        let text = answer(&request);
        Box::pin(async move { Ok(text) })
    }
}

/// The bot's move after its free untap and draw: its first land, then
/// end the turn.
fn tactician(input: &Value) -> Value {
    let seat = input["you"]["seat"].as_u64().unwrap_or(1) as usize;
    let hand = input["view"]["sides"][seat]["hand_known"].as_array().cloned().unwrap_or_default();
    let is_land = |seen: &Value| {
        let stem = seen["card"].as_str().unwrap_or_default();
        input["cards"][stem]["type"].as_str().is_some_and(|t| t.contains("Land"))
    };
    let mut actions = vec![];
    if let Some(land) = hand.iter().find(|s| is_land(s)) {
        actions.push(json!({"do": "move", "ids": [land["id"]], "to": "battlefield"}));
    }
    actions.push(json!({"do": "turn"}));
    json!({"actions": actions, "reason": "Make my land drop; nothing in hand is worth casting into open mana yet."})
}

fn answer(request: &Request) -> String {
    let input: Value = serde_json::from_str(&request.input).unwrap_or(Value::Null);
    let reply = match request.role {
        Role::Strategist => {
            json!({"plan": "Develop lands every turn, hold the removal for their best flyer, and race once two creatures are down."})
        }
        Role::Tactician => tactician(&input),
        // A person's play asked about alone: a ruling worth showing.
        Role::Judge if input["reason"].as_str().is_some_and(str::is_empty) => json!({
            "legal": false, "at": 0,
            "rule": "A second land this turn: a player may play only one land during each of their turns (rule 305.2).",
            "fix": "Return the land to your hand."
        }),
        Role::Judge => {
            json!({"legal": true, "at": null, "rule": "One land this turn is fine.", "fix": ""})
        }
        Role::Coach => {
            json!({"advice": "Play your land first, then the cheapest creature: you keep mana up for the trick next turn, and their only flyer can't block it profitably."})
        }
        Role::Reviewer => json!({
            "decided": "The opponent stalled on lands while seat 1 curved out; the concession came on turn 6 with the board at four creatures to one.",
            "decisions": "Holding the removal for the flyer was right. Attacking into two open mana on turn 4 risked a blowout that never came.",
            "design": "The 2-drops did their job. The common removal felt slightly too cheap for how often it decided combat."
        }),
    };
    reply.to_string()
}
