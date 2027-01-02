# Play Mode

Play Mode is where you play your sets. **Limited** is for one set's cards:
draft it in a Booster draft against seven bots, or build alone from a
Sealed or Arena event, and play the decks on a paper-style table.
**Constructed** builds decks from the cards of several sets.

**Play Mode is experimental.** It is for testing your sets, not for
competitive play, and it has no network support for playing against
others: an opponent is a bot or a person at the same keyboard
([Games](#games)).

## Opening Play Mode

- The **Play Mode** menu, between GitHub and Window in the menu bar (on
  Windows and Linux, the one in the window's title bar; Alt+M opens it):
  **Limited** and **Constructed**.
- **Play Limited** in a set's project tree (under `set.toml`) opens that
  set's Draft Lobby; its right-click menu has **Limited** and
  **Constructed**.
- The command palette: **App: Play Mode – Limited** and **App: Play Mode –
  Constructed**.

Each opens Play Mode in that mode, or switches it there, with its tabs as
you left them. From a set's editor, Limited opens that set's [Draft
Lobby](#the-draft-lobby), and adds the set to Limited if it isn't there; a
draft already open keeps its tab.

Play Mode is a window of its own, one for the app, with or without a set
open in an editor. Opening it again brings it forward. It stays open
while editor windows switch sets or close, until you close it or quit
(`⌘W` on Mac or `Ctrl+W` on Windows and Linux closes the whole Play Mode
window in either mode). To close just a tab, click its ×. Everything saves
as it goes: your tabs come back, and the window remembers its size and position.
**Simulate Draft** on a booster file's tab goes straight to the Draft
Lobby, on a Booster draft with that booster file; on a print run's tab,
with the set's own source.

## Limited and Constructed

Play Mode has two modes, **Limited** and **Constructed**. Each is a window
like the set editor's: a project tree
with a search, tabs and split panes, a status bar and the same keys. Its
name at the left of the title bar, **Limited ▾** or **Constructed ▾**, is a
menu that leads to the other.

If Constructed couldn't save edits to a deck when Play Mode last closed, it
kept them, and says where. In Limited the status bar says so, with **Open
Constructed**, until you have been there.

## Limited

The tree lists the sets you have **added to Limited**, a folder each. In a
set's folder:

- **Pick order** and **Set analytics**: how its cards have done
  ([pick order](#pick-history-and-pick-order), [balance](#balance-checks));
- **Events**: its drafts, Sealed pools and Arena events, latest first, each
  with its date and how far it is ("22/45", "build", "done"). Point at one
  for its boosters, bots and seed. Your saved builds are rows under it. The
  **+** opens the Draft Lobby;
- **Closed**, once you have closed an event;
- **Active Games**: its games that aren't finished;
- **Draft Lobby**, where [events start](#the-draft-lobby), and **Game
  Lobby**, where [games do](#games).

A click opens a row in a tab, or shows the tab it has. The **Limited** menu
has the same places for the set of the open tab, and what can be done with
the open event. The search finds sets, events by format, boosters and date,
and named games; **Go to File…** (`⌘P`) finds them in folded sets too. Tabs,
splits, open folders and widths come back the next time.

**An event** is one tab with four views: **Draft** (the pack, then your
pool), **Deck**, **Results** and **Replay**. It opens where you are in it.
Results and Replay are off until there is something to see. **Commands**
beside it (`⌘⇧K`) has the card under the pointer, what you can do now, and
the deck's curve and colors; in a narrow pane it is hidden until you ask for
it. A draft goes on while its tab is open, also behind another tab: the bots
make this round's picks, then wait for you. Closing the tab stops them, and
opening the event again goes on; LLM bots wait for **Resume Bots** then.

Right-click an event for **Open**, **Same Packs** (or **Same Offers**),
**Close Event** or **Reopen Event**, and **Exclude from Rankings**; the same
is in Commands and in the Limited menu.

- An unfinished event (picks left, or your build not saved) can be
  **closed**: its bots stop at once, and it moves to **Closed**, out of the
  pick order, Arena's history, analytics and the games' decks until you
  **reopen** it, as it was. A finished one can't be closed; exclude it from
  the rankings instead.
- One whose file can't be read is listed in red, with why on hover. The
  others are listed as usual.

### The agent in Limited

The agent panel on the right helps with the open event: ask **which card to
take** from the pack in front of you and why, what your deck lacks, how the set
drafts, or why an event can't start. Ask it to change your deck and it does:
move cards, sort, suggest a deck, add lands, with Undo under the answer and `⌘Z`
in the deck. It never picks for you, and it can't see the other seats'
cards or packs you haven't opened. More in [agent.md](agent.md#limited).

### Choosing sets

- **Limited ▸ Add Set…** (or the button at the top of the tree) lists the
  sets Play Mode knows, those open in an editor first, and **Choose a Set
  Folder…**. Opening Limited from a set's editor, and **Simulate Draft**, add
  that set by themselves. The first time Limited opens, it adds every set it
  knows that has drafts or games already.
- **Remove from Limited** in a set's right-click menu takes it out of the
  tree. Its drafts and games stay in the set, and are there again when you
  add it back.
- With no set added there are three buttons: **Add Set…**, and **Open a
  Set…** and **Add Magic Set…**, which go to an editor window.
- The list is this computer's own, in the Play library's `sets.toml`
  ([storage](#where-things-are-saved)): nobody you share a set with sees it.

**Constructed** draws from several sets instead: each collection you make
picks its own ([Constructed](#constructed)).

A set whose folder is gone (moved, renamed, deleted) is grayed out and
marked missing; point at it for where it was. Its tabs say what to do, with
**Open a Set…**, and come back with the folder. Its cards are left out of
collections, and decks naming them show hints rather than errors.

## The Draft Lobby

One page to start an event, or go on with one, in the set whose folder it
is in. Its tab becomes the event it starts. Top to bottom:

- the **format**: Booster draft, Sealed or Arena
  ([choose a format](#choose-a-format)). Another one keeps the boosters and
  the opponents you picked;
- **Boosters** or **Cards per pack**, only when there is a choice, and the
  deal, with its seed and **Reshuffle**
  ([where the packs come from](#where-the-packs-come-from)). After **Same
  Packs** or **Same Offers** on an event it is that event's, and **New
  packs** or **New offers** deals others;
- for a Booster draft the [opponents](#opponents-and-costs) and the
  [pick order](#pick-history-and-pick-order), for Arena
  [what weights the offers](#how-arena-weights-offers);
- **Start**, with what LLM bots send right above it, or
  [why it can't start](#when-a-draft-cant-start);
- **Go on with**: the set's unfinished events, latest first, each with
  **Resume** or **Build deck**. An event is finished once you save a
  build; those and the closed ones are in the tree.

## Choose a format

In a Booster draft you and seven opponents each build a Limited deck; in
Sealed and Arena you build yours alone, with no opponents. Play the decks
in a [game](#games). Try the sample set's **draft-night** booster
file.

- **Booster draft:** three packs per seat. Pick a card, then pass the
  remaining pack left, right, then left across the three rounds.
- **Sealed:** open six boosters from a freshly shuffled copy of the
  selected runs, straight into the deck builder. Saved Sealed decks inform
  future Arena offers without creating artificial picks.
- **Arena:** choose one of three distinct cards 45 times. Nothing passes;
  cards can appear again on later picks. Use **Human** (the default) or
  **LLM** under **History** to select the history that weights the offers.

Sealed and Arena events deal only your seat: there are no bots to pick or
build, no table to reveal and nothing sent to a provider. Events saved
before this dealt eight seats; they still open as dealt, with their bots,
and **Same Packs** (or **Same Offers**) on one deals your seat's packs
alone.

### How Arena weights offers

Under **Strength**, choose **Uniform** or 25% to 100%. The default,
100%, uses the full adjustment below; 50% halves the adjustment from equal
odds. **Why these offers?** shows each card’s relative weight, pick rate,
and main-deck rates for drafted and Sealed copies when available. Counts
are raw totals, not the group-balanced score. The offer snapshots include
those figures so later drafts don’t change the explanation. Older saves
without this evidence still replay their original offers.

Each distinct eligible card starts equally likely, regardless of print
frequency. Arena uses two kinds of history for the same gameplay revision:

- **Booster and Arena:** choices and passes from completed events without
  a guide. Unlike the [pick order](#pick-history-and-pick-order), Arena
  weights don't use unfinished or guided events.
- **Sealed:** the latest saved build for each seat. Arena compares the
  fraction of a card's copies in the main deck with the fraction of the
  whole pool that made the deck. For example, playing one of two copies
  is above average if the player used only a quarter of the pool. Each
  card counts once per pool. Added basics, unfinished edits and builds
  that use the entire pool or none of it don't count.

For a card's inclusion rate `x` and the pool's rate `r`, add `x × (1 − r)`
to its wins and `(1 − x) × r` to its losses. This keeps average inclusion
neutral. Combine these with picks within each group. The combined history
is people's alone: offers are weighted, not ordered, so there are no ties
for LLM picks to break (see [pick order](#pick-history-and-pick-order)).
Choose **LLM** to weight offers by LLM picks instead. Non-LLM bot decisions
never affect these offers. **Exclude from Rankings** on an event leaves it out of future deals.

The weight is `1 + (score − 0.5) × n / (n + 12)`. Here `n` counts meaningful
offers and eligible Sealed pools for the card, using the smaller sample
when both groups contribute. At 12 observations the effect is half strength.
Weights stay between 0.5 and 1.5, so low-ranked cards still appear.

Sample three times in proportion to the remaining weights, removing each
choice until the next trio. Freeze every offer up front. Resuming, replaying
or choosing **Same Offers** keeps those trios even if the rankings change.
A new Arena uses a fresh seed and the latest eligible history. Completed
Arena decisions can inform future rankings.

## Where the packs come from

The set decides; there is nothing to keep track of:

- **One booster file** (`boosters/*.toml`): every event uses it. The lobby
  shows its name and the [print runs](print-runs.md) it draws from. It
  deals 24 packs from the runs assigned to its slots, using their
  collation and its seed. The booster file is not a second pool. Edits to
  a run's generated copies count; edits to individual packs in a saved
  booster batch don't. Print extras and tokens aren't picks. A land in a
  regular slot is a pick.
- **Several booster files:** pick one under **Boosters**.
- **No booster file:** all the set's print runs, shuffled together as one
  pile (its basic-land runs left out), dealt in packs of the size you pick
  under **Cards per pack**. A booster file gives proper rarity slots:
  make one with **Print ▸ New Boosters…**.
- **No print runs at all:** nothing can be dealt yet; the lobby leads
  to **New Boosters…**, which makes them too.

Check the deal's packs, copies left over and seed. **Reshuffle** changes
the deal. A short or stale run has to be put right before starting
([below](#when-a-draft-cant-start)). Play Mode never modifies the runs
itself. The same card can appear several times, but a physical
copy is dealt only once. Faces share a copy ID. A draft tracks card
identities, not individual foil or art variants. Drafts dealt from a
single print run before this still open, replay and offer **Same Packs**.

## When a draft can't start

A Booster draft, Sealed or Arena that can't be dealt says why in the Draft
Lobby, above a grayed-out Start: every reason, most important first, each
with its numbers, what to do and a button that goes there in the set's
editor window (opened if there is none). Reasons put right in the same
place share one button, and print runs and booster files go by their file
names, as in the file tree. The page follows the set, so once
it is put right, Start is there.

Packs are made from the **copies on the set's print runs**, not from its
list of cards. A Booster draft opens 24 packs (3 for each of 8 players),
Sealed 6. With 10 commons in a pack, a draft needs 240 copies of commons,
which can be 20 different commons printed 12 times each: too few copies
rarely means that you must design more cards.

| What is in the way | What to do | Button |
| --- | --- | --- |
| The set's folder is gone | Put it back, or open the set from where it is | **Open a Set…** |
| The set's settings don't read | Put right the line it names | **Open the Set's Settings** |
| No cards, only tokens, or none that read | Make some; ✦ Fill skeleton gaps can design the first | **Open the Set** |
| No boosters or print runs | Make a booster file | **New Boosters…** |
| A booster file or print run is gone, or doesn't read | Choose another, or put right the line it names; Open goes to that line | **Open …**, **New Boosters…** |
| A print run is out of date | Click Regenerate in it | **Open …** |
| Cards on a print run are gone, don't read, share a name, or are behind a link not allowed | As it says | **Open …**, **Open the Card**, **Open the Set** |
| A pack has more than 100 cards | Put fewer in it | **Open …** |
| Too few copies of a rarity, or no print run for it | Size the print runs; if theirs have no such card, choose another run under Sources | **Size the Print Runs for 24 Boosters**, **Open …** |
| The set has no card of that rarity | Make some first | **Open the Set** |
| No booster file, and too few copies for the pack size | Make a booster file, or play smaller packs | **New Boosters…** |
| Fewer than three different cards (Arena) | Make more cards | **Open the Set** |

**What you can play now** offers, under the reasons, what the set can deal
as it is: the same event in smaller packs, with other boosters or from all
the print runs, another format, or a game with random decks. Nothing is
changed until you click one. With nothing to offer, it says so. There is no draft for fewer than eight
players: bots take the seats, and **Non-LLM bots** need no AI.

These don't stop a draft: missing art, no git (the draft then follows the
set as it is now), another app or window with the set open, no GitHub, and
other drafts not finished. A Magic set being added is listed once it is
whole.

A game says why the same way, above **Start game**: no cards for a random
deck, no decks in the Play library, a deck with no cards in its main deck
or cards its sets don't have, or an LLM bot with no AI. **Play this deck**
in the deck builder waits for a saved build of at least 40 cards.

## Opponents and costs

A Booster draft has opponents: choose who drafts against you.

- **LLM bots**, the default when Codex or Claude is set up ([Set Up
  AI](agent.md)): seven independent seats played by one model. Pick it in
  the menu beside **LLM bots**, from the same list the agent panel's model
  menu shows; it starts on the agent's default model, at your usual
  reasoning effort. The draft keeps that model to its end, whatever the
  default is meanwhile. Beside it are the
  [thinking level and speed](#thinking-level-and-speed).
- **Non-LLM bots** score cards by colors, curve and deck fit, offline and
  free, and explain each pick. They're the only choice until an AI is set
  up; the lobby then says so and links to **Set Up AI…**, a tab of
  Limited's.

### Thinking level and speed

Two menus beside the bots' model set how every request of the draft is
asked, picks and builds alike. Each lists only what the model's CLI says
the model has, and the draft keeps both to its end, with its model
(`effort` and `speed` in `drafts/<id>.json`). The event's row, on hover,
and the draft table show them after the model ("Codex · gpt-6.3-astra · high · Fast").

- **Thinking** is the reasoning effort, as in the agent panel
  ([agent.md](agent.md#reasoning-effort)). **Default** is what the bots
  used before there was a choice: the Reasoning effort setting, else the
  CLI's default (Codex's configured one, else `xhigh`), and adds no flag
  of its own. Codex lists the levels its model catalog gives the model;
  Claude all five, if its CLI takes `--effort`.
- **Speed** is **Standard** unless you pick otherwise, with no flag at
  all. **Fast** and **Ultrafast** appear only when the CLI says the model
  has them; when it has neither, the button is grayed out and its tooltip
  says why.
  - **Codex**: the speed tiers its model catalog (`codex debug models`)
    lists for the model; a tier named Fast (id `priority` today) is Fast,
    one with the id `ultrafast` Ultrafast. Sent as
    `-c service_tier="<id>"`. Codex's default model counts only when its
    config names it.
  - **Claude**: Claude Code's fast mode (`--fast-mode on`, Claude Code
    2.1.352 or later), for a full model id (`claude-opus-5-5`, not the
    alias `opus`) that Claude's own model list (`~/.claude.json`) prices
    in fast mode. On a subscription it **may use extra usage credits**,
    which the menu says. Claude has no Ultrafast.

Each LLM seat has a different preference, not assigned colors. On each
pick it gets its own visible cards, pool, relevant keyword text and latest
strategy. No editing chat or other players' pools are included. Inspect
the instructions in **Help ▸ AI Prompts**.

Starting an LLM draft sends that text to your provider; the lobby says so,
with the number of requests, whenever LLM bots are chosen. Each pick with
a choice asks for a brief explanation and a fresh assessment of the plan.
The last card of a booster pack is a **forced pick**: every bot takes it
without a request, its reason says it was forced and its plan stays as it
was. Each build asks for the list, deck assessment and a separate review
of how well the drafting strategy worked. Booster with 15-card packs uses
**294 pick requests plus 7 builds** (301), before retries or rebuilds;
an old Arena event of eight seats 315 pick requests plus 7 builds, and an
old Sealed one 7 builds. Up to three requests run
at once. Provider charges, usage limits and CLI version
requirements apply.

The provider gets the exact list of copies the bot can pick. The app
checks each reply too. If a bot returns an invalid pick, only that seat
tries again, up to three extra requests for the same offer. These requests
count toward provider usage. Timeouts, connection errors and invalid deck
builds don't trigger automatic retries.

**Pause bots** stops pending work. If the retries run out or another error
stops play, choose **Resume / retry** to ask only for missing decisions,
or **Finish with Non-LLM bots**. Completed picks keep their original source.
Opening a saved LLM draft never starts paid requests by itself, and a
draft whose model's CLI is gone waits until it is back (or you finish with
Non-LLM bots).

## Draft and build

Hover over any card (an offer, a card in your deck, a pick in Replay, the
sample hand) to see it large at the top of Commands, with its type
line and rules text; a double-faced card shows both sides at once. The
preview keeps the last card you hovered over. With Commands hidden, the
card's image shows large beside the pointer instead. Click an offer to select it,
then press Enter to pick it for your main deck or Shift+Enter for the
sideboard; Escape clears the selection. Double-click an offer to pick it
straight into the main deck. In Arena, 1–3 select a card without picking
it. D hides or shows the deck during picks. The next offer arrives once
all seats lock their picks. The last card in each booster still needs a
human pick.

Right-click a card for everything else. An offer: **Pick to Main Deck**,
**Pick to Sideboard**, **Watch This Copy** (Booster: spot it on its way
back) and **Edit Card**. A card in your deck or sideboard: **Edit Card**,
and **Move to Sideboard** or **Move to Main Deck**. In Replay:
**Follow This Copy** and **Edit Card**. **Edit Card** opens the card's
current file in the editor; the draft keeps the card as it was dealt.

A draft freezes each card as it was when the packs were dealt, so editing
a card never changes a draft in progress. A small yellow dot marks a card
edited since the deal, and the preview says what changed ("Edited since
this draft: mana cost, rules text"), so nobody edits the same card twice.
A card whose file has gone says "Archived or renamed since this draft".
Only what the draft keeps counts; design notes such as archetypes, lore
links, flags and art prompts don't.

Cards and their rules follow the [set's language](languages.md). New drafts
save each face's translations for replay. For older drafts without them,
the app shows a current translation only if the card still matches the
saved copy. It never rewrites those picks. Card lists respect **Show Card
Names in English**. Copied decks, copied pick orders and bot inputs use
English names.

Build as you draft in the deck area under the pack, or in the **Deck**
view, which has it alone; once drafting ends the tab goes there. The main deck and the sideboard are each a row of columns
of overlapping cards: every card's title shows, a copy's too, the last one
whole. Each one's **Sort** dropdown lays it out: by **Mana value** in columns 0 to
6+ with lands last, or by **Color** in white, blue, black, red, green,
multicolor, colorless and lands ([in piles of eight](#piles-of-eight)). Drag a card to move it up or down its column, into another column,
into an empty place ([they go on in every direction](#the-grid), and a column
you empty stays until you sort again) or between the main deck and the
sideboard; a line or a highlight shows where it will land. Any drag makes
its order **Custom order**, as the dropdown then says. Double-click a card to move it between the
main deck and the sideboard. New picks go where the area's sort puts them,
or, in a custom order, at the bottom of its last column with a spell
(lands in [piles](#piles-of-eight)). The draft file keeps the columns, so
reopening the draft shows the same layout.

**Edit ▸ Undo** (`⌘Z`) and **Redo** (`⌘⇧Z`) take back and repeat every
change in the deck area: a move, a sort, added lands, Suggest deck. A pick
is never taken back: a card picked since stays in the deck. The steps are
there when you open the draft again, until you quit the app.

Select several cards as in [a constructed deck](#selecting-several-cards)
and drag them together, or right-click for **Move … Cards to Sideboard** or
**Main Deck** and **Copy** (a deck list, to paste elsewhere). The cards of a
pool are the ones you drafted: a move never adds or loses one, nothing is
pasted into it, and Delete takes added basic lands away but sends a main
deck's cards to the sideboard.

Add basic lands with the five **land icons** (the mana symbols,
white to green) in the main deck's top row, here and in a
[constructed deck](#building-a-deck) alike:

- double-click an icon to add one of its land to the main deck;
- drag it to a column of any section to add one there (let go over the
  icons, it adds nothing);
- right-click it to add 1, 5, 10 or 20, to remove one, or to remove all of
  that land from the main deck.

A land is the set's own card when the set has that basic land (one that was
dealt, else the one with the lowest collector number), in the deck and in its
games, else an ordinary one. A draft dealt before the app kept them has the
set's only where a pack held one.

In both Limited and [Constructed](#which-basic-land), Plains, Island, Swamp,
Mountain and Forest use built-in landscape art when they have no art of
their own. It shows in decks, previews, sample hands and games without
changing the set or the deck.

Or try **Suggest Lands**, beside them. Every added basic
is a card of its own, in [piles of eight](#piles-of-eight) of its kind; drag one to
another column or to the other section like any card. The one under the
pointer has a small **−** and **+**; right-click has **Add Copy**,
**Add up to 4 copies** (in that section, only for added basics),
**Remove This Copy** and **Remove All Copies** (**Edit Card** is grayed
out: an added land is no card of the pool), and Delete removes it. `⌘D`
(Ctrl elsewhere) adds one more of each added basic selected, or of the one
under the pointer; never of a card of your pool, which you have only as
often as you drafted or opened it. A game deals only the main
deck's. The live chart counts
lands separately and counts multicolor spells once in each of their
colors. Above 40 cards the builder suggests optional cuts based on color
fit, curve, creature count and a starting point of 23 spells and 17
lands. Click a cut to move that copy to the sideboard or remove one added
basic. **Draw seven** shows a sample hand of up to seven rendered cards.
The count to 40, the suggested cuts and Draw seven come once the picks are
done.
When drafting ends, keep editing the same deck while the opponents build.
**Suggest deck** fills an empty deck using local scoring, without sending
a model request. A saved build needs at least 40 cards. There is no
four-copy limit; every card except additional ordinary basics must belong
to that seat. **Save build** records another version, preserving earlier
builds.

## Results and replay

- **Reveal Table** unlocks the other seats. Compare two decks and their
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
- **Same Packs** starts another draft with the same packs. A new
  playthrough can produce different picks.

## Pick history and pick order

New Booster drafts default to **Human guide · LLM breaks ties**. The
guide is a nudge, strongest on pack 1, pick 1 and useful again when
choosing a second color or switching colors. Look for an accented rank
under a card while your colors are open. Once they're settled, ranks
stay visible but deck fit matters more. Nothing is selected for you.
Bots see ranks only for their own pack. Choose **Blind draft** to turn
off ranks for everyone. Each draft keeps the guide it started with.

**Pick order** compares cards in this order, moving to the next score
only on a tie:

1. Human picks in completed drafts.
2. Human picks in unfinished drafts.
3. LLM picks in completed drafts.
4. LLM picks in unfinished drafts.

For example, if people always picked two cards in completed drafts, a
preference in an unfinished human draft beats any number of LLM picks.
With no offers in a group a card is neutral in that group, level with
as many wins as losses. A dash means no completed human score.

Picks from both guided and blind drafts count as soon as they're saved.
Once the last pick is made, that draft's picks move into the completed
scores; they aren't counted twice. **Close Event** or **Exclude from
Rankings** leaves a draft out. Human picks come from everyone drafting the
set. Non-LLM bots never count, even when they finish an LLM draft.
The **Human** and **LLMs** views pool each group's finished and unfinished
picks for comparison. Viewing or copying either doesn't change the guide.

Taking A over B and C gives A one win and B and C half a loss each. It
says nothing about B versus C. Rank by wins divided by wins plus losses.
Ignore forced choices and duplicate alternatives. Gameplay revisions
are scored separately.

A pick counts less the more cards its drafter already held, because an
early pick is made with no colors to stay in and a later one leans on
what was taken before. The first pick of a draft counts in full, the
eighth about two thirds, the first pick of a second 15-card pack a little
under half and the first of a third pack about a third; no pick counts
less than a quarter. Arena offers count by how many came before them.
Sealed builds have no order and count as before. The offer and pick
counts shown are plain counts.

A small sample gets an asterisk. **Set analytics**
shows the leading colors of built decks and cards frequently cut. Main-deck
counts use the latest saved build per seat, not every attempted build.
Click a card to open its current file.

The page is a table (score, picks and offers, average pick, first picks,
main deck, what broke ties, revision) or, with **Cards**, a grid of the
cards with their ranks. Click a heading to sort by it, again for the other
way, and a third time for the pick order. The search and the filter bar
(type, color, rarity, mana value, rules text) narrow it; every card keeps
the rank it has in the set. Each set's Pick order has its own filter, and
remembers it. Double-click a card to edit it. **Copy pick order** copies the
whole order, whatever is filtered.

If a saved draft can't be read, **Pick order** and **Set analytics** name
its file and why, and rank nothing until it reads again: an order that
silently left picks out would look complete.

The pick order is separate from the [old print list](pickorder.md).

## Balance checks

**Set analytics** compares the largest human and LLM pick-score gaps for
matching revisions. It also compares scores for the same card stem across
revisions, ordered by when each last appeared in a choice. Both panels show
up to 12 comparisons, favoring larger samples. Balance watch needs 20 offers,
5 drafted copies with saved builds and no provisional group. It flags scores
of at least 70% with inclusion of at least 75%, or at most 30% with inclusion
of at most 25%. Check the packs and decks before drawing conclusions.

The **Balance test**, also in Set analytics, drafts 5, 10 or 25 tables with
eight Non-LLM bots. Choose the boosters if the set has several, or the
cards per pack if it has only print runs. The tables use consecutive seeds;
**Reshuffle** starts from other packs. The report shows deck colors,
inclusion and pick counts. Cancel or close the tab to discard it. Nothing
is written to draft history, used for Arena or sent to an AI provider.

## Games

A game plays two decks on a table like paper Magic: zones
and cards, no rules enforced, every action a line in the game's log that
can be taken back (a takeback is a new line). Keys:
[shortcuts](shortcuts.md#gameplay).

A **Game Lobby** sets up a new one and lists the saved ones; each game is a
tab. An unfinished one is also under **Active Games** in the tree. There are
two kinds:

- **Limited** games play in one set: your drafted decks (its events' saved
  builds) or quick random decks of its cards. Each set in Limited has its
  own Game Lobby and Active Games. **Play This Deck** on an event opens the
  lobby with your latest build in seat 1.
- **Constructed** games play two of the Play library's decks, of any
  format ([constructed](#constructed)).

**Who plays.** Each seat of **New game** is you, another person at the
same keyboard, the **Non-LLM bot** (scripted, free, no provider) or an
**LLM bot** (its model in the menu beside a seat it plays). Name the
players there; the defaults are your first name (from your GitHub account
or git's user.name), else "Player 1" and "Player 2", and the bot's kind,
so the log reads "Ann draws a card". A game saved before players were
named this way calls you "You": it shows, and its log reads, the default
name instead, and its file keeps "You". Between two people, **Tab** turns
the table; it can cover the table until the next player is ready, or show
both hands. The Non-LLM bot casts no instants or sorceries and never
carries out card text, so its games say little about balance.

**The LLM bot.** While its seat is to act, it works in batches. At the
start of its turn it untaps and draws for free. Then a strategist updates
its plan (once a turn), a tactician proposes a batch of actions, free
local checks screen it, and a judge rules on it before anything reaches
the table; a rejected play is retried once. It may stop to see what it
drew and play on, at most three batches in a row. Its entries appear one
at a time, and the turn strip says what it waits for ("Opponent is
thinking · tactician · 12 s"); the game bar counts the requests this turn
and this game. Its reasons and plan show with **Show bot reasoning**, and
in the Replay of a finished game: Replay of a game still on shows only
your view, as the table does, and both hands once it is over.

**What it costs.** A move (from getting the table to handing it back) is
usually 2 requests, its play and the judge, and 1 when it only passes,
talks or ends the turn. Its first move in each turn, its own or yours,
adds 1 for a plan update: 3 for a play, 2 for a pass. Untapping and
drawing at the start of its turn is free. A rejected play or stopping to
see what it drew adds more, up to 16 for one move. A turn is several
moves, and a game is dozens of requests. New Game shows this before
**Start**. Provider limits and charges may apply.
It never spends a request you didn't start: a saved game reopens paused
(**Resume the LLM opponent**), **Pause the LLM opponent** stops after the
reply in flight and goes on from there, and a failure (a timeout, no CLI,
a changed model, a reply it can't read) stops with **Retry** and **Let
the Non-LLM bot take this move**, never retrying by itself. A takeback,
your move that changes the table, leaving the table (Replay, Statistics,
another tab in front of it, or the other mode) or closing the game drops the reply in flight, and nothing
of it is recorded; chat doesn't. Then the bot waits ("The opponent's move
was interrupted · Resume"): going on, and paying for that move again, is
your click. Bots playing each other (two LLM bots, or one against the
Non-LLM bot) stop after 5 moves without you and wait for **Resume the
bots**, so at most 5 moves' worth of requests go out without a click; New
Game says so when no seat is a person.

**The judge.** Right-click a log entry for **Ask Judge** (1 request): the
ruling (legal or not, the rule, the fix) shows under the entry, with
**Take Back to Here** when it says your play wasn't legal. The judge
rules from what you saw at that moment, even on the bot's move, and the
ruling is yours. It never blocks anything. **Judge comments** in the log's header (off by default,
remembered per game) has the judge look at your plays without being
asked: 1 request for each play that puts a card on the stack or the
battlefield, attacks or blocks, and that the free rules hints said
nothing about. Off, nothing is sent: turning it off drops the comments
still waiting, and a play taken back is never put to the judge. **Hints** (on by default) shows the
free local rules hints under log lines.

**A finished game.** **Concede** ends the game. Its table then only
looks, as a closed game's does: no seat buttons, nothing to drag, no one
to act, and the turn strip says how it ended ("Ann won · Bo conceded on
turn 7"). **Replay**, **Review**, **Statistics** and **Undo** stay; Undo
takes the concession back and play goes on.

**The coach and the review.** **What Would You Do?** asks the coach about
the seat you're playing (1 request); its advice is private to that seat
while the game is on. Once a game is over, **Review** ▸ **Review This
Game** (1 request) writes a look back at it, saved with the game and
shown from its row in the Game Lobby while the game is over: it names
both hands, so taking the concession back hides it again. The judge, coach and reviewer use
the LLM bot's model, else the connected one; with no AI connected they
are off, with a **Set Up AI…** link that opens that page in an editor
window. Their prompts are in **Help ▸ AI Prompts**.

**What is private.** Each request holds only what its seat may know: its
own hand, the public zones, its narration of the log. While the game is
on the other seat never sees your hand, the coach's advice to you or a
bot's reasons, plans and rejected proposals, nor a note on a card it
can't see (nor can it write one there: **N** and **Note…** are only for a
card you can see or one in a public zone); rulings you ask for are
public.

**Statistics.** **Saved games ▸ Statistics** reads the folder's games:
results (finished and not, on the play and on the draw, by deck colors,
by kind of player, a person's never added to a bot's), each card's play
(drawn, played, stuck in hand, first played, win rate with its sample;
click a card to edit it) and the friction (takebacks, "not legal"
rulings, hints; click one to see it in Replay). Games with the Non-LLM
bot are a view of their own. A small sample is marked with *, and the
page says when there are too few games to mean much.

Games are saved in `games/<id>.json`. The toggles and request counts are
view state in `.mtg/game-view.toml`, not in the game file. A game file
that doesn't read (a newer version's, a hand edit, a half-synced copy)
is named in the Game Lobby with why, and the other games are listed as
usual.

**Deleting a game.** A constructed game, and a file of the Play
library's that doesn't read, has **Delete** on its row in the Game Lobby:
the file moves into the library's archive (committed to its
history, never removed outright), and the notice's **Undo** brings it
back; later, **Restore** under **Recently Deleted** at the bottom of the
Game Lobby does. A game open at its table closes first, and a
bot's move or a judge's answer still on its way is dropped; a window
where it is open elsewhere stops its table and says so, and never saves
it again. A limited game is a file of its set: delete it from the
editor's file tree (`games/<id>.json`, Move to Archive) and bring it back
from **Set ▸ Archive**. A game whose file went some other way (a sync,
Finder) stops its table with **Save as a new game**, which keeps it as it
is there under a new ID. A second click on Delete within half a second
(a double-click) deletes nothing more.

## Constructed

Constructed is the set editor's own window on the Play library instead of
a set: the same title bar, sidebar, search, tabs, split panes, row of
views under a tab, sidebar right of a preview, agent panel, status bar,
zoom and keys ([shortcuts](shortcuts.md)). Choose **Play Mode ▸ Constructed** in the
menu bar, or **Limited ▾ ▸ Constructed** in Play Mode's title bar.

The title bar says **Constructed ▾** where the editor has the set's name,
with the open tab's collection beside it. Its menu and the **Play Mode**
menu offer **Constructed Games** and **Limited**.

**Game Lobby** sits directly below the **Active Games** folder in the project
root, so it stays visible when the folder is collapsed. Each click opens a
new [Games](#games) tab. Set up several games, pin tabs or split the workspace to keep a
table beside a deck. A bot stops when its table is no longer visible;
an interrupted AI opponent waits for **Resume**.

**Active Games** lists unfinished games across all collections by start
time, matchup and turn. Select one to return to its table, even after restarting the app.
Closing a tab leaves the game in this folder. **Close Game** instead sets
the game aside without a result; **Reopen** brings it back. Completed
games remain available in **Games** for replay and statistics. The folder
holds local resume entries rebuilt from the saved games, not extra copies
of the decks or log.

To name a match, right-click its entry in **Active Games** and choose
**Rename…**, or use **Rename…** under **Saved games** in Game Lobby (including
closed games). Enter saves the name, Escape cancels, and clearing the name
restores the automatic matchup. Names are searchable in the project tree for
active games. Renaming doesn't change the file name, players, decks or log.

What only a set has is left out: the Card, Set and Print menus and the
card filters in the sidebar. A **Decks** menu takes their place, and the
command palette lists what applies. The **GitHub** menu and the status
bar's cloud are here too, for the collection of the open tab
([Sharing a collection](#sharing-a-collection)).

### Deck collections

For downloaded Magic sets, **View Card** replaces **Edit Card** in
Constructed. The deck remains editable. See [originals and editable
copies](magic-sets.md#originals-and-editable-copies) for duplication,
recovery and the source checks before a game.

A **deck collection** is a folder of decks, with a history of its own; it
is what you share. A collection has a **format**: the sets its decks may
use. Pick the sets yourself or [add an official format](magic-sets.md#add-format).
Several collections can share a format or some of its sets. **New collection +** at
the top of the sidebar, or **Decks ▸ New Deck Collection…**, asks for the
sets, your own or [real Magic ones](magic-sets.md#sets-of-a-format), and
offers a name after them ("SWE + NOR") to keep or type over. No two
collections go by the same name: a second one of the same sets is "SWE + NOR
2", and so is one you rename to a name that is taken.

The sidebar mirrors the files. Each collection is a folder holding:

- **Cards overview**: every card of the format's sets, as the set
  editor's Cards overview shows a set's: the same grid, the same filter
  bar (colors, rarity, type, mana value and the rest under More filters),
  with **Set** to show only the cards of [the sets you tick](features.md#filters),
  and a search box for names, type lines and rules text, in English and
  in each set's [language](languages.md#the-sets-language). Tokens are left
  out. Each collection has its own, with its own filter; **View ▸ Filters…**
  opens it as a tab. **One printing per card** in the filter bar (on at
  first) shows each card once, in the newest of its printings the filter
  lets through (your own sets first, then Magic's, the newest first), the
  first by collector number there; the count then says both, "812 of
  31,204 cards · 3,110 printings". Turn it off for every printing; each
  collection keeps its choice. Adding or dragging a card takes the printing
  shown. The Creature and Mana cost overviews count the same way, each
  card once or every printing, and say which beside their heading. A big
  format's cards show as they are read, set by set in the format's order,
  under "Reading cards… (120 of 410 sets)", then "410 sets read"; the
  view stays on the cards you look at as more come below them.
- **Creature overview** and **Mana cost overview** use the same cards and
  filters as Cards overview. They summarize this collection, not an open
  deck or a set editor's goals. To move the results, ask the agent
  **Show the same cards in Mana cost overview**.
- **Collection overview**: a table of the collection's decks
  ([below](#the-collection-overview)).
- **collection.toml**: what is about the collection. Its **Preview** has the
  name (Enter renames the collection, and its folder) and a **Collection
  Overview** button.
- **format.toml**: the format. Its **Preview** has the sets, real Magic ones
  too, and **Edit Sets…** to pick others.
  Both files have their **TOML** and **History** beside the Preview.
- **decks**, with a **+** for a new deck or folder, as the editor's
  `card/` folder has one for a new card, and a row per deck with its colors
  and card count, in [folders](#folders) as you make them.

The **Search** box above finds decks by name, file name or the folders
they are in, and collections, as the editor's finds files; **Go to File…**
lists them too.

Right-click a collection for **New Deck…**, **Paste Deck List…**, **Import
Deck…**, **Open Cards Overview**, **Open Collection Overview**, **Rename…**, **Edit Format's Sets…**, **Share
Deck Collection…** and **Delete Deck Collection** (its decks go to the archive). A
collection still named after its sets is named after its new sets when they change.
Right-click a deck for **Open**, **Play This Deck**,
**Duplicate…**, **Rename…** (its file is renamed after it), **Move to ▸**
and **Copy to ▸** ([below](#moving-and-copying-decks)), **Flag for Review…** (or **Clear Flag**,
[below](#reviewing-a-deck)) and **Move to Archive**. That asks nothing: **Archive** at the
bottom of the sidebar restores the deck. Each of these is a step in the
collection's history ("Rename deck Burn to Fire", "Create collection SWE + NOR"),
which every collection has of its own ([storage](#where-things-are-saved)).

### The Collection overview

**Collection overview** shows every deck of a collection, a row each, those
in its [folders](#folders) too, with the folder under the name. Open it from
the collection's folder in the sidebar, its right-click menu, **Decks ▸
Collection Overview** (`⌘⇧O`) or the button on its `collection.toml` page.
Its columns:

- **Main deck**: how many cards. Under 60 it reads "40 / 60" in yellow; over
  60, which is allowed, it says by how many ("75 +15");
- **Sideboard**, **Lands** (basics you added too) and **Creatures**;
- **Mana curve**: the spells by mana value, 0 to 6+;
- **Spells by color**: a multicolor spell counts in each of its colors;
- **Checks**: how many cards short the deck is, and what else the **Checks**
  in the deck's own sidebar say; in red with a card that isn't legal. Point at it to read them whole.

A click on a row opens the deck. A click on a heading sorts by it (Deck,
Main deck, Sideboard, Lands, Creatures, Spells by color), a second turns the
order around, a third puts the sidebar's order back. A deck whose file can't
be read is listed with the reason, last when the decks are sorted by a number
or by color. The table follows the decks as they are edited, here or
elsewhere.

### Sharing a collection

A collection is yours alone until you share it; it needs no account, and
nothing leaves the computer. **Share on GitHub…** (the **☁ Share** in the
status bar, a right-click on the collection, the Collection and GitHub menus)
shares it as a [set is shared](github.md#share-a-set): a new **private**
repository named after the collection, with its decks and their whole history,
or one you already have. Only that collection goes up: no other collection, no
games, nothing of its sets.

From then on it is what a shared set is ([github.md](github.md)): it syncs
by itself, both ways; the status bar says how it stands; **Invite People…**
lets others in; a deck you both changed is merged, or asked about in
**Resolve changes**; and **Force Sync…** settles it all at once. Two people
who change different decks, or the notes and the sideboard of one, never
clash; two who change the same list are asked.

- **Several collections** are each shared, or not, by themselves. The status
  bar shows the collection of the open tab, and beside it any other one that
  needs you ("⚠ Nordic: 1 conflict waiting"): click it to go there.
- **Rename** one as you like: its folder follows (after the sync, if one
  is under way), here and on the others' computers, and its repository
  keeps its name.
- **Stop Sharing…** (right-click, the Decks menu) keeps the collection here
  with every version and no longer syncs it. GitHub's copy stays, for the
  others too; sharing with the same repository again (**Link**) goes on
  from there.
- **Delete Deck Collection** on a shared one deletes it on this computer only.

**Opening someone's collection:** **GitHub ▸ Open from GitHub…**, in any
window, lists collections beside sets. A collection goes straight into the Play
library and opens in Constructed; where another collection has its name, it
goes by a numbered one here ("Nordic 2") and keeps its own for everyone
else. A collection's folder doesn't open as a
set, nor a set's repository as a collection: the app says what it is.

**Sets you don't have.** A collection shares its decks, not its sets: ask for
those to be shared with you too. Until then a deck that uses one opens as
any, says which set is missing ("The set Swedish Tales (SWE) isn't on this
computer"), and keeps every line, whatever you, the agent or a sync change
in it; it can't be played until you have the set. Decks name a set by its
code alone, so a shared collection also says what its sets are called; when the
set you have under that code has another name, the deck's checks say so ("SWE is Space
War on this computer, and Swedish Tales in this format"), and its cards
are drawn from the set you have. If it is the same set after all, take it
off in **Edit Format's Sets…** and pick it again. Two different sets with the same
code *and* the same name can't be told apart.

### Folders

`decks` holds folders at any depth, to keep a collection's decks in order:
**Aggro**, **Aggro/Red**, **Old ideas**. They are only structure: every
deck is built, checked and played alike, wherever it is, and two folders
may each hold a deck of the same name. They work as a set's folders do
([features.md](features.md)):

- **New Folder…** is in the right-click menu and the **+** of `decks` and
  of every folder in it, beside **New Deck…**, which makes the deck in that
  folder; the new folder's name is typed in its row. Folders come first,
  open and close with a click, and are as you left them next time.
- Drag a deck or a folder onto a folder, onto `decks` itself, or onto
  [another collection](#moving-and-copying-decks) or one of its folders; a
  closed folder opens after a moment. A name already taken in the same
  collection is refused, never overwritten. A card
  dragged from a card overview opens closed folders the same way, to reach
  the decks in them.
- **Rename…** (or `↵`, `F2`) renames in place. A folder can't have a name
  that some platform can't make a folder of.
- **Move to Archive** takes a folder's decks along as one entry, after
  asking; restoring it brings each back to its place, folders and all, or
  beside a deck that took its name. An empty folder is just removed.

Each of these is a step in the collection's history (a move to another collection,
in both), and a deck's History goes on through them: it lists the versions
from before a move or a rename too. Only a move into a [shared
collection](#sharing-a-collection) starts the deck's History anew there: its earlier
versions stay in the collection it left, so that nothing of a collection of your own
is uploaded unasked. An empty folder is only on this computer until a deck is in
it: a history, and so a shared collection, holds files.

Where two of a collection's decks have the same name, a constructed game's
seats list them with their folder ("Aggro/Burn"); a card's **Decks** menu
has a submenu per folder. Folders that are links are never followed.

### Moving and copying decks

A deck, or a whole folder of them, goes to another collection, or to a
folder in it, in any of these ways:

- **Drag** its row there: it moves. Hold **Option** (`Ctrl` on Windows and
  Linux) and it is copied; a **+** by the pointer shows it, and pressing or
  letting go of the key during the drag changes it.
- **Move to ▸** and **Copy to ▸** in its right-click menu list every
  collection and its folders.
- `⌘C` on its row and `⌘V` on a folder, a collection or a deck beside which
  it should go: a copy.

All of it works within one collection too. Where the name is taken it gets a
number ("Burn 2"), and nothing is ever overwritten; only a move within one
collection is refused there instead, as in a set.

What comes along:

- **A move** takes the deck's flag and review comments, its open tab and
  its History, also into a shared collection, except that its earlier
  versions stay out of a shared one ([Folders](#folders)).
- **A copy** starts with a history of its own and no comments, and in another
  collection without the flag.
- **Every card stays**, also of sets the other collection's format doesn't
  have. The deck's Checks list them, and **Add SWE to Nordic** in the status
  bar puts the sets in its format.

**With others.** Moving a deck out of a [shared
collection](#sharing-a-collection) asks first, "Others will lose this deck":
**Cancel**, **Move** or **Copy**, which `↵` picks. They lose it at the next
sync; its versions until then stay in that collection's history. Into a shared
one, the status bar says that everyone in it will see the deck after the next
sync, and its comments if it has any.

**Undo** in the status bar, or **Decks ▸ Undo Move or Copy** later, takes the
last one back until Play Mode closes: what moved goes back to its place and
name, with its comments and what was changed in it since, and the sets
added for it leave the format unless another deck uses them. A copy goes to
the archive. In a shared collection that is a new step for everyone, like any
other change.

### Decks from and to other programs

**Paste Deck List…** and **Import Deck…** make a new deck of a list from
Cockatrice, Arena or a deck site: in the **Decks** menu, the command
palette and the right-click menus of a collection, its `decks` and every folder
in it, which the deck is made in. Import Deck… asks for a file (Cockatrice's
`.cod`, or text); one dropped on a folder in the sidebar is imported there.

The dialog shows what the list becomes as you type: the deck's name, the
cards in each section, lines that weren't read as written, and the cards to
look at:

- **In several sets**: pick which one. **Create Deck** waits for it.
- **Not in the format's sets**: pick the card it is if one of a close name
  is offered, add another set that has it to the format's sets (one on this
  computer, one of yours on GitHub, or [a Magic set](magic-sets.md)), or
  leave it and it is added as **only a name**. Sets join the collection when the
  deck is made; Undo Import takes them off again.

Create Deck (`⌘↵`) makes one new deck, numbered when the folder has one of
that name, as one step in the library's history. **Decks ▸ Undo Import**
moves it to the archive again. What is read, and how cards are matched, is
in [Deck files](deck-format.md#deck-lists-of-other-programs).

A card with only a name is an empty card: it is counted, moved and laid out
as any, the deck's **Checks** say it is only a name, and a game plays it as a
blank card. When a set of the collection has a card of that name, Checks offers
**Match Now** (or a button for each set that has one), which puts that card
in its place. That never happens by itself.

**Copy Deck List** puts a deck on the clipboard as text that both Cockatrice
and Arena's kind of importer read. **Export to Cockatrice (.cod)…** saves it
as a Cockatrice deck, with the names and set codes the set's own
[Cockatrice export](cli.md#export-cockatrice) gives its cards. Both are among
the deck's commands in its sidebar, in the Decks menu and in its right-click
menu. Neither has a place for the cards of interest, which are left out.
Copy Deck List leaves out signs of a name that Cockatrice would misread
([the rules](deck-format.md#deck-lists-of-other-programs)) and says which
cards it may still not find in a pasted list; the `.cod` works for those.

When several sets have a card of the same name, Cockatrice shows the
printing of the deck's own set, once it has loaded an export of that set
with the cards' [permanent IDs](development.md#card-ids-for-cockatrice).
**Sets exported before cards had IDs need exporting (`⌘⇧E`) and loading in
Cockatrice again, once**; exporting a `.cod` says which sets lack them.
Cards of one name are still one card to Cockatrice, with **one rules text**,
that of the set it loaded first: only the picture is the printing's. A
different card needs a name of its own.

### Reviewing a deck

A deck is flagged and discussed as a card is
([Flags for review](features.md#flags-for-review)): **Flag for Review…**
(`⌘⇧L`, the Decks menu, the deck's sidebar, its row's menu, the command
palette) asks for an optional note, the first comment of the deck's review
thread. The deck's **Review** view, beside History, holds the thread
("Review 3" counts the comments): write a comment, **Resolve** it, which
clears the flag, or **Reopen** it. On a flagged deck Flag for Review… opens
that view to reply.

A flagged deck shows a yellow flag on its row and its tab, and its last
comments at the top of its sidebar. `flag:` in the Search box finds the
flagged decks, `flag:lands` those whose comments say so; **View ▸ Show
Flagged Decks** searches for them. **Agent: Review Flagged Decks** in the
palette asks the agent to look at each one's comments and make fixes, and
the agent sees the open deck's flag and comments in any request
([agent.md](agent.md#decks)).

The flag is a line of the deck's file and each comment a file of the
collection's `reviews/` folder ([deck files](deck-format.md#flag-and-review-thread)),
so they go wherever the collection's folder goes, and a comment somebody else
wrote shows when its file arrives. The thread follows the deck when it is
renamed or moved (with its folder too), archived and restored; a duplicate
keeps the flag but starts without comments, as a card's does. A flag never
counts as a card and changes no game.


### Building a deck

Cards come from the collection's card overview:

- click a card to select it, or several at once, as
  [in a deck](#selecting-several-cards), and drag them together; the arrows
  move the selection, and a double-click or Enter opens the card in an
  editor of its set;
- drag a card onto a deck in the sidebar: one copy goes to its main deck;
- drag a card into a deck's preview in another pane (split the view, the
  deck on one side and the overview on the other): it lands in the section
  under the pointer, in the column under it, or where it is dropped in a
  free section;
- right-click a card: **Add to Deck** ▸ a deck of the collection (a submenu per
  folder) ▸ **Main Deck**,
  **Sideboard** or **Cards of Interest**: one copy of each card selected.
  **Add 4 to Deck** uses the same destinations and adds four more copies
  of each selected card in one undoable step.
  **Copy** puts them on the clipboard, for a deck, and **Edit Card** opens
  the card in an editor of its set.

A deck's tab has the views a card's has: **Preview**, **TOML** and
**History**. The TOML is the editor's, on the same deck, so an edit in one
shows in the other. Text that doesn't read as a deck is left in the editor
with why, and the deck stays as it was until it reads. History lists the
deck's versions and restores one.

The preview has three sections: the **Main Deck**, the **Sideboard** and
the **Cards of Interest** (cards to keep in mind for the deck, neither
played nor sideboarded). Each section:

- has a **Sort** dropdown, by **Mana value** (0 to 6+, then
  lands), by **Color** (white, blue, black, red, green, multicolor,
  colorless, then lands) or **Custom**, as you arrange the cards by dragging
  (any drag in a sorted section makes it so, everything else keeping its
  place);
- has a **Layout** dropdown: in **Columns** a card dropped goes into a
  column, and **Free** has none, so each card stays wherever you put it. Any
  sort goes with either ([below](#columns-and-free));
- in columns, lies on a [grid of empty places](#the-grid) that goes on in
  every direction: faint, and clearer while you drag a card. One dropped in
  the fifth column or the second row stays there, the empty places between
  with it, whatever the window's width: a row wider than the window goes on
  past its edge ([below](#moving-around-in-a-section)). A sorted section wraps
  to the width instead;
- shows every copy as a card of its own: four Lightning Bolts are four
  cards on top of each other. Every covered card shows its whole name line,
  a copy too, so all lie as far apart however many they are: a column just
  gets taller. The card under the pointer has a small **−** (removes that copy)
  and **+** (adds one under it), and Delete removes it;
- gets what the app adds, 20 Islands say, in [piles of eight](#piles-of-eight);
- takes basic lands: the main deck's **land icons** add them by double-click,
  drag (to any section) and right-click, as in
  [Limited](#draft-and-build), as cards of the format's sets
  [where one has them](#which-basic-land). **Suggest Lands**, beside them, sets
  the main deck's to make a 60-card deck, by the colored mana symbols of its
  spells. In a narrow pane (a split) the top row stays on one line: words
  give way to icons, named in their tooltips.

Drag a copy within a section, to an empty place, anywhere in a Free
section (it lies exactly where you let it go), or to another section; the others stay where they lie. Copies
can lie in different columns; where a new one goes is told
[below](#piles-of-eight). A
double-click moves the copy between the main deck and the sideboard (from
the cards of interest, to the main deck). A card's right-click menu has
**Edit Card** (grayed out for a land added with the land icons, which is no
card of a set; **Find Sets With This Card…** for a card with only a name),
**Add Copy**, **Add up to 4 copies**, **Remove This Copy**, **Remove All Copies**, **Move to**
each other section (**Move One …** and **Move All …** with several
copies), **Select All Copies** (in that section), **Copy**,
**Cut** and **Copy to Deck** ▸ another deck of the collection.

**Add up to 4 copies** adds only the copies missing from the clicked
card's section, in one undoable step. Two in the main deck and one in the
sideboard? Using it in the main deck adds two and leaves the sideboard
alone. At four or more there, the option is grayed out. The menu shows
the keys for adding a copy, removing, copying and cutting.

#### Columns and Free

Sort and Layout are two choices: picking one leaves the other as it is, and
each is a step to [undo](#undo-in-a-deck).

- **Sorted and free**, the cards lie where the sort's columns would be, in the
  same groups, order and [piles of eight](#piles-of-eight), but without
  headings. The section wraps to the window's width as sorted columns do, and
  what is added goes where the sort puts it. A drag makes it Custom: that card
  stays exactly where you let it go, every other where it lay.
- **From Columns to Free**, every card stays where it is drawn, empty columns
  and rows between them too. The cards also keep their size from then on,
  whatever the window's width, so they never come to lie over each other. (In a deck laid out freely
  by an earlier version they get larger and smaller with the window, as they
  did, until the section is made free again.)
- **From Free to Columns**, a Custom section keeps the placement as well as
  columns can. Cards lying on each other, one below another, become one column, from
  the top down; the columns go in their order from left to right, those
  that begin below another's end in a row further down; and where there is
  room for whole empty columns or rows between cards, there are some (at most
  64 columns to a row and 32 rows: the widest gaps shrink first). Cards you haven't moved since
  they were columns come back as exactly those columns.

A sorted section stays sorted whichever layout you pick.
A section without cards is as large in one layout as in the other.

#### The grid

Wherever a section in columns is panned and zoomed to, empty places fill it,
in line with its cards, left of and above them too. A card dropped in any of
them lies there, and nothing else moves on the screen: neither the other
cards nor their size, until the window, the sort or the layout is another.
Undo takes it back the same way.

In both Constructed and Limited, a row or section grows when cards need
more room. Splitting a stack or dragging cards to another section leaves
the space available for drops, so the rows and sections below stay put.
Sorting, switching layouts, resizing the window or reopening the deck fits
the cards again. The deck file doesn't store the extra space.

- An empty row is as high as one with a card. Several cards dropped above the
  others make their row higher, upward.
- The deck keeps the empty columns and rows between, before the others too.
  Opened again, it begins with its leftmost column and its top row.
- A section has room for 64 columns in a row and 32 rows. A card dropped
  farther out stays where it was, and a line says why.
- A **Free** section has no grid: a card lies exactly where you let it go.

#### Piles of eight

Many of a card added at once don't become one long column: they go in piles
filled to eight before the next begins, so 20 Islands are 8, 8 and 4. That is
how cards are laid out that **Suggest Lands**, the land icons' double-click and
**Add 5**, **10** and **20**, the agent, a paste, Quick add, **Move to** a
section and Limited's lands add. Each basic land has piles of its own, other
lands share theirs, and four or fewer of any other card always stay together.

In columns arranged by hand they go, in this order:

1. under a pile of the same card that has fewer than eight;
2. in empty columns to the right of all other cards of a row, as far as shows;
3. in empty columns to the left of them;
4. in the next row.

Never in an empty column between other cards, and nothing that is there
moves. The piles of one add stay together where a side or a row has the room.
In a **Free** section arranged by hand they lie beside the cards in the same order, or below
them, never on top of one. Sorted by mana value or color, the lands come last
in such piles under one heading with their whole count, on the next row when
the width ends, and so does any card there are more than eight of.

A pile you make yourself may be as tall as you like: a drag lands where you
drop it, and **+** on a card (or **Add Copy**, or `⌘D`) adds in its pile. Nothing is split
afterwards by itself. **Split into Piles** does it, in the right-click menu of
the count over a column with more than eight of a card, beside **Select
Column**. In a sorted section the piles are always eight: make it **Custom** to
have taller ones.

#### Which basic land

The land icons, Quick add, pasted lists, **Suggest Lands** and the agent add a real card of the
format's sets when one has a basic land of that name (a Plains of your own set
or of a Magic set), which opens, counts and exports as any card. When none
has, they add an ordinary basic land, a preset of no set.

A **land icon** takes one at random of all the printings the format's sets
have, every art of every set. All that one action adds are the same: **Add 5**
gives five of one, a drag the one it shows. The next time it takes another.

All else always gives a deck the same printing: Quick add, a pasted or imported
list that names no set for the land (one that does keeps its own), **Suggest
Lands** and the agent. It is the first of these there is:

1. the one it has the most copies of, in any section;
2. the one of the set its other basic lands are from;
3. the one of the set most of its main deck and sideboard are from;
4. the one of the newest set: your own sets before Magic's, those by their
   release date.

Of several arts in a set it is the one with the lowest collector number. Lands
of one name share their [piles](#piles-of-eight) when added to columns,
whichever printings they are; in a Free section each printing has its own. A basic land with a name of its own (Snowy Peak) is a card like any other.

Presets a deck has already stay until you take them out or use **Suggest
Lands**, which puts the format's in their place. The icons' counts, **Remove
One** and **Remove All** are of every printing, presets first. In Limited, a deck's added
lands of a kind are all [one card](#draft-and-build).

#### Quick add

Each section's top row ends with a search field, **Quick add**: `⌘F` (Ctrl
elsewhere; Decks ▸ **Quick Add**) goes to the one of the section you used
last. Type a part of a card's name, and the card shows by the field: Enter
adds it to that section, where a new card goes there.

- It finds the cards of the collection's sets, and the five basic lands, by
  the English name or the one in the set's language, a double-faced or split
  card by either face. Case, accents and signs don't matter. The very name
  comes first, then names that start so, those with a word that does, and
  those with it inside; when there are none, names a typo or two away.
- Under the card: how many the deck has and where, which of the cards found it
  is ("1 of 7"; ↑ and ↓ show the others), and its set when another one found
  has the same name.
- `4 shock` or `4x shock` adds four, and `20 island` makes
  [piles](#piles-of-eight); one at a time, a land whose piles all have eight
  begins a new one. A card whose own name starts with that
  number comes first.
- **⇧Enter** always adds to the sideboard, **⌥Enter** (Alt) to the cards of
  interest and **⌃Enter** (or `⌘Enter`) to the main deck, whichever section's
  field it is; the card then says where it went. A line under it names these
  keys, when the window is high enough.
- The text stays, selected: Enter again adds another, and typing starts anew.
  Escape clears the text, and again leaves the field; only then does it do
  what else it does. The added cards are selected in the deck.
- Each Enter is one step to undo. `⌘Z` in the field takes back what Enter
  added since you last typed, then your typing, then the deck's earlier steps.

In a narrow pane the field gets smaller, then an icon. It widens while you
type in it, to the left only: its right edge stays where it was, and the card
found ends there too. It lies over what is to the left of it (Suggest Lands,
the land icons, and as much more as it needs), at most to where the title
begins. A button it reaches is covered whole. Nothing under it moves or
changes, and it is all there again when you leave the field.

#### Moving around in a section

Each section can be panned and zoomed by itself, here and in Limited's
deck builder, as in a drawing program:

- the active section has a blue border and title. It starts on the main
  deck. Click anywhere in a section to make it active, even on its title
  or an empty spot. **⌘1** zooms that section out and **⌘2** zooms it in
  (Ctrl on Windows and Linux), just like its **−** and **+** buttons;
- hold **Space** and drag, or drag with the middle mouse button, to move its
  cards along, a little past the outermost ones;
- the buttons in its lower right corner, clear while the pointer is in the
  section, zoom out and in (**−**, **+**), from 25% to 400%; `⌘` and a
  scroll (Ctrl elsewhere), or a pinch, zoom about the pointer;
- the **find** button, the crosshair, shows every card of the section,
  however far out one lies; pressed again it goes back to 100%, the normal
  view. It turns blue while a card is out of sight.

The section's zoom is multiplied with the app's (`⌘+`, `⌘−`): at 125% and
80% cards are as large as at 100%. Its frame stays as large as it is. A
card dragged near a section's edge moves the section on when there is more
that way. In a **Free** section a card let go partly outside stays exactly
there, the part outside cut off; pan to see it whole.

A deck opens in the normal view: pan and zoom are kept while its tab is
open, not in its file, and undo doesn't take them back. Another sort or
layout from the dropdowns starts in the normal view too; a drag that makes a
sorted section Custom leaves the view as it is.

#### A section that fills the window

The button with the arrows outward, beside **find**, **−** and **+**, makes a
section fill the whole window under its title bar, over the sidebar, the tabs,
the agent panel and, in a split, the other pane. **⌘⇧Enter** (Ctrl+Shift+Enter
on Windows and Linux) or `⇧Esc` does it for the active section (View ▸
**Expand Deck Area**, also in the command palette). It works for every section here and for both of
Limited's deck builder.

- The deck's name and collection stand on a line over the section, and there
  too is what the status bar would say. The section's own top row is as
  always.
- It starts with every card in sight, never larger than at 100%. In columns
  [the grid](#the-grid) fills the rest.
- A plain scroll, with the wheel or two fingers, moves the cards along, up,
  down and sideways (`⇧` and a wheel), as far as a drag with Space does.
- Everything works as in the page. While a card is dragged, the other sections
  are drop spots along the lower edge, with how many cards they have: a card
  let go there lands where that section puts it.
- The button (its arrows now inward), the same shortcut or Escape goes back. Escape first
  closes a menu or ends a drag, then selects none, then goes back.

The page is then panned, zoomed and scrolled as it was before. None of this is
in the deck's file, and undo doesn't know of it. It also goes back by itself
when something else is to show: another tab or deck, the deck archived or
deleted, the draft left, or a command on something that is out of sight (the
sidebar, the search, the agent panel, a sample hand). Changes the agent makes
to the deck show at once.

#### Selecting several cards

A click selects that copy, with a blue outline; `⌘`-click (Ctrl elsewhere)
adds or takes one, in any section; `⇧`-click selects from the last one
clicked to it, down the columns. Drag from an empty spot to draw a box
around cards; near the top or bottom edge it scrolls on, and `⇧` or `⌘`
adds to what is selected. `⌘A` selects the section you clicked in last,
**Select Column** on a column's heading that column. Escape, or a click on
an empty spot, selects none. "7 cards selected" shows at the bottom.

Then all of them:

- drag one, and the pointer shows a small stack with the count: they land
  together, in order, in a column, a section or a Free section (where they
  keep how they lie to each other), or on another deck in the sidebar or
  another pane, which gets a copy of each while this deck keeps its own;
- right-click one: **Edit Card** (that one), **Move … Cards to** a section, **Copy to Deck** ▸,
  **Duplicate … Cards**, **Copy**, **Cut** and **Remove … Cards**;
- `⌘D` (**Edit ▸ Duplicate**, or **Duplicate … Cards** in the right-click
  menu) adds one more of each to the section it is in, right below it, as
  **+** does; with none selected, of the card under the pointer. The new
  copies are selected, so `⌘D` again adds as many more;
- Delete removes them (with none selected, the copy under the pointer);
- `⌘C`, `⌘X` and `⌘V` copy, cut and paste between decks, each card to the
  section it came from; cards from a single section go to the section you
  clicked in last. Anywhere else they paste as a deck list, and a deck list
  copied in another program pastes into a deck: a card the collection's sets
  don't have comes [by its name](#decks-from-and-to-other-programs).

A group's move is one step to [undo](#undo-in-a-deck), and never adds or
loses a card: one that doesn't fit (over 250 copies) moves nothing. The −
and + act on the card under the pointer, and a double-click moves that copy
alone.

#### Undo in a deck

**Edit ▸ Undo** (`⌘Z`; Ctrl elsewhere) and **Redo** (`⌘⇧Z`) take back and
repeat every change of a deck's cards: adding, moving and removing, basic
lands, Suggest Lands, a sort, a layout and an arrangement, each one step. The steps
are the deck's own. They stay while you work in other tabs, close the
deck's and open it again, or move the deck, until Play Mode closes, and a
card dropped on a closed deck in the sidebar is one too. Only the cards go
back: a new name, notes or a flag stay.

A change made by anyone else (the agent, a sync, another window, or you in
the deck's TOML) that changes the cards ends the steps before it, so an undo
never brings back a deck from before someone else's change. An answer of the
agent's that only sorts the deck or puts its cards in other columns is a
step like your own. The TOML view
has its own undo, of the text.

The sidebar right of the preview (**◨ Commands**, as a card's) has, from the top:

- a large image of the last card hovered, showing both sides of double-faced cards;
- the deck's flag and its last comments, if it is flagged for review;
- **Checks**: a card that isn't **legal** in the collection (in red: outside
  its sets or [format rules](magic-sets.md#add-format), banned, or over the
  restricted limit), more than four copies of a card, a main deck
  under 60 cards, a sideboard over 15, a card no known set has. They never
  stop you saving or playing; a game draws on the format's sets and every
  set the decks name;
- **Deck**: **Draw Seven** (or H) shows a sample hand from the main deck, a
  new one each time (Escape puts it away); **Play This Deck** opens the
  setup in a new **Games** tab with the deck in seat 1: pick the
  opponent's deck, from any collection, and who plays it, and start;
  **Duplicate Deck…**, **Rename Deck…**, **Copy Deck List** and **Export to
  Cockatrice (.cod)…**.

With the sidebar closed, the card under the pointer shows beside it: the
image alone, clearly larger than the card and turned to be read if it lies
on its side. It goes where the pointer goes, always whole in the window.

A deck's `notes` (what it is trying to do; an LLM opponent playing it is
told them) are in its file: write them in its **TOML** view, or ask the
agent to ([deck files](deck-format.md)).

The sidebar's commands, and **Suggest Lands**, are in the **Decks** menu.
How the deck is made up (its size, lands, creatures, mana curve and colors)
is in its collection's [Collection overview](#the-collection-overview).

The preview saves each change half a second after the last one (at once
when its last tab closes), and the collection records the deck in its history
once the edits settle ("Save deck Burn"). When the deck's file changes on
disk while it is open (a hand edit, another app), the preview reads it
again. It never saves over a change made elsewhere: when another window
or app saved the deck while you edited it, or its file no longer reads,
that file is left as it is and your edits become a deck of their own,
"Burn (your version)", open from then on in the same tab (the next such
copy is "Burn (your version 2)"; Play This Deck then plays it, and New
Game says why seat 1 is that deck); a deck deleted elsewhere while you
edit it is saved again. The preview says which happened, and you keep or
delete either deck. When edits can't be saved at all, nothing half-made
is left: the preview says so and keeps them open, trying again with your
next edit. Closing its tab or Play Mode then waits once, in the deck's
tab, to say so; closing again (or **Close Anyway**) keeps the edits in
the archive as "Burn (unsaved edits)", to restore as a deck of their own. A quit can't wait: the edits are kept the same way, and Play Mode
says so when it next opens. If not even the Play library can be written,
they go to a file in the system's temporary folder, and Play Mode names
that file when it next opens. Without an edit of yours it writes nothing:
a deck deleted elsewhere stays deleted (**Restore** beside the notice
brings it back), and a file that no longer reads is left alone until it
reads again.

### Tabs, splits and the agent

Tabs, splits, dragging and pinning are the editor's
([Tabs and panes](development.md#tabs-and-panes)), and so is **View ▸
Editor Layout**. The tabs, splits, open folders and widths come back when
Play Mode next opens.

The agent panel on the right (**Focus Agent**, **Toggle Agent Panel**) is
the editor's too, with chats of the Play library's own. It knows the
collections and decks, the open deck with its facts and checks, the other open
decks and the open format's cards, and it changes decks when you ask:
"build a red-green deck from this format", "fix the mana base", "move the
six weakest cards to the sideboard". It makes, renames, copies and archives
decks, changes their cards, basic lands and notes, and makes collections and
picks their sets. "Suggest lands" gives any deck
what the button does, to 60 cards or as many as you say. It reads and
compares any of your decks, open or not ("which of my decks need work?"), and
gives the odds of a draw, which the app counts exactly: "how likely are two
lands and a two-drop by turn two?", "show me five opening hands". "What changed in this deck?" and
"take back yesterday's version" work from its history. "Swap Shock for Lightning
Strike in all my decks" shows what changes in which deck and waits for your
yes; "what could replace Shock?" finds cards of the same role. Paste a deck list under "make a deck
of this list" and it becomes a deck, what the format lacks kept by name. It reads a deck's whole review and replies in it when you
ask it to; resolving one is yours. It lays a section out too: "sort the sideboard by color",
"put the removal in column 3", "lands on the second row", "creatures left,
spells right" (everything you don't name stays where it lies, and a sorted
section becomes columns arranged by hand; a **Free** section is left alone).
It moves and copies decks and folders of them: "move this deck to Modern",
"copy the folder Aggro to Pauper"; it makes, renames and (when empty)
removes folders, renames collections, and brings a deck back from the archive
("restore Burn"), asking which when several had the name. When a move takes decks from others, out of
a shared collection, the app asks you first, and nothing moves before you answer. What it changed is listed under its answer, with
**↶ Undo this reply** (and then **↷ Redo**); it is one step of the collection's
history (a deck or folder moved is a step of its own), and the app
checks it against the deck's own Checks and asks the agent once to fix what
it got wrong. It never changes a set or its cards, and nothing is deleted:
an archived deck is in the **Archive**. Details:
[Decks](agent.md#decks).

### Libraries from before deck collections

Older libraries are moved over when they are opened, once; nothing is
deleted, and a move cut short goes on the next time.

- **Formats.** A collection used to be called a format: its folder was in
  `formats/`, and its name in `format.toml`. The folders move to
  `collections/`, whole, and each gets its `collection.toml` with the name:
  one commit in its own history, "Put the collection's name in
  collection.toml". Every version of every deck stays where its History
  shows it; open tabs, the archive, saved games and review threads go on
  working. A shared one gets the same commit, which its next sync uploads;
  two people who each move theirs over merge cleanly.
- **One history.** Before each had a history of its own, the library's had
  them all. Each gets its part of that ([below](#where-things-are-saved)).
- **The constructed pool.** Before that there was one pool (the sets turned
  on under Constructed in Play Mode) and every deck was in the library's
  `decks/`. Its decks, each file whole, move into a collection of the pool's
  sets, named after them (or, with no set turned on, of the sets the decks
  name): "Move the constructed decks into collection SWE + NOR". A deck from
  then restored from the archive joins that collection too. Games played
  before keep their decks' cards as they were played.

## Where things are saved

Everything saves as it goes; there is nothing to save by hand.

**Limited, in the set.** Each draft autosaves as versioned JSON in
`drafts/<id>.json` in the set, and each limited game in `games/<id>.json`,
**not** in the private `.mtg/` cache. They are recorded in the set's
history like any edit:

- While an editor window has the set open, that editor records them and
  syncs them to GitHub with your other edits, as usual.
- While none has, Play Mode records them itself, once the edits settle,
  and only them: the set's other changes wait for its next editor. A
  shared set gets them on GitHub the next time it is open in an editor.
  Play Mode never takes the set's lock (another app may have it open:
  then that app records them), and never writes anything in a set but
  its `drafts/` and `games/` files (and caches in `.mtg/`).

Anyone who can read the set repository can inspect a draft's log,
including unopened packs, even when the UI hides them. Avoid editing the
same draft from two machines at once.

**The Play library.** Constructed collections, decks and games, and the sets
Play Mode knows, live in a folder of their own with a history of its own
(in its `.mtg/`): `play` in the app's data folder (`~/Library/Application
Support/mtg-ai-set-creator/play` on macOS; `MTG_PLAY_DIR` puts it
elsewhere, [cli.md](cli.md)). In it:

```
play/
├── sets.toml                     the sets by code, their folders, those added to Limited, the one last opened there
├── collections/
│   └── SWE + NOR/                a collection's folder, named after the collection: a git repository
│       ├── collection.toml       its name
│       ├── format.toml           its format: the sets its decks may use
│       ├── reviews/<deck>/*.md   its decks' review threads
│       ├── decks/
│       │   ├── Burn.toml         a deck, named after the deck (deck-format.md)
│       │   └── Aggro/Burn.toml   a deck in a folder
│       └── .mtg/history.git      its history (.git once it is shared)
├── games/<id>.json               constructed games
├── .mtg/limited/                 Limited's tabs, filters and widths: this computer's own
├── .mtg/Active Games/<id>.resume local links to unfinished games
└── .mtg/                         the library's own history, the archive, deleted collections
```

**Each collection is a git repository of its own**, made with it, kept as a
set's is: in `.mtg/history.git` in its folder while it is yours alone, in a
normal `.git` once it is shared
([development.md](development.md#each-collections-repository)). The library's
own history keeps `sets.toml` and the games.

A library from before each had its own had one history for all of it.
Opening it gives each collection its part: every version of its decks, with
who made it and when, also from before the collection was renamed, the deck
moved there from another or there were any at all. The old history stays as
it is, with one last step, "Keep each collection's history in its own
folder". Without git that waits, the decks usable meanwhile.

`collection.toml` holds what is about the collection: its name (`name = "SWE
+ NOR"`). `format.toml` holds its format: the codes of the sets
(`sets = ["SWE", "NOR"]`), the optional [official preset](magic-sets.md#add-format),
and in a shared one what they are called
(`[set_names]`, `SWE = "Swedish Tales"`; never where they are). Play Mode
finds the collections by these files, and keeps fields in both that it
doesn't know. Deck files: [deck-format.md](deck-format.md). Nothing of the
library is synced but the collections you share. When
the folder can't be made or opened, there is no Constructed, and Limited
works but can't remember the sets you add and your tabs. Its status bar says
so: make the folder writable, or point `MTG_PLAY_DIR` at
another folder, and open Play Mode again.

**Play Mode's window** keeps its size and position beside the recent
sets (`play-window.toml`).

The file contains the format, deal, run hashes, frozen card data, keyword text,
seed, guide, watched copies, each seat's offers, picks and decision source,
public explanations, strategy updates, current working deck (and where
the deck builder shows each card) and saved builds with their
assessments. It doesn't embed image files, provider
credentials, raw CLI responses or private model reasoning. The app checks
pack rotation, copy ownership and build legality when reopening a draft.

## What a draft is frozen to

A draft keeps the version of the set it was dealt from: editing the set
while drafting (Edit Card stays available) never changes the draft in
progress, nor a game.

- The cards' text and numbers are frozen in the draft file when it is
  dealt, and so is the keywords' text the bots read.
- Everything else a card is drawn from stays in the set: its art and
  finished image, the card template (`template/`), `set.toml` (set
  symbol, code, language, card types) and the keywords' reminder text.
  So when a draft is dealt, the app first records those files in the
  set's history if they changed since the last version (only those, as
  the editor would record them anyway), and the draft file keeps that
  version's commit id (`commit` in its deal). The Start button says
  "Dealing…" meanwhile; if the history takes more than five seconds, the
  draft is dealt without a version.
- A game keeps the version of its set when it starts (`commit`), dealt
  the same way. A game of two decks from one draft keeps the draft's
  version instead, with the set's tokens as of that version and the
  keywords as the draft dealt them, so a card edited since the draft
  shows its old text and its old art together (if that version's
  tokens can't be read, they are the set's as it is now). A constructed
  game keeps one version per set its cards come from (`set_commits`, by
  set code), and each card is drawn from its own set's; added basic
  lands and made-up tokens are drawn as before.
- While nothing the cards are drawn from has changed since, they are
  drawn from the set itself. Once something has (an art file is painted
  over, the template, `set.toml` or a keyword is edited), the app writes
  the files those cards need, as they were, to
  `.mtg/snapshots/<commit>/` in the set and draws the cards from there.
  A new art version, or a card pointed at another one, changes nothing:
  the dealt card keeps the art it was dealt with. A meld card's back
  drawn from another card keeps the art that card named.
- The app compares the set with a draft's or game's version in the
  background: opening one, its cards show the set as it is now for a
  moment, then as dealt.
- Snapshots are a cache in `.mtg/`, never recorded or synced. Whenever
  one is written, those no draft or game of the set names are deleted
  once unused for an hour (a constructed game's is named only in the
  Play library), and so are those unused for 30 days; past 1 GiB in
  all, the least recently used go first. One a draft or game is drawn
  from, in any copy of the app, is never deleted (each holds a lock on
  it, `.mtg/snapshots/.locks/`). A draft whose snapshot was deleted
  writes it again when opened. In a folder OneDrive keeps, OneDrive
  uploads the snapshots like any other file (up to 1 GiB of them). The
  locks don't reach other computers, so the cleanup on one can delete a
  snapshot that a draft or game open on another is drawn from.
- Nothing put in a set's `.mtg/` by someone else is followed or used: a
  set from GitHub could carry files there. A `.mtg` that is a link is
  never followed; inside it, a link or file where a snapshot's
  folder belongs is replaced by a folder, and a snapshot keeps only
  files of the version (or copies of the set's file as it is now); a set
  whose repository records files under `.mtg/` gets no snapshots. A
  folder OneDrive keeps counts as a folder.
- Drafts and games from before versions were kept, and those dealt in a
  set whose history couldn't record one (no git, a read-only folder),
  are drawn from the set as it is now, as before, and a line on the
  draft table or the game table says so ("Not pinned to a set version:
  …"). Files a sync conflict holds back are never recorded, so cards
  follow those as they are until the conflict is settled. In a set an
  editor of this app has open, the deal is recorded through that
  editor's history; in a set another app has open, nothing is recorded:
  the deal keeps the newest version, and the changed files its cards use
  are followed as they are (`live` in the deal or game), as are files
  that keep changing while the deal is recorded. Recording never makes
  the window wait: dealing waits five seconds at most, then deals without
  a version. In a set opened from GitHub, old versions download when
  first needed, one download per set at a time, for as long as GitHub
  keeps sending them, ten minutes at most, and stop when the draft or
  game is closed; if GitHub stops for 45 seconds or takes longer, or
  can't be reached, the current file stands in, the table's line says
  how many and which of the two, and what did come is kept for the next
  time the draft opens. A file this disk can't hold is
  left out, and the line says so.
