//! `game:<command>` screenshot steps (`crate::screenshot`): set up and
//! play a table without aiming clicks at an offscreen window. Each step
//! records ordinary entries through the same path as a person's moves.
use super::canned::Canned;
use super::object::{is_land, is_permanent};
use super::*;
use anyhow::bail;
use card::game::Place;
use std::rc::Rc;

thread_local! {
    /// The canned transport of `game:llm` games, for the steps after.
    static CANNED: Rc<Canned> = Rc::new(Canned::default());
}

fn canned() -> Rc<Canned> {
    CANNED.with(Rc::clone)
}

fn to(ids: Vec<Id>, zone: Zone, controller: Option<usize>) -> Action {
    Action::Move { ids, to: zone, place: Place::Top, face_down: false, controller }
}

impl GameView {
    pub fn script(&mut self, command: &str, cx: &mut Context<Self>) {
        let (name, arg) = command.split_once('=').unwrap_or((command, ""));
        if let Err(e) = self.step(name, arg, cx) {
            eprintln!("screenshot: game:{command}: {e:#}");
        }
        cx.notify();
    }

    fn step(&mut self, name: &str, arg: &str, cx: &mut Context<Self>) -> Result<()> {
        // Every step that can ask (the LLM bot, the judge, the coach, the
        // review) asks the canned transport: never a provider.
        self.set_transport(canned());
        match name {
            "quick" | "bot" | "hotseat" => {
                self.setup.who = match name {
                    "quick" => [Who::You, Who::You],
                    "bot" => [Who::You, Who::Local],
                    _ => [Who::You, Who::Person],
                };
                self.setup.first = Some(0);
                self.start(cx)
            }
            "llm" => {
                // Never a provider from a screenshot run.
                self.set_transport(canned());
                self.setup.who = [Who::You, Who::Llm];
                self.setup.first = Some(if arg == "second" { 0 } else { 1 });
                self.start(cx)
            }
            "ai" => {
                self.set_transport(canned());
                Ok(())
            }
            "llm-hold" => {
                canned().hold.set(true);
                Ok(())
            }
            "llm-release" => {
                canned().release();
                Ok(())
            }
            "llm-fail" => {
                *canned().fail.borrow_mut() = Some("The AI CLI didn’t answer within 150 seconds.".into());
                Ok(())
            }
            "resume" => {
                self.resume_llm(cx);
                Ok(())
            }
            // The Games page's list, and its Delete and Undo as their
            // buttons do: `delete=<n>` the nth game listed (`broken` the
            // first file that doesn't read), `undo` the notice's Undo.
            "home" => {
                self.show_home();
                Ok(())
            }
            "delete" => {
                let id = match arg {
                    "broken" => self.broken_games.first().and_then(|broken| pages::broken_id(&broken.file)),
                    n => self.listed().0.get(n.parse::<usize>().unwrap_or(0)).map(|game| game.id.clone()),
                };
                self.last_delete = None;
                self.delete_listed(&id.context("No such game.")?, 1, cx)
            }
            "undo" => {
                let entry = self.undoable().map(|deleted| deleted.entry.clone()).context("Nothing to undo.")?;
                self.restore_listed(&entry, cx)
            }
            "reopen" => {
                let id = self.game.as_ref().map(|g| g.id.clone()).context("Open a game first.")?;
                self.show_home();
                let game = store::read(&self.root, &id)?;
                self.open(game, cx)
            }
            "judge" => {
                let game = self.game.as_ref().context("Open a game first.")?;
                let alive = game::live(&game.log);
                let index = (0..game.log.len())
                    .rev()
                    .find(|&i| alive[i] && game.log[i].seat == self.viewer && !game.log[i].action.is_talk())
                    .context("Nothing of yours to judge.")?;
                self.ask_judge(index, cx)
            }
            "comments" => {
                self.prefs.judge = true;
                Ok(())
            }
            "coach" => self.ask_for(assist::Ask::Coach(self.viewer), cx),
            "concede" => self.answer(Prompt::Concede, "", cx),
            "close" => {
                let id = self.game.as_ref().map(|g| g.id.clone()).context("Open a game first.")?;
                self.close_game(&id, cx)
            }
            "show-closed" => {
                self.show_closed = !self.show_closed;
                Ok(())
            }
            "review" => self.ask_for(assist::Ask::Review, cx),
            "stats" => {
                self.show_stats();
                Ok(())
            }
            "attach" => {
                let game = self.game.clone().context("Start a game first.")?;
                let field = self.state.sides[self.viewer].battlefield.clone();
                let creature = field.iter().copied().find(|&id| !is_land(self.state.card(&game, id)));
                let land = field.iter().copied().find(|&id| is_land(self.state.card(&game, id)));
                let (Some(creature), Some(land)) = (creature, land) else { bail!("Nothing to attach.") };
                if arg == "pick" {
                    self.selected = vec![creature];
                    self.menu_act(menus::Target::Card(creature), menus::Act::AttachTo, cx)
                } else {
                    self.attach(vec![creature], land, cx)
                }
            }
            "mid" => self.mid_game(cx),
            "home" => {
                self.show_home();
                Ok(())
            }
            "turn" => self.play_turn(cx),
            "reasoning" => {
                self.reasoning = !self.reasoning;
                Ok(())
            }
            "browse" => {
                self.browse = Some((self.viewer, Zone::Graveyard));
                Ok(())
            }
            "hover" => {
                let field = &self.state.sides[self.viewer].battlefield;
                self.hover =
                    field.iter().rev().copied().find(|&id| !is_land(self.state.card(self.game.as_ref().unwrap(), id)));
                Ok(())
            }
            "select" => {
                self.selected = self.state.sides[self.viewer].hand.iter().take(2).copied().collect();
                Ok(())
            }
            "key" => {
                self.table_key(arg, None, Modifiers::default(), cx);
                Ok(())
            }
            "replay" => {
                self.show_replay(arg.parse().ok());
                Ok(())
            }
            "table" => {
                self.page = Page::Table;
                self.drive(cx);
                Ok(())
            }
            other => Err(anyhow!("No game step {other}.")),
        }
    }

    /// The viewer's turn: untap, draw, a land and the cheapest creature.
    fn play_turn(&mut self, cx: &mut Context<Self>) -> Result<()> {
        let game = self.game.clone().context("Start a game first.")?;
        self.record(vec![Action::UntapAll, Action::Draw { count: 1 }], cx)?;
        let hand = self.state.sides[self.viewer].hand.clone();
        let card = |id: Id| self.state.card(&game, id);
        let land = hand.iter().copied().find(|&id| is_land(card(id)));
        let creature = hand
            .iter()
            .copied()
            .filter(|&id| card(id).is_some_and(card::stats::is_creature) && !is_land(card(id)))
            .min_by_key(|&id| card(id).map_or(0, card::Card::mana_value));
        let mut moves = vec![];
        moves.extend(land.map(|id| to(vec![id], Zone::Battlefield, Some(self.viewer))));
        moves.extend(creature.map(|id| to(vec![id], Zone::Battlefield, Some(self.viewer))));
        if moves.is_empty() { Ok(()) } else { self.record(moves, cx) }
    }

    /// Up to `n` of `seat`'s cards that `fits`: from its hand first, then
    /// from its library's top, so the table set up doesn't depend on what
    /// the clock-seeded deal put in hand.
    fn cards_of(&self, game: &Game, seat: usize, n: usize, fits: impl Fn(Option<&card::Card>) -> bool) -> Vec<Id> {
        let side = &self.state.sides[seat];
        let ids = side.hand.iter().chain(side.library.iter().rev()).copied();
        ids.filter(|&id| fits(self.state.card(game, id))).take(n).collect()
    }

    /// A few turns' worth of table for both seats: lands, creatures (some
    /// tapped, one with counters and a note), a token, a spell on the
    /// stack, cards in the graveyard and exile, life and poison.
    fn mid_game(&mut self, cx: &mut Context<Self>) -> Result<()> {
        let game = self.game.clone().context("Start a game first.")?;
        let viewer = self.viewer;
        for seat in [Game::opponent(viewer), viewer] {
            self.viewer = seat;
            self.act(Action::Draw { count: 4 }, cx)?;
            let lands = self.cards_of(&game, seat, 5, is_land);
            let creatures = self.cards_of(&game, seat, 3, |c| !is_land(c) && c.is_some_and(card::stats::is_creature));
            // The table refuses a move that names no card.
            let moves: Vec<Action> = [&lands, &creatures]
                .into_iter()
                .filter(|ids| !ids.is_empty())
                .map(|ids| to(ids.clone(), Zone::Battlefield, Some(seat)))
                .collect();
            if !moves.is_empty() {
                self.record(moves, cx)?;
            }
            let mut tap: Vec<Id> = lands.iter().copied().take(3).collect();
            tap.extend(creatures.first());
            if !tap.is_empty() {
                self.act(Action::Tap { ids: tap }, cx)?;
            }
            if let Some(&id) = creatures.last() {
                self.act(Action::Counter { id, kind: "+1/+1".into(), delta: 2 }, cx)?;
            }
            let rest: Vec<Id> = self.state.sides[seat].hand.iter().copied().take(2).collect();
            if !rest.is_empty() {
                self.act(to(rest, Zone::Graveyard, None), cx)?;
            }
        }
        if let Some(stem) = game.cards.iter().find(|(_, c)| setup::is_token(c)).map(|(s, _)| s.clone()) {
            self.act(Action::Token { stem: Some(stem), card: None, count: 1 }, cx)?;
        }
        let mine = self.state.sides[viewer].battlefield.clone();
        if let Some(&id) =
            mine.iter().find(|&&id| !is_land(self.state.card(&game, id)) && !self.state.objects[id].tapped)
        {
            self.act(Action::Note { id, text: "+2/+2 until end of turn".into() }, cx)?;
            self.record(
                vec![
                    Action::Phase { phase: card::game::Phase::Combat },
                    Action::Attack { ids: vec![id] },
                    Action::Tap { ids: vec![id] },
                ],
                cx,
            )?;
        }
        let them = Game::opponent(viewer);
        self.viewer = them;
        let hand = self.state.sides[them].hand.clone();
        let spell =
            hand.iter().copied().find(|&id| !is_permanent(self.state.card(&game, id))).or(hand.first().copied());
        if let Some(id) = spell {
            self.act(to(vec![id], Zone::Stack, Some(them)), cx)?;
        }
        if let Some(&id) = self.state.sides[them].library.last() {
            self.act(to(vec![id], Zone::Exile, None), cx)?;
        }
        self.viewer = viewer;
        self.record(
            vec![
                Action::Life { seat: them, delta: -4 },
                Action::PlayerCounter { seat: them, kind: "poison".into(), delta: 1 },
                Action::Say { text: "Nice block.".into() },
            ],
            cx,
        )
    }
}
