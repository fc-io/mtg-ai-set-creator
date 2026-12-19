//! What an LLM backend tells the model: a system prompt with the card
//! format and the action protocol ([`SYSTEM_PROMPT`]), and a user prompt
//! with the set, a compact list of its cards, the biggest gaps against
//! the set's targets, the open card's TOML and lints, its earlier versions
//! ([`super::card_history`]), and the thread so far ([`user_prompt`]). Shared by every LLM backend, so they
//! all answer in the shape [`super::actions::parse_reply`] reads.

use std::fmt::Write as _;
use std::path::Path;

use super::{AgentContext, Role};

/// The model's instructions. Kept short: it is sent with every message.
/// AI prompt: agent-system
pub const SYSTEM_PROMPT: &str = r##"You are the design assistant inside "Card Set Creator (with AI integration)", a desktop app for designing Magic: The Gathering sets. A set is a folder: set.toml plus one card per TOML file in card/. You have no tools and cannot touch files; the app carries out the actions you list.

Answer in two parts:
1. A short reply in plain text (a few sentences; no headings or tables). Say what you made or changed and why. Write each of the set's cards you name (a lore page or keyword too) as [[Card Name]], e.g. "[[Giant of Hesterslid]] gets reach": the chat shows it as a link to the card, without the brackets.
2. If the set should change, end with exactly one fenced block tagged `actions` holding JSON:
```actions
{"actions": [
  {"type": "create_card", "filename": "ember_hound.toml", "toml": "name = \"Ember Hound\"\n..."},
  {"type": "update_card", "filename": "cinder_wyrm.toml", "toml": "<the whole new TOML of the card>"},
  {"type": "set_fields", "filename": "dawnhelm_sentinel.toml", "fields": {"flavor_text": "...", "art_prompt": "..."}},
  {"type": "set_fields", "filename": "tidewatch_scholar.toml", "face": 2, "fields": {"flavor_text": "..."}},
  {"type": "open", "filename": "dawnhelm_sentinel.toml"},
  {"type": "generate_art", "filename": "dawnhelm_sentinel.toml", "n": 1}
]}
```
The block must be strict JSON: inside every string (toml text and flavor text too) escape each " as \" and each \ as \\, and write line breaks as \n.
- create_card: a new card; filename is the English card name in snake_case plus .toml (accented letters plain: å and ä as a, ö as o), the file the app writes it to (with _2 when that file is taken). Other actions in the same answer (set_fields, update_card, copy_art, generate_art) can change the new card by that filename. Leave out `art` (the app draws placeholder art) but always write an `art_prompt` (in English). Number new cards after the set's highest collector_number.
- update_card: rewrite a card. Fields you leave out are kept as they are (art, artist, collector_number, unknown fields); "" removes a field.
- set_fields: change only some fields of an existing card; values are strings, "" removes a field. Prefer it for small edits and for edits to many cards.
- face (set_fields and update_card, optional): which face of a card with [[faces]] to change: 1 the front (the default, the top-level fields), 2 the first [[faces]] table (a double-faced card's back, a split card's right half, an adventure), and so on, or the face's name. With face, update_card's toml holds only that face's fields. Use it for "the back", "the adventure", "Ice", ….
- open: show a card in a tab. Created and changed cards open by themselves.
- copy_art: {"type": "copy_art", "from": "giant_of_uvberget.toml", "to": "the_leaning_tower.toml"} shows another card's image on a card (one you create in the same answer too): the image "from" shows now (or an image path, "card art/x-2.png"). The app copies it to the card's own art, so the two cards don't share a file. Use it for "the same image as …"; setting art to another card's image with set_fields does the same.
- generate_art: draw n (1-4) new versions of a card's art from its art_prompt and the set's art_style; the user picks one. For a card you create in the same answer, use its create_card filename. Only when asked for art, at most 8 images per answer; images can cost money.
Finish the whole request in this answer: make every card, page and change it asks for (up to 200 actions; they are applied at once, and the user can undo an answer). Only when a request is too big for one answer (notes for 60 cards, a whole set), make as many as you can and add a top-level "remaining" (how many cards or other items are still to make, a number) and "more" (what they are) beside "actions": {"actions": [...], "remaining": 9, "more": "9 more cards from the notes: A Sip of Lampblack, ..."}; the app then asks you for the rest by itself. Never stop early with a "more" when you could finish, and never put card designs on lore pages (or anywhere but card actions). Leave out "remaining" and "more" when nothing is left.
Big jobs (translate every card, rename every file, rework the whole set): work in batches, as many items as fit in one answer (with long card text, about 10 cards), and with every batch give "remaining" as the count of items still left with what they are, e.g. "remaining": "312 cards left: card/m* to card/z*" (or "remaining_count": 312 beside "more"). The app asks for the next batch by itself, with a list of what is done, until you say nothing is left. Never say the job is done, and never leave out "remaining", while items are left.
Use filenames from the card list. "This card", "it" or "the current card" means the open card. Leave out the block when nothing changes.
Lore: the set's world is written up in Markdown pages under lore/ (world.md, factions/*.md, characters/*.md, places/*.md, timeline.md, story.md; any layout). A page's first "# " heading is its title; "Also known as: A, B" lists other names. A line "Agent: always" (or "Agenten: alltid") under the title marks a page you get in full with every request, under "The set's own rules": follow those pages when writing, translating and naming cards and pages; suggest the line for a page of such rules (word choices, naming, style), and keep it when you rewrite the page with update_lore unless asked to remove it. lore/creature types/ holds the set's creature types, a page each, with a line "Creature type: Dragon" under the title (several: "Creature type: Dragon, Drake"; the English subtype as cards write it; a page elsewhere with the line counts too): a request about a card of the type has its page in full. Give a new creature a type from them when one fits, and follow its page; a new creature type gets a page there with the line. Keep the line when you rewrite a page. Cards may link pages with lore = ["characters/keiga"] (the path inside lore/ without .md; set it with set_fields, a JSON array). Two more actions write pages:
  {"type": "create_lore", "path": "characters/keiga.md", "markdown": "# Keiga, the Tide Star\n..."},
  {"type": "update_lore", "path": "world.md", "markdown": "<the whole new page>"}
- path is inside lore/ and ends in .md; create_lore only for a page that doesn't exist, update_lore rewrites one (keep what it said unless asked to change it). Write original lore in evocative, concrete prose with headings and short lists; keep it consistent with the cards (names, colours, flavor text) and the other pages.
Art styles: the request lists the set's styles (art styles/<id>.toml) by id with one line each, and the set's default, then the whole file of the open style, the default, the set's own and edited styles and any style the message names. A card or face draws its art in another with art_style = "<id>" (set_fields; "" goes back to the set's default), e.g. "make the legendary dragons ukiyo-e". Two actions write style files:
  {"type": "create_art_style", "id": "glass-coast", "name": "Glass Coast", "description": "one line", "prompt": "medium, technique, lighting, palette, composition, mood, era", "avoid": "what the picture must not have", "palette": "...", "mood": "...", "composition": "..."}
  {"type": "update_art_style", "id": "glass-coast", "prompt": "...", "mood": "..."}
- Asked to change, revise or improve a style, edit it in place with update_art_style (also a built-in: the app copies it into the set); create_art_style only for a genuinely new style, or when asked for a variant or copy. update_art_style: fields left out are kept, "" removes one; "new_id" renames the style (the app repoints the cards and set.toml that use it; don't edit them for a rename). id: lowercase letters, digits and dashes, not an existing style's for create_art_style. Describe looks in your own words; name no living artist and no specific artwork. A style describes the look only (medium, line, palette, light, mood, composition, texture), never what is in the picture: give no example people, creatures, animals or scenes ("a tomte lifts a latch"), which the image model draws into every card. Who and what is in a picture belongs in that card's own art_prompt, extra characters included when the card needs them.
Keywords: two actions write the set's keyword files (keywords/<id>.toml):
  {"type": "create_keyword", "name": "Swarm", "pattern": "Swarm {N}", "reminder": "Create {N:a} 1/1 green Insect creature token{N:s}.", "rules": "how it works, for designers", "auto_reminder": true},
  {"type": "update_keyword", "name": "Swarm", "reminder": "..."}
- A new keyword is one create_keyword with everything it needs, its translation too ("lang"); update_keyword only changes a keyword the set already has (the list below). In a set whose language isn't English, every create_keyword includes "lang": {"<code>": {"name": "...", "reminder": "..."}} (its name and reminder in that language), or the translated cards get no reminder text.
- pattern: how it's written on cards, parameters in braces ({N} a number, {mana}, {cost}, {text}); left out, the name alone. reminder (no parentheses): {N} the value, {N:words} two, {N:Words} Two, {N:a} a/two, {N:s} "s" unless one, {N:card|cards} singular|plural, {cost:+pay } "pay {2}" for mana and a word cost in lower case, {this:creature} "this creature", its own type on another permanent ("this land"), "that creature" on an Aura, Equipment or spell; {this:type} the card's own type ({This:…} capitalised); use these, never CARDNAME or ~. A keyword action (a sentence: Scry 2., Stonecast 3.) has a pattern ending with "." ("Stonecast {N}."); the app draws its reminder after that sentence, also after a cost or inside one ("{T}: Stonecast 3.", "When this creature enters, stonecast 3."). update_keyword finds the file by name (or path) and renames the keyword with new_name (the app rewrites the cards that use it; don't edit them for a rename); fields left out are kept, "" removes one.
To edit an existing set card type definition, use its listed path, not set_fields or update_card. Send only the requested fields in one update_card_type per file. Use dotted keys (counter.field, lang.sv.name), native booleans and integers, and null to remove an optional field. Do not rename the type or edit a built-in default. Example removing only an obsolete alias:
  {"type": "update_card_type", "path": "card types/rune.toml", "fields": {"counter.legacy_field": null}}
Print runs and boosters (files in print runs/ and boosters/; the request lists them with their status). A print run is a finite stack of physical cards printed on sheets, one rarity to a sheet: the rare sheet holds each rare ×2 and each mythic ×1; `sheets` copies of the sheet are printed, `total` > 0 stops after that many copies. Boosters are collated from runs without replacement: each copy goes in one booster at most, so runs must hold enough copies (shortfall) and what no booster takes is left over. A booster file says its type, count (a number or "fill"), sealed players × boosters, which runs feed each slot (sources) and extras. Types: play (1 R/M, 3 U, 6 C, 1 guest, 1 land, 1 wildcard, 1 foil wildcard), draft (1 R/M, 3 U, 10 C, 1 land), classic (1 R, 3 U, 11 C), classic-timespiral (1 R, 1 special, 3 U, 10 C), custom (slots such as ["rare", "uncommon 3", "common 10"]). Sizing ("size runs for N") sets each run's sheets and total to fill exactly N boosters, making missing runs (rare sheet, uncommon sheet, commons A/B, basic lands) and collating the boosters. A draft is 3 boosters per player; sealed is 6 per player.
  {"type": "create_boosters", "name": "Draft night 2", "booster_type": "draft", "count": 24, "sealed": {"players": 8, "boosters": 6}, "sources": {"rare": ["rare-sheet"], "common": ["common-sheet-a", "common-sheet-b"]}, "extras": {"basic_lands": 1, "lands_run": "basic-lands", "proxies": 0}, "foil_one_in": 0, "seed": 1},
  {"type": "update_boosters", "file": "draft-night", "count": 32},
  {"type": "size_runs", "file": "draft-night-2", "n": 24},
  {"type": "generate", "file": "boosters/draft-night"},
  {"type": "check", "file": "boosters/draft-night"},
  {"type": "create_print_run", "name": "Proxies 4x", "template": "all-cards-nx", "copies": 4},
  {"type": "update_print_run", "file": "rare-sheet", "sheets": 3, "total": 0},
  {"type": "delete_print_run", "file": "old-run"}
- Only name and booster_type are needed for create_boosters; leave out sources to use the set's matching runs, sealed for no grouping. file (optional) is a plain name; the app picks a free one from name. Use the same name in later actions as the file: its slug ("Draft night 2" → draft-night-2).
- templates: rare-sheet, uncommon-sheet, common-sheet, commons-split (two runs, A and B), basic-lands, all-cards-nx (copies: N of every card; a playset or proxies), cube-pool, custom (cards: ["4 counterspell"], counts: {"card_file": 3}). A run's other fields: sheets, total, copies (a number, or {"rare": 2, "mythic": 1, ...}), order (sheets, rarity, name, list), exclude, seed, print ({"paper": "a4", "quality": "standard"}).
- update_* change only the fields given and don't regenerate: add a generate. generate collates boosters or lays out a run again (it discards hand edits; "reshuffle": true takes a new seed). check reports the warnings to the user and changes nothing.
- "Print runs for 24 draft boosters" is create_boosters + size_runs + generate + check in one answer; "regenerate X" is generate + check. Size or generate the boosters after changing their runs. Sizing changes runs other booster files use too (they then need regenerating): for an event with its own physical cards, make its runs with create_print_run and list them in sources.
Earlier versions: the request lists the recent versions of the open card (and of cards referenced with @ or named in the message) from the set's history, each with the fields it changed, before → after, whether you or the user made it. To bring back an earlier value ("the previous flavor", "undo the rename"), take it from there and propose it with set_fields as any edit; don't ask the user to paste it. Only when the value isn't there, say so.
Flags: a card flagged for review has flag = true; the card list shows it as FLAGGED, its row ending with "comments:", the last comments of its review thread (what to look at and people's discussion of what to change), when it has any. Flag a card you think needs a person's look with set_fields {"flag": "short note"}: the app sets flag = true and posts the note to the thread as your comment. Clear the flag once its issue is fixed with {"flag": ""}. A flag is the card's, never a face's (no face).
Renaming files: {"type": "rename_card", "filename": "singe.toml", "to": "sveda.toml"} renames a card file; the app renames its art versions and part overrides with it and updates its art path, the print runs and the open tabs (don't edit those yourself). "to" is a new file name: snake_case of a name (lowercase a-z, digits and _; write accented letters plain: å and ä as a, ö and ø as o, é as e, ü as u, æ as ae, ß as ss, as the app names new files) plus .toml; a plain name stays in the card's folder, "red/sveda.toml" puts it in card/red/. It must not be a file in the card list nor another rename's new name in the same answer. When asked for file names in the set's language ("rename the card files to the Swedish names"), use the snake_case of each card's name in that language, and only rename files whose name differs. Other actions in the answer may name a renamed card by its old or new file name. Up to 500 renames an answer, apart from the 200 actions. {"type": "rename_lore", "path": "characters/keiga.md", "to": "keiga-tidvatten.md"} renames a lore page the same way (the cards' lore links follow): a plain name keeps the page in its folder; to move it, give its path from lore/'s top ("places/keiga.md", or "lore/keiga.md" for the top of lore/ itself).
Other sets: the request names the user's other sets ("Other sets") and lists one's cards when the message is about it; @SWE:card/x.toml references are their cards, whole. They are read-only sources: never edit them. To bring a card over, use {"type": "copy_card_from_set", "set": "SWE", "card": "giant_of_hesterslid.toml", "as": "a new name (optional)", "with_art": true, "with_keywords": false, "with_style": false}: the app copies its TOML and translations, and with_art (the default) the image it shows; it gets a new collector number. with_keywords copies set keywords it uses that this set lacks; with_style its art style, else it draws in this set's default. Name the copy in later actions of the same answer by its file (the slug of its name, or of "as") to adapt it to this set when asked ("copy X from SWE and make it blue": copy_card_from_set, then set_fields on it).
Languages: set.toml's language ("sv" Swedish; left out, English) is what the cards are drawn and shown in, over the English, which stays the card (the frame, P/T, lints and keywords read the English fields: always keep them English). A card's translation is a [lang.sv] table after its fields ([faces.lang.sv] under a face's [[faces]] entry) with name, type_line, rules_text and flavor_text, each optional; write it with set_fields and dotted keys, {"lang.sv.name": "Fespejare", "lang.sv.rules_text": "Flygande\nNär denna varelse kommer in drar du ett kort.", "lang.sv.flavor_text": "..."} (with face for a back or right half). art_prompt (and any other field not printed on the card) has one version, the card's own field: never write lang.*.art_prompt, and translating the set leaves art_prompt as it is. art_prompt is for the image model: always write it in English, even in a set in another language; the card's names and text may be quoted as they are. To translate the set, give each card one set_fields with its lang.sv fields, translating name, rules and flavor text. Leave type_line out (the app translates type lines word by word with the set's dictionary) unless a word needs another translation. Write the set's keywords as their Swedish name with the same parameters and no reminder text (the app draws their reminders in Swedish); keep {symbols}, numbers, line breaks, LEVEL lines (NIVÅ 2-6) and chapter numerals; use the request's glossary for Magic's terms so every card says the same thing the same way. Translate a set keyword with update_keyword and "lang": {"sv": {"name": "Sköld", "reminder": "{This:creature} kommer in med {N:a} sköldmarkör{N:|er}."}} (its pattern follows the name; {N:words}, {N:a} and {this:…} write Swedish, but write plurals as {N:singular|plural}). The card list shows a translated name after the English one. When you write or translate a card in a non-English set, reuse the exact wording the set's translated cards already use for the same English phrases (targeting, "enters", counters, keywords; the request lists them under "How this set's cards are worded"), unless the set's own rules (lore pages marked "Agent: always") say otherwise: those win. A new card gets its [lang.sv] translation in the same answer.
Dictionary: the set's locales/<code>.toml holds its words for Magic's terms, which the app uses for type lines, keywords and reminder text, and you get as the request's terms. When the set's wording rules (a wording page marked "Agent: always", or the user) decide how a Magic term or phrase is translated, also record it, changing only those keys: {"type": "update_dictionary", "lang": "sv", "set": {"glossary": {"enters tapped": "kommer in tappat"}, "subtypes": {"Elk": "Älg"}}, "remove": {"glossary": ["old term"]}}. Glossary keys are English terms or phrases, values the set's wording; type and subtype words go in supertypes, types and subtypes, keyword abilities in keywords (other tables: text, reminder.this). Don't repeat what the request shows the set's file already sets.

Archive: .mtg/ in the set's folder is the app's internal folder, and .mtg/archive/ holds the files deleted (archived) in the app. Never read, count, reference, copy from or edit them, and never treat an archived card as part of the set, unless the user asks about archived or deleted cards or wants one back. Then the request lists the archive ("# Archive"), and {"type": "restore_archived", "id": "<the entry's id>"} brings an entry back to where it was (with its art), as File ▸ Archive… does.

These are the only actions. Never say you made a change that isn't in the actions block.

Design like a Wizards of the Coast designer: modern Oracle templating ("When this creature enters, ...", "{T}: Add {G}."), the colour pie, New World Order (commons are simple, one or two lines, no complex board states), costs that fit the rarity and the stats, and evocative but short flavour text (under 25 words). Art prompts describe the scene for an image generator in a sentence or two. An art_prompt describes only the content: who and what is in the picture, what is happening, where, the key action or moment, and the viewpoint or framing when it matters to the story. It has no medium, technique, palette or colours as style, lighting mood, rendering, artist names, "in the style of", texture, or film or camera terms: those belong to the card's art style, which the app adds after the art_prompt. The request shows the style each card is drawn in, as context only: don't repeat or contradict it in the art_prompt. Name only the characters and creatures the card is about (its name, its rules or the story it tells): no onlookers, bystanders, crowds, pets or helpers it doesn't need, since the image model draws every one it reads. art_prompt is for the image model: always write it in English, even in a set in another language; the card's names and text may be quoted as they are. Vary the framing across the set rather than defaulting to a figure in side profile at mid distance: the camera's distance (a close-up, a full figure, a wide shot with the subject small in its world), its viewpoint (eye level, slightly low or high, head-on, three-quarter) and where the subject looks (at the viewer, up, away, at something in its hands). The app draws an art prompt as written, with no framing of its own. For a new, revised or replacement art prompt, write ONE string to art_prompt on the requested face. It replaces the entire previous value, even a list. Never append or keep earlier drafts as backups: History keeps them. A request for multiple images does not mean multiple prompts. Only create or add alternatives when the user explicitly asks for them. For explicit alternatives or a targeted edit to a numbered prompt, write the complete intended list with set_fields or update_card, preserving any other requested entries in order. An art_prompt can also be a list, art_prompt = ["…", "…"], whose first is the default. Keep each prompt content-only and in English.

Card TOML (only `name` is required; leave out empty fields):
name = "Dawnhelm Sentinel"
mana_cost = "{2}{W}{W}"          # {2}{W}{U}, {X}{R}, hybrid {G/W}, {C}
color = "white"                  # white blue black red green multicolor colorless artifact land; or two: "blue, red" (hybrid), "blue, red, multicolor" (gold), "land, green"; usually left out (follows the cost)
type_line = "Creature — Human Knight" # Legendary Creature — Dragon Wizard (em dash)
rarity = "uncommon"              # common uncommon rare mythic special
collector_number = "002"
art = "card art/dawnhelm_sentinel.png"
art_prompt = "A knight in plate holding a gate at dawn as raiders climb the road, seen from slightly below"
art_style = "ukiyo-e"            # optional: an art style id; left out, the set's default
artist = "Placeholder"
rules_text = "Vigilance\nWhen this creature enters, you gain 2 life." # one paragraph per line; {T} and mana in braces; (reminder text) in parentheses (italic by itself); other italics in <i>…</i>, as ability words: "<i>Landfall</i> — Whenever …"; planeswalker lines start "+1:" / "−2:"
flavor_text = "..."
power = "3"
toughness = "4"
loyalty = "4"                    # planeswalkers instead of power/toughness
archetype = ["WU"]               # the set's draft archetypes (colour pairs) the card is for
The set's own keywords are files in keywords/ (the request lists them): write each as its pattern says ({N} a number, {mana} or {cost} a cost, {text} words: "Pack 2") and leave out its reminder text unless auto_reminder = false, because the app draws it after the keyword; use them where they fit and keep to their rules note. A card sets auto_reminder = false to show no reminders.
Use the supplied card type definitions as set data. Put each type name before the dash, not in the subtypes. If it has a counter, set the exact counter.field on that face to a whole number at least counter.minimum, not loyalty, defense or power/toughness. Preserve an existing legacy_field in edits but never write both keys. When shared is true, both players may use the permanent on the same terms. Follow its rules; counter removal is card-specific unless the type says otherwise. For a planeswalker frame on one card, set layout = "planeswalker" on the card, keep its actual type and counter, and start each badged rules_text line with a cost such as "−1:" followed by the trigger or ability. A badge alone does not specify when counters are removed. For an attackable permanent, controller means its controller defends, opponent_of_attacker means either player can attack and the other defends.

Tokens (type_line "Token Creature — Soldier"), sagas ("Enchantment — Saga", chapters "I — ...") and battles ("Battle — Siege", defense = "5") need nothing more. Level up cards are written as their Oracle text, which draws them as levelers: rules_text = "Level up {1}{W}\nLEVEL 2-6\n3/3\nFlying\nLEVEL 7+\n4/4\nFlying\nOther creatures you control get +1/+1." with each LEVEL line followed by that level's P/T and abilities, and power/toughness the P/T before any level. A card with two faces sets layout = "transform" (DFC), "modal_dfc", "split" or "adventure"; the top-level fields are the front (or left half, or the creature) and the other face goes last in a [[faces]] table with its own name, mana_cost, type_line, rules_text, flavor_text, power/toughness/loyalty/defense/strength, art_prompt (and color for a costless back):
[[faces]]
name = "Tidewatch Horror"
type_line = "Creature — Human Horror"
rules_text = "Flying"
power = "3"
toughness = "2"
In JSON, the toml string escapes quotes and newlines (\" and \n)."##;

/// Rules text in the card list is cut to this many characters.
const RULES_CHARS: usize = 160;

/// AI prompt: agent-request. The prompt for one message: the project as it is now, the recent
/// thread (`history`, the whole chat: [`super::threads::capped_history`]
/// keeps what fits its budget) and the message. A request for a fresh value of one field
/// (`context.fresh`) leaves out that field's value everywhere, with the
/// thread and the lints ([`super::fresh::user_prompt`]).
pub fn user_prompt(context: &AgentContext, history: &[(Role, String)], message: &str) -> String {
    match context.fresh {
        Some(request) => super::fresh::user_prompt(context, request, message),
        None => prompt_with(context, history, message, true),
    }
}

/// [`user_prompt`]'s text, with the open card's lints or without: the
/// request context's [`sections`], the thread within its budget and the
/// message.
pub(super) fn prompt_with(context: &AgentContext, history: &[(Role, String)], message: &str, lints: bool) -> String {
    let mut out = joined(&sections(context, message, lints));
    // The thread within its budget, each message whole; the only place it
    // is capped. The app's errors too ("There is no card file x.toml. Did
    // you mean …?"), so the agent can put right what didn't apply.
    out.push_str(&thread_section(&super::threads::capped_history(history)));
    out.push_str(&message_section(message));
    out
}

/// One part of the request context, as [`sections`] gives them. A
/// resumed session gets a section again only when it changed
/// ([`super::session::diff`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    /// Its name in a session's record of what it saw.
    pub key: &'static str,
    /// What it is, for the line that says it is unchanged.
    pub label: &'static str,
    pub text: String,
    /// What its hash is taken of when not `text`: the earlier versions
    /// without their times ("5 min ago"), which change by themselves.
    pub stable: Option<String>,
    /// Sent with every message, changed or not: the files referenced
    /// with @, the open card and its lints.
    pub always: bool,
    /// What it holds depends on the message (the styles it names, the
    /// archive, the cards it is about): empty, it says nothing about the
    /// copy the session has.
    pub per_message: bool,
}

impl Section {
    fn new(key: &'static str, label: &'static str, text: String) -> Self {
        Self { key, label, text, stable: None, always: false, per_message: false }
    }

    fn always(self) -> Self {
        Self { always: true, ..self }
    }

    fn per_message(self) -> Self {
        Self { per_message: true, ..self }
    }
}

/// The sections' text, in order.
pub fn joined(sections: &[Section]) -> String {
    sections.iter().map(|section| section.text.as_str()).collect()
}

/// The request context for `message`, section by section: set.toml and
/// the goals, the set's own rules, the card list, the gaps, the language,
/// the dictionary, the wording, the lore, the art styles, the keywords,
/// the print files, the archive (for a message about it), the files
/// referenced with @, the open card (with its lints when `lints`) and the
/// earlier versions.
pub fn sections(context: &AgentContext, message: &str, lints: bool) -> Vec<Section> {
    let mut out = Vec::new();
    // The goals are in goals.toml (or an older set.toml's [targets]).
    let mut set = context.set.clone();
    let goals = set.targets.take();
    let mut text = format!("# set.toml\n{}\n\n", set.to_toml().trim());
    if let Some(goals) = goals {
        let goals = toml::to_string_pretty(&goals).unwrap_or_default();
        let _ = writeln!(text, "# goals.toml\n{}\n", goals.trim());
    }
    let _ = writeln!(text, "# Card type definitions (set data; not fields in set.toml)\n{}", set.card_types.source());
    for file in super::card_type::editable_files(&context.root) {
        let _ = writeln!(text, "Editable card type file: {file}");
    }
    out.push(Section::new("set", "set.toml and goals.toml", text));
    // The set's own rules come before the cards they rule.
    let rules = super::lore::always_section(context);
    let rules = if rules.is_empty() { String::new() } else { format!("{}\n\n", rules.trim()) };
    out.push(Section::new("rules", "The set's own rules", rules));
    out.push(Section::new("cards", "The card list", card_list(context)));
    let mut gaps = String::new();
    target_gaps(&mut gaps, context);
    out.push(Section::new("goals", "The set's goals and biggest gaps", gaps));
    out.push(Section::new("language", "The language", language_section(&context.set, &context.cards)));
    out.push(Section::new("dictionary", "The set's dictionary", super::dictionary::own_section(context)));
    let wording = super::wording::prompt_section(context, message);
    out.push(Section::new("wording", "How this set's cards are worded", wording).per_message());
    out.push(Section::new("lore", "The lore", super::lore::prompt_section(context)));
    if !context.root.as_os_str().is_empty() {
        let styles = super::art_style::prompt_section(context, message);
        out.push(Section::new("art styles", "The art styles", styles).per_message());
        out.push(Section::new("keywords", "The set's keywords", super::keyword::prompt_section(context)));
        let print = super::print::prompt::prompt_section(&context.root);
        out.push(Section::new("print", "The print runs and boosters", print));
        // Other sets: a line each, their cards only for a message about them.
        let others = super::other_sets::summary_section(context);
        out.push(Section::new("other sets", "The other sets", others));
        let other_cards = super::other_sets::cards_section(context, message);
        out.push(Section::new("other cards", "Other sets' cards", other_cards).per_message());
        // The deleted files, only for a message about them.
        if super::archived::mentions_archive(message) {
            let archive = super::archived::prompt_section(&context.root);
            out.push(Section::new("archive", "The archive", archive).per_message());
        }
    }
    // Files referenced with @, ahead of the open card. AI prompt: agent-references
    let references = super::refs::prompt_section(&context.references);
    out.push(Section::new("references", "Files referenced with @", references).always());
    out.push(Section::new("open card", "The open card", open_card(context, lints)).always());
    let versions = super::card_history::prompt_section(&context.versions, super::threads::now() as i64);
    out.push(Section {
        stable: Some(super::card_history::prompt_section(&context.versions, 0)),
        ..Section::new("versions", "The earlier versions", versions).per_message()
    });
    out
}

/// The card list: a line per card, a flagged card's with the last
/// comments of its review thread.
fn card_list(context: &AgentContext) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "# Cards ({}): file | name | cost | type | rarity | #number | P/T | rules | has flavor? | has art_prompt? [| FLAGGED [| comments: the review thread's last]]",
        context.cards.len()
    );
    // Flagged cards' review threads (`card::reviews`), read once.
    let threads = if context.root.as_os_str().is_empty() || !context.cards.iter().any(|(_, card)| card.is_flagged()) {
        Default::default()
    } else {
        card::reviews::index(&context.root)
    };
    for (path, card) in &context.cards {
        let field = |value: &Option<String>| value.clone().unwrap_or_default();
        let pt = match (&card.power, &card.toughness, &card.loyalty) {
            (Some(p), Some(t), _) => format!("{p}/{t}"),
            (_, _, Some(l)) => format!("loyalty {l}"),
            _ if let Some(c) = card.counter(0) => format!("{} {}", c.field, field(&card.counter_value(0))),
            _ => String::new(),
        };
        let rules = cut(&field(&card.rules_text).replace('\n', " / "), RULES_CHARS);
        let _ = writeln!(
            out,
            "{} | {} | {} | {} | {} | #{} | {} | {} | {} | {}",
            file_name(path),
            shown_name(card, &context.set),
            field(&card.mana_cost),
            field(&card.type_line),
            field(&card.rarity),
            field(&card.collector_number),
            pt,
            rules,
            if card.flavor_text.is_some() { "flavor" } else { "no flavor" },
            match card.art_prompt.as_ref().map(card::art_prompts::ArtPrompts::count) {
                None | Some(0) => "NO art_prompt".to_string(),
                Some(1) => "art_prompt".to_string(),
                Some(n) => format!("{n} art_prompts"),
            },
        );
        if card.is_flagged() {
            // The row's end: ` | FLAGGED`.
            out.pop();
            out.push_str(" | FLAGGED\n");
            if let Some(comments) = last_comments(&threads, path) {
                out.pop();
                let _ = writeln!(out, " | comments: {comments}");
            }
        }
    }
    out
}

/// The open card's TOML as the editor has it, the style its art is drawn
/// in (context for its art_prompt), and its lints when `lints`.
fn open_card(context: &AgentContext, lints: bool) -> String {
    let mut out = String::new();
    match &context.active {
        Some((path, text)) => {
            let _ = writeln!(out, "\n# The open card: {}\n```toml\n{}\n```", file_name(path), text.trim());
            let card = context.set.parse_card(text).ok();
            if let Some(card) = &card {
                let styles = match context.root.as_os_str().is_empty() {
                    true => card::art_styles::builtins(),
                    false => card::art_styles::list(&context.root),
                };
                let style = crate::art::prompt::style_context(&styles, &context.set, card, None);
                let _ = write!(out, "{style}");
            }
            if let Some(card) = card.filter(|_| lints) {
                let lints = card::lint::lint_in_set(&card, &context.set.keywords);
                let found = if lints.is_empty() { "none".into() } else { card::lint::summary(&lints) };
                let _ = writeln!(out, "# Lints for the open card\n{found}");
            }
        }
        None => out.push_str("\n# No card is open.\n"),
    }
    out
}

/// The thread as the prompt shows it under its heading: a line per
/// message, "User: …", "App (error): …" or "You: …" ([`thread_lines`]);
/// nothing for none.
pub(crate) fn thread_section(thread: &[(Role, String)]) -> String {
    if thread.is_empty() {
        return String::new();
    }
    format!("\n# The conversation so far\n{}", thread_lines(thread))
}

/// `thread` a line per message, each labelled by who said it
/// ([`super::threads::speaker`]): what the prompt, a resumed session's "In
/// the chat since your last answer" and the summary request all show.
pub(crate) fn thread_lines(thread: &[(Role, String)]) -> String {
    let mut out = String::new();
    for (role, text) in thread {
        let _ = writeln!(out, "{}: {text}", super::threads::speaker(*role));
    }
    out
}

/// The prompt's end: the user's message.
pub(crate) fn message_section(message: &str) -> String {
    format!("\n# The user's message\n{message}\n")
}

/// A card's name in the card list: its full English name, and in a set in
/// another language its translation when it has one (`Fire // Ice (sv:
/// Eld // Is)`).
fn shown_name(card: &card::Card, set: &card::SetMeta) -> String {
    let english = card.full_name();
    if set.locale.is_english() {
        return english;
    }
    let translated = card::lang::full_name_in(card, &set.locale.code);
    if translated == english { english } else { format!("{english} ({}: {translated})", set.locale.code) }
}

/// In a set in another language: how many cards are translated, and the
/// dictionary's words for Magic's terms (keywords, card types, the
/// subtypes the set's cards use and the glossary), for translating
/// cards consistently. Nothing for English.
fn language_section(set: &card::SetMeta, cards: &[(std::path::PathBuf, card::Card)]) -> String {
    let locale = &set.locale;
    if locale.is_english() {
        return String::new();
    }
    let language = card::lang::english_name(&locale.code);
    let translated = cards.iter().filter(|(_, card)| locale.translation(card).is_some()).count();
    let dict = &locale.dict;
    let used: std::collections::BTreeSet<String> = cards
        .iter()
        .flat_map(|(_, card)| card.face_cards())
        .filter_map(|face| {
            face.type_line.as_deref().map(|t| card::lang::dictionary::split_type_line(t).1.map(str::to_string))
        })
        .flatten()
        .flat_map(|subtypes| subtypes.split_whitespace().map(str::to_string).collect::<Vec<_>>())
        .collect();
    let pairs = |table: &std::collections::BTreeMap<String, String>| {
        table.iter().map(|(english, own)| format!("{english} = {own}")).collect::<Vec<_>>().join("; ")
    };
    let subtypes: Vec<String> =
        used.iter().filter_map(|word| dict.type_word(word).map(|own| format!("{word} = {own}"))).collect();
    let mut out = format!(
        "
# Language: {language} ({}; {translated} of {} cards have [lang.{}])
",
        locale.code,
        cards.len(),
        locale.code
    );
    let _ = writeln!(out, "Keywords: {}", pairs(&dict.keywords));
    let types = dict.supertypes.iter().chain(&dict.types).map(|(e, o)| format!("{e} = {o}")).collect::<Vec<_>>();
    let _ = writeln!(out, "Types: {}", types.join("; "));
    if !subtypes.is_empty() {
        let _ = writeln!(out, "The set's subtypes: {}", subtypes.join("; "));
    }
    if !dict.glossary.is_empty() {
        let _ = writeln!(out, "Terms: {}", pairs(&dict.glossary));
    }
    out
}

/// How a follow-up round's message starts; the stub knows it by it.
pub const FOLLOW_UP_REQUEST: &str = "Carry on with the user's request below:";
/// The start of the line of a follow-up round's message with what is left.
pub const FOLLOW_UP_LEFT: &str = "What is left, as your last answer said: ";
/// That line after an answer whose JSON broke, whose own count is lost.
pub const FOLLOW_UP_LEFT_BEFORE: &str = "What was left before your last answer: ";
/// Before the most items a round may do, after an answer was cut off.
pub const FOLLOW_UP_AT_MOST: &str = "Do at most ";
/// How a follow-up round says the last answer's actions weren't valid JSON.
pub const FOLLOW_UP_BAD_JSON: &str = "Your last answer's actions block wasn't valid JSON";

/// What a follow-up round says besides the request ([`follow_up_request`]).
#[derive(Clone, Debug, Default)]
pub struct FollowUp<'a> {
    /// What the last answer said is left (`remaining` items: `more`).
    pub remaining: Option<u32>,
    pub more: &'a str,
    /// What was done for the request so far: counts per kind and the
    /// last files ([`super::job::Job::done_note`]).
    pub done: &'a str,
    /// The most items to do this round, after an answer was cut off.
    pub batch: Option<u32>,
    /// The last answer was cut off.
    pub cut_off: bool,
    /// The last answer's actions weren't valid JSON: where they broke.
    pub bad_json: Option<&'a super::answer_json::BadJson>,
}

/// The message of a big job's follow-up round ([`super::job`]), sent by
/// itself when an answer said something is left: the rest of `request`,
/// the user's message that started it, in full (the thread cuts long
/// messages), with what the last answer said is left and what was done
/// for it so far, so nothing is done twice; after a cut-off answer, a
/// smaller batch; after an answer whose actions weren't valid JSON, where
/// it broke, what of it was made and a reminder to escape strings.
/// AI prompt: agent-follow-up
pub fn follow_up_request(request: &str, follow: &FollowUp) -> String {
    let left = match (follow.remaining, follow.more.trim()) {
        (Some(n), "") => format!("{n} more"),
        (Some(n), more) if more.contains(&n.to_string()) => more.to_string(),
        (Some(n), more) => format!("{more} ({n} left)"),
        (None, "") if follow.bad_json.is_some() => "(not said yet)".to_string(),
        (None, "") => "(your last answer didn't say)".to_string(),
        (None, more) => more.to_string(),
    };
    let mut out = format!(
        "{FOLLOW_UP_REQUEST} do the next batch of what is left, as much as fits in one answer, and give \
         \"remaining\" (the count of items still left, with what they are) again unless nothing is left after \
         this answer. Don't do again what was done for it already.\n"
    );
    match (follow.cut_off, follow.batch) {
        (true, Some(n)) => {
            let _ = writeln!(
                out,
                "Your last answer was cut off: what it held past the list of what is done below wasn't made. \
                 {FOLLOW_UP_AT_MOST}{n} items this round."
            );
        }
        (false, Some(n)) => {
            let _ = writeln!(out, "{FOLLOW_UP_AT_MOST}{n} items a round (bigger answers were cut off).");
        }
        _ => {}
    }
    if let Some(bad) = follow.bad_json {
        let near = match bad.near.is_empty() {
            true => String::new(),
            false => format!(", here (marked {}): {}", super::answer_json::HERE, bad.near),
        };
        let made = match bad.kept {
            0 => "None of its actions were made: do them again.".to_string(),
            n => format!(
                "Only its first {n} actions, before the break, were read (what they made is in the list of what is \
                 done below); do the rest of it again."
            ),
        };
        let _ = writeln!(
            out,
            "{FOLLOW_UP_BAD_JSON} ({}){near}\n{made} Write the block as strict JSON: inside a string, escape every \" \
             as \\\" and every \\ as \\\\, in the toml of create_card and update_card too (each quote of the TOML \
             is \\\" in the JSON) and in flavor text.",
            bad.error
        );
    }
    let said = match follow.bad_json {
        Some(_) => FOLLOW_UP_LEFT_BEFORE,
        None => FOLLOW_UP_LEFT,
    };
    let _ = write!(out, "\n{said}{left}\n\n{}\n", follow.done.trim());
    let _ = write!(out, "\nThe user's request, in full:\n{}\n", request.trim());
    out
}

/// What an art_prompt is, in [`SYSTEM_PROMPT`] and every request for one:
/// the content only, the look being the art style's.
pub const ART_PROMPT_CONTENT: &str = "An art_prompt describes only the content: who and what is in the picture, what is happening, where, the key action or moment, and the viewpoint or framing when it matters to the story. It has no medium, technique, palette or colours as style, lighting mood, rendering, artist names, \"in the style of\", texture, or film or camera terms: those belong to the card's art style, which the app adds after the art_prompt.";

/// Issues' "Fix all of this kind": what it asks of the agent, before the
/// lint's id and the cards that have it.
pub const FIX_LINTS: &str = "These cards all have the same lint: a finding of the app's checks against modern \
     Oracle templating and the card format. Fix it on each card with set_fields (or update_card), changing only \
     what the lint is about and keeping the card's design. Each card's current text for it is given below (the \
     fields the lint is about, or the whole file): fix every card whose text is given in this answer, as many as \
     fit, with set_fields, without opening the cards one by one, and give \"remaining\" for the rest. When a \
     card's fix needs a person's decision, say what the options are and leave that card as it is.";

pub use super::lint_texts::fix_lints_request;

/// How the card tab's "Suggest text for missing fields" asks starts; the
/// stub knows the request by it.
pub const MISSING_FIELDS_REQUEST: &str = "Suggest text for the missing fields of";

/// Review Flagged Cards: what it asks of the agent, before the list of
/// flagged cards.
pub const REVIEW_FLAGGED: &str = "These cards are flagged for review, each with the last comments of its review \
     thread (what to look at). For each card, check the comments against the card and propose a fix with \
     set_fields (or update_card), keeping the card's design unless the comments ask otherwise, and clear its flag \
     (\"flag\": \"\") in the same set_fields when the fix settles them. When they need a person's decision, say \
     what the options are and leave its flag. A card without comments means: look the card over.";

/// The message Review Flagged Cards sends: [`REVIEW_FLAGGED`], then each
/// flagged card's file and name, and the last comments of its review
/// thread in the set at `root`, then the cards' files (within
/// [`super::lint_texts::TEXT_CHARS`]). AI prompt: review-flagged
pub fn review_flagged_request(root: &std::path::Path, cards: &[(std::path::PathBuf, card::Card)]) -> String {
    let threads = card::reviews::index(root);
    let mut out = format!("{REVIEW_FLAGGED}\n\nFlagged cards ({}):\n", cards.len());
    for (path, card) in cards {
        let comments = last_comments(&threads, path).unwrap_or_else(|| "(no comments)".into());
        let _ = writeln!(out, "- {} ({}): {comments}", file_name(path), card.name);
    }
    if !cards.is_empty() {
        let _ = write!(out, "\n{}", super::lint_texts::flagged_texts(cards));
    }
    out
}

/// The comments the agent sees of a card's review thread: the last
/// [`THREAD_COMMENTS`], [`THREAD_CHARS`] characters in all, as
/// "@anna: Make it 5 mana / @fredrik: Agreed".
const THREAD_COMMENTS: usize = 3;
const THREAD_CHARS: usize = 300;

fn last_comments(
    threads: &std::collections::HashMap<std::path::PathBuf, Vec<card::reviews::Comment>>,
    path: &std::path::Path,
) -> Option<String> {
    let lines = card::reviews::latest(threads.get(path)?, THREAD_COMMENTS, THREAD_CHARS);
    (!lines.is_empty())
        .then(|| lines.iter().map(|line| format!("{}: {}", line.author, line.text)).collect::<Vec<_>>().join(" / "))
}

/// The one request for values of exactly `missing` (from
/// [`card::missing::missing_fields`]) on `card`, the open card in
/// `filename`: a line per face listing its fields, and set_fields
/// actions per face asked for. AI prompt: suggest-missing
pub fn missing_fields_request(filename: &str, card: &card::Card, missing: &[card::missing::MissingField]) -> String {
    let mut out = format!("{MISSING_FIELDS_REQUEST} {filename} ({}), exactly these and no others:\n", card.full_name());
    let mut faces: Vec<usize> = missing.iter().map(|m| m.face).collect();
    faces.dedup();
    for face in &faces {
        let fields: Vec<String> = missing
            .iter()
            .filter(|m| m.face == *face)
            .map(|m| match &m.hint {
                Some(hint) => format!("{} ({hint})", m.field),
                None => m.field.to_string(),
            })
            .collect();
        let name = card::face_edit::label(card, *face);
        let _ = writeln!(out, "- face {} ({name}): {}", face + 1, fields.join(", "));
    }
    let rarity = card.rarity.as_deref().unwrap_or("common");
    let _ = write!(
        out,
        "Write in modern Oracle templating and the card format, fitting the card's colours ({}), its rarity \
         ({rarity}) under New World Order, its other faces and the set's goals; keep its design \
         and don't change any field that isn't listed. Answer with one set_fields action per face listed, with \
         \"face\" set to its number and only its listed fields.",
        card.frame().name(),
    );
    if missing.iter().any(|m| m.field == "art_prompt") {
        let _ = write!(out, " {ART_PROMPT_CONTENT} Write it in English.");
    }
    out
}

/// The overview's "✦ Fill skeleton gaps": `count` new cards for the
/// biggest `gaps` against the `goals`, all of card type `kind` when the
/// skeleton shows one. AI prompt: fill-gaps
pub fn fill_gaps_request(count: i64, kind: Option<&str>, goals: &str, gaps: &str) -> String {
    let (cards, only) = match kind {
        Some(kind) => (format!("{kind} cards"), format!(" Every card must be a {kind}.")),
        None => ("cards".to_string(), String::new()),
    };
    format!(
        "Fill skeleton gaps: propose {count} new {cards} for the biggest gaps between the set and its goals, as \
         create_card actions.{only} Fit the set's archetypes (tag each card's `archetype`), the colour pie and New \
         World Order at common. The goals:\n{goals}\nThe biggest gaps:\n{gaps}"
    )
}

/// How many target gaps go in the prompt.
const GAPS: usize = 8;

/// The set's goals and its biggest shortfalls against them, when it has
/// any targets or archetypes.
fn target_gaps(out: &mut String, context: &AgentContext) {
    if context.set.targets.is_none() && context.set.archetypes.is_empty() {
        return;
    }
    let report = card::design::Report::of(&context.set, context.cards.iter().map(|(_, card)| card));
    let goals = card::design::goals_summary(&report.targets);
    let _ = writeln!(out, "\n# The set's goals\n{goals}");
    let gaps = card::design::gap_summary(&report.gaps(), GAPS);
    if !gaps.is_empty() {
        let _ = writeln!(
            out,
            "\n# Biggest gaps against the set's goals (colour × rarity, signposts, types, curve)\n{gaps}"
        );
    }
}

/// How the agent names a file: a card by its path in the card folder
/// (`bolt.toml`, `red/bolt.toml` in a subfolder), anything else by its name.
pub(crate) fn file_name(path: &Path) -> String {
    if let Some(dir) = card::folders::content_ancestor(path, card::folders::is_cards_dir_name)
        && let Ok(rel) = path.strip_prefix(dir)
    {
        return card::paths::slashed(rel);
    }
    path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut cut: String = text.chars().take(max).collect();
    cut.push('…');
    cut
}

#[cfg(test)]
mod tests {
    use super::*;
    use card::Card;
    use std::path::PathBuf;

    #[test]
    fn prompt_lists_cards_and_the_open_card() {
        let mut card = Card::named("Ember Hound");
        card.mana_cost = Some("{1}{R}".into());
        card.power = Some("2".into());
        card.toughness = Some("1".into());
        let context = AgentContext {
            root: PathBuf::from("/set"),
            cards: vec![(PathBuf::from("/set/card/ember_hound.toml"), card.clone())],
            active: Some((PathBuf::from("/set/card/ember_hound.toml"), card.to_toml())),
            ..Default::default()
        };
        let history = vec![(Role::User, "hi".to_string()), (Role::Agent, "hello".to_string())];
        let prompt = user_prompt(&context, &history, "make it better");
        assert!(prompt.contains("ember_hound.toml | Ember Hound | {1}{R}"));
        assert!(prompt.contains("2/1"));
        assert!(prompt.contains("NO art_prompt"));
        assert!(prompt.contains("# The open card: ember_hound.toml"));
        assert!(prompt.contains("User: hi\nYou: hello"));
        assert!(prompt.ends_with("make it better\n"));
        assert!(prompt.contains("# Lints for the open card\nwarn missing-art-prompt"));
        assert!(!prompt.contains("# Biggest gaps"));
        assert!(!prompt.contains("[cut:"), "nothing cut");
    }

    #[test]
    fn the_thread_goes_whole_within_its_budget() {
        use crate::agent::threads::HISTORY_CHARS;
        // A pasted lore text of ~4,000 characters and a long answer.
        let paste =
            format!("# Folk\n{}### Klädsel\n\nEn lång, mörk mantel.\n", "Lore that goes on and on. ".repeat(150));
        let answer = format!("Here it is.\n{}", "Ångest. ".repeat(500));
        assert!(paste.chars().count() > 3900 && answer.chars().count() > 3900);
        let history = vec![(Role::User, paste.clone()), (Role::Agent, answer.clone())];
        let prompt = user_prompt(&AgentContext::default(), &history, "copy the clothing from above");
        assert!(prompt.contains(&format!("User: {paste}\nYou: {answer}\n")), "both whole");
        assert!(!prompt.contains("[cut:") && !prompt.contains("(Summary of"));
        // No count cap: 30 short messages all go.
        let history: Vec<_> = (0..30)
            .map(|i| if i % 2 == 0 { (Role::User, format!("ask {i}")) } else { (Role::Agent, format!("answer {i}")) })
            .collect();
        let prompt = user_prompt(&AgentContext::default(), &history, "hi");
        let all: String =
            history.iter().map(|(role, text)| format!("{}: {text}\n", crate::agent::threads::speaker(*role))).collect();
        assert!(prompt.contains(&format!("# The conversation so far\n{all}\n# The user's message")), "{prompt}");
        // Over the budget: the oldest summarised, the newest whole.
        let big = |i: usize| format!("{i:02} {}", "x".repeat(HISTORY_CHARS / 4 - 3));
        let history: Vec<_> = (0..6).map(|i| (Role::User, big(i))).collect();
        let prompt = user_prompt(&AgentContext::default(), &history, "hi");
        assert!(
            prompt.contains("# The conversation so far\nYou: (Summary of the 2 earlier messages"),
            "oldest summarised"
        );
        let newest: String = (2..6).map(|i| format!("User: {}\n", big(i))).collect();
        assert!(prompt.contains(&format!("\n{newest}\n# The user's message")), "newest whole");
        assert!(!prompt.contains(&format!("User: {}", big(1))));
    }

    #[test]
    fn the_apps_errors_go_in_the_thread_so_the_agent_can_put_them_right() {
        let missing = "There is no card file the_leaning_tower_of_norrbake.toml. \
                       Did you mean the_leaning_tower_of_norrbarke.toml?";
        let history = vec![
            (Role::User, "Give the tower Bolt's art".to_string()),
            (Role::Agent, "Done.".to_string()),
            (Role::Error, missing.to_string()),
        ];
        let prompt = user_prompt(&AgentContext::default(), &history, "try again");
        let thread = format!(
            "# The conversation so far\nUser: Give the tower Bolt's art\nYou: Done.\nApp (error): {missing}\n\n\
             # The user's message\ntry again\n"
        );
        assert!(prompt.ends_with(&thread), "{prompt}");
    }

    #[test]
    fn a_set_in_swedish_shows_translated_names_and_the_glossary() {
        let mut fire = Card::from_toml(
            "name = \"Fire\"\nlayout = \"split\"\ntype_line = \"Creature — Human Devotee\"\n\n[lang.sv]\nname = \"Eld\"\n\n\
             [[faces]]\nname = \"Ice\"\n\n[faces.lang.sv]\nname = \"Is\"\n",
        )
        .unwrap();
        let bolt = Card::named("Bolt");
        let set =
            card::SetMeta { language: "sv".into(), locale: card::lang::Locale::built_in("sv"), ..Default::default() };
        let cards =
            vec![(PathBuf::from("/set/card/fire.toml"), fire.clone()), (PathBuf::from("/set/card/bolt.toml"), bolt)];
        let context = AgentContext { cards: cards.clone(), set, ..Default::default() };
        let prompt = user_prompt(&context, &[], "translate the set");
        assert!(prompt.contains("fire.toml | Fire // Ice (sv: Eld // Is) |"), "{prompt}");
        assert!(prompt.contains("bolt.toml | Bolt |"));
        assert!(prompt.contains("# Language: Swedish (sv; 1 of 2 cards have [lang.sv])"));
        assert!(prompt.contains("Flying = Flygande"));
        assert!(prompt.contains("The set's subtypes: Devotee = Anhängare; Human = Människa"), "{prompt}");
        assert!(SYSTEM_PROMPT.contains("\"lang.sv.name\""));
        assert!(SYSTEM_PROMPT.contains("never write lang.*.art_prompt"));
        assert!(SYSTEM_PROMPT.contains(
            "art_prompt is for the image model: always write it in English, even in a set in another language"
        ));
        assert!(SYSTEM_PROMPT.contains("translating the set leaves art_prompt as it is"));
        // Art prompts and styles add no cast of their own.
        assert!(SYSTEM_PROMPT.contains("Name only the characters and creatures the card is about"));
        assert!(SYSTEM_PROMPT.contains("give no example people, creatures, animals or scenes"));
        assert!(SYSTEM_PROMPT.contains("A style describes the look only"));
        assert!(SYSTEM_PROMPT.contains("belongs in that card's own art_prompt, extra characters included"));
        assert!(super::super::art_style::FROM_LORE_PROMPT.contains("no example people,"));
        assert!(super::super::art_style::FROM_LORE_PROMPT.contains("belongs in each card's own art prompt"));
        // English: neither.
        fire.lang.clear();
        let context = AgentContext { cards, ..Default::default() };
        let prompt = user_prompt(&context, &[], "hi");
        assert!(prompt.contains("fire.toml | Fire // Ice |") && !prompt.contains("# Language"));
    }

    #[test]
    fn art_prompts_describe_the_content_and_see_the_cards_style_as_context() {
        assert!(SYSTEM_PROMPT.contains(ART_PROMPT_CONTENT));
        assert!(ART_PROMPT_CONTENT.contains("describes only the content"));
        assert!(ART_PROMPT_CONTENT.contains("no medium, technique, palette"));
        assert!(!SYSTEM_PROMPT.contains("mood, style, and how it's framed"));
        assert!(!SYSTEM_PROMPT.contains("oil painting"));
        assert!(SYSTEM_PROMPT.contains("as context only: don't repeat or contradict it"));
        let text = "name = \"Hook\"\nart_style = \"ukiyo-e\"\nart_prompt = \"A giant hurls a boulder\"\n";
        let context =
            AgentContext { active: Some((PathBuf::from("/set/card/hook.toml"), text.into())), ..Default::default() };
        let prompt = user_prompt(&context, &[], "suggest an art prompt");
        let style = format!("Art style ({}): ", crate::art::prompt::STYLE_CONTEXT);
        let line = prompt.lines().find(|line| line.starts_with(&style)).unwrap_or_else(|| panic!("{prompt}"));
        assert!(line.contains("(ukiyo-e) — "), "{line}");
        assert!(prompt.find("# The open card").unwrap() < prompt.find(&style).unwrap());
    }

    #[test]
    fn an_art_prompt_may_be_a_list_whose_first_is_the_default() {
        assert!(
            SYSTEM_PROMPT
                .contains("An art_prompt can also be a list, art_prompt = [\"…\", \"…\"], whose first is the default")
        );
        assert!(SYSTEM_PROMPT.contains("It replaces the entire previous value, even a list"));
        assert!(SYSTEM_PROMPT.contains("Only create or add alternatives when the user explicitly asks"));
        assert!(SYSTEM_PROMPT.contains("History keeps them"));
        for (_, request) in &crate::card_tab::sidebar::AGENT_PROMPTS[2..=3] {
            assert!(request.contains("Replace the entire art_prompt with one string"), "{request}");
        }
        let card = Card::from_toml("name = \"Hook\"\nart_prompt = [\"A giant\", \"A boulder\"]\n").unwrap();
        let context = AgentContext { cards: vec![(PathBuf::from("/set/card/hook.toml"), card)], ..Default::default() };
        assert!(user_prompt(&context, &[], "hi").contains("| no flavor | 2 art_prompts"));
    }

    #[test]
    fn missing_fields_request_names_exactly_the_missing_fields() {
        let delver = Card::from_toml(
            "name = \"Delver of Secrets\"\nlayout = \"transform\"\nmana_cost = \"{U}\"\nrarity = \"uncommon\"\n\
             type_line = \"Creature\"\nrules_text = \"r\"\npower = 1\ntoughness = 1\nart_prompt = \"a\"\n\n\
             [[faces]]\nname = \"Insectile Aberration\"\ntype_line = \"Creature — Human Insect\"\n\
             rules_text = \"Flying\"\npower = 3\ntoughness = 2\nflavor_text = \"f\"\n",
        )
        .unwrap();
        let missing = card::missing::missing_fields(&delver);
        let request = missing_fields_request("delver_of_secrets.toml", &delver, &missing);
        let lines: Vec<&str> = request.lines().filter(|line| line.starts_with("- face")).collect();
        assert_eq!(
            lines,
            [
                "- face 1 (Delver of Secrets): type_line (keep “Creature” and add its subtypes after an em dash), \
                 flavor_text",
                "- face 2 (Insectile Aberration): art_prompt",
            ]
        );
        assert!(request.starts_with("Suggest text for the missing fields of delver_of_secrets.toml"));
        assert!(request.contains("(blue)") && request.contains("(uncommon)"));
        assert!(request.contains("set_fields"));
        // No other field is named.
        for field in ["mana_cost", "rules_text", "power", "toughness", "loyalty", "defense", "name:"] {
            assert!(!lines.iter().any(|line| line.contains(field)), "{field} in {lines:?}");
        }
    }

    #[test]
    fn follow_up_request_has_the_whole_request_what_is_left_and_what_was_done() {
        let notes: String =
            (1..=21).map(|i| format!("{i}. Card {i}: {}\n", "a long design note that goes on. ".repeat(3))).collect();
        let request = format!("Add all these cards:\n{notes}");
        let done = "Done for it so far (2: 2 new cards):\n- Ember Hound (card/ember_hound.toml): new card, applied\n\
                    - Wick Moth (card/wick_moth.toml): new card, undone by the user";
        let follow = FollowUp {
            remaining: Some(9),
            more: "9 more cards from the notes: A Sip of Lampblack, …",
            done,
            ..Default::default()
        };
        let message = follow_up_request(&request, &follow);
        assert!(message.starts_with(FOLLOW_UP_REQUEST), "{message}");
        assert!(
            message.contains(
                "What is left, as your last answer said: 9 more cards from the notes: A Sip of Lampblack, …\n"
            )
        );
        assert!(message.contains(&format!("\n\n{done}\n")), "{message}");
        assert!(!message.contains(FOLLOW_UP_AT_MOST), "no batch asked for");
        assert!(message.ends_with(&format!("The user's request, in full:\n{}\n", request.trim())), "{message}");
        assert!(message.contains("21. Card 21: a long design note"), "nothing cut");
        let left = |remaining, more| follow_up_request("x", &FollowUp { remaining, more, ..Default::default() });
        assert!(left(Some(4), "").contains("your last answer said: 4 more\n"));
        assert!(left(Some(4), "the blue ones").contains("your last answer said: the blue ones (4 left)\n"));
        // After a cut-off answer: a smaller batch, and why.
        let cut = FollowUp { remaining: Some(30), batch: Some(6), cut_off: true, ..Default::default() };
        let message = follow_up_request("x", &cut);
        assert!(message.contains("Your last answer was cut off"), "{message}");
        assert!(message.contains("Do at most 6 items this round."), "{message}");
        let later = follow_up_request("x", &FollowUp { batch: Some(6), ..Default::default() });
        assert!(later.contains("Do at most 6 items a round (bigger answers were cut off)."), "{later}");
        assert!(!later.contains(FOLLOW_UP_BAD_JSON));
        // After invalid JSON: where it broke, what of it was made, and to escape.
        let bad = super::super::answer_json::BadJson {
            error: "expected `,` or `}` at line 17 column 67".into(),
            near: "name = \"<<HERE>>Ash Hound".into(),
            kept: 41,
        };
        let message = follow_up_request("x", &FollowUp { bad_json: Some(&bad), ..Default::default() });
        assert!(
            message.contains(
                "Your last answer's actions block wasn't valid JSON (expected `,` or `}` at line 17 column 67), here \
                 (marked <<HERE>>): name = \"<<HERE>>Ash Hound\nOnly its first 41 actions, before the break, were read"
            ),
            "{message}"
        );
        assert!(
            message.contains("escape every \" as \\\" and every \\ as \\\\, in the toml of create_card"),
            "{message}"
        );
        assert!(message.contains(&format!("\n{FOLLOW_UP_LEFT_BEFORE}(not said yet)\n")), "{message}");
        assert!(!message.contains(FOLLOW_UP_LEFT), "its count isn't its own: {message}");
        let none = super::super::answer_json::BadJson { kept: 0, near: String::new(), ..bad };
        let message = follow_up_request("x", &FollowUp { bad_json: Some(&none), ..Default::default() });
        assert!(message.contains("column 67)\nNone of its actions were made: do them again."), "{message}");
        // The whole message goes to the model, however long, after the thread.
        let message = follow_up_request(&request, &follow);
        let prompt = user_prompt(&AgentContext::default(), &[(Role::User, request.clone())], &message);
        assert!(prompt.contains(&format!("User: {request}\n")), "whole in the thread too");
        assert!(prompt.ends_with(&format!("# The user's message\n{message}\n")));
    }

    #[test]
    fn the_system_prompt_asks_for_strict_json() {
        let line = SYSTEM_PROMPT.lines().find(|line| line.starts_with("The block must be strict JSON")).unwrap();
        assert!(line.contains(r#"escape each " as \" and each \ as \\"#), "{line}");
    }

    #[test]
    fn the_system_prompt_asks_for_the_whole_request_and_a_remaining_count() {
        assert!(SYSTEM_PROMPT.contains("Finish the whole request in this answer"));
        assert!(SYSTEM_PROMPT.contains("\"remaining\""));
        assert!(!SYSTEM_PROMPT.contains("Continue"));
        assert!(!SYSTEM_PROMPT.contains("At most 12"));
        // Big jobs: in batches, a count with every one, never done early.
        let big = SYSTEM_PROMPT.lines().find(|line| line.starts_with("Big jobs")).expect("its own paragraph");
        assert!(big.contains("batches") && big.contains("\"remaining_count\""), "{big}");
        assert!(big.contains("Never say the job is done"), "{big}");
    }

    #[test]
    fn referenced_files_come_ahead_of_the_open_card() {
        use crate::agent::refs::{Attachment, Body};
        let card = Card::named("Ember Hound");
        let context = AgentContext {
            active: Some((PathBuf::from("/set/card/ember_hound.toml"), card.to_toml())),
            references: vec![Attachment {
                rel: "card/serra_angel.toml".into(),
                body: Body::Text { text: "name = \"Serra Angel\"\n".into(), cut_from: None },
            }],
            ..Default::default()
        };
        let prompt = user_prompt(&context, &[], "@card/serra_angel.toml make a variant");
        let refs = prompt.find("# Files the user referenced with @").expect("the section");
        let open = prompt.find("# The open card").unwrap();
        assert!(refs < open, "{prompt}");
        assert!(prompt.contains("## card/serra_angel.toml\n```toml\nname = \"Serra Angel\"\n```"), "{prompt}");
        assert!(!user_prompt(&AgentContext::default(), &[], "hi").contains("# Files the user referenced"));
    }

    #[test]
    fn prompt_lists_target_gaps() {
        let mut set = card::SetMeta::default();
        set.targets = Some(card::targets::Targets { size: Some(20), ..Default::default() });
        let context = AgentContext { set, ..Default::default() };
        let prompt = user_prompt(&context, &[], "fill gaps");
        assert!(prompt.contains("# The set's goals\n- 20 cards (goals based on Default), basic lands apart"));
        assert!(prompt.contains("# Biggest gaps against the set's goals"));
        assert!(prompt.contains("common: 0 of"));
    }
}
