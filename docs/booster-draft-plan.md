# Booster draft simulator

Open **View ▸ Drafts** or the **Drafts** row in the project tree. Use
**New draft**, or **Simulate Draft** from a print run or booster file.
Try the sample set's **draft-night** recipe first. You draft against seven
opponents. The app builds decks and tracks choices; it doesn't play matches.

## Start from print runs

- **Booster recipe:** deal 24 packs from the [print runs](print-runs.md)
  assigned to the recipe's slots, using the existing collation and seed.
  The recipe is not a second pool. Edits to a run's generated copies count;
  edits to individual packs in a saved booster batch don't. Print extras
  and tokens aren't picks. A land in a regular slot is a pick.
- **Single print run:** shuffle its eligible copies and deal equal-sized
  packs as a cube. Select the pack size. No separate booster file needed.
- Check the sources, number of copies left over and seed. **Reshuffle**
  changes the deal. Fix a short or stale run before starting. The simulator
  doesn't modify or replenish the runs. The same card can appear several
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
and a separate review of how well the drafting strategy worked. At 15
cards per pack this is **315 pick requests plus 7 builds** before retries
or rebuilds. Up to three requests run at once. Provider charges, usage
limits and CLI version requirements apply.

**Pause bots** stops pending work. If a timeout or invalid answer stops
play, resume to retry missing decisions, or explicitly switch to local bots.
Completed picks retain their original source. Opening a saved LLM draft
never starts paid requests by itself.

## Draft and build

In **Draft table**, select a card to inspect it, watch it or pick it into
your main deck or sideboard. The eight seats pass left, right, then left
in the three rounds. The next pack arrives once everyone locks a pick.
The last card still needs a human pick. Watch for a marked copy coming back.

Cards and their rules follow the [set's language](languages.md). New drafts
save each face's translations for replay. For older drafts without them,
the app shows a current translation only if the card still matches the
saved copy. It never rewrites those picks. Card lists respect **Show Card
Names in English**. Copied decks, copied pick orders and bot inputs use
English names.

Build as you draft: use the arrows or drag cards between piles. Adjust
ordinary basic lands, try **Suggest lands**, and **Draw seven** for a sample
hand. When drafting ends, keep editing the same deck while the opponents
build. A saved build needs at least 40 cards. There is no four-copy limit;
every card except additional ordinary basics must belong to that seat.
**Save build** records another version, preserving earlier builds.

## Results and replay

- **Reveal table** unlocks the other seats. Compare two decks and their
  sideboards, copy a list, revisit builds or ask for a new bot build.
  Each bot build keeps its assessment and strategy review. They describe
  what the seat drafted, not a match result or a measured win rate.
- In **Replay**, choose a seat, round and pick. See the original pack,
  selected card, source, explanation and strategy before and after the
  pick. Follow a physical copy to its destination. Replay uses saved
  decisions, not fresh model calls.
- **History** resumes a draft, reopens a finished table or starts another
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

Copy the order or choose a human, LLM or combined guide in **New draft**.
The draft keeps that order; bots see only ranks for the current pack.
Guided drafts, unfinished drafts and drafts excluded in History don't
contribute to the next ranking. This is separate from the [old print list](pickorder.md).

## What the set repository stores

Each draft autosaves as versioned JSON in `drafts/<id>.json` in the set,
**not** in the private `.mtg/` cache. The normal history and GitHub sync
rules apply. Anyone who can read the set repository can inspect the log,
including unopened packs, even when the UI hides them. Avoid editing the
same draft from two machines at once.

The file contains the deal, run hashes, frozen card data, keyword text,
seed, guide, watched copies, each seat's offers, picks and decision source,
public explanations, strategy updates, current working deck and saved
builds with their assessments. It doesn't embed image files, provider
credentials, raw CLI responses or private model reasoning. The app checks
pack rotation, copy ownership and build legality when reopening a draft.
