//! `deck:<command>` screenshot steps (`crate::screenshot`), for the deck
//! preview in the Constructed view's active tab: build a deck without
//! aiming clicks at an offscreen window. Each step goes through the same
//! paths as the mouse.
//!
//! - `deck:fill=60`: four copies of the collection's first spells in its two
//!   most common colors, then Suggest Lands, to that many cards;
//! - `deck:add=<key>`, `deck:side=<key>`, `deck:interest=<key>`,
//!   `deck:copies=<key>:<n>`, `deck:basics=0/13/0/8/0` (WUBRG, main deck),
//!   `deck:sidebasics=…`;
//! - `deck:sort=main:cost`, `deck:sort=side:color`, `deck:sort=interest:custom`,
//!   `deck:layout=main:free`, `deck:layout=main:columns`;
//! - `deck:place=main:0:0>main:5:0` (area, column and position, to where),
//!   `deck:free=main:<n>@<x>/<y>` (the nth card of a free area to x, y);
//! - `deck:paste=20_Island/4_Shock` (a deck list), `deck:split=main:3` (Split
//!   into Piles, of that column);
//! - `deck:hover=main:<column>:<position>`;
//! - `deck:hand`, `deck:notes=<text>` (`_` for spaces), `deck:play` (Play
//!   This Deck);
//! - `deck:elsewhere=save`, `=delete` or `=break`: another app on the same
//!   Play library saves the open deck with a Plains more, deletes it, or
//!   leaves its file half written; `deck:poll` looks for such a change now,
//!   and `deck:save` saves what waits now (the conflict notices);
//! - `deck:jam` makes the deck's folder read-only, so nothing saves there,
//!   and `deck:unjam` writable again (Unix); `=library`, the whole library,
//!   archive and all; `deck:close` asks the preview whether its window may
//!   close, as the close button does ([`DeckView::may_close`]).
use super::*;
use anyhow::{anyhow, bail};
use card::decks::{Slot, Sort};

fn part(name: &str) -> Result<Part> {
    match name {
        "main" => Ok(Part::Main),
        "side" => Ok(Part::Sideboard),
        "interest" => Ok(Part::Interest),
        other => bail!("No deck area {other}."),
    }
}

impl DeckView {
    pub(crate) fn script(&mut self, command: &str, cx: &mut Context<Self>) {
        let (name, arg) = command.split_once('=').unwrap_or((command, ""));
        if let Err(err) = self.step(name, arg, cx) {
            eprintln!("screenshot: deck:{command}: {err:#}");
        }
        cx.notify();
    }

    /// The stack at `area:column:position` of the open deck as shown.
    fn stack_at(&self, at: &str) -> Result<(Part, usize, usize, Slot, usize)> {
        let mut parts = at.split(':');
        let area = part(parts.next().unwrap_or_default())?;
        let mut number = || parts.next().and_then(|n| n.parse::<usize>().ok()).context("Write area:column:position.");
        let (column, index) = (number()?, number()?);
        let open = self.open.as_ref().context("Open a deck first.")?;
        let layout = open.deck.shown_layout(&self.pool.cards);
        let columns = &layout.area(area).columns;
        let slot = columns.get(column).and_then(|col| col.get(index)).cloned().unwrap_or(Slot::Basic(0));
        let before = columns.iter().take(column).flatten().chain(columns.get(column).into_iter().flatten().take(index));
        let nth = before.filter(|s| **s == slot).count();
        Ok((area, column, index, slot, nth))
    }

    fn step(&mut self, name: &str, arg: &str, cx: &mut Context<Self>) -> Result<()> {
        match name {
            "fill" => self.fill(arg.parse().unwrap_or(60), cx),
            "add" | "side" | "interest" => {
                let key = self.find_key(arg)?;
                let to = match name {
                    "add" => Part::Main,
                    "side" => Part::Sideboard,
                    _ => Part::Interest,
                };
                self.add_card(&key, to, cx)
            }
            "copies" => {
                let (key, n) = arg.rsplit_once(':').context("Write key:count.")?;
                let (key, n) = (self.find_key(key)?, n.parse::<u32>()?);
                self.edit_added(cx, |deck, _| {
                    deck.set_count(Part::Main, &key, n);
                    Ok(())
                })
            }
            "basics" | "sidebasics" => {
                let counts: Vec<u32> = arg.split(['/', ',']).map(|n| n.trim().parse().unwrap_or(0)).collect();
                let counts: [u32; 5] = counts.try_into().map_err(|_| anyhow!("Write five counts, WUBRG."))?;
                self.edit_added(cx, |deck, _| {
                    match name {
                        "basics" => deck.basics = card::decks::Basics::from_counts(counts),
                        _ => deck.side_basics = card::decks::Basics::from_counts(counts),
                    }
                    Ok(())
                })
            }
            "sort" => {
                let (area, by) = arg.split_once(':').context("Write area:cost or area:color.")?;
                let sort = match by {
                    "cost" => Sort::Cost,
                    "color" => Sort::Color,
                    "custom" => Sort::Custom,
                    other => bail!("No sort {other}."),
                };
                self.arrange(part(area)?, Some(sort), None, cx)
            }
            "layout" => {
                let (area, to) = arg.split_once(':').context("Write area:columns or area:free.")?;
                let spread = card::decks::Spread::from_key(to).with_context(|| format!("No layout {to}."))?;
                self.arrange(part(area)?, None, Some(spread), cx)
            }
            "place" => {
                let (from, to) = arg.split_once('>').context("Write from>to.")?;
                let (from_part, _, _, slot, nth) = self.stack_at(from)?;
                let (to_part, column, index, ..) = self.stack_at(to)?;
                let stem = self.open.as_ref().map(|open| open.stem.clone()).unwrap_or_default();
                self.drop_on(
                    &area::Drag {
                        owner: stem,
                        from: Some(from_part),
                        slot,
                        nth,
                        with: Default::default(),
                        grab: Default::default(),
                    },
                    to_part,
                    card::decks::To::Column(column, index),
                    cx,
                )
            }
            "free" => {
                let (at, to) = arg.split_once('@').context("Write area:n@x/y.")?;
                let (area, n) = at.split_once(':').context("Write area:n@x/y.")?;
                let (x, y) = to.split_once('/').context("Write area:n@x/y.")?;
                let area = part(area)?;
                let open = self.open.as_ref().context("Open a deck first.")?;
                let mut layout = open.deck.shown_layout(&self.pool.cards);
                let drawn = self.drawn(area);
                drawn.into_iter().for_each(|drawn| layout.lie(area, drawn));
                let (places, n) = (&layout.area(area).places, n.parse::<usize>()?);
                let slot = places.get(n).map(|(slot, ..)| slot.clone()).context("No such card.")?;
                let nth = places[..n].iter().filter(|(s, ..)| *s == slot).count();
                let at = (x.parse::<f32>()?, y.parse::<f32>()?);
                let copy = card::decks::CopyAt { part: area, slot, nth };
                let to = card::decks::To::Free { x: at.0, y: at.1, held: 0, drawn };
                self.edit(cx, |deck, cards| deck.move_copies(&[copy], area, to, cards).map(drop))
            }
            // `paste=20_Island/4_Shock`: a deck list pasted.
            "paste" => {
                let text = arg.replace('/', "\n").replace('_', " ");
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                self.paste(cx);
                Ok(())
            }
            // `split=main:3`: Split into Piles, of that column.
            "split" => {
                let (area, column) = arg.split_once(':').context("Write area:column.")?;
                deck_sections::Sections::split_column(self, part(area)?, column.parse()?, cx)
            }
            // `view=main:-200/0/0.5`: panned by that many points, zoomed.
            "view" => {
                let (area, to) = arg.split_once(':').context("Write area:x/y/zoom.")?;
                let to: Vec<f32> = to.split('/').map(str::parse).collect::<Result<_, _>>()?;
                let [x, y, zoom] = to[..] else { bail!("Write area:x/y/zoom.") };
                self.eyes.set(part(area)?, deck_sections::eye::Eye { pan: (x, y), zoom });
                Ok(())
            }
            // `fill-window=main`: the section fills the window, or goes back.
            "fill-window" => {
                let area = part(arg)?;
                match self.eyes.expanded() == Some(area) {
                    true => self.collapse(cx),
                    false => self.eyes.expand(area),
                }
                Ok(())
            }
            "hover" => {
                let (area, _, _, slot, _) = self.stack_at(arg)?;
                self.hover = Some(Shown::Stack(area, slot));
                Ok(())
            }
            "hand" => {
                self.draw_seven();
                Ok(())
            }
            "notes" => {
                let notes = arg.replace('_', " ");
                self.edit(cx, |deck, _| {
                    deck.notes = notes;
                    Ok(())
                })
            }
            // As the button: its error shown in the builder.
            "play" => {
                if let Err(err) = self.play(cx) {
                    self.error = Some(format!("{err:#}"));
                }
                Ok(())
            }
            #[cfg(unix)]
            "jam" | "unjam" => {
                use std::os::unix::fs::PermissionsExt as _;
                let mode = if name == "jam" { 0o555 } else { 0o755 };
                let key = self.open.as_ref().map_or_else(|| "x".to_owned(), |open| open.stem.clone());
                let file = super::deck_path(self.library.root(), &key);
                let mut dirs = vec![file.parent().map(Path::to_path_buf).unwrap_or_default()];
                if arg == "library" {
                    let mut at = 0;
                    dirs = vec![self.library.root().to_path_buf()];
                    while let Some(dir) = dirs.get(at).cloned() {
                        let inner = std::fs::read_dir(&dir).into_iter().flatten().flatten();
                        dirs.extend(inner.filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()));
                        at += 1;
                    }
                    // Deepest first, so each is still writable as it is made read-only.
                    dirs.reverse();
                }
                for dir in dirs {
                    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(mode))?;
                }
                Ok(())
            }
            "close" => {
                eprintln!("screenshot: deck:close: may close: {}", self.may_close(cx));
                Ok(())
            }
            "elsewhere" => {
                let stem = self.open.as_ref().map(|open| open.stem.clone()).context("Open a deck first.")?;
                let other = Library::open(self.library.root())?;
                match arg {
                    "save" => {
                        let mut deck = other.deck(&stem)?;
                        let mut counts = deck.basics.counts();
                        counts[0] += 1;
                        deck.basics = card::decks::Basics::from_counts(counts);
                        other.save_deck_and_commit(&stem, &deck)
                    }
                    "delete" => other.delete_deck(&stem).map(drop),
                    "break" => Ok(std::fs::write(super::deck_path(other.root(), &stem), "main = [")?),
                    other => bail!("No change elsewhere {other}."),
                }
            }
            "poll" => {
                self.poll_now(cx);
                Ok(())
            }
            "save" => {
                self.save_now(cx);
                Ok(())
            }
            other => Err(anyhow!("No deck step {other}.")),
        }
    }

    /// A pool key from a key or a card's name.
    fn find_key(&self, name: &str) -> Result<String> {
        if self.pool.get(name).is_some() {
            return Ok(name.to_owned());
        }
        let wanted = name.replace('_', " ").to_lowercase();
        self.pool
            .iter()
            .find(|c| c.card.name.to_lowercase() == wanted || c.id == name)
            .map(|c| c.key.to_owned())
            .with_context(|| format!("No card {name} in the pool."))
    }

    /// A deck of the pool's first spells in its two most common colors,
    /// four of each, with lands suggested up to `size` cards.
    fn fill(&mut self, size: usize, cx: &mut Context<Self>) -> Result<()> {
        let spells: Vec<(String, Vec<card::mana::ManaColor>)> = self
            .pool
            .iter()
            .filter(|c| !c.is_token() && !card::stats::is_land(c.card))
            .map(|c| (c.key.to_owned(), c.card.colors()))
            .collect();
        let mut counts = [0usize; 5];
        for (_, colors) in &spells {
            for color in colors {
                counts[*color as usize] += 1;
            }
        }
        let mut order: Vec<usize> = (0..5).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(counts[i]));
        let pair = [order[0], order[1]];
        let fits = |colors: &Vec<card::mana::ManaColor>| colors.iter().all(|c| pair.contains(&(*c as usize)));
        let wanted = size * 3 / 5 / 4;
        let keys: Vec<String> =
            spells.iter().filter(|(_, colors)| fits(colors)).take(wanted).map(|(k, _)| k.clone()).collect();
        let lands = self.basic_lands.clone();
        self.edit_added(cx, |deck, cards| {
            for key in &keys {
                deck.set_count(Part::Main, key, 4);
            }
            let picks = lands.picks(deck, cards);
            deck.suggest_lands(cards, size, &picks);
            Ok(())
        })
    }
}
