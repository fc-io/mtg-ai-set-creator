//! A field-level edit, never a model-supplied replacement file.
use super::{AgentAction, AgentContext, refs, review::FieldChange};
use anyhow::{Context, Result, bail, ensure};
use card::card_types::{DIR, Definition, edit};
use serde_json::Value;
use std::path::Path;

pub fn editable_files(root: &Path) -> Vec<String> {
    if root.as_os_str().is_empty() {
        return Vec::new();
    }
    card::folders::files_under(&root.join(DIR))
        .into_iter()
        .filter_map(|path| card::paths::try_rel(root, &path))
        .filter(|file| edit::existing(root, file).is_ok())
        .collect()
}

fn scalar(value: &Value) -> Result<Option<toml_edit::Value>> {
    Ok(Some(match value {
        Value::Null => return Ok(None),
        Value::Bool(v) => (*v).into(),
        Value::String(v) => v.as_str().into(),
        Value::Number(v) => v.as_i64().context("Expected an integer")?.into(),
        _ => bail!("Use dotted field names and scalar values, or null to remove a field"),
    }))
}

pub(super) fn add(context: &AgentContext, action: &Value, actions: &mut Vec<AgentAction>) -> Result<()> {
    let file = action["path"].as_str().context("Missing card type path")?.trim();
    let file = file.strip_prefix('@').unwrap_or(file);
    let path = edit::existing(&context.root, file)?;
    let fields = action["fields"].as_object().filter(|m| !m.is_empty()).context("Missing card type fields")?;
    let edits = fields.iter().map(|(key, value)| Ok((key.as_str(), scalar(value)?))).collect::<Result<Vec<_>>>()?;
    let before = std::fs::read_to_string(&path)?;
    if let Some(refs::Body::Text { text, cut_from: None }) =
        context.references.iter().find(|r| r.rel == file).map(|r| &r.body)
    {
        ensure!(text == &before, "{file} changed since the request. Ask again.");
    }
    let old = Definition::parse(&before)?;
    ensure!(
        context.set.card_types.get(&old.name) == Some(&old),
        "{file} isn't the current definition. Check the set and ask again."
    );
    let prior = actions.iter().position(|a| matches!(a, AgentAction::UpdateCardType { path: p, .. } if p == &path));
    let source = match prior.map(|i| &actions[i]) {
        Some(AgentAction::UpdateCardType { before: first, text, .. }) => {
            ensure!(first == &before, "{file} changed since the request. Ask again.");
            text
        }
        _ => &before,
    };
    let text = edit::apply(source, edits)?;
    let new = Definition::parse(&text)?;
    if old.counter != new.counter {
        for (_, card) in &context.cards {
            edit::check_card(&old, &new, &context.set.bind(card))?;
        }
    }
    if let Some(i) = prior {
        actions.remove(i);
    }
    if !changes(&before, &text).is_empty() {
        actions.push(AgentAction::UpdateCardType { path, before, text });
    }
    Ok(())
}

/// Show the precise dotted keys, not a whole inline counter or language table.
pub fn changes(before: &str, after: &str) -> Vec<FieldChange> {
    fn flat(text: &str) -> toml::Table {
        fn add(out: &mut toml::Table, prefix: &str, table: toml::Table) {
            for (key, v) in table {
                let key = format!("{prefix}{key}");
                match v {
                    toml::Value::Table(t) => add(out, &format!("{key}."), t),
                    _ => {
                        out.insert(key, v);
                    }
                }
            }
        }
        let mut out = toml::Table::new();
        add(&mut out, "", text.parse().unwrap_or_default());
        out
    }
    super::review::ordered(&flat(before), &flat(after), "")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::{actions::parse_reply, review};
    use card::card_types::RUNE;
    use serde_json::json;
    use std::fs;

    const FILE: &str = "card types/rune.toml";

    fn fixture() -> (tempfile::TempDir, AgentContext) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        fs::create_dir(root.join(DIR)).unwrap();
        fs::write(root.join(FILE), format!("# Set rules\n{RUNE}")).unwrap();
        let set = card::project::load_set(&root).unwrap();
        (dir, AgentContext { root, set, ..Default::default() })
    }

    fn remove() -> Value {
        json!({"type":"update_card_type", "path":FILE, "fields":{"counter.legacy_field":null}})
    }

    #[test]
    fn referenced_rune_has_one_reviewable_removal_and_no_card_writes() {
        let (_dir, mut ctx) = fixture();
        let message = "Remove legacy_field from @card types/rune.toml";
        let paths = refs::referenced(message, &refs::candidates(&ctx.root));
        assert_eq!(paths, [FILE]);
        ctx.references = refs::attach(&ctx.root, &paths);
        let stone = ctx.set.parse_card("name='Stone'\ntype_line='Rune'\ngalder=3\n").unwrap();
        ctx.cards.push((ctx.root.join("card/stone.toml"), stone));
        let answer = format!("```actions\n{}\n```", json!({"actions":[remove()]}));
        let reply = parse_reply(&ctx, &answer);
        assert!(reply.errors.is_empty(), "{:?}", reply.errors);
        let [AgentAction::UpdateCardType { path, before, text }] = &reply.actions[..] else { panic!("{reply:?}") };
        assert_eq!(path, &ctx.root.join(FILE));
        assert_eq!(*before, fs::read_to_string(path).unwrap());
        assert_eq!(*text, before.replace("legacy_field = \"strength\"\n", ""));
        let (now, mut items) = review::split(reply.actions.clone(), &ctx.root, |_| unreachable!());
        assert!(now.is_empty());
        assert_eq!(items.len(), 1);
        assert_eq!(
            items[0].changes,
            [FieldChange { field: "counter.legacy_field".into(), before: Some("strength".into()), after: None }]
        );
        let saved = serde_json::to_string(&items).unwrap();
        items = serde_json::from_str(&saved).unwrap();
        assert_eq!(review::decide(&mut items, &ctx.root, |_| true, false), reply.actions);
        assert_eq!(review::stored_actions(&review::store(&reply.actions, &ctx.root), &ctx.root), reply.actions);
        fs::write(path, format!("{before}# someone else\n")).unwrap();
        assert!(add(&ctx, &remove(), &mut vec![]).is_err());
    }

    #[test]
    fn protects_legacy_values_on_either_face_but_not_subtypes() {
        let (_dir, mut ctx) = fixture();
        for (line, blocked) in [
            ("type_line='Rune'\nstrength=3", true),
            ("type_line='Creature'\n[[faces]]\nname='Back'\ntype_line='Rune'\nstrength=3", true),
            ("type_line='Enchantment — Rune'\nstrength=3", false),
        ] {
            let card = ctx.set.parse_card(&format!("name='Stone'\n{line}\n")).unwrap();
            ctx.cards = vec![(ctx.root.join("card/stone.toml"), card)];
            let result = add(&ctx, &remove(), &mut vec![]);
            assert_eq!(result.is_err(), blocked, "{line}: {result:?}");
        }
    }

    #[test]
    fn edits_set_type_fields_together_and_keeps_unrelated_text() {
        let (_dir, ctx) = fixture();
        let path = card::card_types::create(&ctx.root).unwrap();
        let ctx = AgentContext { set: card::project::load_set(&ctx.root).unwrap(), ..ctx };
        let mut actions = vec![];
        for fields in [
            json!({"attackable":false,"defender":null,"counter.minimum":2}),
            json!({"lang.sv.name":"Borg","lang.de.name":"Burg","layout":"planeswalker"}),
        ] {
            add(&ctx, &json!({"path":"@card types/fortress.toml","fields":fields}), &mut actions).unwrap();
        }
        let [AgentAction::UpdateCardType { before, text, .. }] = &actions[..] else { panic!() };
        assert_eq!(*before, fs::read_to_string(path).unwrap());
        assert!(text.starts_with("# Use this name"));
        let def = Definition::parse(text).unwrap();
        assert_eq!(def.counter.unwrap().minimum, 2);
        assert!(!def.attackable && def.defender.is_none());
        assert_eq!(def.lang["sv"].name.as_deref(), Some("Borg"));
        assert_eq!(def.lang["de"].name.as_deref(), Some("Burg"));
        assert_eq!(def.layout, card::card_types::Layout::Planeswalker);
    }

    #[test]
    fn rejects_bad_paths_and_invalid_changes_and_skips_noops() {
        let (_dir, ctx) = fixture();
        let mut actions = vec![];
        for path in [
            "set.toml",
            "card types/../set.toml",
            "card types/absent.toml",
            "card types/./rune.toml",
            "card types/..\\set.toml",
            "/card types/rune.toml",
        ] {
            let mut action = remove();
            action["path"] = json!(path);
            assert!(add(&ctx, &action, &mut actions).is_err());
        }
        for fields in [
            json!({"counter":null}),
            json!({"counter.minimum":-1}),
            json!({"counter.field":null}),
            json!({"counter.field":"name"}),
            json!({"counter":{"field":"x"}}),
            json!({"name":"Fortress"}),
            json!({"defender":null}),
            json!({"bad.key":null}),
        ] {
            assert!(add(&ctx, &json!({"path":FILE,"fields":fields}), &mut actions).is_err());
        }
        add(&ctx, &json!({"path":FILE,"fields":{"counter.field":"galder","lang.de.name":null}}), &mut actions).unwrap();
        assert!(actions.is_empty());
        fs::remove_file(ctx.root.join(FILE)).unwrap();
        assert!(add(&ctx, &remove(), &mut actions).is_err());
        assert!(editable_files(&ctx.root).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn refuses_linked_files_and_parents() {
        let (_dir, ctx) = fixture();
        let dir = ctx.root.join(DIR);
        std::os::unix::fs::symlink(dir.join("rune.toml"), dir.join("link.toml")).unwrap();
        std::os::unix::fs::symlink(&dir, ctx.root.join("linked")).unwrap();
        std::os::unix::fs::symlink(ctx.root.join("linked"), dir.join("sub")).unwrap();
        assert!(edit::existing(&ctx.root, "card types/link.toml").is_err());
        assert!(edit::existing(&ctx.root, "card types/sub/rune.toml").is_err());
    }
}
