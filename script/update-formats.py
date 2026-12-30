#!/usr/bin/env python3
"""Refresh the offline Constructed catalog. Review the diff before shipping it.

Pass a directory with sets.json, bulk-data.json, cards.jsonl.gz and wotc.html
instead to replay a snapshot without contacting either service.
"""
from collections import defaultdict
from datetime import date
import gzip
import json
from pathlib import Path
import re
import sys
import tempfile
import time
from urllib.request import Request, urlopen

OUT = Path(__file__).resolve().parents[1] / "crates/card/src/play/official"
WIZARDS = "https://magic.wizards.com/en/banned-restricted-list"
FORMATS = {
    "standard": "Standard", "pioneer": "Pioneer", "modern": "Modern",
    "extended": "Extended", "legacy": "Legacy", "vintage": "Vintage",
    "pauper": "Pauper", "commander": "Commander", "oathbreaker": "Oathbreaker",
    "historic": "Historic", "timeless": "Timeless", "alchemy": "Alchemy",
    "brawl": "Brawl", "competitivebrawl": "Competitive Brawl", "standardbrawl": "Standard Brawl",
}
ARENA = {"historic", "timeless", "alchemy", "brawl", "competitivebrawl", "standardbrawl"}
# At the July 22, 2013 retirement announcement (before Theros rotation).
EXTENDED = "zen wwk roe m11 som mbs nph m12 isd dka avr m13 rtr gtc dgm m14".split()
OLD_BANS = {"Jace, the Mind Sculptor", "Mental Misstep", "Ponder", "Preordain", "Stoneforge Mystic"}


def fetch(url, path):
    request = Request(url, headers={"User-Agent": "CardSetCreator-Formats/1.0 (https://github.com/fc-io/mtg-ai-set-creator)",
                                    "Accept": "*/*"})
    with urlopen(request, timeout=120) as response, path.open("wb") as file:
        while chunk := response.read(1024 * 1024):
            file.write(chunk)
    time.sleep(.15)


def download(folder):
    fetch(WIZARDS, folder / "wotc.html")
    fetch("https://api.scryfall.com/sets", folder / "sets.json")
    fetch("https://api.scryfall.com/bulk-data", folder / "bulk-data.json")
    url = bulk(folder)["jsonl_download_uri"]
    if not url.startswith("https://data.scryfall.io/default-cards/"):
        raise ValueError("Unexpected bulk data address")
    fetch(url, folder / "cards.jsonl.gz")


def bulk(folder):
    return next(f for f in json.loads((folder / "bulk-data.json").read_bytes())["data"]
                if f["type"] == "default_cards")


def updates(html):
    # The page's content entries have separate updatedAt timestamps. Never
    # substitute the fetch time or the date of the most recent announcement.
    dates = {}
    for entry in html.split('updatedAt:"')[1:]:
        match = re.search(r'identifier:"([a-zA-Z-]+)-banned"', entry[:450])
        if match:
            key = match[1].lower().replace("-", "")
            dates[key] = date.fromisoformat(entry[:10]).isoformat()
    for key in FORMATS.keys() - {"extended", "standardbrawl"}:
        if key not in dates:
            raise ValueError(f"No Wizards section date for {key}; check {WIZARDS}")
    return dates


def previous():
    """Keep the per-format app date when another format changes."""
    if not (OUT / "catalog.json").exists():
        return {}
    old = json.loads((OUT / "catalog.json").read_bytes())
    members = [set() for _ in old["formats"]]
    for line in (OUT / "cards.tsv").read_text().splitlines():
        bits, name = line.split("\t", 1)
        mask = int(bits, 16)
        for i, group in enumerate(members):
            if mask & (1 << i):
                group.add(name)
    return {f["id"]: (f, group) for f, group in zip(old["formats"], members)}


def generate(folder):
    day = bulk(folder)["updated_at"][:10]
    prior = previous()
    dates = updates((folder / "wotc.html").read_text())
    sets = {s["code"]: s for s in json.loads((folder / "sets.json").read_bytes())["data"]
            if s["released_at"] <= day and re.fullmatch("[a-z0-9]{2,8}", s["code"])
            and s["set_type"] not in ("token", "memorabilia", "minigame")}
    cards, games, statuses = defaultdict(set), defaultdict(set), defaultdict(dict)
    for line in gzip.open(folder / "cards.jsonl.gz"):
        card = json.loads(line)
        code = card["set"]
        if code not in sets or card["released_at"] > day or card["layout"] in (
                "token", "double_faced_token", "art_series", "emblem"):
            continue
        name = card.get("card_faces", [card])[0]["name"]
        cards[code].add(name)
        games[code].update(card["games"])
        for key, status in card["legalities"].items():
            if key in FORMATS and status != "not_legal":
                if status not in {"legal", "restricted", "banned"}:
                    raise ValueError((key, name, status))
                statuses[key][name] = status
    for code in EXTENDED:
        for name in cards[code]:
            statuses["extended"][name] = "banned" if name in OLD_BANS else "legal"

    def releases(key, eligible):
        if key == "extended":
            return set(EXTENDED)
        # Standard and its successors include the main releases, even when
        # every card is a reprint. Detect rotation from the current pool.
        def main(code):
            s = sets[code]
            return not s["digital"] and s["set_type"] in ("expansion", "core") and cards[code]

        if key in ("standard", "standardbrawl", "alchemy"):
            start = {k for k in sets if main(k) and len(cards[k] & eligible) >= len(cards[k]) * .92
                     and sets[k]["released_at"] >= "2023-09-08"}
        elif key in ("pioneer", "modern"):
            since = "2012-10-05" if key == "pioneer" else "2003-07-28"
            start = {k for k in sets if main(k) and sets[k]["released_at"] >= since}
            start.update(["w16", "w17", "g18"])
            if key == "modern":
                start.update(["mh1", "mh2", "mh3", "ltr", "acr"])
        else:
            start = set()
        # A practical cover of supplemental/eternal pools instead of every
        # promo and alternate printing. Prefer releases on the right platform.
        left = eligible.difference(*(cards[k] for k in start))
        platform = "arena" if key in ARENA else "paper"
        choices = {k for k in cards if platform in games[k]}
        while left:
            def score(k):
                count = len(cards[k] & left)
                # Favor ordinary sets, especially over huge reprint lists.
                regular = sets[k]["set_type"] in ("expansion", "core", "draft_innovation", "masters")
                return (count / (len(cards[k]) + 100) ** .45, regular, count, k)
            best = max(choices, key=score)
            if not left & cards[best]:
                # Some cards have only a digital printing, or are recorded
                # only in a paper product even for the Arena formats.
                if len(choices) == len(cards):
                    raise ValueError((key, sorted(left)))
                choices = set(cards)
                continue
            start.add(best)
            left -= cards[best]
        return start

    catalog = []
    masks = defaultdict(int)
    used = set()
    for index, (key, label) in enumerate(FORMATS.items()):
        status = statuses[key]
        if len(status) < 1000:
            raise ValueError(f"Incomplete card pool: {key}")
        codes = releases(key, set(status))
        used |= codes
        for name in status:
            masks[name] |= 1 << index
        lists = {kind: sorted(name for name, value in status.items() if value == kind)
                 for kind in ("banned", "restricted")}
        # Competitive Brawl's restrictions apply only to the commander.
        if key == "competitivebrawl":
            lists["commander_only"] = lists.pop("restricted")
        print(label, dates.get(key), len(status), len(codes), "sets:", " ".join(sorted(codes)) if len(codes) < 25 else "")
        current = dict(id=key, name=label, arena=key in ARENA, wizards=dates.get(key),
                       sets=sorted(codes, key=lambda k: (sets[k]["released_at"], k), reverse=True), **lists)
        old, members = prior.get(key, ({}, set()))
        last = old.pop("updated", day)
        if day < last:
            raise ValueError(f"{key}: refusing to replace {last} with older data from {day}")
        current["updated"] = last if old == current and members == status.keys() else day
        catalog.append(current)
    info = {code: {k: sets[code][k] for k in ("code", "name", "released_at", "card_count", "set_type", "digital")}
            for code in sorted(used)}
    body = dict(updated=day, formats=catalog, sets=info)
    OUT.mkdir(exist_ok=True)
    (OUT / "catalog.json").write_text(json.dumps(body, indent=2, ensure_ascii=False) + "\n")
    # One membership mask per English front name. No card text or images.
    (OUT / "cards.tsv").write_text("".join(f"{mask:x}\t{name}\n" for name, mask in sorted(masks.items())))


if __name__ == "__main__":
    if len(sys.argv) == 2:
        generate(Path(sys.argv[1]))
    else:
        with tempfile.TemporaryDirectory() as tmp:
            download(Path(tmp))
            generate(Path(tmp))
