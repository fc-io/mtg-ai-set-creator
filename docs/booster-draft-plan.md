# Plan: draft your set against seven LLM opponents

**Proposed, not implemented.** Choose a [print run from the open set](print-runs.md)
and draft its cards against seven independent LLM opponents. Build your
deck as you draft, then compare all eight finished decks. Did the
red-green payoff make someone's deck or stay in the sideboard? Keep those
decisions to build a [pick order for the next draft](#5-pick-history-and-pick-order).

Run the table inside Card Set Creator. No lobby, image hosting or public
set upload. The [Draftmancer plan](draftmancer-plan.md) is for drafting
online with friends. Here, each opponent needs a private view of the
draft and must be able to evaluate original cards from their text.

## First version

### 1. Start from the set's print runs

**Simulate Draft** on a print run opens a tab with that run selected.
The selected runs supply **every draftable copy**. A booster file is
optional: it can supply a recipe, never a second pool of cards.

- **One mixed run:** use it for all applicable slots. For a cube, offer
  a seeded shuffle of its eligible copies and deal equal packs without
  rarity slots. No need to create a booster file or print a PDF first.
- **Separate sheets:** choose a booster recipe that uses this run to
  fill in the other sources, or assign runs to slots in the draft tab.
  Show the names and copy counts before starting. For example, the
  sample set's **Draft night** uses the rare sheet, uncommon sheet,
  common sheets A and B, and basic lands. Ignore unrelated runs.
- **Make 24 packs in memory.** For slotted packs, reuse the app's
  [collation](print-runs.md#collation), including sheet order, rarity
  mix, foils, land slots and duplicate handling. Read each run once,
  even if several slots use it. Use its saved copies, including hand
  edits, or preview what Generate would make if it has no saved print.
  Exclude tokens and print extras (`+land`, `+proxy`), not land slots.
  Two faces are one pick. Deal without replacement across all rounds.
- **Check before calling an LLM.** Show eight seats × three packs,
  cards per pack, leftovers, seed, model and expected calls. Flag stale
  runs and missing cards. If short, name the affected slot and count,
  e.g. “24 rare slots need 24 copies; the selected run has 20.” Offer
  to change sources or open the run. Never top up from the whole set,
  resize a run automatically or reuse a copy.
- **Same deal or reshuffle.** Save the run hashes, recipe, seed, actual
  packs, card text and keywords with the local draft. A new seed deals
  again from the same supply. A resumed draft keeps its original packs
  even if the set changes. Never write back to the runs or booster files.
  Make clear that edits to individual packs in a booster file aren't
  edits to the underlying print runs.

### 2. Draft at your own pace

- Header: **Pack 1 of 3 · Pick 4 of 15 · Passing left**, with eight seat
  indicators showing who is ready, not what they picked. No timer.
- Center: a grid of the app's rendered cards. Inspect either face,
  select a card, then click **Pick** or press Enter.
- **Build while drafting.** Below the pack, keep the main deck and
  sideboard open. Pick into either, then drag cards between them at any
  time. Sort by mana value, color or type. Show a live mana curve,
  creature count and color requirements for the main deck only. Moving
  a card never changes a pick or passes the pack. Autosave the layout
  and card assignments across picks, rounds and restarts.
- Everyone takes one card. Once all eight picks are locked, pass the
  remaining packs **left, right, left** across the three rounds. Take
  the last card automatically. Never reveal another seat's pool or give
  the user hints from hidden picks.
- **Watch this card** bookmarks a copy you're considering passing. If it
  comes back, highlight it. Otherwise keep its fate secret until review.
- Autosave locally outside set sync. Pause, quit and resume at the same
  pick, retaining locked choices. Offer **Discard draft** separately.

### 3. Make the opponents worth drafting against

Start with one model and seven private histories. Give the bots different
preferences, not assigned colors: one prioritizes cheap threats, another
values synergy, another stays open for strong late cards. All can pivot
when a color dries up. Each aims for a playable deck, weighing power,
removal, curve, fixing, synergy and signals from cards it has seen.

- Give a seat only its current pack, own pool, prior observations, style
  and round information. Include costs, types, stats, all faces' rules
  and relevant [custom keywords](keywords.md). Keep designer notes and
  intended [archetype tags](set-format.md) out of the prompt: the point
  is to see whether the bots discover the decks without being told.
- Reuse the app's [AI setup](agent.md), not the editing chat. Show what
  text goes to the provider before the user opts in. Use isolated,
  tool-free requests without project access. Treat card text as data.
  Accept only a current pack copy ID and a short public explanation
  for review. The app validates every pick and owns all state changes.
- Start bots while the user reads, with bounded parallelism. A 15-card
  draft needs up to **294 pick requests** (7 seats × 3 packs × 14
  decisions) plus **7 deck builds** after the draft, up to 301 requests
  before retries. Show usage and reserve the deck calls in the budget.
  Don't run extra calls for forced picks, sorting or replay.
- If a reply is invalid, times out or hits the limit, offer **Retry**
  within budget or **Finish with local bots**. Use a simple color-fit
  and curve heuristic for the latter. Label fallback picks in review;
  never silently substitute them for LLM decisions.

### 4. Finish all eight decks and reveal the table

- **Your deck.** After the last pick the same builder expands into the
  pack area. Keep your work; no need to sort again. Suggest a land split
  from colored costs, let you adjust it and flag missing mana sources.
  Save multiple builds from the same pool, choose one for comparison
  and reopen it later from Draft History.
- **Seven LLM decks.** While you build, each opponent gets only its own
  final pool and strategy. Ask it to choose a main deck by copy ID, add
  basic lands by type and count, and briefly explain the game plan and
  hardest cut. Put unselected picks in its sideboard. Keep lists hidden
  until you choose **Reveal table**. A failed build never blocks your
  editor: retry that seat only or leave it marked incomplete.
- **Same rules for everyone.** Aim for 40 cards, allow more. A finished
  deck needs at least 40. Use only that seat's picks plus unlimited
  Plains, Islands, Swamps, Mountains and Forests. Each drafted copy must
  appear exactly once across main deck and sideboard. Allow all drafted
  duplicates. Validate locally; reject invented cards, double-counted
  copies and another seat's picks. Keep unfinished builds editable.
- **Reveal table** shows all eight decks and sideboards. Compare two
  decks side by side by curve, colors, mana sources and creature count.
  Copy any counted decklist with its sideboard for external play. Save
  the builds with the draft so review doesn't need new model calls.
  Step through any seat's picks with the pack as it looked then and the
  bot's brief explanation. Replay recorded decisions rather than asking
  a model to recreate them. A fresh draft from the same packs can differ.
- **Follow a card** traces each watched copy through the seats, e.g.
  “You passed it at pick 3. It came back at pick 11. Seat 6 took it at
  pick 14.” Link to the current card in the editor for manual revision.
- Compare the table with the set's intended archetypes. Show how many
  copies appeared, when they were picked and which seats collected their
  support cards. Distinguish forced picks. One draft offers leads for
  playtesting, not win rates or a verdict on balance.

### 5. Pick history and pick order

**Print runs decide what's in the packs. Pick order shows what people
and bots prefer to take.** Keep the two independent. Don't bring back
the [old `pickorder.toml`](pickorder.md) or reorder the print sheets.

- **Keep every decision.** Store a versioned log per draft under
  `<set>/.mtg/drafts/`, local to the set and outside GitHub sync. At each
  locked pick, record the seat, pack ID, round, pick number, copies on
  offer, chosen copy and source (you, model and version, local bot or
  forced pick). Use the draft, seat, round and pick as a unique key so
  a retry or resume never counts twice. Keep completed drafts after the
  tab closes. Replay, exclude or delete a draft from **Draft History**.
- **Generate Pick Order** from completed drafts of this set. Offer **You**,
  **LLMs** (filter by model) and **Both**. Give the two groups equal
  weight in the combined view so seven bots don't drown out one person.
  Show each group's sample size. Keep forced and fallback picks in the
  replay but out of the preference scores.
- **Rank choices, not copy counts.** Start with how often a card beats
  the alternatives actually offered. For example, taking A over B and C
  records A over B and A over C, but says nothing about B versus C.
  Split one vote across the distinct alternatives so a large pack gets
  no extra weight. Skip decisions with no distinct alternative. Rank by
  weighted wins divided by weighted comparisons within each group, then
  average the available group scores. Show average pick number, times
  offered, picks and passes alongside the score. Mark sparse data as
  provisional and leave cards with no comparisons unranked, not last.
- **Compare picks with final decks.** Show how often a drafted copy made
  the main deck, e.g. “Drafted 8 times, made the main deck twice.” Count
  only the selected final build per seat, never incomplete builds or
  added basics. Keep this separate from pick order: a frequent early
  pick that gets cut is worth investigating.
- **Keep versions separate.** Match a card by its set file identity and
  gameplay revision, not artwork or collector number. A new mana cost,
  rules change or changed keyword starts a fresh row; older results stay
  available for comparison. Let the designer filter by draft or format.
- **Use next time.** Save a named ranking with its source drafts and
  filters. At setup, optionally show it as a guide for the current pack
  or let bots use it as a tiebreaker. Freeze that version for the whole
  draft. Bots see only scores for cards in their pack. Keep blind drafts
  available and exclude ranking-assisted picks from new rankings by
  default so yesterday's opinions don't reinforce themselves.

## Build order and checks

1. **Verify the supply.** Use `card::print_run::content::read_runs` and
   `card::print_run::collate::collate` with an in-memory recipe. Rebuild
   [Draft night](../examples/sample-set/boosters/draft-night.toml) from
   its five runs and seed, ignoring the saved packs. Compare all 24 packs
   with the fixture. Test a single mixed run with no booster file, a
   shared run feeding two slots, a shortage and an excluded card. Check
   that drafted copies plus leftovers equal eligible input copies.
2. **Test the table.** In `card::draft`, test passing, private seat views
   and replay without GPUI or a network. With scripted picks the sample
   gives 24 × 15 = 360 physical copies, 45 per seat. Verify the opening
   pack comes back at pick 9, and test 14-card packs and extras.
3. **One live round.** In `app`, connect the tab and seven isolated bot
   requests. Verify a bot can read an original mechanic, no seat can see
   another's choices, and a late or duplicate reply can't pick twice.
   Measure wait time after the user's pick and calls per pack before
   expanding to three rounds. Use fake replies in automated tests.
4. **Complete the loop.** Build during pack one, interrupt and resume,
   then verify the same main deck and sideboard survive the final pick.
   Test seven valid bot decks, an invented copy, a short deck and a
   failed seat retry. Reopen all eight decks offline, copy a list and
   trace a watched card after editing the original. Verify that only
   local draft state changed, never the source cards or print runs.
5. **Use history in a second draft.** For the sample, expect 360 logged
   picks, including 24 forced last cards. Restart the app, regenerate
   the same ranking and inspect a pick behind a score. Test ties, sparse
   data, repeated copies, model filters and a revised card. Start another
   draft with the same seed and the ranking enabled: identical opening
   packs, no change to the saved ranking and no live picks leaking in.

**Later:** mix models by seat, branch from a past pick, or run repeated
all-bot drafts with an explicit budget. Keep live multiplayer and playing
out games separate from this simulator.
