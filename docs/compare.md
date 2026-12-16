# Compare Magic set editors

All four editors let you design a set and generate boosters. For a paper
draft, the difference is [how they turn a set into packs](#how-boosters-use-print-runs).

| Editor | Release dates and history | Editing interface | Platform support |
| --- | --- | --- | --- |
| [Card Set Creator](../README.md) | [First release](https://github.com/fc-io/mtg-ai-set-creator/releases/tag/v0.1.0) on 22 Nov 2026. [v0.1.6](https://github.com/fc-io/mtg-ai-set-creator/releases/tag/v0.1.6) on 13 Dec 2026. | Switch between a card's TOML and live preview. Browse a grid of cards or edit by chat with an optional AI agent. | [Desktop downloads](../README.md#download) for Windows (x64), macOS (Apple silicon) and Linux (x64 and ARM64). |
| [Magic Set Editor](https://magicseteditor.boards.net/) | [MSE 2 alpha](https://sourceforge.net/projects/magicseteditor/files/Magic%20Set%20Editor%202/0.0.1%20alpha/) on 27 Jun 2005. [Community installer updated to v2.6.3](https://github.com/MagicSetEditorPacks/Installer-Pack/commit/0dd46a91ea771c0fb61703cb4ffd3342e2b07a4c) on 9 Sep 2026. | Edit fields on the card. Switch tabs to change frames, inspect statistics or generate packs. | [Windows bundles](https://github.com/MagicSetEditorPacks/Full-Magic-Pack), [Linux Flatpak](https://flathub.org/apps/io.github.twanvl.MagicSetEditor2) (v2.1.2) and [source builds](https://github.com/G-e-n-e-v-e-n-s-i-S/MagicSetEditor2#building-on-linux--freebsd) for Linux, FreeBSD and macOS. |
| [SetForger](https://setforger.com/) | [Terms dated Apr 2026](https://setforger.com/terms). | Click a field on the card to edit it. Changes save automatically. Draft with friends or bots and play on a shared board. | Web browser. Sign in to create or edit cards. |
| [Multiverse](https://www.magicmultiverse.net/about) | [User registrations in Oct 2010](https://www.magicmultiverse.net/users). | Fill in a card-shaped form or import a CSV file. Plan the set in a skeleton and track feedback on each card. | Web browser. Sign in to create a set. |

The [original Magic Set Editor](https://www.twanvl.nl/software/) dates
back to 2001. The table lists its successor, MSE 2. Release dates use UTC.
For SetForger and Multiverse, the dates refer to public records. Their
exact launch dates are unconfirmed.

## Features

**Yes** means the editor supports the feature. **Partial** means it covers
only part of the task, as explained below. **No** means we found no
documented support in the editor or its standard packages. Checked
16 December 2026.

| Feature | Card Set Creator | Magic Set Editor | SetForger | Multiverse |
| --- | :---: | :---: | :---: | :---: |
| Create original cards | Yes | Yes | Yes | Yes |
| Organise cards into sets | Yes | Yes | Yes | Yes |
| Custom card frames and layouts | Yes | Yes | Partial | Partial |
| Custom keywords and reminder text | Yes | Yes | Yes | Yes |
| Search and filter cards | Yes | Yes | Yes | Yes |
| Set statistics | Yes | Yes | Yes | Partial |
| Mana curve analysis | Yes | Yes | Yes | Partial |
| Set skeletons | Yes | Partial | No | Yes |
| Track progress against [numerical goals](set-format.md#goals) | Yes | No | No | No |
| Export individual card images in bulk | Yes | Yes | No | No |
| Printable card sheets | Yes | Yes | Yes | Partial |
| Publish a visual spoiler on the web | No | Partial | Yes | Yes |
| Export a set to an external play client | Yes | Yes | No | No |
| Multiple designers can edit one set | Yes | No | Yes | Yes |
| Built-in Git version history | Yes | No | No | No |
| AI card design | Yes | No | No | No |
| AI artwork generation | Yes | No | No | No |
| AI balance checks | Yes | No | No | No |
| Automated set translation | Yes | No | No | No |
| Built-in multiplayer drafting | No | No | Yes | No |
| Built-in gameplay testing | No | No | Yes | No |
| Generate random boosters | Yes | Yes | Yes | Yes |
| Generate Sealed pools | Yes | Yes | Yes | Partial |
| **Custom boosters** | **Yes** | **Yes** | **Yes** | **Partial** |
| **Ordered print runs** | **Yes** | **No** | **No** | **No** |
| **Deal from the same ordered runs across packs** | **Yes** | **No** | **No** | **No** |
| Size print runs for a given number of packs | Yes | No | No | No |
| Report shortages and leftover copies | Yes | No | No | No |
| Print a PDF with booster boundaries marked | Yes | No | No | No |

## How boosters use print runs

A **custom booster** specifies what goes in each slot. An **ordered print
run** specifies the sequence of physical copies that feed those slots.
Card Set Creator [deals from the same runs across packs](print-runs.md#collation).
Each printed copy can go into only one booster in the batch.

For an eight-player draft with three packs each, you need 24 boosters.
With ten commons per pack, that's 240 common cards. If one run feeds the
common slots, the second pack picks up where the first left off.

In Card Set Creator, **Size runs for N** works out the quantities for each
run. You can [check for shortages and leftovers](print-runs.md#warnings)
and [print the cards in booster order](print-runs.md#the-pdf).
The page footer marks where each booster starts, even in the middle of
a page.

## How the editors differ

- **Card Set Creator** stores [one text file per card](writing-toml.md).
  Its [set overview](features.md) highlights gaps against your goals.
  [AI assistance](agent.md) is optional. You can [share a set on GitHub](github.md),
  [import or export an MSE set](mse-guide.md), or [export to Cockatrice](features.md#export) for play.
- **Magic Set Editor** offers a large [template collection](https://github.com/MagicSetEditorPacks/Full-Magic-Pack)
  and [HTML and game exports](https://github.com/twanvl/MagicSetEditor2).
  You can export a spoiler as HTML and host it yourself.
  Its [Skeleton Extractor](https://github.com/MagicSetEditorPacks/Full-Magic-Pack/blob/main/data/magic-skeleton-extractor.mse-export-template/export-template)
  exports existing cards for planning. Its [pack generator](https://github.com/G-e-n-e-v-e-n-s-i-S/MagicSetEditor2/blob/main/src/data/pack.cpp)
  uses weighted pools and shuffles the cards when drawing without
  replacement.
- **SetForger** offers [preset frames, booster slots and multiplayer play](https://setforger.com/documentation).
  It generates previews in bulk and exports printable PDFs. Its guide
  doesn't describe downloading the individual image files in bulk.
  Print sheets lay out cards for cutting, while booster settings control
  slot odds.
- **Multiverse** offers [frame choices and sortable card lists](https://www.magicmultiverse.net/help),
  [custom mechanics](https://www.magicmultiverse.net/cardsets/2395/mechanics)
  and [basic statistics](https://www.magicmultiverse.net/cards/20708).
  You can sort by mana value to inspect the curve. Its [virtual booster](https://www.magicmultiverse.net/cardsets/474/booster)
  has preset distributions and a printable view. To make a Sealed pool,
  generate the packs one at a time.
