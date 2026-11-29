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
        ..Default::default()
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

/// MSE's reminder script as reminder text ([`card::keywords::template`]):
/// `{paramN}` and the functions real keyword packs use as placeholders
/// ([`script_placeholder`]), MSE's plural hints after a number
/// (`counter(s)`, `<singular>mouse</singular><plural>mice</plural>`) as
/// `{N:s}` and `{N:mouse|mice}`, tags as text (symbols in braces), lines
/// joined. The scripts it can't translate are left as they were, and
/// returned.
fn reminder_from_mse(text: &str, params: &[String]) -> (String, Vec<String>) {
    let mut out = String::new();
    let mut unknown = Vec::new();
    let mut number: Option<String> = None;
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        out.push_str(&literal_from_mse(&rest[..open], number.as_deref()));
        let Some(close) = closing_brace(&rest[open..]) else {
            out.push_str(&rest[open..]);
            rest = "";
            break;
        };
        let script = &rest[open + 1..open + close];
        match script_placeholder(script, params) {
            Some(text) => {
                // The number a plural hint after it follows.
                let inner = text.trim_start_matches(|c| c != '{').trim_start_matches('{');
                let name = inner.split([':', '}']).next().unwrap_or("");
                if Param::of(name) == Param::Number && params.iter().any(|p| p == name) {
                    number = Some(name.to_string());
                }
                out.push_str(&text)
            }
            None => {
                out.push_str(&rest[open..=open + close]);
                unknown.push(script.to_string());
            }
        }
        rest = &rest[open + close + 1..];
    }
    out.push_str(&literal_from_mse(rest, number.as_deref()));
    let joined = out.lines().map(str::trim).filter(|line| !line.is_empty()).collect::<Vec<_>>().join(" ");
    (joined.replace(" .", ".").replace(" ,", ","), unknown)
}

/// Text between scripts: tags as text, and MSE's plural hints as forms of
/// `number`, the last number placeholder before it.
fn literal_from_mse(text: &str, number: Option<&str>) -> String {
    let Some(n) = number else { return tags::from_mse(text) };
    let mut out = String::new();
    let mut rest = text;
    loop {
        let plural = rest.find("(s)").map(|at| (at, 3, format!("{{{n}:s}}")));
        let tagged = rest.find("<singular>").and_then(|at| {
            let after = &rest[at + "<singular>".len()..];
            let (one, after) = after.split_once("</singular>")?;
            let after = after.strip_prefix("<plural>")?;
            let (many, _) = after.split_once("</plural>")?;
            let len = "<singular></singular><plural></plural>".len() + one.len() + many.len();
            Some((at, len, format!("{{{n}:{}|{}}}", tags::plain(one), tags::plain(many))))
        });
        let next = match (plural, tagged) {
            (Some(a), Some(b)) => Some(if a.0 < b.0 { a } else { b }),
            (a, b) => a.or(b),
        };
        let Some((at, len, placeholder)) = next else { break };
        out.push_str(&tags::from_mse(&rest[..at]));
        out.push_str(&placeholder);
        rest = &rest[at + len..];
    }
    out.push_str(&tags::from_mse(rest));
    out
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

/// `text` split at its top-level commas (not in quotes or brackets).
fn split_args(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut depth, mut quoted, mut start) = (0i32, false, 0);
    for (at, ch) in text.char_indices() {
        match ch {
            '"' => quoted = !quoted,
            '(' | '{' | '[' if !quoted => depth += 1,
            ')' | '}' | ']' if !quoted => depth -= 1,
            ',' if !quoted && depth == 0 => {
                out.push(text[start..at].trim());
                start = at + 1;
            }
            _ => {}
        }
    }
    out.push(text[start..].trim());
    out
}

/// A quoted MSE string's text: `"pay "` → `pay `.
fn quoted(text: &str) -> Option<&str> {
    text.trim().strip_prefix('"')?.strip_suffix('"').filter(|inner| !inner.contains('"'))
}

/// A reminder script real MSE keyword packs use (the Full Magic Pack's
/// `keywords_en`: `this_or_that` in 84 of its 380 keywords, `paramN`,
/// `english_number_a`, `for_mana_costs`, `english_number` and plurals by
/// `if paramN.value == 1`), as our placeholder text; `None` for others.
fn script_placeholder(script: &str, params: &[String]) -> Option<String> {
    let script = script.trim();
    if script == this_creature_script(false) {
        return Some("{this:creature}".into());
    }
    if script == this_creature_script(true) {
        return Some("{This:creature}".into());
    }
    let param = |text: &str| -> Option<String> {
        let text = text.trim();
        let text = text.strip_suffix(".value").unwrap_or(text);
        let n: usize = text.strip_prefix("param")?.parse().ok()?;
        params.get(n.checked_sub(1)?).cloned()
    };
    if let Some(name) = param(script) {
        return Some(format!("{{{name}}}"));
    }
    if let Some(found) = plural_if(script, &param) {
        return Some(found);
    }
    let (function, args) = script.split_once('(')?;
    let args = split_args(args.trim_end().strip_suffix(')')?);
    let one = |form: &str| -> Option<String> {
        let [arg] = args.as_slice() else { return None };
        Some(format!("{{{}:{form}}}", param(arg)?))
    };
    match function.trim() {
        "english_number" => one("words"),
        "english_number_a" => one("a"),
        "english_number_multiple" => one("multiple"),
        "english_number_ordinal" => one("ordinal"),
        "to_lower" => one("lower"),
        "to_title" => {
            // to_title(english_number(param1)), as this app exports "Two".
            let inner = script_placeholder(args.first()?, params)?;
            let (name, form) = inner.trim_matches(['{', '}']).split_once(':')?;
            let form = match form {
                "words" | "a" | "ordinal" => {
                    let mut chars = form.chars();
                    chars.next()?.to_uppercase().chain(chars).collect::<String>()
                }
                _ => return None,
            };
            Some(format!("{{{name}:{form}}}"))
        }
        "for_mana_costs" => {
            // for_mana_costs(add:"pay ", param1): "{cost:+pay }".
            let mut add = "";
            let mut name = None;
            for arg in &args {
                match arg.strip_prefix("add:") {
                    Some(value) => add = quoted(value)?,
                    None => name = Some(param(arg)?),
                }
            }
            Some(format!("{{{}:+{add}}}", name?))
        }
        "this_or_that" => {
            // this_or_that("creature", upper:true).
            let mut kind = None;
            let mut upper = false;
            for arg in &args {
                match arg.strip_prefix("upper:") {
                    Some(value) => upper = value.trim() == "true",
                    None => kind = Some(quoted(arg)?),
                }
            }
            // MSE says "that creature" on every card that isn't one; our
            // {this:creature} names a land or an artifact by its type.
            let kind = match kind? {
                "creature" => "creature|that",
                kind => kind,
            };
            Some(format!("{{{}:{kind}}}", if upper { "This" } else { "this" }))
        }
        _ => None,
    }
}

/// `if param1.value == 1 then "x" else "y"` (or `"1"`, or `!=`, with
/// or without the else) as `{N:x|y}`.
fn plural_if(script: &str, param: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    let body = script.strip_prefix("if ")?;
    let (test, branches) = body.split_once(" then ")?;
    let (lhs, op, rhs) = if let Some((l, r)) = test.split_once("!=") {
        (l, "!=", r)
    } else {
        let (l, r) = test.split_once("==")?;
        (l, "==", r)
    };
    let name = param(lhs)?;
    let rhs = rhs.trim();
    if rhs != "1" && rhs != "\"1\"" {
        return None;
    }
    let (then, otherwise) = match branches.split_once(" else ") {
        Some((then, otherwise)) => (quoted(then)?, quoted(otherwise)?),
        None => (quoted(branches)?, ""),
    };
    let (one, many) = if op == "==" { (then, otherwise) } else { (otherwise, then) };
    if one.contains(['|', '}']) || many.contains(['|', '}']) {
        return None;
    }
    Some(if one.is_empty() && many == "s" { format!("{{{name}:s}}") } else { format!("{{{name}:{one}|{many}}}") })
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
    let split: Vec<String> = text.split('\n').map(|line| split_merged_reminders(line, &drawn)).collect();
    let text = split.join("\n");
    let mut out = String::new();
    let mut rest = text.as_str();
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

/// Our `{this:creature}` as MSE script: MSE's `this_or_that("creature")`
/// says "that creature" on every card that isn't one, so a permanent
/// other than an Aura or Equipment gets `this_or_that("type")` ("this
/// land"). Read back as `{this:creature}`.
fn this_creature_script(upper: bool) -> String {
    let upper = if upper { ", upper:true" } else { "" };
    format!(
        "if is_creaturish(card.type) or is_spell(card.type) or contains(card.type, match:\"Aura\") or \
         contains(card.type, match:\"Equipment\") then this_or_that(\"creature\"{upper}) else \
         this_or_that(\"type\"{upper})"
    )
}

/// A line where MSE merged several keywords' reminders into one
/// parenthesis (`Toxic 2, Pack 1 (Players dealt … poison counters. When
/// you cast …)`), split by its `<atom-reminder-*>`s, one per keyword (the
/// parenthesis opens in the first and closes in the last): on a keyword
/// line the parts of keywords the app draws are dropped, and the others
/// follow the line, each in its own parentheses. A line with one reminder,
/// or with text after its reminders, stays as it is.
fn split_merged_reminders(line: &str, drawn: &dyn Fn(&str) -> bool) -> String {
    let atoms = reminder_atoms(line);
    let blank = |text: &str| tags::plain(text).is_empty();
    let at_end = atoms.windows(2).all(|pair| blank(&line[pair[0].1..pair[1].0]))
        && atoms.last().is_some_and(|last| blank(&line[last.1..]));
    if atoms.len() < 2 || !at_end {
        return line.to_string();
    }
    let mut without = String::new();
    let mut at = 0;
    for &(start, end) in &atoms {
        without.push_str(&line[at..start]);
        at = end;
    }
    without.push_str(&line[at..]);
    let bare = tags::plain(&without);
    let keyword_line = bare.split(", ").all(|part| !part.trim().is_empty() && !part.contains(['.', ':']));
    // Each keyword's reminder, in the order they come.
    let mut reminders: Vec<(String, String)> = Vec::new();
    for &(start, end) in &atoms {
        let ability = owner_ability(line, start, end);
        let text = tags::from_mse(&line[start..end]);
        let text = text.trim().trim_start_matches('(').trim_end_matches(')').trim();
        match reminders.iter_mut().find(|(owner, _)| *owner == ability) {
            Some((_, kept)) => {
                kept.push(' ');
                kept.push_str(text);
            }
            None => reminders.push((ability, text.to_string())),
        }
    }
    let mut out = without.trim_end().to_string();
    for (ability, text) in reminders {
        if text.is_empty() || (keyword_line && drawn(&ability)) {
            continue;
        }
        out.push_str(&format!(" ({})", text.replace('<', "\u{1}")));
    }
    out
}

/// Where each `<atom-reminder-*>…</atom-reminder-*>` in `line` starts and
/// ends.
fn reminder_atoms(line: &str) -> Vec<(usize, usize)> {
    let mut atoms = Vec::new();
    let mut from = 0;
    while let Some(open) = line[from..].find("<atom-reminder").map(|at| from + at) {
        let Some(close) = line[open..].find("</atom-reminder").map(|at| open + at) else { break };
        let Some(end) = line[close..].find('>').map(|at| close + at + 1) else { break };
        atoms.push((open, end));
        from = end;
    }
    atoms
}

/// The keyword a reminder atom (`start..end` in `line`) belongs to, as
/// plain text (`Toxic 2`): the `<kw-…>` its end closes, else the innermost
/// one open around it; the keyword's `<key>`, or its text up to the next
/// tag of another keyword or reminder.
fn owner_ability(line: &str, start: usize, end: usize) -> String {
    let after = line[end..].trim_start();
    let closed = after
        .strip_prefix("</")
        .filter(|rest| rest.starts_with("kw-"))
        .and_then(|rest| rest.find('>').map(|close| &rest[..close]))
        .and_then(|name| line[..start].rfind(&format!("<{name}>")));
    let open = closed.or_else(|| {
        let mut stack = Vec::new();
        let mut at = 0;
        while let Some(tag) = line[at..start].find('<').map(|found| at + found) {
            let rest = &line[tag..start];
            if rest.starts_with("<kw-") {
                stack.push(tag);
            } else if rest.starts_with("</kw-") {
                stack.pop();
            }
            at = tag + 1;
        }
        stack.pop()
    });
    let Some(open) = open else { return String::new() };
    let body = &line[open..start];
    let body = &body[body.find('>').map_or(0, |close| close + 1)..];
    if let Some(key) = body.find("<key>")
        && let Some(close) = body[key..].find("</key>")
    {
        return tags::plain(&body[key + "<key>".len()..key + close]);
    }
    let stop = ["<kw-", "<atom-reminder"].iter().filter_map(|tag| body.find(tag)).min().unwrap_or(body.len());
    tags::plain(&body[..stop])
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

/// Reminder text as MSE's script: placeholders as `{paramN}` and the
/// functions [`script_placeholder`] reads back, `{this:…}` as
/// `this_or_that`, other symbols in `<sym>`.
fn reminder_to_mse(reminder: &str, params: &[(String, Param)]) -> String {
    let mut out = String::new();
    let mut literal = String::new();
    let mut rest = reminder.trim();
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}') else { break };
        let inner = &rest[open + 1..open + close];
        let (name, form) = inner.split_once(':').unwrap_or((inner, ""));
        let script = match params.iter().position(|(param, _)| param == name) {
            Some(ix) => Some(form_to_mse(ix + 1, params[ix].1, form)),
            None if form == "creature" && (name == "this" || name == "This") => {
                Some(format!("{{{}}}", this_creature_script(name == "This")))
            }
            None if name == "this" || name == "This" => {
                let kind = if form.is_empty() { "type" } else { form.strip_suffix("|that").unwrap_or(form) };
                let upper = if name == "This" { ", upper:true" } else { "" };
                Some(format!("{{this_or_that(\"{kind}\"{upper})}}"))
            }
            None => None,
        };
        match script {
            Some(script) => {
                literal.push_str(&rest[..open]);
                out.push_str(&tags::to_mse(&std::mem::take(&mut literal), ""));
                out.push_str(&script);
            }
            None => literal.push_str(&rest[..=open + close]),
        }
        rest = &rest[open + close + 1..];
    }
    literal.push_str(rest);
    out.push_str(&tags::to_mse(&literal, ""));
    out
}

/// Parameter `n` in `form` as MSE script.
fn form_to_mse(n: usize, kind: Param, form: &str) -> String {
    if let Some((one, many)) = form.split_once('|') {
        return format!("{{if param{n}.value == \"1\" then \"{one}\" else \"{many}\"}}");
    }
    if let Some(add) = form.strip_prefix('+') {
        return format!("{{for_mana_costs(add:\"{add}\", param{n})}}");
    }
    match form {
        "words" => format!("{{english_number(param{n})}}"),
        "Words" => format!("{{to_title(english_number(param{n}))}}"),
        "a" if kind == Param::Number => format!("{{english_number_a(param{n})}}"),
        "A" if kind == Param::Number => format!("{{to_title(english_number_a(param{n}))}}"),
        // MSE turns "a" before a parameter into "an" itself.
        "a" => format!("a {{param{n}}}"),
        "A" => format!("A {{param{n}}}"),
        "multiple" => format!("{{english_number_multiple(param{n})}}"),
        "ordinal" => format!("{{english_number_ordinal(param{n})}}"),
        "Ordinal" => format!("{{to_title(english_number_ordinal(param{n}))}}"),
        "s" => format!("{{if param{n}.value == \"1\" then \"\" else \"s\"}}"),
        "lower" => format!("{{to_lower(param{n})}}"),
        _ => format!("{{param{n}}}"),
    }
}

#[cfg(test)]
#[path = "keywords_tests.rs"]
mod tests;
