//! Bound memory by one JSONL record, not by the size of All Cards.
use super::super::{is_id, scryfall::ScryCard};
use super::Feed;
use crate::deck_list::matching::normal;
use anyhow::{Context, Result, ensure};
use flate2::read::MultiGzDecoder;
use rusqlite::{Transaction, params};
use serde::Deserialize;
use std::io::{BufRead, BufReader, Read};

#[derive(Deserialize)]
struct Ruling {
    oracle_id: String,
    published_at: String,
    comment: String,
}
#[derive(Deserialize)]
struct Tag {
    label: String,
    taggings: Vec<Tagging>,
}
#[derive(Deserialize)]
struct Tagging {
    oracle_id: Option<String>,
    illustration_id: Option<String>,
}

pub(super) fn load(
    tx: &Transaction<'_>,
    feed: &Feed,
    gzip: impl Read,
    report: &impl Fn(&str, u64) -> Result<()>,
) -> Result<()> {
    let kind = feed.kind.as_str();
    if kind == "all_cards" {
        tx.execute_batch(
            "DROP TABLE IF EXISTS cards; DROP TABLE IF EXISTS names;
            CREATE TABLE cards(code TEXT, lang TEXT, data BLOB);
            CREATE TABLE names(name TEXT, code TEXT);",
        )?;
    } else {
        tx.execute("DELETE FROM refs WHERE kind=?", [kind])?;
    }
    let mut print = tx.prepare("INSERT INTO cards VALUES (?,?,?)")?;
    let mut name = tx.prepare("INSERT INTO names VALUES (?,?)")?;
    let mut reference = tx.prepare("INSERT INTO refs VALUES (?,?,?)")?;
    let mut input = BufReader::with_capacity(256 * 1024, MultiGzDecoder::new(gzip));
    let mut buf = Vec::new();
    let mut count = 0;
    let mut total = 0_u64;
    let phase = format!("Indexing {}", feed.title());
    loop {
        if count % 512 == 0 {
            report(&phase, count)?;
        }
        buf.clear();
        let limit = 32 << 20;
        let n = input.by_ref().take(limit).read_until(b'\n', &mut buf)? as u64;
        if n == 0 {
            break;
        }
        total += n;
        ensure!(n < limit && total <= 12_000_000_000, "Scryfall file exceeds the indexing limit");
        if buf.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        count += 1;
        match kind {
            "all_cards" => {
                let card: ScryCard = serde_json::from_slice(&buf).with_context(|| format!("Card {count}"))?;
                ensure!(
                    is_id(&card.id)
                        && !card.set.is_empty()
                        && !card.whole.name.is_empty()
                        && (2..=8).contains(&card.lang.len())
                        && card.lang.bytes().all(|c| c.is_ascii_lowercase()),
                    "Invalid card at row {count}"
                );
                print.execute(params![card.set, card.lang, serde_json::to_vec(&card)?])?;
                if card.games.iter().any(|g| g == "paper") {
                    for face in std::iter::once(&card.whole).chain(&card.card_faces) {
                        for value in [Some(&face.name), face.printed_name.as_ref()].into_iter().flatten() {
                            if !value.is_empty() {
                                name.execute(params![normal(value), card.set])?;
                            }
                        }
                    }
                }
            }
            "rulings" => {
                let row: Ruling = serde_json::from_slice(&buf)?;
                ensure!(is_id(&row.oracle_id) && !row.comment.is_empty(), "Invalid ruling");
                reference.execute(params![kind, row.oracle_id, format!("{}: {}", row.published_at, row.comment)])?;
            }
            _ => {
                let tag: Tag = serde_json::from_slice(&buf)?;
                for item in tag.taggings {
                    let id = if kind == "art_tags" { item.illustration_id } else { item.oracle_id };
                    let id = id.filter(|id| is_id(id)).context("Invalid tag target")?;
                    reference.execute(params![kind, id, tag.label])?;
                }
            }
        }
    }
    ensure!(count > 0, "Empty Scryfall feed");
    report(&phase, count)?;
    if kind == "all_cards" {
        report("Organizing sets and names", 0)?;
        tx.execute_batch("CREATE INDEX cards_by_set ON cards(code); CREATE INDEX sets_by_name ON names(name,code);")?;
    }
    Ok(())
}
