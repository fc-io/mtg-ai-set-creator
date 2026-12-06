#!/usr/bin/env python3
"""Recompute the set presets in crates/card/presets/ from Scryfall.

    python3 script/presets-from-scryfall.py            # writes inv, mrd, rav, tsp, zen, roe, blb
    python3 script/presets-from-scryfall.py zen        # only Zendikar

How the numbers are counted (docs/set-format.md, "Presets"):

- Cards: `set:<code> is:booster`, one print per Oracle card (Scryfall's
  default `unique=cards`), so showcase and borderless reprints of the same
  card count once. Basic lands are counted apart (`basics`, every printed
  art) and left out of everything else, so `size` is the set without its
  basics.
- Time Spiral is the 301-card main set only: its 121 "timeshifted" cards
  are Scryfall's separate set TSB (a reprint sheet with its own rarity) and
  aren't searched.
- Rarity: Scryfall's rarity; `special`/`bonus` cards count toward none.
- Colour: lands (any card with Land in its type line) are `land`; other
  cards go by their colours: none is `colorless`, one is that colour, two
  or more (hybrid too) is `multicolor`.
- Curve: nonland cards by mana value, 0 to 7+.
- Type: each card counted once per main type on its front face's type
  line, before the dash (an artifact creature is an artifact and a
  creature, a Dryad Arbor a land and a creature, a vehicle an artifact),
  as Scryfall's `t:` and the app's Card types panel count
  (`card::stats::CardType::all_of`); a card with none of them (a battle)
  is `other`. So the types add up to more than `size`.
- Common curve per colour: mono-coloured nonland commons by mana value.
- Cards (`<key>.cards.csv`, beside the preset): one row per card counted
  in `size`, numbers only, no names, for the Creature and Mana cost
  overviews (`card::reference`): rarity letter (c u r m s), colour group
  (W U B R G M C L, as above), the types it counts as (C creature,
  I instant, S sorcery, E enchantment, A artifact, P planeswalker, L land;
  `-` for none), mana value, the front face's mana cost (a split card's
  left half; empty for none) and, for a creature, power and toughness
  (`*` for anything not a plain number: `*`, `1+*`, X).
- Face rows: a split, adventure or modal double-faced card's faces after
  the first (Scryfall's `card_faces`; each is cast or played from the
  hand) follow its row, one each, `+` for the rarity, then the face's own
  colour group (from its cost; L for a land), type letters, mana value
  (from its cost), cost and power and toughness. The card's row stays as
  it was (front types, the card's mana value), so older readers' counts
  and the preset's numbers don't change. A transform, flip or meld
  card's back, which isn't cast, gets none; nor does a modal back with no
  cost unless it is a land. The overviews count these faces under a type
  filter (`card::compare`).

Text data only, one request per page with a User-Agent, well under
Scryfall's 10 requests a second. Not run by `cargo test`.
"""

import json
import sys
import time
import urllib.parse
import urllib.request
from pathlib import Path

SETS = {
    "inv": ("invasion", "Invasion", "INV", 2000),
    "mrd": ("mirrodin", "Mirrodin", "MRD", 2003),
    "rav": ("ravnica", "Ravnica: City of Guilds", "RAV", 2005),
    "tsp": ("time-spiral", "Time Spiral", "TSP", 2006),
    "zen": ("zendikar", "Zendikar", "ZEN", 2009),
    "roe": ("rise-of-the-eldrazi", "Rise of the Eldrazi", "ROE", 2010),
    "blb": ("bloomburrow", "Bloomburrow", "BLB", 2024),
}
OUT = Path(__file__).resolve().parent.parent / "crates" / "card" / "presets"
COLORS = ["W", "U", "B", "R", "G"]
COLOR_KEYS = ["w", "u", "b", "r", "g", "multicolor", "colorless", "land"]
TYPES = ["creature", "instant", "sorcery", "enchantment", "artifact", "planeswalker", "land"]
RARITIES = ["common", "uncommon", "rare", "mythic"]
HEADERS = {"User-Agent": "mtg-ai-set-creator/0.1 (preset stats)", "Accept": "application/json"}


def fetch(query, unique="cards"):
    url = "https://api.scryfall.com/cards/search?" + urllib.parse.urlencode(
        {"q": query, "unique": unique, "order": "set"}
    )
    cards = []
    while url:
        with urllib.request.urlopen(urllib.request.Request(url, headers=HEADERS)) as resp:
            page = json.load(resp)
        cards += page["data"]
        url = page.get("next_page") if page.get("has_more") else None
        time.sleep(0.15)
    return cards


def face(card, key):
    if key in card:
        return card[key]
    return (card.get("card_faces") or [{}])[0].get(key)


def tally(cards):
    rarity = dict.fromkeys(RARITIES, 0)
    color = dict.fromkeys(COLOR_KEYS, 0)
    curve = [0] * 8
    types = dict.fromkeys(TYPES + ["other"], 0)
    common_curve = {c.lower(): [0] * 8 for c in COLORS}
    basics, size, commons, common_creatures = 0, 0, 0, 0
    for card in cards:
        type_line = face(card, "type_line") or ""
        if "Basic" in type_line and "Land" in type_line:
            basics += 1
            continue
        size += 1
        if card["rarity"] in rarity:
            rarity[card["rarity"]] += 1
        land = "Land" in type_line
        colors = card.get("colors")
        if colors is None:
            colors = sorted({c for f in card.get("card_faces", []) for c in f.get("colors", [])})
        if land:
            group = "land"
        elif not colors:
            group = "colorless"
        elif len(colors) == 1:
            group = colors[0].lower()
        else:
            group = "multicolor"
        color[group] += 1
        mv = min(int(card.get("cmc", 0)), 7)
        if not land:
            curve[mv] += 1
        words = type_line.split("—")[0].split(" // ")[0].split()
        kinds = [t for t in TYPES if t.capitalize() in words] or ["other"]
        for kind in kinds:
            types[kind] += 1
        if card["rarity"] == "common":
            commons += 1
            common_creatures += "creature" in kinds
            if group in common_curve:
                common_curve[group][mv] += 1
    return dict(size=size, basics=basics, rarity=rarity, color=color, curve=curve, types=types,
                common_curve=common_curve, commons=commons, common_creatures=common_creatures)


TYPE_LETTERS = dict(zip(TYPES, "CISEAPL"))


def pt(value):
    return value if value is not None and value.isdigit() else "*"


FACE_LAYOUTS = {"split", "adventure", "modal_dfc"}


def cost_mv(cost):
    """A mana cost's mana value: `{2}{W}{W}` is 4, `{X}` 0, a hybrid 1."""
    total = 0
    for sym in cost.replace("}", "").split("{")[1:]:
        if sym.isdigit():
            total += int(sym)
        elif sym.startswith("2/"):
            total += 2
        elif sym not in ("X", "Y", "Z"):
            total += 1
    return total


def face_row(f):
    """A face row: `+`, then the face's own numbers."""
    type_line = f.get("type_line") or ""
    cost = f.get("mana_cost") or ""
    words = type_line.split("—")[0].split()
    kinds = "".join(TYPE_LETTERS[t] for t in TYPES if t.capitalize() in words) or "-"
    colors = [c for c in COLORS if "{" + c in cost or "/" + c + "}" in cost]
    group = "L" if "Land" in words else "C" if not colors else colors[0] if len(colors) == 1 else "M"
    power, toughness = ("", "") if "C" not in kinds else (pt(f.get("power")), pt(f.get("toughness")))
    return f"+,{group},{kinds},{cost_mv(cost)},{cost},{power},{toughness}"


def card_rows(cards):
    """The `<key>.cards.csv` rows, one per non-basic card."""
    rows = []
    for card in cards:
        type_line = face(card, "type_line") or ""
        if "Basic" in type_line and "Land" in type_line:
            continue
        land = "Land" in type_line
        colors = card.get("colors")
        if colors is None:
            colors = sorted({c for f in card.get("card_faces", []) for c in f.get("colors", [])})
        group = "L" if land else "C" if not colors else colors[0] if len(colors) == 1 else "M"
        words = type_line.split("—")[0].split(" // ")[0].split()
        kinds = "".join(TYPE_LETTERS[t] for t in TYPES if t.capitalize() in words) or "-"
        cost = (face(card, "mana_cost") or "").split(" // ")[0]
        power, toughness = "", ""
        if "C" in kinds:
            power, toughness = pt(face(card, "power")), pt(face(card, "toughness"))
        rarity = card["rarity"][0] if card["rarity"] in RARITIES else "s"
        rows.append(f"{rarity},{group},{kinds},{int(card.get('cmc', 0))},{cost},{power},{toughness}")
        if card.get("layout") in FACE_LAYOUTS:
            for f in card.get("card_faces", [])[1:]:
                if f.get("mana_cost") or "Land" in (f.get("type_line") or ""):
                    rows.append(face_row(f))
    return rows


def to_csv(key, rows):
    slug, name, code, year = SETS[key]
    head = [
        f"# {name} ({code}, {year}): every booster card but the basics, one per",
        "# Oracle card, numbers only; written by script/presets-from-scryfall.py.",
        "# A `+` row is another face of the card above (split, adventure, modal DFC).",
        "rarity,color,types,mv,cost,power,toughness",
    ]
    return "\n".join(head + rows) + "\n"


def to_toml(key, t):
    slug, name, code, year = SETS[key]
    inline = lambda d: "{ " + ", ".join(f"{k} = {v}" for k, v in d.items()) + " }"
    lines = [
        f"# {name} ({code}, {year}), counted from Scryfall by",
        "# script/presets-from-scryfall.py: booster cards, one per Oracle card,",
        "# basic lands apart. Don't edit by hand; run the script again.",
        f'id = "{slug}"',
        f'name = "{name}"',
        f'code = "{code}"',
        f"year = {year}",
        f"size = {t['size']}",
        f"basics = {t['basics']}",
        f"creature_share = {t['common_creatures'] / max(t['commons'], 1):.3f}"
        f"   # {t['common_creatures']} of {t['commons']} commons",
        f"rarities = {inline(t['rarity'])}",
        f"colors = {inline(t['color'])}",
        f"curve = {t['curve']}   # nonland, mana value 0 to 7+",
        f"types = {inline(t['types'])}",
        "",
        "[common_curve]   # mono-coloured nonland commons, 0 to 7+",
    ]
    lines += [f"{c} = {v}" for c, v in t["common_curve"].items()]
    return "\n".join(lines) + "\n"


def main():
    keys = sys.argv[1:] or list(SETS)
    OUT.mkdir(parents=True, exist_ok=True)
    for key in keys:
        cards = fetch(f"set:{key} is:booster")
        t = tally(cards)
        (OUT / f"{key}.cards.csv").write_text(to_csv(key, card_rows(cards)))
        # One Oracle card per basic land type; count their printed arts.
        # (Zendikar's 230a–249a, the non-full-art intro pack versions, aren't.)
        prints = fetch(f"set:{key} is:booster t:basic -is:boosterfun", unique="prints")
        t["basics"] = sum(p["collector_number"].isdigit() for p in prints)
        (OUT / f"{key}.toml").write_text(to_toml(key, t))
        time.sleep(0.5)
        print(key, t["size"], t["rarity"], t["color"], t["curve"], t["types"], "basics", t["basics"])


if __name__ == "__main__":
    main()
