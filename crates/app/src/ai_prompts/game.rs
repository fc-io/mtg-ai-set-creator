//! The AI Prompts page's entries for a game's AI roles
//! ([`card::game::bot`], sent by [`crate::game_llm`]): the AI opponent's
//! strategist, tactician and judge, the coach and the review.

use std::collections::BTreeMap;

use card::draft::Source;
use card::game::bot::{self, Request, Step, Turn, prompts};
use card::game::setup::{self, Seat};
use card::game::{Action, Control, Game, Place, Zone};

use super::{PromptDoc, Sample, failed, stand_in};

/// What a game role's example says for a set without cards to deal.
pub(super) const NO_CARDS: &str = "The set has no cards to play with yet.";

/// The model label the examples use.
const MODEL: &str = "<model>";
const BACKEND: &str = "A separate, tool-free Codex or Claude CLI request with the model the game started with, isolated as the draft opponents' are. The scripted opponent sends nothing.";

/// A table from the open set's cards: two quick random decks, the AI
/// opponent (seat 1) first, as the game's Quick decks deal them.
fn table(sample: &Sample) -> Option<Game> {
    let mut cards: BTreeMap<String, card::Card> = sample
        .context
        .cards
        .iter()
        .filter_map(|(path, card)| Some((path.file_stem()?.to_string_lossy().into_owned(), card.clone())))
        .collect();
    if setup::quick(&cards, 1).is_err() {
        cards.insert("stand_in".into(), stand_in());
    }
    let [mine, theirs] = setup::quick(&cards, 1).ok()?;
    let keywords = sample
        .context
        .set
        .keywords
        .iter()
        .map(|k| (k.name.clone(), [k.pattern.as_str(), k.reminder.as_str()].join("\n").trim().to_owned()))
        .collect();
    let seats = [
        Seat { name: "You".into(), control: Control::Human, deck: mine },
        Seat { name: "AI opponent".into(), control: Control::Llm(MODEL.into()), deck: theirs },
    ];
    setup::new_game(1, 1, seats, BTreeMap::new(), keywords, None, 0).ok()
}

/// The prompt as the CLI gets it: the instructions, then the JSON.
fn whole(request: Request) -> String {
    format!("{}\n\n{}", request.instructions, request.input)
}

fn example(sample: &Sample, build: fn(Game) -> Option<Request>) -> String {
    let note = "With two quick random decks from the open set's cards, at the AI opponent's first move:\n\n";
    let Some(game) = table(sample) else { return NO_CARDS.into() };
    match build(game) {
        Some(request) => format!("{note}{}", whole(request)),
        None => failed("the AI opponent asked nothing at its first move."),
    }
}

/// The opponent's first move: its first request is the strategist's,
/// after the start of its turn, which asks nothing and is recorded here.
fn first_ask(game: &mut Game) -> Option<(Turn, Request)> {
    for _ in 0..2 {
        match Turn::begin(game, 1, MODEL).ok()? {
            (turn, Step::Ask(request)) => return Some((turn, request)),
            (_, Step::Done(outcome)) if !outcome.handed_over => {
                game.record_all(outcome.entries).ok()?;
            }
            _ => return None,
        }
    }
    None
}

/// Why [`played`] gave no game.
const NOT_PLAYED: &str = "the first card in your hand couldn’t be played.";

/// You played the first card of your hand onto the battlefield.
fn played(mut game: Game) -> Option<(Game, usize)> {
    let id = *game.state().ok()?.sides[0].hand.first()?;
    let play =
        Action::Move { ids: vec![id], to: Zone::Battlefield, place: Place::Top, face_down: false, controller: None };
    game.act(0, Source::Human, play, 0).ok()?;
    let index = game.log.len() - 1;
    Some((game, index))
}

/// The game's [`PromptDoc`]s, for [`super::all`].
pub fn docs() -> Vec<PromptDoc> {
    vec![
        PromptDoc {
            id: "game-strategist",
            title: "Game opponent: plan",
            purpose: "At the AI opponent's first move in each turn, update its game plan (its role, what to race, what to play around) in up to 600 characters. The plan is kept with its moves and guides its tactician until the next update.",
            backend: BACKEND,
            fixed: || prompts::STRATEGIST.into(),
            dynamic: "The opponent's view of the table (its own hand; the other hand and both libraries only as counts, without IDs), the gameplay fields of every card it can see, the set's keywords those cards mention, both players' names, turn, phase, turn facts (lands, untapped mana), its deck brief from the draft, its current plan and the log since it last moved, as it saw it.",
            current: None,
            example: |sample| example(sample, |mut game| Some(first_ask(&mut game)?.1)),
        },
        PromptDoc {
            id: "game-tactician",
            title: "Game opponent: moves",
            purpose: "Each time it is the AI opponent's move: a short batch of table actions (tap lands, cast by moving to the stack, attack, record damage) with a one-line reason, ending by handing over (pass, end the turn or concede), or by asking to see what it drew or looked at before it plays on. The table untaps and draws for it at the start of its turn without a request. Plays are checked by the free local rules hints and then the judge before they reach the table; on an objection it gets one retry.",
            backend: BACKEND,
            fixed: || prompts::TACTICIAN.into(),
            dynamic: "The same view, cards, keywords, turn facts and recent log as the plan, with its deck brief and current plan. A retry adds the objection (which action, the rule, a fix) and the rejected batch.",
            current: None,
            example: |sample| {
                example(sample, |mut game| {
                    let (mut turn, _) = first_ask(&mut game)?;
                    match turn.answer(&game, r#"{"plan":"<the plan>"}"#, 0).ok()? {
                        Step::Ask(request) => Some(request),
                        Step::Done(_) => None,
                    }
                })
            },
        },
        PromptDoc {
            id: "game-judge",
            title: "Game judge",
            purpose: "Rules on a batch of the AI opponent's plays before they reach the table, against the cards' text and the set's keywords (a batch that only talks or hands over needs none); on request, on one of your own plays. A ruling against a play is logged for both players.",
            backend: BACKEND,
            fixed: || prompts::JUDGE.into(),
            dynamic: "The acting player's view of the table just before the plays (never the other hand), the cards it can see and their keywords, turn facts, the turn's log as that player saw it, the batch (each action with how it reads), the player's reason and the local rules hints that may matter.",
            current: None,
            example: |sample| {
                let Some(game) = table(sample) else { return NO_CARDS.into() };
                let Some((game, index)) = played(game) else { return failed(NOT_PLAYED) };
                let note = "With two quick random decks from the open set's cards, on your play of the first card in your hand:\n\n";
                bot::judge_request(&game, index).map_or_else(failed, |r| format!("{note}{}", whole(r)))
            },
        },
        PromptDoc {
            id: "game-coach",
            title: "Game coach",
            purpose: "On request, “What would you do here?” for your seat: what to play, attack and hold back now, and why. Its answer is logged for you; your opponent sees only that you asked until the game ends.",
            backend: BACKEND,
            fixed: || prompts::COACH.into(),
            dynamic: "Your view of the table (never the other hand), the cards you can see and their keywords, turn facts and the turn's log as you saw it.",
            current: None,
            example: |sample| match table(sample).map(|game| bot::coach_request(&game, 0)) {
                Some(Ok(request)) => {
                    format!("With two quick random decks from the open set's cards:\n\n{}", whole(request))
                }
                Some(Err(e)) => failed(e),
                None => NO_CARDS.into(),
            },
        },
        PromptDoc {
            id: "game-review",
            title: "Game review",
            purpose: "After a game, on request: what decided it, the key decisions, and feedback for the set's designer (dead or too strong cards, confusing wording, rules questions the game met), kept with the game.",
            backend: BACKEND,
            fixed: || prompts::REVIEWER.into(),
            dynamic: "Both players and their decks (the gameplay fields of every card), the set's keywords those cards mention, the result, the AI opponents' plans and the whole log with every hidden card, takebacks, rulings, coaching and the opponents' reasons (the newest 60,000 characters).",
            current: None,
            example: |sample| {
                let Some(game) = table(sample) else { return NO_CARDS.into() };
                let Some((mut game, _)) = played(game) else { return failed(NOT_PLAYED) };
                // A game is reviewed once it is over: the AI opponent concedes.
                if let Err(e) = game.act(1, Source::Llm(MODEL.into()), Action::Concede, 0) {
                    return failed(e);
                }
                match bot::review_request(&game) {
                    Ok(request) => format!(
                        "With two quick random decks from the open set's cards, after one play and the AI opponent's concession:\n\n{}",
                        whole(request)
                    ),
                    Err(e) => failed(e),
                }
            },
        },
    ]
}
