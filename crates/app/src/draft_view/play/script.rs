//! `limited:step=<command>` screenshot steps on the active tab: set up and
//! play a local draft and arrange its deck area without aiming clicks. `booster`, `sealed` or
//! `arena` start a local event from the set's first source; `format=sealed`
//! (or the others) only chooses it in the lobby, `bots-demo` or
//! `bots-demo=<engine:model>` has LLM bots on made-up models there
//! ([`DraftView::screenshot_bots_demo`]); `resume`
//! opens the newest saved one (`resume=1` the one before); `picks=<n>` picks the first offer `n` times
//! as the bots lock (`pick` once, `side` once to the sideboard);
//! `select=<k>` selects offer `k`; `hover=<card>` previews a card and
//! `over=<card>` also floats it in a narrow window, where `<card>` is
//! `offer:<k>`, `main:<column>:<index>`, `side:<column>:<index>`,
//! `stem:<card id>` or `none`; `place=<from>><to>` moves a card as a drag
//! would (`main:<column>:<index>` both); `sort=main:color` (or `side:`,
//! `:cost`); `basics=<W>/<U>/<B>/<R>/<G>`; `suggest` (Suggest deck),
//! `hand` (Draw seven), `collapse` (D), `scroll=<points>` from the top.
use super::*;
use card::draft::layout::{Slot, Sort};

fn spot(text: &str) -> Option<(bool, usize, usize)> {
    let mut parts = text.split(':');
    let main = match parts.next()? {
        "main" => true,
        "side" => false,
        _ => return None,
    };
    Some((main, parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
}

fn script_format(name: &str) -> Format {
    match name {
        "sealed" => Format::Sealed,
        "arena" => Format::Arena,
        _ => Format::Booster,
    }
}

impl DraftView {
    fn script_card(&self, what: &str) -> Option<Id> {
        let d = self.current.as_ref()?;
        if let Some(k) = what.strip_prefix("offer:") {
            return d.turn(0)?.offered.get(k.parse::<usize>().ok()?).copied();
        }
        if let Some(stem) = what.strip_prefix("stem:") {
            let offered = d.turn(0).map(|t| t.offered).unwrap_or_default();
            return offered.into_iter().chain(d.pool(0)).find(|&id| d.deal.copies[id] == stem);
        }
        let (main, column, index) = spot(what)?;
        let layout = d.layout.repaired(d);
        match layout.area(main).columns.get(column)?.get(index)? {
            Slot::Card(id) => Some(*id),
            Slot::Basic(_) => None,
        }
    }

    pub(crate) fn screenshot_draft(&mut self, command: &str, cx: &mut Context<Self>) {
        let (verb, arg) = command.split_once('=').unwrap_or((command, ""));
        let result = match verb {
            "format" => {
                self.choose_format(script_format(arg), cx);
                Ok(())
            }
            "bots-demo" => {
                self.screenshot_bots_demo(if arg.is_empty() { "codex:gpt-quick" } else { arg });
                Ok(())
            }
            "booster" | "sealed" | "arena" => {
                self.format = script_format(verb);
                self.navigate(Page::Lobby);
                self.local = true;
                self.start(cx)
            }
            "resume" => match self.history.get(arg.parse().unwrap_or(0)).cloned() {
                Some(d) => self.open_saved(&d.id, cx),
                None => Err(anyhow::anyhow!("no saved draft")),
            },
            "pick" | "side" => match self.script_card("offer:0") {
                Some(id) => self.choose(id, verb == "pick", cx),
                None => Err(anyhow::anyhow!("no offer")),
            },
            "picks" => {
                let mut left: usize = arg.parse().unwrap_or(1);
                cx.spawn(async move |this, cx| {
                    while left > 0 {
                        cx.background_executor().timer(std::time::Duration::from_millis(60)).await;
                        let Ok(picked) = this.update(cx, |v, cx| {
                            let Some(id) = v.script_card("offer:0") else { return false };
                            if let Err(e) = v.choose(id, true, cx) {
                                eprintln!("screenshot: draft pick: {e:#}");
                            }
                            cx.notify();
                            true
                        }) else {
                            break;
                        };
                        left -= usize::from(picked);
                    }
                })
                .detach();
                Ok(())
            }
            "select" => {
                self.focus = self.script_card(&format!("offer:{arg}"));
                self.hover = self.focus.or(self.hover);
                Ok(())
            }
            "hover" => {
                let id = self.script_card(arg);
                if let (Some(id), Some(d)) = (id, &self.current) {
                    eprintln!("screenshot: limited:step={verb} {} (copy {id})", d.deal.copies[id]);
                }
                self.hover = id.or(self.hover);
                Ok(())
            }
            "place" => {
                let (Some(from), Some(to)) =
                    arg.split_once('>').map_or((None, None), |(from, to)| (spot(from), spot(to)))
                else {
                    return eprintln!("screenshot: limited:step=place=main:0:1>side:2:0");
                };
                let slot = self.current.as_ref().and_then(|d| {
                    let layout = d.layout.repaired(d);
                    layout.area(from.0).columns.get(from.1)?.get(from.2).copied()
                });
                match slot {
                    Some(slot) => self.change(cx, |d| d.place(slot, to.0, to.1, to.2)),
                    None => Err(anyhow::anyhow!("no card at {from:?}")),
                }
            }
            "sort" => {
                let (area, sort) = arg.split_once(':').unwrap_or((arg, "cost"));
                self.sort_area(area != "side", if sort == "color" { Sort::Color } else { Sort::Cost }, cx)
            }
            "basics" => {
                let counts: Vec<usize> = arg.split('/').filter_map(|n| n.parse().ok()).collect();
                match <[usize; 5]>::try_from(counts) {
                    Ok(basics) => self.edit_deck(cx, |b| b.basics = basics),
                    Err(_) => Err(anyhow::anyhow!("basics=W/U/B/R/G")),
                }
            }
            "suggest" => match self.current.as_ref().map(|d| deck::local_build(d, 0)) {
                Some(b) => self.edit_deck(cx, |work| {
                    work.main = b.main;
                    work.basics = b.basics;
                }),
                None => Err(anyhow::anyhow!("no draft")),
            },
            "hand" => {
                if let Some(d) = &self.current {
                    self.hand = opening(d);
                }
                Ok(())
            }
            "collapse" => {
                self.collapsed = !self.collapsed;
                Ok(())
            }
            "scroll" => {
                self.scroll.set_offset(point(px(0.), px(-arg.parse::<f32>().unwrap_or(0.))));
                Ok(())
            }
            _ => Err(anyhow::anyhow!("unknown command")),
        };
        if let Err(e) = result {
            eprintln!("screenshot: limited:step={command}: {e:#}");
        }
        cx.notify();
    }
}
