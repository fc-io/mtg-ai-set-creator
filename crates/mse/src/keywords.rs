//! MSE's custom keywords (`keyword:` blocks at the end of the `set` file)
//! as `set.toml`'s `[[keywords]]` ([`card::keywords`]) and back. MSE's
//! `match` names its parameters by type (`Pack <atom-param>number</atom-param>`)
//! and its `reminder` is a script (`{param1}`,
//! `{english_number(param1)}`, `{for_mana_costs(add:"pay ", param1)}`);
//! they become placeholders (`Pack {N}`, `{N}`, `{N:words}`, `pay {cost}`).
//! A script with no placeholder here is kept as written, with
//! `auto_reminder = false`, and MSE's own text goes in the keyword's
//! `[keywords.mse]` table so an export writes it back.

use card::keywords::{Keyword, Param};

use crate::tags;
use crate::tree::Entry;

/// The table in a keyword that keeps MSE's text.
const STASH: &str = "mse";

/// One `keyword:` block as a keyword, and what was lost.
pub fn from_mse(entry: &Entry) -> (Keyword, Vec<String>) {
    let mut warnings = Vec::new();
    let name = tags::plain(entry.str("keyword"));
    let raw_match = entry.str("match").trim().to_string();
    let raw_reminder = entry.str("reminder").trim().to_string();
    let (pattern, params, odd_params) = pattern_from_mse(&raw_match);
    let (reminder, scripts) = reminder_from_mse(&raw_reminder, &params);
    let mut keyword = Keyword {
        name: name.clone(),
        pattern: if pattern.trim() == name || pattern.trim().is_empty() { String::new() } else { pattern },
        reminder,
        rules: entry.str("rules").lines().map(tags::from_mse).collect::<Vec<_>>().join("\n").trim().to_string(),
        auto_reminder: true,
        extra: toml::Table::new(),
    };
    let mut stash = toml::Table::new();
    if !scripts.is_empty() {
        keyword.auto_reminder = false;
        warnings.push(format!(
            "keyword {name}: its reminder text has MSE script this app doesn't run ({}): kept as written, not drawn on cards",
            scripts.join(", ")
        ));
    }
    if !scripts.is_empty() || !odd_params.is_empty() {
        stash.insert("match".into(), raw_match.into());
        stash.insert("reminder".into(), raw_reminder.into());
    }
    let mode = entry.str("mode").trim();
    if !mode.is_empty() && mode != "custom" {
        stash.insert("mode".into(), mode.into());
    }
    if !stash.is_empty() {
        keyword.extra.insert(STASH.into(), toml::Value::Table(stash));
    }
    (keyword, warnings)
}

/// MSE's `match` as a pattern: each `<atom-param>type</atom-param>` a
/// placeholder (`number` `{N}`, `mana` `{mana}`, `cost` `{cost}`, any other
/// `{text}`; the second of a kind `{N2}`). The placeholders in order, and
/// the parameter types read as `{text}`.
fn pattern_from_mse(text: &str) -> (String, Vec<String>, Vec<String>) {
    let mut out = String::new();
    let mut params: Vec<String> = Vec::new();
    let mut odd = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find("<atom-param>") {
        out.push_str(&rest[..open]);
        let after = &rest[open + "<atom-param>".len()..];
        let close = after.find("</atom-param>").unwrap_or(after.len());
        let kind = tags::plain(&after[..close]).to_ascii_lowercase();
        let base = match kind.as_str() {
            "number" => "N",
            "mana" => "mana",
            "cost" => "cost",
            other => {
                odd.push(other.to_string());
                "text"
            }
        };
        let taken = params.iter().filter(|p| p.trim_end_matches(|c: char| c.is_ascii_digit()) == base).count();
        let name = if taken == 0 { base.to_string() } else { format!("{base}{}", taken + 1) };
        out.push_str(&format!("{{{name}}}"));
        params.push(name);
        rest = after.get(close + "</atom-param>".len()..).unwrap_or("");
    }
    out.push_str(rest);
    (tags::plain(&out), params, odd)
}

/// MSE's reminder script as reminder text: `{paramN}` and the number and
/// cost functions as placeholders, tags as text (symbols in braces), lines
/// joined. The scripts left as they were.
fn reminder_from_mse(text: &str, params: &[String]) -> (String, Vec<String>) {
    let mut out = String::new();
    let mut unknown = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        out.push_str(&tags::from_mse(&rest[..open]));
        let Some(close) = closing_brace(&rest[open..]) else {
            out.push_str(&rest[open..]);
            rest = "";
            break;
        };
        let script = &rest[open + 1..open + close];
        match script_placeholder(script, params) {
            Some(text) => out.push_str(&text),
            None => {
                out.push_str(&rest[open..=open + close]);
                unknown.push(script.to_string());
            }
        }
        rest = &rest[open + close + 1..];
    }
    out.push_str(&tags::from_mse(rest));
    let joined = out.lines().map(str::trim).filter(|line| !line.is_empty()).collect::<Vec<_>>().join(" ");
    (joined.replace(" .", ".").replace(" ,", ","), unknown)
}

/// The index of the `}` closing the script at the start of `text`.
fn closing_brace(text: &str) -> Option<usize> {
    let mut depth = 0;
    let mut quoted = false;
    for (at, ch) in text.char_indices() {
        match ch {
            '"' => quoted = !quoted,
            '{' if !quoted => depth += 1,
            '}' if !quoted => {
                depth -= 1;
                if depth == 0 {
                    return Some(at);
                }
            }
            _ => {}
        }
    }
    None
}

/// A reminder script MSE's Magic keywords use, as our placeholder text.
fn script_placeholder(script: &str, params: &[String]) -> Option<String> {
    let script = script.trim();
    let param = |text: &str| -> Option<String> {
        let n: usize = text.trim().strip_prefix("param")?.parse().ok()?;
        params.get(n.checked_sub(1)?).cloned()
    };
    if let Some(name) = param(script) {
        return Some(format!("{{{name}}}"));
    }
    let (function, args) = script.split_once('(')?;
    let args = args.strip_suffix(')')?;
    match function.trim() {
        "english_number" | "english_number_multiple" => Some(format!("{{{}:words}}", param(args)?)),
        "english_number_a" => Some(format!("{{{}:a}}", param(args)?)),
        "for_mana_costs" => {
            // for_mana_costs(add:"pay ", param1): "pay {cost}".
            let (add, p) = args.rsplit_once(',')?;
            let add = add.trim().strip_prefix("add:")?.trim().trim_matches('"');
            Some(format!("{add}{{{}}}", param(p)?))
        }
        _ => None,
    }
}

/// The set's keywords in `package`, as [`from_mse`] reads them.
pub fn of_package(package: &crate::Package) -> Vec<Keyword> {
    package.set.iter().filter(|entry| entry.key == "keyword").map(|entry| from_mse(entry).0).collect()
}

/// MSE rules text without the reminder text MSE wrote for a keyword the
/// app draws it for itself (it has reminder text and `auto_reminder`, and
/// ends its line, where the app adds it back): MSE 2's
/// `<kw-A>Pack 1<atom-reminder-custom> <i-auto>(…)</i-auto></atom-reminder-custom></kw-A>`
/// and MSE 0.3's `<kw-a>Pack 1</kw-a> <i-auto>(…)</i-auto>`.
pub fn strip_auto_reminders(text: &str, keywords: &[Keyword]) -> String {
    if !text.contains("<i-auto>") || keywords.iter().all(|k| !k.auto_reminder || k.reminder.trim().is_empty()) {
        return text.to_string();
    }
    let drawn = |ability: &str| {
        keywords.iter().any(|k| k.auto_reminder && !k.reminder.trim().is_empty() && k.matches(ability).is_some())
    };
    let mut out = String::new();
    let mut rest = text;
    while let Some(open) = rest.find("<kw-") {
        let Some(name_end) = rest[open..].find('>') else { break };
        let tag = &rest[open + 1..open + name_end];
        let closing = format!("</{tag}>");
        let Some(close) = rest[open..].find(&closing) else { break };
        let kw_end = open + close + closing.len();
        let block = &rest[open..kw_end];
        let line_start = out.len() + rest[..open].rfind('\n').map_or(0, |at| at + 1);
        out.push_str(&rest[..open]);
        let before = tags::plain(&out[line_start.min(out.len())..]);
        let after = &rest[kw_end..];
        let fits = |line_rest: &str| {
            line_rest.split('\n').next().unwrap_or("").trim().is_empty() && !before.contains(['.', ':'])
        };
        // The reminder inside the keyword's tag (MSE 2).
        let inner = block.find("<atom-reminder").and_then(|at| {
            let end_tag = block[at..].find("</atom-reminder")?;
            let end = at + end_tag + block[at + end_tag..].find('>')? + 1;
            Some((at, end))
        });
        if let Some((at, end)) = inner {
            let ability = tags::plain(&format!("{}{}", &block[..at], &block[end..]));
            if drawn(&ability) && fits(after) {
                out.push_str(&block[..at]);
                out.push_str(&block[end..]);
            } else {
                out.push_str(block);
            }
            rest = after;
            continue;
        }
        out.push_str(block);
        rest = after;
        // The reminder after it (MSE 0.3).
        let spaces = after.len() - after.trim_start_matches(' ').len();
        if let Some(auto) = after[spaces..].strip_prefix("<i-auto>")
            && let Some(end) = auto.find("</i-auto>")
        {
            let line_rest = &auto[end + "</i-auto>".len()..];
            if drawn(&tags::plain(block)) && fits(line_rest) {
                rest = line_rest;
            }
        }
    }
    out.push_str(rest);
    out
}

/// A keyword as an MSE `keyword:` block: MSE's own text where the import
/// kept it and it still says the same, else written from the keyword.
pub fn to_mse(keyword: &Keyword) -> Entry {
    let stash = keyword.extra.get(STASH).and_then(toml::Value::as_table);
    let kept = |key: &str| stash.and_then(|t| t.get(key)).and_then(toml::Value::as_str).map(str::to_string);
    let params = keyword.params();
    let raw_match = kept("match").filter(|raw| {
        let (pattern, _, _) = pattern_from_mse(raw);
        pattern == keyword.written()
    });
    let raw_reminder = kept("reminder").filter(|raw| {
        let names: Vec<String> = params.iter().map(|(name, _)| name.clone()).collect();
        reminder_from_mse(raw, &names).0 == keyword.reminder.trim()
    });
    let pattern = raw_match.unwrap_or_else(|| match_to_mse(keyword));
    let reminder = raw_reminder.unwrap_or_else(|| reminder_to_mse(&keyword.reminder, &params));
    Entry::block(
        "keyword",
        vec![
            Entry::text("keyword", keyword.name.trim().to_string()),
            Entry::text("match", pattern),
            Entry::text("reminder", reminder),
            Entry::text("rules", keyword.rules.trim().to_string()),
            Entry::text("mode", kept("mode").unwrap_or_else(|| "custom".into())),
        ],
    )
}

/// The pattern as MSE's `match`: placeholders as `<atom-param>` of their
/// type.
fn match_to_mse(keyword: &Keyword) -> String {
    let mut out = String::new();
    let mut rest = keyword.written();
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}') else { break };
        out.push_str(&rest[..open]);
        let kind = match Param::of(&rest[open + 1..open + close]) {
            Param::Number => "number",
            Param::Mana => "mana",
            Param::Cost => "cost",
            Param::Text => "name",
        };
        out.push_str(&format!("<atom-param>{kind}</atom-param>"));
        rest = &rest[open + close + 1..];
    }
    out.push_str(rest);
    out
}

/// Reminder text as MSE's script: placeholders as `{paramN}` (and the
/// number functions), other symbols in `<sym>`.
fn reminder_to_mse(reminder: &str, params: &[(String, Param)]) -> String {
    let mut out = String::new();
    let mut literal = String::new();
    let mut rest = reminder.trim();
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}') else { break };
        let inner = &rest[open + 1..open + close];
        let (name, form) = inner.split_once(':').unwrap_or((inner, ""));
        match params.iter().position(|(param, _)| param == name) {
            Some(ix) => {
                literal.push_str(&rest[..open]);
                out.push_str(&tags::to_mse(&std::mem::take(&mut literal), ""));
                let n = ix + 1;
                out.push_str(&match form {
                    "words" => format!("{{english_number(param{n})}}"),
                    "a" => format!("{{english_number_a(param{n})}}"),
                    _ => format!("{{param{n}}}"),
                });
            }
            None => literal.push_str(&rest[..=open + close]),
        }
        rest = &rest[open + close + 1..];
    }
    literal.push_str(rest);
    out.push_str(&tags::to_mse(&literal, ""));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree;

    fn block(text: &str) -> Entry {
        tree::parse(text).into_iter().next().unwrap()
    }

    #[test]
    fn reads_keywords_with_parameters() {
        let (pack, warnings) = from_mse(&block(
            "keyword:\n\tkeyword: Pack\n\tmatch: Pack <atom-param>number</atom-param>\n\treminder: When you cast this creature, you may search your library for {param1} of this creature.\n\trules: \n\tmode: custom\n",
        ));
        assert!(warnings.is_empty());
        assert_eq!(pack.pattern, "Pack {N}");
        assert_eq!(pack.reminder, "When you cast this creature, you may search your library for {N} of this creature.");
        assert!(pack.auto_reminder && pack.extra.is_empty());
        let (dormant, _) = from_mse(&block(
            "keyword:\n\tkeyword: Dormant\n\tmatch: Dormant <atom-param>number</atom-param>—<atom-param>mana</atom-param>\n\treminder: If you cast this for its dormant cost, it enters tapped with {english_number_a(param1)} stun counters on it.\n\tmode: custom\n",
        ));
        assert_eq!(dormant.pattern, "Dormant {N}—{mana}");
        assert!(dormant.reminder.contains("with {N:a} stun counters"));
        let (final_form, _) = from_mse(&block(
            "keyword:\n\tkeyword: Final form\n\tmatch: Final form<atom-param>cost</atom-param>\n\treminder: Whenever this attacks, add a level counter. {for_mana_costs(add:\"Pay \", param1)} as a sorcery: Skip to max level.\n",
        ));
        assert_eq!(final_form.pattern, "Final form{cost}");
        assert!(final_form.reminder.contains("level counter. Pay {cost} as a sorcery"), "{}", final_form.reminder);
        let (odd, warnings) =
            from_mse(&block("keyword:\n\tkeyword: Odd\n\tmatch: Odd\n\treminder: {if x then \"a\" else \"b\"}\n"));
        assert!(!odd.auto_reminder && warnings.len() == 1);
        assert_eq!(odd.extra["mse"]["reminder"].as_str(), Some("{if x then \"a\" else \"b\"}"));
    }

    #[test]
    fn drops_reminders_the_app_draws() {
        let pack = Keyword {
            name: "Pack".into(),
            pattern: "Pack {N}".into(),
            reminder: "Find {N}.".into(),
            auto_reminder: true,
            ..Default::default()
        };
        let text = "<kw-a><nospellcheck>Pack <param-number>2</param-number></nospellcheck></kw-a> <i-auto>(Find 2.)</i-auto>\nDraw. <kw-a>Pack 1</kw-a> <i-auto>(Find 1.)</i-auto> More.";
        assert_eq!(
            strip_auto_reminders(text, std::slice::from_ref(&pack)),
            "<kw-a><nospellcheck>Pack <param-number>2</param-number></nospellcheck></kw-a>\nDraw. <kw-a>Pack 1</kw-a> <i-auto>(Find 1.)</i-auto> More."
        );
        let mse2 = "<kw-A><nospellcheck><key>Pack <param-number>1</param-number></key></nospellcheck><atom-reminder-custom> <i-auto>(Find 1.)</i-auto></atom-reminder-custom></kw-A>";
        assert_eq!(tags::plain(&strip_auto_reminders(mse2, std::slice::from_ref(&pack))), "Pack 1");
        let quiet = Keyword { auto_reminder: false, ..pack };
        assert_eq!(strip_auto_reminders(text, &[quiet]), text);
    }

    #[test]
    fn writes_keywords_back() {
        let keyword = Keyword {
            name: "Pack".into(),
            pattern: "Pack {N}".into(),
            reminder: "Search for {N:words} copies. {T}: nothing.".into(),
            auto_reminder: true,
            ..Default::default()
        };
        let entry = to_mse(&keyword);
        assert_eq!(entry.str("match"), "Pack <atom-param>number</atom-param>");
        assert_eq!(entry.str("reminder"), "Search for {english_number(param1)} copies. <sym>T</sym>: nothing.");
        assert_eq!(entry.str("mode"), "custom");
        let (again, _) = from_mse(&entry);
        assert_eq!((again.pattern, again.reminder), (keyword.pattern, keyword.reminder));
    }
}
