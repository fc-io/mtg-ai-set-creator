# Languages: a set in Swedish

> The [AI agent](agent.md) can do this for you: ask it to "translate the
> set", "translate this card's flavor text" or "always write 'enters
> tapped' as 'kommer in tappat'", and it writes the translations and
> records the word choices in the set's dictionary. The rest of this page
> is for when you want to do it by hand.

A set can be drawn and shown in another language than English: Swedish
first. English stays the card, and a translation layer on top is what
the cards show:

- **English is the card.** The type line decides the frame, the P/T box,
  nyx and snow frames, the layout (sagas, tokens, battles, classes), the
  overviews, goals, filters and print runs; the rules text the lints,
  keywords, levelers and split kinds. None of that reads a translation.
- **The app names cards as they're drawn.** Card tabs, Issues, the
  overviews and the pickers show the Swedish names
  ([Names in the app](#names-in-the-app)); file names stay as they are.
- **A translation is text over it.** Each card (and each face) can have a
  `[lang.sv]` table with its name, type line, rules text and flavor text
  in Swedish. What it leaves out falls back: the type line to the
  dictionary's word-by-word translation, the rest to English. The art
  prompt isn't printed and is for the image model, which follows
  English best, so it has one version, the card's own `art_prompt` in
  English, never a translated copy: the agent writes it in English even
  in a Swedish set, leaves it as it is when translating
  ([agent.md](agent.md)), and a lint flags one that isn't English
  ([`art-prompt-language`](set-format.md#lints)).
- **A dictionary** has the words the app writes by itself: type line
  words, Magic's keywords, the renderer's fixed text (the collector
  line's `SV`, a leveler's `NIVÅ`) and reminder text's numbers.

Magic has never been printed in Swedish, so the Swedish terms are this
app's own choices ([below](#the-dictionary)). Change any of them for your
set in its `locales/sv.toml`.

## Quick look

- **Switch the set**: `language = "sv"` in `set.toml`, or Language on
  its Preview ([below](#the-sets-language)).
- **Switch one card**: the **SV** button in a card tab's toolbar shows
  it in English (**EN**) and back.
- **Switch the names**: View ▸ Show Card Names in English names the
  cards in English in tabs, lists and pickers
  ([Names in the app](#names-in-the-app)).

The same card from the swe set, `language = "EN"` and `"sv"`:

![Giant of Hesterslid in English beside Jätten i Hesterslid in Swedish](screenshots/translation-en-sv.jpg)

Its translation is a table in its own file (art and art prompt left
out; [Translating a card](#translating-a-card)):

```toml
name = "Giant of Hesterslid"
mana_cost = "{4}{R}{R}"
type_line = "Creature — Giant"
rules_text = "When this creature enters, stonecast 3. Then stonecast 4."
flavor_text = "Two steeples, two bells. He broke the stone pin neatly in half."
power = "4"
toughness = "4"

[lang.sv]
name = "Jätten i Hesterslid"
type_line = "Gubbe — Jätte"
rules_text = "När den här gubben kommer in, utför Stenkast 3. Utför sen Stenkast 4."
flavor_text = "Två torn, två klockor. Han bröt vagnens tågsticka i två jämna delar."
```

The set's own words, over the app's built-in Swedish, in
`locales/sv.toml` (an excerpt; [The dictionary](#the-dictionary)):

```toml
[types]
Creature = "Gubbe"
Instant = "Snabbformel"

[reminder.this]
"this creature" = "denna gubbe"

[glossary]
"battlefield" = "brädet"
"target creature" = "targeta en gubbe"
"exile" = "exila"
```

## The set's language

```toml
# set.toml
language = "sv"     # left out (or "EN"): English
```

`language` is the language the cards are drawn and shown in, and its
code is on every card's collector line (`GLD • SV`). Pick it on
`set.toml`'s Preview, under **Language** (English, Svenska; any other
code a file names is listed too). Every card image follows it: the card
tabs, Cards, the set page, the Keywords page, print previews and PDFs,
`render` and the exports ([Exports](#exports)).

A card tab's preview has an **SV** button in its toolbar while the set
is in Swedish: click it (**EN**) to see the card in English, and again
for Swedish. It's the tab's own and isn't saved.

Play Mode's Constructed reads each set's cards in English and in the
set's language only: a collection's Cards overview, a deck, a game and
the agent draw them so and find a card by its English name or its name
in its set's language. The translations into other languages stay in
the files; change the set's `language` and its cards are read again in
the new one.

### Names in the app

Where you read cards as cards, a set in Swedish names them in Swedish:
the translation's name (`[lang.sv].name`), else the English, as the card
is drawn; type lines too, the translation's or else the dictionary's.

- **Card tabs**: the title (the tooltip adds the English name: `Jätten
  från Hesterslid · Giant of Hesterslid`), the Front · / Back · labels
  over both sides and the card sidebar's Face buttons.
- **Cards overview**: the back's name in a double-faced card's ⇋.
- **Issues**: the lint rows and the flagged cards.
- **Overviews**: the creature and mana cost overviews' card lists, the
  set page's archetype signposts.
- **The Keywords page** (the cards using a keyword) and **a lore page's
  cards**.
- **Pickers**: Go to File (`⌘P`), the agent's `@` and a print
  run's Add/Replace card list show the Swedish name and type line, sorted
  by it, and find a card by either name. The file tree's Search matches
  the translations too: a card by either name (each face's), its art
  images with it, and a keyword, card type or art style by its own
  translated name ("Stenkast" finds `keywords/stonecast.toml`).

**View ▸ Show Card Names in English** switches all of these to English,
and **Show Card Names in Swedish** back; it's Settings ▸ Appearance ▸
Card names ([settings.md](settings.md)), the same for every set, and
shows only while the open set is in another language.

What's about the files, not the cards, stays as the files have it: the
file tree's file names (a card's row has both names as its tooltip),
history and commit messages, the agent's list of changes and chat (its
changes are to the English fields and `[lang.sv]`), print run and
booster sheets (cards there go by their English names, as their ids do),
lints' messages, the art batch list (art goes by the English name),
exports and the agent's prompts. Editing doesn't change either: the
editor and the card's fields are the English, with `[lang.sv]` as its
own table.

## Translating a card

```toml
name = "Faerie Scout"
mana_cost = "{1}{U}"
type_line = "Creature — Faerie Scout"
rules_text = "Flying\nShield 2"
flavor_text = "Quick."
power = "1"
toughness = "1"

[lang.sv]
name = "Fespejare"
rules_text = "Flygande\nSköld 2"
flavor_text = "Snabb."
# type_line = "Varelse — Fe Spejare"   # left out: the dictionary's
```

- `name`, `type_line`, `rules_text`, `flavor_text`: each optional. Left
  out, the type line is the English one translated word by word
  ([Type lines](#type-lines)); the name, rules and flavor text are the
  English (a rules text of only keywords translates by itself:
  [Keyword lines](#keyword-lines)).
- A face's translation is a `[faces.lang.sv]` table under its `[[faces]]`
  entry (a TOML sub-table of the array entry above it):

  ```toml
  [[faces]]
  name = "Insectile Aberration"
  rules_text = "Flying"

  [faces.lang.sv]
  name = "Insektsavart"
  ```

- Write the rules text as the card would be printed in Swedish, keeping
  `{symbols}`, line breaks, a saga's chapter numerals (`I, II — …`) and
  a leveler's lines: `Nivå upp {W}` and `NIVÅ 2-6` (`LEVEL 2-6` works
  too). The set's keywords go in their Swedish names with no reminder
  text: the app adds it in Swedish ([Keywords](#keywords)).
- Unknown fields in a translation are kept, as everywhere.
- The art goes by the English name (`card art/faerie_scout.png`), as do
  print runs, ids and file names.

### Type lines

A type line is translated word by word through the dictionary, keeping
the em dash (a ` - ` becomes one): `Legendary Creature — Human Wizard`
is drawn `Legendarisk Varelse — Människa Trollkarl`. Several words the
dictionary has together win (`Basic Land` → `Basland`, `Artifact
Creature` → `Artefaktvarelse`). A word it doesn't have stays as it is,
and the `translation-missing` lint names the card; add the word to your
`locales/sv.toml` or give the card its own `type_line`.

### Keyword lines

When a card has no Swedish `rules_text`, a line of only keywords
(`Flying, vigilance`) is drawn with the dictionary's words (`Flygande,
vaksamhet`), parameters kept (`Ward {2}` → `Värn {2}`), and the set's
own keywords with their Swedish names. Any other line stays English.
So a vanilla flier needs only its name translated.

## Keywords

A keyword file can have its Swedish name, pattern and reminder:

```toml
# keywords/shield.toml
name = "Shield"
pattern = "Shield {N}"
reminder = "This creature enters with {N:a} shield counter{N:s} on it."

[lang.sv]
name = "Sköld"              # the pattern follows: "Sköld {N}"
# pattern = "Sköld {N}"     # when it isn't the name and the parameters
reminder = "{This:creature} kommer in med {N:a} sköldmarkör{N:|er} på sig."
```

Cards drawn in Swedish get the Swedish reminder after the keyword,
filled in as in English ([keywords.md](keywords.md#reminder-text)), with
the dictionary's words: `{N:words}` and `{N:a}` write Swedish numbers
(`två`, `en`), `{N:ordinal}` Swedish ordinals (`andra`), `{this:…}` the
dictionary's phrase for the English one (`this creature` → `denna
varelse`, `that creature` → `den varelsen`), and a cost's parts are
joined with `och`. `{N:s}` is still an English plural s: write Swedish
plurals as `{N:singular|plural}` (`markör{N:|er}`), and articles
yourself (`{text:a}` writes the value alone). The English pattern still
matches the English rules text (lints, the Keywords page); a keyword
left in English in a Swedish text gets the Swedish reminder too. Without
a Swedish reminder, the English one is drawn. A card's `auto_reminder =
false` turns both off.

A keyword action (`Stonecast {N}.`, [keywords.md](keywords.md#keyword-actions))
is found in the Swedish text by its Swedish name too (`{T}: Stenkast 3.`,
`…, utför Stenkast 3.`). Without one, the Swedish text's own word isn't
the keyword and gets no reminder: the `keyword-translation` lint says so
(“Stenkast isn't one of the set's keywords in Swedish: add its Swedish
name …”).

## The dictionary

The built-in dictionary is `crates/card/locales/sv.toml`, shipped in the
app. A set changes or adds words in its own `locales/sv.toml`, merged
over it key by key (as a template's `template.toml` is): write only what
changes, under the same tables. A list (`numbers`) is replaced whole. A
file that doesn't parse is skipped with a warning; the built-in words
are used. Any other language works the same way with only the set's
file: `language = "de"` and `locales/de.toml`.

```toml
# <set>/locales/sv.toml
[subtypes]
Devotee = "Trogen"          # instead of "Anhängare"
Keiga = "Keiga"             # a word of the set's own

[text]
language_code = "SE"
```

| Table | What | Examples |
| --- | --- | --- |
| `[text]` | Fixed text the renderer writes | `language_code = "SV"` (the collector line), `level = "NIVÅ"` (a leveler's badge and LEVEL lines), `level_up = "Nivå upp"`, `class_level = "Nivå"` (a class's `{2}{G}: Nivå 2`), `fuse = "Sammanfoga"` (the fuse bar), `melded_card` |
| `[supertypes]` | Type line words | Legendary → Legendarisk, Basic → Bas, Snow → Snö, Token → Spelmarker, Kindred → Släkt |
| `[types]` | Card types and compounds | Creature → Varelse, Instant → Omedelbar, Sorcery → Trolldom, Enchantment → Förtrollning, Artifact → Artefakt, Land → Land, Planeswalker → Planeswalker, Battle → Fältslag; `"Basic Land"` → Basland, `"Artifact Creature"` → Artefaktvarelse |
| `[subtypes]` | Creature and other subtypes | Human → Människa, Elf → Alv, Goblin → Vätte, Wizard → Trollkarl, Spirit → Ande, Devotee → Anhängare, Sliver → Skärva, Aura → Aura, Equipment → Utrustning, Forest → Skog, Island → Ö |
| `[keywords]` | Magic's keyword abilities | Flying → Flygande, Vigilance → Vaksamhet, Trample → Nedtrampning, Haste → Brådska, Reach → Räckvidd, Deathtouch → Dödsberöring, Lifelink → Livslänk, First strike → Första slag, Double strike → Dubbelslag, Menace → Hot, Defender → Försvarare, Hexproof → Förhäxningsskydd, Indestructible → Oförstörbar, Flash → Blixt, Ward → Värn |
| `[reminder]` | Reminder text's words | `numbers` (noll, en, två, …), `ordinals` (nollte, första, andra, …), `and = "och"`, `[reminder.this]` (`"this creature" = "denna varelse"`) |
| `[glossary]` | Terms for the agent | battlefield → slagfältet, graveyard → kyrkogården, library → leken, exile → förvisa, sacrifice → offra, cast → frammana, discard → slänga, mana value → manavärde, token → spelmarker, until end of turn → till och med turens slut |

Keys are English, matched without case. The renderer and the agent read
the dictionary; editing `locales/sv.toml` redraws every card.

The agent edits the set's file too, key by key, with `update_dictionary`
([below](#the-agent)). A set's wording page (a lore page marked `Agent:
always`, [lore.md](lore.md)) is the prose side of its word choices; the
dictionary is the machine-readable side the app and the agent use.

## Terminology in Issues

For the set's active language, Issues checks translated type lines and
rules text on every face, and each set keyword's translated name,
pattern and reminder. These checks are local and cost no AI calls.
They skip flavor text, symbols and template parameters.

- **Outdated terminology** (`outdated-term`, warning): a previous word
  for a dictionary entry is still in use. For example, a Swedish set's
  English *Adventure* now reads *Äventyr*, but a keyword's reminder
  still says *sägenfärd*. **Open keyword** goes to that file. One row
  lists the cards that actually get the reminder, not cards that supply
  their own or have automatic reminders turned off.
- **Check terminology** (`translation-term`, suggestion): the English
  uses a term but its expected translation isn't there. This is a
  cross-check of type lines, prominent Magic terms and set glossary
  entries, not a requirement to translate word for word.

**Fix** is only offered for unambiguous whole words confirmed by the
English source. It checks the current field again and edits that translation
only, as one History step. A guessed Swedish ending, such as in
*sägenfärden*, never gets an automatic replacement. **Ignore** hides
that finding in Issues until the set is reopened or **Show ignored** is
clicked. A changed finding shows up again.

When the agent changes a dictionary word, the set's dictionary remembers
the previous translation by table and English key. You can also record
older words by hand in `locales/<code>.toml`:

```toml
[previous]
"subtypes.Adventure" = ["Sägenfärd"]
```

Previous words do not change how cards are drawn. For manual edits,
Issues also compares the last loaded dictionary and up to 24 recent
local revisions of that file when available. It skips partial repositories
rather than fetching old versions over the network.

**✦ Review translations** is a separate, optional agent request. It
asks for a report comparing English and translated keywords and card
faces against the dictionary and the set's language guidance (mark a
lore page `Agent: always` to include it). The comparison includes up to
40 KB of examples, keywords first; omitted entries are counted. The
report appears in chat. The app discards any edits or follow-up jobs.

## What stays English

- The card's own fields: everything the app works out from a card (its
  frame and frame effect, layout, P/T, colors, mana value, card types
  for goals and overviews, print runs, numbering) reads the English.
- **File names, history, print runs and the agent's review** name cards
  in English; the rest of the app shows the Swedish names unless you ask
  for English ([Names in the app](#names-in-the-app)).
- **Lints** check the English card, and the rules that make sense in
  any language check each translation too ([Lints and
  translations](#lints-and-translations)). In addition to
  [terminology checks](#terminology-in-issues), there's
  `translation-missing` (info), on a card (or face) of a
  set in another language with English text in a field and no
  translation of it in `[lang.<code>]`. The type line counts only when
  the dictionary leaves a word of it untranslated; the rules text not
  when it is only keywords the dictionary translates. And
  `keyword-translation` (warn), when the English rules text uses a set
  keyword the translation doesn't write as that keyword (in Swedish or
  English), naming the word it wrote instead when it can.
- **Art** matches the English name; per-card template parts too.
- **Search** finds a card by its English or translated name and text,
  in the filters, the pickers and the file tree's filter.
- **Magic Set Editor** exports the English ([Exports](#exports)).

## Lints and translations

Except for [terminology fixes](#terminology-in-issues), a lint fix
changes every language the card has, not only the English
(`card::lint::translated`):

- The lints that make sense in any language run on each translation's
  own name, rules text and type line, in every `[lang.<code>]` the card
  (or a face) has, whatever the set's language: `self-name`,
  `cardname`, `rules-symbol`, `rules-hyphen`, `loyalty-hyphen`,
  `keywords-one-line`, `keyword-order`, `ability-word`, `type-reminder`,
  `type-line-hyphen` and `type-line-dash`. Their messages start with the
  language ("Swedish: …", "Swedish, Night: …" for a later face), and
  their fixes edit that translation's field.
- The words a fix writes come from the language's dictionary (the set's
  own over the built-in one; a language the set isn't in, the built-in
  one): "this spell" is `[reminder.this]`'s `"this spell" = "denna
  besvärjelse"`, keywords are `[keywords]` (`Vaksamhet\nFlygande` →
  `Flygande, vaksamhet`), and a missing em dash goes where the
  dictionary's translation of the English type line has it.
- An English lint whose translation has the same problem takes the
  translation's fix into its own: one click (or Issues' "Fix all")
  fixes both, the message says so ("The fix changes the Swedish rules
  text too.") and the translation's lint isn't listed twice. So a
  `self-name` fix on Runebolt changes "Runebolt deals …" to "This spell
  deals …" and "Runblixt gör …" to "Denna besvärjelse gör …".
- What can't be changed mechanically stays flagged: the translation's
  lint has no fix and says to update it by hand (the dictionary has no
  words for "this Rune", a Saga's reminder text to translate, an em dash
  the dictionary can't place), and the English lint's message says the
  fix doesn't change that translation.
- [Built-in keyword reminders](set-format.md#built-in-keyword-reminders)
  also check existing Swedish rules text using the set's dictionary.
  The fix doesn't create a translation or copy English into other languages.
- Lints about English wording only (`etb-wording`) leave translations alone.

The agent fixes every language too: a fix-lints request shows each
card's translated fields beside the English (`lang.sv.rules_text = …`)
and asks for each language to be fixed in the same `set_fields`; the
repair round after an answer says the same and gives each fix's
translated text (`Use "this creature"; lang.sv.rules_text = "…"`), and
the open card's lints in the prompt include its translations'.

## The agent

The agent's prompt says what a set's language means, and when the set
isn't in English its request lists each card's translated name beside
the English one (`Fire // Ice (sv: Eld // Is)`), how many cards are
translated, and the dictionary's words for keywords, card types, the
subtypes the set uses and its glossary. It translates with `set_fields`
and dotted keys, which write into `[lang.sv]` (or `[faces.lang.sv]` with
`face`), changing only those lines, comments kept:

```json
{"type": "set_fields", "filename": "faerie_scout.toml",
 "fields": {"lang.sv.name": "Fespejare", "lang.sv.rules_text": "Flygande\nSköld 2"}}
{"type": "set_fields", "filename": "delver_of_secrets.toml", "face": 2,
 "fields": {"lang.sv.name": "Insektsavart"}}
{"type": "update_keyword", "name": "Shield",
 "lang": {"sv": {"name": "Sköld", "reminder": "…"}}}
```

When the set's wording rules (its `Agent: always` wording page, or the
person) decide how a Magic term or phrase is translated, the agent also
records it in the set's dictionary, only the keys it changes:

```json
{"type": "update_dictionary", "lang": "sv",
 "set": {"glossary": {"enters tapped": "kommer in tappat"}, "subtypes": {"Elk": "Älg"}},
 "remove": {"glossary": ["old term"]}}
```

It writes `locales/<lang>.toml` with `toml_edit` (`card::lang::edit`):
the file and its tables are made when missing, an existing key (in any
case) keeps its place and comment, everything else stays. `lang` is the
set's language when left out. The tables are the [dictionary's](#the-dictionary)
(`text`, `supertypes`, `types`, `subtypes`, `keywords`, `reminder`, whose
only word is `and`, `reminder.this`, `glossary`; `"reminder": {"this":
{…}}` works too); any other is an error the chat shows. Glossary keys
are English terms or phrases, values the set's wording; type words go in
their tables. Two in one answer make one write. It applies at once with
a chip ("✎ Updated locales/sv.toml", `1 subtype, 2 glossary terms`), a
review item listing each entry (`glossary: enters tapped = kommer in
tappat`, `subtypes: Elk: Alg → Älg`) and Undo, and the set's locale
reloads, so cards redraw with new type-line words. The request lists
what the set's own file already sets (`[subtypes] Elk = Älg;
[glossary] enters tapped, …`: keys only for the tables it shows in full),
so the agent doesn't repeat it.

`""` (or `null`) takes a field out, and its table once empty. So
"translate the set to Swedish" is a `set_fields` with `lang.sv.*` for each
card ([agent.md](agent.md)). Review shows each field (`lang.sv.name: — →
Fespejare`).

So that new cards and translations say things the way the set already
does, the request also has "# How this set's cards are worded in Swedish
(match this phrasing)" (`agent/wording.rs`): the set's translated cards
as English → Swedish pairs (name, type line as drawn, rules and flavor
text, face by face). The open card and the cards referenced with `@` are
left out (the request has them in full); cards whose rules text is
translated come first (their wording is what the agent copies), then
the most alike (words shared with the open card's rules text or the
message count most, then a shared color or card type), then the most
recently changed, up
to 5,000 characters (`WORDING_CHARS`); untranslated cards are left out.
The section and the system prompt tell the agent to reuse that wording
for the same English phrases (targeting, "enters", counters, keywords)
unless the set's own rules say otherwise (lore pages marked
`Agent: always`, [lore.md](lore.md#the-agent-and-lore)), which win, and
to give a new card its `[lang.sv]` translation in the same answer.

## Exports

- **Card images** (the export's `export/images/`, `render`, the print
  PDFs) are drawn in the set's language.
- **Cockatrice** (`export/<CODE>.xml`): names, types and texts in the
  set's language; the main type and table row from the English, the
  images by their English names.
- **Magic Set Editor** export writes the English card: MSE has no place
  for a translation, and an export it reimports would lose the English.
  The `[lang.sv]` tables aren't exported ([TODO](../TODO.md)).

## In code

`card::lang` (the `Translation` on `Card::lang` and `Face::lang`, the
`Locale` on `SetMeta::locale`, read by `load_set`), `card::lang::dictionary`
(type lines, keyword lines, merging), `card::lang::shown` (the rules text
drawn, with Swedish reminders), `card::lang::missing` (the lint),
`card::lint::translated` (lints on translations and their fixes),
`card::face_edit::set_path` (dotted keys). The renderer draws through
`Locale::name`, `type_line`, `rules`, `flavor` and `text`; its Swedish
goldens are `crates/card_render/tests/golden-sv/`. The app lists cards
through the same `Locale` (`full_name`, `face_name`, `type_line`), the
set's or English as `card::lang::listed` picks, which
`crates/app/src/card_names.rs` calls with the setting.
