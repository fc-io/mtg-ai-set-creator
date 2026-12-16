# Compare Magic set editors

[Card design](#card-design) · [Set planning](#set-planning) ·
[Collaboration and publishing](#collaboration-and-publishing) · [AI assistance](#ai-assistance) ·
[Boosters and drafting](#boosters-and-drafting) · [Deck building and playtesting](#deck-building-and-playtesting) ·
[Import](#import) · [Export](#export) · [Printing](#printing)

| Editor | Release dates and history | Editing interface | Platform support |
| --- | --- | --- | --- |
| [Card Set Creator](../README.md) | [First release](https://github.com/fc-io/mtg-ai-set-creator/releases/tag/v0.1.0) on 22 Nov 2026. [v0.1.6](https://github.com/fc-io/mtg-ai-set-creator/releases/tag/v0.1.6) on 13 Dec 2026. | Switch between a card's TOML and live preview. Browse a grid of cards or edit by chat with an optional AI agent. | [Desktop downloads](../README.md#download) for Windows (x64), macOS (Apple silicon) and Linux (x64 and ARM64). |
| [Magic Set Editor](https://magicseteditor.boards.net/) | [MSE 2 alpha](https://sourceforge.net/projects/magicseteditor/files/Magic%20Set%20Editor%202/0.0.1%20alpha/) on 27 Jun 2005. [Community installer updated to v2.6.3](https://github.com/MagicSetEditorPacks/Installer-Pack/commit/0dd46a91ea771c0fb61703cb4ffd3342e2b07a4c) on 9 Sep 2026. | Edit fields on the card. Switch tabs to change frames, inspect statistics or generate packs. | [Windows bundles](https://github.com/MagicSetEditorPacks/Full-Magic-Pack), [Linux Flatpak](https://flathub.org/apps/io.github.twanvl.MagicSetEditor2) (v2.1.2) and [source builds](https://github.com/G-e-n-e-v-e-n-s-i-S/MagicSetEditor2#building-on-linux--freebsd) for Linux, FreeBSD and macOS. |
| [SetForger](https://setforger.com/) | [Terms dated Apr 2026](https://setforger.com/terms). | Click a field on the card to edit it. Changes save automatically. Draft with friends or bots and play on a shared board. | Web browser. Sign in to create or edit cards. |

The [original Magic Set Editor](https://www.twanvl.nl/software/) dates
back to 2001. The table lists its successor, MSE 2. Release dates use UTC.
The date for SetForger is when its terms were updated, not a confirmed
launch date.

## Features

**Yes** means the editor supports the feature. **Partial** means it covers
only part of the task, as explained [below](#how-the-editors-differ).
**No** means we found no documented support in the editor or its standard
packages. Checked 16 December 2026.

[Yes]: badges/yes.svg
[Partial]: badges/partial.svg
[No]: badges/no.svg

### Card design

| Feature | Card Set Creator | Magic Set Editor | SetForger |
| --- | :---: | :---: | :---: |
| Create original cards | ![Yes] | ![Yes] | ![Yes] |
| Edit fields directly on the card | ![No] | ![Yes] | ![Yes] |
| Save card edits automatically | ![Yes] | ![No] | ![Yes] |
| Built-in frames for planeswalkers, Sagas and Battles | ![Yes] | ![Yes] | ![Yes] |
| Design double-faced cards | ![Yes] | ![Yes] | ![Yes] |
| Custom card frames and layouts | ![Yes] | ![Yes] | ![Partial] |
| Keep [alternate art](card-format.md#art-versions) on the same card | ![Yes] | ![No] | ![Yes] |
| Custom keywords and reminder text | ![Yes] | ![Yes] | ![Yes] |
| Generate token cards from rules text | ![Yes (via AI)](badges/yes-via-ai.svg) | ![No] | ![Yes (built-in)](badges/yes-built-in.svg) |

### Set planning

| Feature | Card Set Creator | Magic Set Editor | SetForger |
| --- | :---: | :---: | :---: |
| Organise cards into sets | ![Yes] | ![Yes] | ![Yes] |
| Assign card rarities | ![Yes] | ![Yes] | ![Yes] |
| Use a [custom set symbol](templates.md#set-symbol) | ![Yes] | ![Yes] | ![Yes] |
| Search and filter cards | ![Yes] | ![Yes] | ![Yes] |
| Set statistics | ![Yes] | ![Yes] | ![Yes] |
| Mana curve analysis | ![Yes] | ![Yes] | ![Yes] |
| Set skeletons | ![Yes] | ![Partial] | ![No] |
| Track progress against [numerical goals](set-format.md#goals) | ![Yes] | ![No] | ![No] |

### Collaboration and publishing

| Feature | Card Set Creator | Magic Set Editor | SetForger |
| --- | :---: | :---: | :---: |
| Multiple designers can edit one set | ![Yes] | ![No] | ![Yes] |
| [Comment on individual cards](card-format.md#review-threads) | ![Yes] | ![No] | ![Yes] |
| Publish a visual spoiler on the web | ![No] | ![Partial] | ![Yes] |
| Browse other designers' sets in a public gallery | ![No] | ![No] | ![Yes] |
| Built-in Git version history | ![Yes] | ![No] | ![No] |

### AI assistance

| Feature | Card Set Creator | Magic Set Editor | SetForger |
| --- | :---: | :---: | :---: |
| AI card design | ![Yes] | ![No] | ![No] |
| AI artwork generation | ![Yes] | ![No] | ![No] |
| AI balance checks | ![Yes] | ![No] | ![No] |
| Automated set translation | ![Yes] | ![No] | ![No] |

### Boosters and drafting

| Feature | Card Set Creator | Magic Set Editor | SetForger |
| --- | :---: | :---: | :---: |
| Generate random boosters | ![Yes] | ![Yes] | ![Yes] |
| Custom booster slots | ![Yes] | ![Yes] | ![Yes] |
| Open a pack with animated card reveals | ![No] | ![No] | ![Yes] |
| Generate Sealed pools | ![Yes] | ![Yes] | ![Yes] |
| Draft online with friends | ![No] | ![No] | ![Yes] |
| Draft against bots | ![No] | ![No] | ![Yes] |
| Mix sets in a Chaos Draft | ![No] | ![No] | ![Yes] |

### Deck building and playtesting

| Feature | Card Set Creator | Magic Set Editor | SetForger |
| --- | :---: | :---: | :---: |
| Build a deck from a draft or Sealed pool | ![No] | ![No] | ![Yes] |
| Build and save Constructed and Commander decks | ![No] | ![No] | ![Yes] |
| Playtest a deck solo in the editor | ![No] | ![No] | ![Yes] |
| Play with friends on a shared board in real time | ![No] | ![No] | ![Yes] |

### Import

- **Card Set Creator** can [import a Magic Set Editor `.mse-set`](mse-guide.md#import-an-mse-set)
  to keep editing the cards in a new or existing set. To preserve a custom
  frame when printing, use a finished card image with [`card_image`](card-format.md#a-card).
- **Magic Set Editor** can open a [`.mse-set` exported by Card Set Creator](mse-guide.md#export-a-set-to-mse)
  to edit the cards with MSE's templates. Its deprecated [Image Only style](https://github.com/MagicSetEditorPacks/Full-Magic-Pack/blob/main/data/magic-m15-imageupload.mse-style/style)
  lets you reuse a finished card face instead.
- **SetForger** can [import a finished card image](https://setforger.com/documentation#card-styles)
  from either editor. Players see the original art, frame and text in a
  draft, but SetForger doesn't turn the text into editable fields. For
  search, deck building and playtesting, enter the name, mana cost and
  rules text by hand on the card's **Base** printing.

### Export

| Destination or output | Card Set Creator | Magic Set Editor | SetForger |
| --- | --- | --- | --- |
| [Cockatrice](https://github.com/Cockatrice/Cockatrice/wiki/Custom-Cards-%26-Sets) | ![Yes], [XML v4](development.md#exporting) and optional PNGs | [XML v4](https://github.com/MagicSetEditorPacks/Full-Magic-Pack/blob/main/data/magic-cockatrice-v2.mse-export-template/export-template) and optional images | ![No] |
| [Draftmancer](https://draftmancer.com/cubeformat.html) | Not yet ([export plan](draftmancer-plan.md)) | ![Yes], with a [community export template](https://github.com/mse-cgs/mse-cgs.github.io#readme) | ![No] |
| Individual card images in bulk | [PNG](cli.md#render) | PNG or JPEG | ![No] |
| Print-ready PDF | [![Yes]](print-runs.md#the-pdf) | System PDF printer, if available | [![Yes]](https://setforger.com/documentation#export) |

Card Set Creator can also [export an editable set to Magic Set Editor (MSE)](mse-guide.md#export-a-set-to-mse).
The `.mse-set` file can include art and custom keywords, but some layouts
and styles may change [when moving between editors](mse-guide.md#going-back-and-forth).

Magic Set Editor's Cockatrice template comes with
the [Full Magic Pack](https://github.com/MagicSetEditorPacks/Full-Magic-Pack).
Install the Draftmancer template separately.
SetForger documents [copying a deck list as text](https://setforger.com/documentation#decks),
but not downloading an editable set or a batch of individual card images.

### Printing

| Feature | Card Set Creator | Magic Set Editor | SetForger |
| --- | :---: | :---: | :---: |
| Printable card sheets | ![Yes] | ![Yes] | ![Yes] |
| Print custom card backs | ![Yes] | ![No] | ![Yes] |
| [Ordered print runs](print-runs.md#print-run-files) | ![Yes] | ![No] | ![No] |
| [Deal from the same ordered runs across packs](print-runs.md#collation) | ![Yes] | ![No] | ![No] |
| [Size print runs for a given number of packs](print-runs.md#sizing-size-runs-for-n-boosters) | ![Yes] | ![No] | ![No] |
| [Report shortages and leftover copies](print-runs.md#warnings) | ![Yes] | ![No] | ![No] |
| [Print a PDF with booster boundaries marked](print-runs.md#the-pdf) | ![Yes] | ![No] | ![No] |

## How the editors differ

- **Card Set Creator** stores [one text file per card](writing-toml.md).
  Its [set overview](features.md) highlights gaps against your goals.
  You can ask the optional [AI agent](agent.md) to read the set's rules
  text and create any missing [token cards](card-types.md#token).
  You can also [share a set on GitHub](github.md).
- **Magic Set Editor** can [export a spoiler as HTML](https://github.com/twanvl/MagicSetEditor2)
  for you to host yourself.
  Its [Skeleton Extractor](https://github.com/MagicSetEditorPacks/Full-Magic-Pack/blob/main/data/magic-skeleton-extractor.mse-export-template/export-template)
  exports existing cards for planning. Its [pack generator](https://github.com/G-e-n-e-v-e-n-s-i-S/MagicSetEditor2/blob/main/src/data/pack.cpp)
  uses weighted pools and shuffles the cards when drawing without
  replacement.
- **SetForger** lets you edit cards in place using [preset frames](https://setforger.com/documentation#card-types)
  and invite other designers to [work on your set](https://setforger.com/documentation#collaboration).
  You can [draft with friends or bots](https://setforger.com/documentation#drafting),
  build a deck from your picks and [play it in the browser](https://setforger.com/playtest).
