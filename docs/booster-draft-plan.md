# Draft Simulator

Open **View ▸ Draft Simulator** or select **Draft Simulator** in the project
tree. It opens a separate window for the set. Open it again to bring that
window forward, or use **Simulate Draft** from a print run or booster file
to go straight to setup. The simulator remembers its window size and
position. Close it to pause and pick up from **Home** later. Closing the
last editor for this set also closes its simulator.

## Choose a format

You and seven opponents each build a Limited deck. The simulator compares
decks; it doesn't play matches. Try the sample set's **draft-night** recipe.

- **Booster draft:** three packs per seat. Pick a card, then pass the
  remaining pack left, right, then left across the three rounds.
- **Sealed:** each seat opens six boosters from an independently shuffled
  copy of the selected runs. A source with six packs is enough for all
  eight seats. Open the full pool straight in the deck builder. Saved
  Sealed decks inform future Arena offers without creating artificial picks.
- **Arena:** choose one of three distinct cards 45 times. Each seat gets
  its own offers. Nothing passes between seats. Cards can appear again on
  later picks. Use **Human**, **LLM** or **Human + LLM** to select the
  history that weights the offers, not a guide to show to the bots.

### How Arena weights offers

Choose **Uniform** or a history strength from 25% to 100%. The default,
100%, uses the full adjustment below; 50% halves the adjustment from equal
odds. **Why these offers?** shows each card’s relative weight, pick rate,
and main-deck rates for drafted and Sealed copies when available. Counts
are raw totals, not the group-balanced score. The offer snapshots include
those figures so later drafts don’t change the explanation. Older saves
without this evidence still replay their original offers.

Each distinct eligible card starts equally likely, regardless of print
frequency. Arena uses two kinds of history for the same gameplay revision:

- **Booster and Arena:** the same choices and passes that determine the
  [pick order](#pick-history-and-pick-order).
- **Sealed:** the latest saved build for each seat. Arena compares the
  fraction of a card's copies in the main deck with the fraction of the
  whole pool that made the deck. For example, playing one of two copies
  is above average if the player used only a quarter of the pool. Each
  card counts once per pool. Added basics, unfinished edits and builds
  that use the entire pool or none of it don't count.

For a card's inclusion rate `x` and the pool's rate `r`, add `x × (1 − r)`
to its wins and `(1 − x) × r` to its losses. This keeps average inclusion
neutral. Combine these with picks within each group, then average the human
and LLM scores equally if both contribute. Local bot decisions never affect
these offers. Exclude an event on **Home** to leave it out of future deals.

The weight is `1 + (score − 0.5) × n / (n + 12)`. Here `n` counts meaningful
offers and eligible Sealed pools for the card, using the smaller sample
when both groups contribute. At 12 observations the effect is half strength.
Weights stay between 0.5 and 1.5, so low-ranked cards still appear.

Sample three times in proportion to the remaining weights, removing each
choice until the next trio. Freeze every offer up front. Resuming, replaying
or choosing **Same offers** keeps those trios even if the rankings change.
A new Arena uses a fresh seed and the latest eligible history. Completed
Arena decisions can inform future rankings.

## Start from print runs

- **Booster recipe:** for Booster draft, deal 24 packs from the [print runs](print-runs.md)
  assigned to the recipe's slots, using the existing collation and seed.
  The recipe is not a second pool. Edits to a run's generated copies count;
  edits to individual packs in a saved booster batch don't. Print extras
  and tokens aren't picks. A land in a regular slot is a pick.
- **Single print run:** shuffle its eligible copies and deal equal-sized
  packs as a cube. Select the pack size. No separate booster file needed.
- Check the sources, number of copies left over and seed. **Reshuffle**
  changes the deal. Fix a short or stale run before starting. The simulator
  never modifies the runs. The same card can appear several
  times, but a physical copy is dealt only once. Faces share a copy ID.
  The simulator tracks card identities, not individual foil or art variants.

## Opponents and costs

**Local bots** use rules for colors, curve and deck fit without a provider.
**LLMs** use the configured Codex or Claude CLI and one model for seven
independent seats. Each seat has a different preference, not assigned
colors. On each pick it gets its own visible cards, pool, relevant keyword
text and latest strategy. No editing chat or other players' pools are
included. Inspect the instructions in **Help ▸ AI Prompts**.

Starting an LLM draft sends that text to your provider. Each pick,
**including the forced last card**, asks for a brief explanation and a
fresh assessment of the plan. Each build asks for the list, deck assessment
and a separate review of how well the drafting strategy worked. Booster with 15-card packs and Arena each use **315 pick requests plus
7 builds**. Sealed uses **7 builds only**, before retries or rebuilds. Up to three requests run at once. Provider charges, usage
limits and CLI version requirements apply.

**Pause bots** stops pending work. If a timeout or invalid answer stops
play, resume to retry missing decisions, or explicitly switch to local bots.
Completed picks retain their original source. Opening a saved LLM draft
never starts paid requests by itself.

## Draft and build

Hover for a larger preview on wide windows. Pin the selected or hovered
card with P, then pin a second card for side-by-side comparison. Pinning a
third replaces the oldest pin. Escape or making a pick clears the pins.
Double-click an offer to pick it directly into the main deck. Click a card to keep it in
view. Choose **Edit card** to open its current file in the editor without
changing the frozen deal. Press Enter to pick the selected card for your
main deck, Shift+Enter for the sideboard, Escape to clear the selection
and D to hide or show the deck during picks. In Arena, 1–3 selects a card
without committing the pick. In Booster, watch a copy to spot it on its
way back. The next offer arrives once all seats lock their picks. The
last card in each booster still needs a human pick.

Cards and their rules follow the [set's language](languages.md). New drafts
save each face's translations for replay. For older drafts without them,
the app shows a current translation only if the card still matches the
saved copy. It never rewrites those picks. Card lists respect **Show Card
Names in English**. Copied decks, copied pick orders and bot inputs use
English names.

Build as you draft: double-click or drag between the main deck and sideboard.
The stacks group drafted cards by mana value. The live chart counts lands
separately and counts multicolor spells once in each of their colors.
Above 40 cards the builder suggests optional cuts based on color fit, curve,
creature count and a starting point of 23 spells and 17 lands. Click a cut
to move that copy to the sideboard or remove one added basic. Adjust
ordinary basic lands, try **Suggest lands**, and **Draw seven** for a sample
hand of up to seven rendered cards. When drafting ends, keep editing the same deck while the opponents
build. Filter the sideboard by color or lands. **Suggest deck** fills an
empty deck using local scoring, without sending a model request. A saved build needs at least 40 cards. There is no four-copy limit;
every card except additional ordinary basics must belong to that seat.
**Save build** records another version, preserving earlier builds.

## Results and replay

- **Reveal table** unlocks the other seats. Compare two decks and their
  sideboards, copy a list, revisit builds or ask for a new bot build.
  Each bot build keeps its assessment and strategy review. They describe
  what the seat drafted, not a match result or a measured win rate.
- Select a player to review early cuts, color changes and strategy signals.
  Click a pick label to open the exact offer and copy. Early picks are the
  first three choices per Booster pack or first five Arena offers. Color
  shifts estimate the leading colors over the last six nonforced choices;
  strategy cues come from local priorities or words in the bot’s saved plan.
  A possible missed signal is a color or archetype passed in the latter
  half of at least two different packs in a round that made other seats’
  decks. These are review prompts, not proof another pick was better.
- In **Replay**, choose a seat, round and pick. See the original pack,
  selected card, source, explanation and strategy before and after the
  pick. Follow a physical copy to its destination. Replay uses saved
  decisions, not fresh model calls.
- **Home** resumes a draft, reopens a finished table or starts another
  draft with the same packs. A new playthrough can produce different picks.

## Pick history and pick order

**Pick order** separates Human, LLM and Local bot decisions. The combined
view averages human and LLM scores equally where both have data. Local
fallback picks are not labeled as LLM picks. Historical human picks are
from seat one across the set's drafts, not restricted to the current user.

Taking A over B and C gives A one win and B and C half a loss each. It
says nothing about B versus C. Rank by wins divided by wins plus losses.
Ignore forced choices and duplicate alternatives. Gameplay revisions
are scored separately. A small sample gets an asterisk. **Set analytics**
shows the leading colors of built decks and cards frequently cut. Main-deck
counts use the latest saved build per seat, not every attempted build.
Click a card to open its current file.

Copy the order or choose a human, LLM or combined guide in **New event**.
The draft keeps that order; bots see only ranks for the current pack.
Guided drafts, unfinished drafts and drafts excluded on Home don't
contribute to the next ranking. This is separate from the [old print list](pickorder.md).

## Balance checks

**Set analytics** compares the largest human and LLM pick-score gaps for
matching revisions. It also compares scores for the same card stem across
revisions, ordered by when each last appeared in a choice. Both panels show
up to 12 comparisons, favoring larger samples. Balance watch needs 20 offers,
5 drafted copies with saved builds and no provisional group. It flags scores
of at least 70% with inclusion of at least 75%, or at most 30% with inclusion
of at most 25%. Check the packs and decks before drawing conclusions.

In **New event → Booster draft**, use **Balance test** to run 5, 10 or 25
tables with eight local bots. Each uses the selected source and a consecutive
seed starting with the preview. The report shows deck colors, inclusion and
pick counts. Cancel or leave setup to discard the test. Nothing is written
to draft history, used for Arena or sent to an AI provider.

## What the set repository stores

Each draft autosaves as versioned JSON in `drafts/<id>.json` in the set,
**not** in the private `.mtg/` cache. The normal history and GitHub sync
rules apply. Anyone who can read the set repository can inspect the log,
including unopened packs, even when the UI hides them. Avoid editing the
same draft from two machines at once.

The file contains the format, deal, run hashes, frozen card data, keyword text,
seed, guide, watched copies, each seat's offers, picks and decision source,
public explanations, strategy updates, current working deck and saved
builds with their assessments. It doesn't embed image files, provider
credentials, raw CLI responses or private model reasoning. The app checks
pack rotation, copy ownership and build legality when reopening a draft.
