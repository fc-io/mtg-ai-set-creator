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

<!-- The picture wrappers stop GitHub from linking each badge to its SVG. -->
[Yes]: badges/yes.svg
[Partial]: badges/partial.svg
[No]: badges/no.svg

### Card design

| Feature | Card Set Creator | Magic Set Editor | SetForger |
| --- | :---: | :---: | :---: |
| Create original cards | <picture>![Yes]</picture> | <picture>![Yes]</picture> | <picture>![Yes]</picture> |
| Edit fields directly on the card | <picture>![No]</picture> | <picture>![Yes]</picture> | <picture>![Yes]</picture> |
| Save card edits automatically | <picture>![Yes]</picture> | <picture>![No]</picture> | <picture>![Yes]</picture> |
| Built-in frames for planeswalkers, Sagas and Battles | <picture>![Yes]</picture> | <picture>![Yes]</picture> | <picture>![Yes]</picture> |
| Design double-faced cards | <picture>![Yes]</picture> | <picture>![Yes]</picture> | <picture>![Yes]</picture> |
| Custom card frames and layouts | <picture>![Yes]</picture> | <picture>![Yes]</picture> | <picture>![Partial]</picture> |
| Keep [alternate art](card-format.md#art-versions) on the same card | <picture>![Yes]</picture> | <picture>![No]</picture> | <picture>![Yes]</picture> |
| Custom keywords and reminder text | <picture>![Yes]</picture> | <picture>![Yes]</picture> | <picture>![Yes]</picture> |
| Generate token cards from rules text | <picture>![Yes (via AI)](badges/yes-via-ai.svg)</picture> | <picture>![No]</picture> | <picture>![Yes (built-in)](badges/yes-built-in.svg)</picture> |

### Set planning

| Feature | Card Set Creator | Magic Set Editor | SetForger |
| --- | :---: | :---: | :---: |
| Organise cards into sets | <picture>![Yes]</picture> | <picture>![Yes]</picture> | <picture>![Yes]</picture> |
| Assign card rarities | <picture>![Yes]</picture> | <picture>![Yes]</picture> | <picture>![Yes]</picture> |
| Use a [custom set symbol](templates.md#set-symbol) | <picture>![Yes]</picture> | <picture>![Yes]</picture> | <picture>![Yes]</picture> |
| Search and filter cards | <picture>![Yes]</picture> | <picture>![Yes]</picture> | <picture>![Yes]</picture> |
| Set statistics | <picture>![Yes]</picture> | <picture>![Yes]</picture> | <picture>![Yes]</picture> |
| Mana curve analysis | <picture>![Yes]</picture> | <picture>![Yes]</picture> | <picture>![Yes]</picture> |
| Set skeletons | <picture>![Yes]</picture> | <picture>![Partial]</picture> | <picture>![No]</picture> |
| Track progress against [numerical goals](set-format.md#goals) | <picture>![Yes]</picture> | <picture>![No]</picture> | <picture>![No]</picture> |

### Collaboration and publishing

| Feature | Card Set Creator | Magic Set Editor | SetForger |
| --- | :---: | :---: | :---: |
| Multiple designers can edit one set | <picture>![Yes]</picture> | <picture>![No]</picture> | <picture>![Yes]</picture> |
| [Comment on individual cards](card-format.md#review-threads) | <picture>![Yes]</picture> | <picture>![No]</picture> | <picture>![Yes]</picture> |
| Publish a visual spoiler on the web | <picture>![No]</picture> | <picture>![Partial]</picture> | <picture>![Yes]</picture> |
| Browse other designers' sets in a public gallery | <picture>![No]</picture> | <picture>![No]</picture> | <picture>![Yes]</picture> |
| Built-in Git version history | <picture>![Yes]</picture> | <picture>![No]</picture> | <picture>![No]</picture> |

### AI assistance

| Feature | Card Set Creator | Magic Set Editor | SetForger |
| --- | :---: | :---: | :---: |
| AI card design | <picture>![Yes]</picture> | <picture>![No]</picture> | <picture>![No]</picture> |
| AI artwork generation | <picture>![Yes]</picture> | <picture>![No]</picture> | <picture>![No]</picture> |
| AI balance checks | <picture>![Yes]</picture> | <picture>![No]</picture> | <picture>![No]</picture> |
| Automated set translation | <picture>![Yes]</picture> | <picture>![No]</picture> | <picture>![No]</picture> |

### Boosters and drafting

| Feature | Card Set Creator | Magic Set Editor | SetForger |
| --- | :---: | :---: | :---: |
| Generate random boosters | <picture>![Yes]</picture> | <picture>![Yes]</picture> | <picture>![Yes]</picture> |
| Custom booster slots | <picture>![Yes]</picture> | <picture>![Yes]</picture> | <picture>![Yes]</picture> |
| Open a pack with animated card reveals | <picture>![No]</picture> | <picture>![No]</picture> | <picture>![Yes]</picture> |
| Generate Sealed pools | <picture>![Yes]</picture> | <picture>![Yes]</picture> | <picture>![Yes]</picture> |
| Draft online with friends | <picture>![No]</picture> | <picture>![No]</picture> | <picture>![Yes]</picture> |
| Draft against bots | <picture>![No]</picture> | <picture>![No]</picture> | <picture>![Yes]</picture> |
| Mix sets in a Chaos Draft | <picture>![No]</picture> | <picture>![No]</picture> | <picture>![Yes]</picture> |

### Deck building and playtesting

| Feature | Card Set Creator | Magic Set Editor | SetForger |
| --- | :---: | :---: | :---: |
| Build a deck from a draft or Sealed pool | <picture>![No]</picture> | <picture>![No]</picture> | <picture>![Yes]</picture> |
| Build and save Constructed and Commander decks | <picture>![No]</picture> | <picture>![No]</picture> | <picture>![Yes]</picture> |
| Playtest a deck solo in the editor | <picture>![No]</picture> | <picture>![No]</picture> | <picture>![Yes]</picture> |
| Play with friends on a shared board in real time | <picture>![No]</picture> | <picture>![No]</picture> | <picture>![Yes]</picture> |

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
| [Cockatrice](https://github.com/Cockatrice/Cockatrice/wiki/Custom-Cards-%26-Sets) | <picture>![Yes]</picture>, [XML v4](development.md#exporting) and optional PNGs | [XML v4](https://github.com/MagicSetEditorPacks/Full-Magic-Pack/blob/main/data/magic-cockatrice-v2.mse-export-template/export-template) and optional images | <picture>![No]</picture> |
| [Draftmancer](https://draftmancer.com/cubeformat.html) | Not yet ([export plan](draftmancer-plan.md)) | <picture>![Yes]</picture>, with a [community export template](https://github.com/mse-cgs/mse-cgs.github.io#readme) | <picture>![No]</picture> |
| Individual card images in bulk | [PNG](cli.md#render) | PNG or JPEG | <picture>![No]</picture> |
| Print-ready PDF | <picture>![Yes]</picture> | System PDF printer, if available | <picture>![Yes]</picture> |

PDF guides: [Card Set Creator](print-runs.md#the-pdf) · [SetForger](https://setforger.com/documentation#export)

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
| Printable card sheets | <picture>![Yes]</picture> | <picture>![Yes]</picture> | <picture>![Yes]</picture> |
| Print custom card backs | <picture>![Yes]</picture> | <picture>![No]</picture> | <picture>![Yes]</picture> |
| [Ordered print runs](print-runs.md#print-run-files) | <picture>![Yes]</picture> | <picture>![No]</picture> | <picture>![No]</picture> |
| [Deal from the same ordered runs across packs](print-runs.md#collation) | <picture>![Yes]</picture> | <picture>![No]</picture> | <picture>![No]</picture> |
| [Size print runs for a given number of packs](print-runs.md#sizing-size-runs-for-n-boosters) | <picture>![Yes]</picture> | <picture>![No]</picture> | <picture>![No]</picture> |
| [Report shortages and leftover copies](print-runs.md#warnings) | <picture>![Yes]</picture> | <picture>![No]</picture> | <picture>![No]</picture> |
| [Print a PDF with booster boundaries marked](print-runs.md#the-pdf) | <picture>![Yes]</picture> | <picture>![No]</picture> | <picture>![No]</picture> |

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
