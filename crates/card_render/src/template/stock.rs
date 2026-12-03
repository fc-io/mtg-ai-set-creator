//! What the default template has been: every file it has had and every
//! value its TOML files have had (`stock/history.toml`, made from the
//! repository's history by `card-render stock-history`). A set's template
//! folder starts as a copy of the default (File ▸ New Set), so it keeps
//! old copies when the default changes; a file or value the default once
//! had is such a copy, not the set's own choice, and the current default's
//! is used instead ([`is_stock`], [`strip`]).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::process::Command;
use std::sync::LazyLock;

use anyhow::{Context, bail};

/// Where the default template is in the repository.
const DEFAULT_DIR: &str = "crates/card_render/template-default";

struct History {
    hashes: HashSet<String>,
    /// Per TOML file, the values each dotted key has had (normalised);
    /// a `[[layers]]` entry is `layers.<name>`.
    values: HashMap<String, HashMap<String, Vec<toml::Value>>>,
}

static HISTORY: LazyLock<History> = LazyLock::new(|| {
    let table: toml::Table =
        toml::from_str(include_str!("../../stock/history.toml")).expect("the stock history parses");
    let hashes =
        table["hashes"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect();
    let values = table
        .get("values")
        .and_then(toml::Value::as_table)
        .into_iter()
        .flatten()
        .map(|(rel, keys)| {
            let keys = keys
                .as_table()
                .into_iter()
                .flatten()
                .map(|(key, seen)| (key.clone(), seen.as_array().into_iter().flatten().map(normalised).collect()))
                .collect();
            (rel.clone(), keys)
        })
        .collect();
    History { hashes, values }
});

/// The hash a file is known by in the history: a PNG's by its pixels (so a
/// copy saved again or optimised is still known), any other by its bytes.
fn hash(bytes: &[u8]) -> String {
    match png_pixels(bytes) {
        Some(image) => pixels_hash(&image),
        None => blake3::hash(bytes).to_hex()[..32].to_string(),
    }
}

fn png_pixels(bytes: &[u8]) -> Option<image::RgbaImage> {
    bytes.starts_with(b"\x89PNG").then(|| image::load_from_memory(bytes).ok()).flatten().map(|i| i.into_rgba8())
}

fn pixels_hash(image: &image::RgbaImage) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"pixels");
    hasher.update(&image.width().to_le_bytes());
    hasher.update(&image.height().to_le_bytes());
    hasher.update(image.as_raw());
    hasher.finalize().to_hex()[..32].to_string()
}

/// Whether `bytes` are a file the default template has had (at any path).
pub fn is_stock(bytes: &[u8]) -> bool {
    HISTORY.hashes.contains(&hash(bytes))
}

/// Whether a decoded PNG is one the default template has had.
pub fn is_stock_image(image: &image::RgbaImage) -> bool {
    HISTORY.hashes.contains(&pixels_hash(image))
}

/// Integers as floats, so `2` and `2.0` compare equal.
fn normalised(value: &toml::Value) -> toml::Value {
    match value {
        toml::Value::Integer(n) => toml::Value::Float(*n as f64),
        toml::Value::Array(items) => toml::Value::Array(items.iter().map(normalised).collect()),
        toml::Value::Table(table) => {
            toml::Value::Table(table.iter().map(|(key, value)| (key.clone(), normalised(value))).collect())
        }
        other => other.clone(),
    }
}

/// Takes out of a set's TOML file `rel` every value the default's file
/// once had at that key, so the current default's shows through when the
/// set's file is merged over it. A `[[layers]]` entry the default once
/// had becomes the current default's layer of that name (or goes, if the
/// default no longer has it); when every entry was the default's, the
/// list goes, so the default's whole list (new layers too) is used. The
/// manifest's `version` stays, for [`super::manifest::Manifest::upgrade`].
pub fn strip(rel: &str, user: &mut toml::Table, default: &toml::Table) {
    let Some(seen) = HISTORY.values.get(rel) else { return };
    let stock =
        |key: &str, value: &toml::Value| seen.get(key).is_some_and(|values| values.contains(&normalised(value)));
    if rel == super::MANIFEST
        && let Some(toml::Value::Array(layers)) = user.get_mut("layers")
    {
        let theirs = default.get("layers").and_then(toml::Value::as_array);
        let mut own = false;
        layers.retain_mut(|layer| {
            let Some(name) = layer.get("name").and_then(toml::Value::as_str).map(String::from) else {
                own = true;
                return true;
            };
            if !stock(&format!("layers.{name}"), layer) {
                own = true;
                return true;
            }
            let current =
                theirs.into_iter().flatten().find(|d| d.get("name").and_then(toml::Value::as_str) == Some(&name));
            match current {
                Some(current) => {
                    *layer = current.clone();
                    true
                }
                None => false,
            }
        });
        if !own {
            user.remove("layers");
        }
    }
    strip_table("", user, &stock, rel == super::MANIFEST);
}

fn strip_table(prefix: &str, table: &mut toml::Table, stock: &impl Fn(&str, &toml::Value) -> bool, manifest: bool) {
    table.retain(|key, value| {
        let path = if prefix.is_empty() { key.to_string() } else { format!("{prefix}.{key}") };
        if manifest && prefix.is_empty() && (key == "version" || key == "layers") {
            return true;
        }
        match value {
            toml::Value::Table(inner) => {
                strip_table(&path, inner, stock, manifest);
                !inner.is_empty()
            }
            value => !stock(&path, value),
        }
    });
}

/// Every dotted key of `table` with its value (tables recursed into,
/// `[[layers]]` entries by name).
fn flatten(prefix: &str, table: &toml::Table, out: &mut BTreeMap<String, Vec<toml::Value>>) {
    for (key, value) in table {
        let path = if prefix.is_empty() { key.clone() } else { format!("{prefix}.{key}") };
        match value {
            toml::Value::Table(inner) => flatten(&path, inner, out),
            toml::Value::Array(items) if prefix.is_empty() && key == "layers" => {
                for item in items {
                    if let Some(name) = item.get("name").and_then(toml::Value::as_str) {
                        push(out, format!("layers.{name}"), item);
                    }
                }
            }
            value => push(out, path, value),
        }
    }
}

fn push(out: &mut BTreeMap<String, Vec<toml::Value>>, key: String, value: &toml::Value) {
    let seen = out.entry(key).or_default();
    if !seen.iter().any(|v| normalised(v) == normalised(value)) {
        seen.push(value.clone());
    }
}

fn git(repo: &Path, args: &[&str]) -> anyhow::Result<Vec<u8>> {
    let output = Command::new("git").arg("-C").arg(repo).args(args).output().context("running git")?;
    if !output.status.success() {
        bail!("git {}: {}", args.join(" "), String::from_utf8_lossy(&output.stderr).trim());
    }
    Ok(output.stdout)
}

/// `stock/history.toml` made from the repository at `repo`: every version
/// of the default template in its history and the working tree's.
pub fn history(repo: &Path) -> anyhow::Result<String> {
    let log = String::from_utf8(git(repo, &["log", "--format=%H", "--", DEFAULT_DIR])?)?;
    // Blob id → the paths it was at.
    let mut blobs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for commit in log.lines() {
        let tree = String::from_utf8(git(repo, &["ls-tree", "-r", commit, "--", DEFAULT_DIR])?)?;
        for line in tree.lines() {
            let Some((meta, path)) = line.split_once('\t') else { continue };
            let Some(id) = meta.split_whitespace().nth(2) else { continue };
            let rel = path.strip_prefix(DEFAULT_DIR).unwrap_or(path).trim_start_matches('/');
            blobs.entry(id.to_string()).or_default().insert(rel.to_string());
        }
    }
    let mut hashes = BTreeSet::new();
    let mut values: BTreeMap<String, BTreeMap<String, Vec<toml::Value>>> = BTreeMap::new();
    let mut take = |rel: &str, bytes: &[u8]| {
        hashes.insert(hash(bytes));
        if rel.ends_with(".toml")
            && let Ok(table) = std::str::from_utf8(bytes).unwrap_or("").parse::<toml::Table>()
        {
            flatten("", &table, values.entry(rel.to_string()).or_default());
        }
    };
    for (id, paths) in &blobs {
        let bytes = git(repo, &["cat-file", "blob", id])?;
        for rel in paths {
            take(rel, &bytes);
        }
    }
    for (rel, bytes) in super::builtin_files() {
        take(&rel.to_string_lossy().replace('\\', "/"), bytes);
    }
    let mut table = toml::Table::new();
    let values: toml::Table = values
        .into_iter()
        .map(|(rel, keys)| {
            let keys: toml::Table = keys.into_iter().map(|(key, seen)| (key, toml::Value::Array(seen))).collect();
            (rel, toml::Value::Table(keys))
        })
        .collect();
    table.insert("values".into(), toml::Value::Table(values));
    let header = "# Every file and TOML value the default card template has had, so a set's\n\
                  # old copies of them are recognised (src/template/stock.rs). Made by\n\
                  # `card-render stock-history`; run it after changing template-default/.\n\n";
    // One hash a line, so changes read as diffs.
    let hashes: String = hashes.iter().map(|hash| format!("    \"{hash}\",\n")).collect();
    Ok(format!("{header}hashes = [\n{hashes}]\n\n{}", toml::to_string(&table)?))
}
