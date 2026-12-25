use super::*;
use crate::attribution::AgentMark;

const DAY: i64 = 86_400;
/// 2026-12-08 00:00 UTC, a Tuesday.
const TUE: i64 = 1_796_688_000;

fn commit(id: &str, time: i64, message: &str, who: Who, files: &[(Change, &str)]) -> NewsCommit {
    NewsCommit {
        id: id.into(),
        time,
        committed: time,
        message: message.into(),
        who,
        files: files.iter().map(|(change, file)| (change.clone(), file.to_string())).collect(),
    }
}

fn utc(_: i64) -> i64 {
    0
}

/// Each group's files, in order.
fn summary(day: &Day) -> Vec<(Group, Vec<&str>)> {
    let mut groups: Vec<(Group, Vec<&str>)> = Vec::new();
    for group in Group::ALL {
        let files: Vec<&str> = day.items().filter(|(g, _)| *g == group).map(|(_, news)| news.file.as_str()).collect();
        if !files.is_empty() {
            groups.push((group, files));
        }
    }
    groups
}

#[test]
fn a_day_lists_added_changed_archived_and_restored_cards() {
    use Change::*;
    // Newest first, as git lists them.
    let commits = [
        commit("5", TUE + 900, "Restore card/c.toml from the archive", Who::You, &[(Added, "card/c.toml")]),
        commit("4", TUE + 800, "Archive card/d.toml", Who::You, &[(Deleted, "card/d.toml")]),
        commit("3", TUE + 700, "Edit card/b.toml", Who::You, &[(Modified, "card/b.toml")]),
        commit(
            "2",
            TUE + 600,
            "Agent: created card/a.toml",
            Who::Agent,
            &[(Added, "card/a.toml"), (Added, "card art/a.jpg"), (Modified, "lore/world.md")],
        ),
        commit("1", TUE + 500, "Edit set.toml", Who::You, &[(Modified, "set.toml")]),
    ];
    let days = days(&commits, utc);
    assert_eq!(days.len(), 1);
    assert_eq!(days[0].day, TUE / DAY);
    assert_eq!(
        summary(&days[0]),
        [
            (Group::Added, vec!["card/a.toml"]),
            (Group::Changed, vec!["card/b.toml", "lore/world.md"]),
            (Group::Archived, vec!["card/d.toml"]),
            (Group::Restored, vec!["card/c.toml"]),
        ]
    );
    assert_eq!(days[0].also, Also { art: 1 });
    assert_eq!(days[0].by_group()[0].1[0].who, [Who::Agent]);
}

#[test]
fn commits_in_the_same_second_count_in_gits_order() {
    use Change::*;
    // Newest first, as git lists them, all at once: Alpha and Beta
    // renumbered, then Alpha edited and Beta archived.
    let commits = [
        commit("3", TUE + 60, "Archive card/beta.toml", Who::You, &[(Deleted, "card/beta.toml")]),
        commit("2", TUE + 60, "Edit card/alpha.toml", Who::You, &[(Modified, "card/alpha.toml")]),
        commit(
            "1",
            TUE + 60,
            "Renumber cards",
            Who::You,
            &[(Modified, "card/alpha.toml"), (Modified, "card/beta.toml")],
        ),
    ];
    let days = days(&commits, utc);
    assert_eq!(
        summary(&days[0]),
        [(Group::Changed, vec!["card/alpha.toml"]), (Group::Archived, vec!["card/beta.toml"])]
    );
    // Read before the first and after the last, for its fields.
    let alpha = days[0].by_group()[0].1[0].clone();
    assert_eq!((alpha.first_id.as_str(), alpha.last_id.as_str()), ("1", "2"));
}

#[test]
fn a_card_edited_many_times_shows_once_with_its_authors_deduped() {
    let edit = |id: &str, at: i64, who: Who| {
        commit(id, TUE + at, "Edit card/a.toml", who, &[(Change::Modified, "card/a.toml")])
    };
    let anna = Who::Person("@anna-b".into());
    let commits = [
        edit("4", 400, Who::You),
        edit("3", 300, Who::Agent),
        edit("2", 200, anna.clone()),
        edit("1", 100, Who::Agent),
    ];
    let days = days(&commits, utc);
    let (group, list) = days[0].by_group()[0].clone();
    assert_eq!((group, list.len()), (Group::Changed, 1));
    let news = &list[0];
    assert_eq!(news.edits, 4);
    assert_eq!(news.who, [Who::Agent, anna, Who::You], "each once, in the order they first edited");
    assert_eq!((news.last, news.first_id.as_str(), news.last_id.as_str()), (TUE + 400, "1", "4"));
}

#[test]
fn a_card_added_then_edited_is_added_and_archived_last_is_archived() {
    use Change::*;
    let commits = [
        commit("4", TUE + 400, "Archive card/b.toml", Who::You, &[(Deleted, "card/b.toml")]),
        commit("3", TUE + 300, "Edit card/b.toml", Who::You, &[(Modified, "card/b.toml")]),
        commit("2", TUE + 200, "Edit card/a.toml", Who::You, &[(Modified, "card/a.toml")]),
        commit("1", TUE + 100, "Agent: created card/a.toml", Who::Agent, &[(Added, "card/a.toml")]),
    ];
    let days = days(&commits, utc);
    assert_eq!(summary(&days[0]), [(Group::Added, vec!["card/a.toml"]), (Group::Archived, vec!["card/b.toml"])]);
    assert_eq!(days[0].by_group()[0].1[0].edits, 2);
}

#[test]
fn renames_show_under_changed_with_the_old_name() {
    use Change::*;
    let commits = [
        // git saw this one.
        commit(
            "3",
            TUE + 300,
            "Edit card/c.toml",
            Who::You,
            &[(Renamed { from: "card/b.toml".into() }, "card/c.toml")],
        ),
        // A partial clone's: one card gone, one new.
        commit("2", TUE + 200, "Edit 2 files", Who::Agent, &[(Deleted, "card/a.toml"), (Added, "card/z.toml")]),
        commit("1", TUE + 100, "Edit card/b.toml", Who::You, &[(Modified, "card/b.toml")]),
    ];
    let days = days(&commits, utc);
    let changed = days[0].by_group()[0].clone();
    assert_eq!(changed.0, Group::Changed);
    let lines: Vec<(&str, Option<&str>, usize)> =
        changed.1.iter().map(|n| (n.file.as_str(), n.renamed_from.as_deref(), n.edits)).collect();
    assert_eq!(lines, [("card/c.toml", Some("card/b.toml"), 2), ("card/z.toml", Some("card/a.toml"), 1)]);
    assert_eq!(days[0].by_group().len(), 1, "no Added or Archived for a rename");

    // Archiving one card and adding another isn't a rename.
    let commits =
        [commit("1", TUE, "Archive card/a.toml", Who::You, &[(Deleted, "card/a.toml"), (Added, "card/b.toml")])];
    let days = super::days(&commits, utc);
    assert_eq!(summary(&days[0]), [(Group::Added, vec!["card/b.toml"]), (Group::Archived, vec!["card/a.toml"])]);
}

#[test]
fn days_follow_the_local_offset_newest_first() {
    let edit = |id: &str, time: i64| commit(id, time, "Edit", Who::You, &[(Change::Modified, "card/a.toml")]);
    // 23:30 UTC on Tuesday is Wednesday in Stockholm (+1), still Tuesday
    // in UTC; 00:30 UTC Wednesday is Tuesday in New York (−5).
    let late = TUE + 23 * 3600 + 1800;
    let early = TUE + DAY + 1800;
    let commits = [edit("2", early), edit("1", late)];
    let stockholm = |_: i64| 3600;
    let new_york = |_: i64| -5 * 3600;
    let days_of = |offset: &dyn Fn(i64) -> i64| -> Vec<(i64, usize)> {
        days(&commits, offset).iter().map(|day| (day.day - TUE / DAY, day.by_group()[0].1[0].edits)).collect()
    };
    assert_eq!(days_of(&utc), [(1, 1), (0, 1)]);
    assert_eq!(days_of(&stockholm), [(1, 2)]);
    assert_eq!(days_of(&new_york), [(0, 2)]);
    assert_eq!(clock(late, &stockholm), "00:30");
    assert_eq!(clock(late, &utc), "23:30");
}

#[test]
fn day_labels_read_well() {
    let today = TUE / DAY;
    assert_eq!(day_label(today, today), "Today");
    assert_eq!(day_label(today - 1, today), "Yesterday");
    assert_eq!(day_label(today - 2, today), "Sun 6 Dec");
    assert_eq!(day_label(today - 8, today), "Mon 30 Nov");
    assert_eq!(day_label(today - 365, today), "Mon 8 Dec 2025");
    assert_eq!(day_label(0, today), "Thu 1 Jan 1970");
}

#[test]
fn long_groups_show_five_until_expanded() {
    assert_eq!((DAYS, COLLAPSE_OVER, COLLAPSED), (10, 10, 5));
    assert_eq!(shown(3, false), 3);
    assert_eq!(shown(10, false), 10, "ten still show in full");
    assert_eq!(shown(11, false), 5);
    assert_eq!(shown(23, false), 5);
    assert_eq!(shown(23, true), 23);
}

#[test]
fn authors_read_as_you_agent_or_their_login() {
    let me = Some("1+me@users.noreply.github.com");
    assert_eq!(Who::of("Agent", "x@y", me), Who::Agent);
    assert_eq!(Who::of(crate::history::DEFAULT_NAME, "history@x", None), Who::You);
    assert_eq!(Who::of("Me Myself", "1+me@users.noreply.github.com", me), Who::You);
    assert_eq!(Who::of("Anna B", "42+anna-b@users.noreply.github.com", me), Who::Person("@anna-b".into()));
    assert_eq!(Who::of("Bo", "bo@example.com", me), Who::Person("Bo".into()));
}

#[test]
fn agent_changes_read_as_who_asked_via_which_ai() {
    let me = Some("1+me@users.noreply.github.com");
    let trailers = "Agent: codex\u{1d}Model: gpt-5.2-codex\u{1d}Reasoning: high\u{1d}\
                    Requested-by: Me Myself <1+me@users.noreply.github.com>\u{1d}Prompt: A white flyer";
    let mine = Who::of_commit("Me Myself", "1+me@users.noreply.github.com", me, trailers);
    assert_eq!(mine.label(), "You via Agent (Codex gpt-5.2-codex · high)");
    assert_eq!(
        mine.detail().unwrap(),
        "Asked by Me Myself <1+me@users.noreply.github.com>\nAI: Codex · gpt-5.2-codex\nThinking: high\n\
         Asked: \u{201c}A white flyer\u{201d}"
    );
    let claude =
        "Agent: claude\u{1d}Model: claude-opus-4-5-20251101\u{1d}Reasoning: high\u{1d}Tool: Claude Code 2.1.311";
    let anna = Who::of_commit("Anna B", "42+anna-b@users.noreply.github.com", me, claude);
    assert_eq!(anna.label(), "@anna-b via Agent (Claude Opus 4.5 · thinking high)");
    assert_eq!(Who::of_commit("Bo", "bo@example.com", me, "Agent: stub").label(), "Bo via Agent (Built-in helper)");
    // Made before the set was shared, by the app's own name: who asked.
    let before = "Agent: codex\u{1d}Requested-by: Anna B <42+anna-b@users.noreply.github.com>";
    let old = Who::of_commit(crate::history::DEFAULT_NAME, "history@x", me, before);
    assert_eq!(old.label(), "@anna-b via Agent (Codex)");
    // Older agent commits, and other people's own edits, as they were.
    assert_eq!(Who::of_commit("Agent", "agent@x", me, ""), Who::Agent);
    assert_eq!(Who::Agent.label(), "Agent");
    assert_eq!(Who::of_commit("Anna B", "42+anna-b@users.noreply.github.com", me, "").label(), "@anna-b");
    assert_eq!(Who::of_commit("Me", "1+me@users.noreply.github.com", me, "Signed-off-by: x").label(), "You");
}

#[test]
fn a_line_lists_each_requester_and_ai_once() {
    let mark = |prompt: &str| AgentMark::new("codex", "gpt-5.2", "Me").with_prompt(prompt);
    let via = |prompt: &str| Who::ViaAgent { by: Box::new(Who::You), mark: mark(prompt) };
    let edit = |id: &str, time: i64, who: Who| commit(id, time, "Edit", who, &[(Change::Modified, "card/a.toml")]);
    let commits =
        [edit("3", TUE + 300, via("second")), edit("2", TUE + 200, Who::Agent), edit("1", TUE + 100, via("first"))];
    let days = days(&commits, utc);
    let labels: Vec<String> = days[0].by_group()[0].1[0].who.iter().map(Who::label).collect();
    assert_eq!(labels, ["You via Agent (Codex gpt-5.2)", "Agent"]);
}

#[test]
fn changed_fields_lists_top_level_keys_and_tables_one_down() {
    let parse = |text: &str| text.parse::<toml::Table>().unwrap();
    let before =
        parse("name = \"A\"\nrules = \"Flying\"\nflavor = \"x\"\n[lang.sv]\nname = \"Å\"\n[lang.de]\nname = \"B\"\n");
    let after =
        parse("name = \"A\"\nrules = \"Trample\"\npower = \"2\"\n[lang.sv]\nname = \"Ö\"\n[lang.de]\nname = \"B\"\n");
    assert_eq!(changed_fields(&before, &after), ["rules", "power", "lang.sv", "flavor"]);
}

#[test]
fn loads_the_log_with_statuses_renames_and_fields() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("card")).unwrap();
    let write = |file: &str, text: &str| std::fs::write(root.join(file), text).unwrap();
    let history = History::open(root).unwrap();
    write("card/a.toml", "name = \"A\"\nrules = \"Flying\"\n");
    write("card/b.toml", "name = \"B\"\nrules = \"Long enough text to be found as a rename\"\n");
    let mark = AgentMark::new("codex", "gpt-5.2-codex", "Fredrik Carlsson").with_prompt("Two cards");
    history.commit_as("Agent: created card/a.toml, card/b.toml", Some(&mark)).unwrap();
    write("card/a.toml", "name = \"A\"\nrules = \"Trample\"\n");
    history.commit("Edit card/a.toml").unwrap();
    std::fs::rename(root.join("card/b.toml"), root.join("card/c.toml")).unwrap();
    history.commit("Edit 2 files").unwrap();
    std::fs::remove_file(root.join("card/a.toml")).unwrap();
    history.commit("Archive card/a.toml").unwrap();

    let commits = load(&history, 0).unwrap();
    type Line<'a> = (&'a str, Who, &'a [(Change, String)]);
    let files: Vec<Line> = commits.iter().map(|c| (c.message.as_str(), c.who.clone(), c.files.as_slice())).collect();
    assert_eq!(files[0].0, "Archive card/a.toml");
    assert_eq!(files[0].2, [(Change::Deleted, "card/a.toml".to_string())]);
    assert_eq!(files[1].2, [(Change::Renamed { from: "card/b.toml".into() }, "card/c.toml".to_string())]);
    assert_eq!(files[3].0, "Agent: created card/a.toml, card/b.toml", "the summary, without the trailers");
    assert_eq!(files[3].1, Who::ViaAgent { by: Box::new(Who::You), mark: mark.clone() });
    assert_eq!(files[3].1.label(), "You via Agent (Codex gpt-5.2-codex)");
    assert_eq!(files[2].1, Who::You);
    assert!(load(&history, card_now() + DAY).unwrap().is_empty(), "nothing since tomorrow");
    assert!(has_older(&history, card_now() + DAY));
    assert!(!has_older(&history, card_now() - DAY), "nothing before yesterday");

    // The edit to a, read from the versions before and after it.
    let edit = &commits[2];
    let news = NewsItem {
        kind: ItemKind::Card,
        file: "card/a.toml".into(),
        renamed_from: None,
        edits: 1,
        who: vec![Who::You],
        last: edit.time,
        first_id: edit.id.clone(),
        last_id: edit.id.clone(),
        fields: Vec::new(),
        title: None,
    };
    let kinds = vec![KindNews { kind: ItemKind::Card, groups: vec![(Group::Changed, vec![news])] }];
    let mut days = vec![Day { day: 0, kinds, also: Also::default() }];
    fill_fields(&history, &mut days);
    assert_eq!(days[0].by_group()[0].1[0].fields, ["rules"]);
}

#[test]
fn files_are_lines_of_their_kind() {
    use ItemKind::*;
    let cases = [
        ("card/a.toml", Some(Card)),
        ("lore/world.md", Some(Lore)),
        ("lore/places/keep.md", Some(Lore)),
        ("lore/creature types/dragon.md", Some(CreatureType)),
        ("lore/map.png", None),
        ("keywords/pack.toml", Some(Keyword)),
        ("keywords/README.md", None),
        ("print runs/default.toml", Some(PrintRun)),
        ("boosters/draft-night.toml", Some(Booster)),
        ("template/template.toml", Some(Template)),
        ("template/cards/frame.png", Some(Template)),
        ("template/.DS_Store", None),
        ("set.toml", None),
        ("card art/a.jpg", None),
        ("art styles/ink.toml", Some(ArtStyle)),
        ("art styles/ukiyo/night.toml", Some(ArtStyle)),
        ("art styles/references/ink.jpg", None),
        ("art styles/references/old.toml", None),
        ("art styles/README.md", None),
        ("art styles/.hidden.toml", None),
    ];
    for (file, kind) in cases {
        assert_eq!(ItemKind::of(file), kind, "{file}");
    }
}

#[test]
fn lore_keywords_runs_and_the_template_are_listed_after_cards() {
    use Change::*;
    let commits = [
        commit("9", TUE + 900, "Archive lore/old.md", Who::You, &[(Deleted, "lore/old.md")]),
        commit("8", TUE + 800, "Edit lore/b.md", Who::You, &[(Renamed { from: "lore/a.md".into() }, "lore/b.md")]),
        commit(
            "7",
            TUE + 700,
            "Copy Default Card Template into Set",
            Who::You,
            &[(Modified, "template/template.toml"), (Added, "template/back.png"), (Modified, "template/m15.toml")],
        ),
        commit("6", TUE + 600, "Edit template/template.toml", Who::Agent, &[(Modified, "template/template.toml")]),
        commit("5", TUE + 500, "Edit print runs/default.toml", Who::You, &[(Modified, "print runs/default.toml")]),
        commit("4", TUE + 400, "Edit keywords/pack.toml", Who::You, &[(Modified, "keywords/pack.toml")]),
        commit("3", TUE + 300, "Agent: created keywords/ward.toml", Who::Agent, &[(Added, "keywords/ward.toml")]),
        commit(
            "2",
            TUE + 200,
            "Agent: wrote lore/creature types/dragon.md",
            Who::Agent,
            &[(Added, "lore/creature types/dragon.md"), (Modified, "lore/world.md")],
        ),
        commit("1", TUE + 100, "Edit card/a.toml", Who::You, &[(Modified, "card/a.toml")]),
    ];
    let days = days(&commits, utc);
    assert_eq!(
        summary(&days[0]),
        [
            (Group::Added, vec!["lore/creature types/dragon.md", "keywords/ward.toml"]),
            (
                Group::Changed,
                vec![
                    "card/a.toml",
                    "lore/b.md",
                    "lore/world.md",
                    "keywords/pack.toml",
                    "print runs/default.toml",
                    TEMPLATE_FILE
                ]
            ),
            (Group::Archived, vec!["lore/old.md"]),
        ]
    );
    let kinds: Vec<ItemKind> = days[0].by_group()[1].1.iter().map(|news| news.kind).collect();
    use ItemKind::*;
    assert_eq!(kinds, [Card, Lore, Lore, Keyword, PrintRun, Template]);
    let renamed = days[0].by_group()[1].1[1].clone();
    assert_eq!(renamed.renamed_from.as_deref(), Some("lore/a.md"));
    // One line for the template, its files summed up.
    let template = days[0].by_group()[1].1[5].clone();
    assert_eq!(template.fields, ["m15.toml, template.toml changed", "back.png added"]);
    assert_eq!((template.edits, template.who.clone()), (2, vec![Who::Agent, Who::You]));
    assert_eq!(days[0].also, Also { art: 0 });
}

#[test]
fn a_day_with_only_lore_changes_has_news() {
    let commits = [commit("1", TUE, "Edit lore/world.md", Who::You, &[(Change::Modified, "lore/world.md")])];
    let days = days(&commits, utc);
    assert_eq!(summary(&days[0]), [(Group::Changed, vec!["lore/world.md"])]);
}

#[test]
fn lore_and_keywords_in_the_same_second_count_in_gits_order() {
    use Change::*;
    let commits = [
        commit("3", TUE + 60, "Archive keywords/pack.toml", Who::You, &[(Deleted, "keywords/pack.toml")]),
        commit("2", TUE + 60, "Edit lore/world.md", Who::You, &[(Modified, "lore/world.md")]),
        commit(
            "1",
            TUE + 60,
            "Edit 2 files",
            Who::You,
            &[(Modified, "lore/world.md"), (Modified, "keywords/pack.toml")],
        ),
    ];
    let days = days(&commits, utc);
    assert_eq!(
        summary(&days[0]),
        [(Group::Changed, vec!["lore/world.md"]), (Group::Archived, vec!["keywords/pack.toml"])]
    );
    let world = days[0].by_group()[0].1[0].clone();
    assert_eq!((world.first_id.as_str(), world.last_id.as_str()), ("1", "2"));
}

#[test]
fn the_template_is_added_or_removed_only_when_all_its_files_are() {
    use Change::*;
    let one = |files: &[(Change, &str)]| {
        let days = days(&[commit("1", TUE, "Edit", Who::You, files)], utc);
        days[0].by_group().iter().map(|(group, list)| (*group, list[0].fields.clone())).collect::<Vec<_>>()
    };
    let s = |items: &[&str]| items.iter().map(|item| item.to_string()).collect::<Vec<_>>();
    assert_eq!(
        one(&[(Added, "template/template.toml"), (Added, "template/a.png")]),
        [(Group::Added, s(&["a.png, template.toml added"]))]
    );
    assert_eq!(one(&[(Deleted, "template/template.toml")]), [(Group::Archived, s(&["template.toml removed"]))]);
    let many: Vec<(Change, String)> = (0..6).map(|n| (Modified, format!("template/f{n}.png"))).collect();
    let many: Vec<(Change, &str)> = many.iter().map(|(c, f)| (c.clone(), f.as_str())).collect();
    assert_eq!(one(&many), [(Group::Changed, s(&["f0.png, f1.png, f2.png +3 changed"]))]);
}

#[test]
fn reads_lore_lines_keyword_fields_and_titles() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for folder in ["card", "lore", "keywords"] {
        std::fs::create_dir_all(root.join(folder)).unwrap();
    }
    let write = |file: &str, text: &str| std::fs::write(root.join(file), text).unwrap();
    let history = History::open(root).unwrap();
    write("lore/world.md", "# The World\n\nOne.\nTwo.\nThree.\n");
    write("lore/old.md", "# Old Tales\n");
    write("keywords/pack.toml", "name = \"Pack\"\nreminder = \"Old.\"\n");
    history.commit("Set up").unwrap();
    write("lore/world.md", "# The World\n\nOne.\nTwo and a half.\nThree.\nFour.\n");
    write("keywords/pack.toml", "name = \"Pack\"\nreminder = \"New.\"\n[lang.sv]\nname = \"Flock\"\n");
    history.commit("Edit 2 files").unwrap();
    std::fs::remove_file(root.join("lore/old.md")).unwrap();
    history.commit("Archive lore/old.md").unwrap();

    // All on one day, where the files were added: read the edits without
    // the set-up, as if it was a day earlier.
    let commits = load(&history, 0).unwrap();
    let edits: Vec<NewsCommit> = commits.into_iter().filter(|c| c.message != "Set up").collect();
    let mut edited = days(&edits, utc);
    fill_fields(&history, &mut edited);
    fill_titles(&history, &mut edited);
    let changed = edited[0].by_group().into_iter().find(|(g, _)| *g == Group::Changed).unwrap().1;
    let lines: Vec<(&str, Vec<String>, Option<&str>)> =
        changed.iter().map(|n| (n.file.as_str(), n.fields.clone(), n.title.as_deref())).collect();
    assert_eq!(
        lines,
        [
            ("lore/world.md", vec!["+2 \u{2212}1 lines".to_string()], Some("The World")),
            ("keywords/pack.toml", vec!["reminder".to_string(), "lang".to_string()], Some("Pack")),
        ]
    );
    // An archived page is named from the history.
    let archived = edited[0].by_group().into_iter().find(|(g, _)| *g == Group::Archived).unwrap().1[0].clone();
    assert_eq!((archived.file.as_str(), archived.title.as_deref()), ("lore/old.md", Some("Old Tales")));
}

#[test]
fn art_styles_are_listed_after_keywords_and_before_runs() {
    use Change::*;
    let commits = [
        commit("8", TUE + 800, "Archive art styles/noir.toml", Who::You, &[(Deleted, "art styles/noir.toml")]),
        // The agent's update_art_style with a new id: the old file gone,
        // the new one written, in one commit.
        commit(
            "7",
            TUE + 700,
            "Agent: Change art style: Green",
            Who::Agent,
            &[(Deleted, "art styles/green.toml"), (Added, "art styles/moss.toml"), (Modified, "card/elf.toml")],
        ),
        commit("6", TUE + 600, "Edit art styles/ink.toml", Who::You, &[(Modified, "art styles/ink.toml")]),
        commit("5", TUE + 500, "Edit print runs/default.toml", Who::You, &[(Modified, "print runs/default.toml")]),
        commit("4", TUE + 400, "Edit keywords/pack.toml", Who::You, &[(Modified, "keywords/pack.toml")]),
        // create_art_style, with a reference image beside it.
        commit(
            "3",
            TUE + 300,
            "Agent: New art style: Ash",
            Who::Agent,
            &[(Added, "art styles/ash.toml"), (Added, "art styles/references/ash.jpg")],
        ),
        commit("2", TUE + 200, "Edit lore/world.md", Who::You, &[(Modified, "lore/world.md")]),
        commit("1", TUE + 100, "Edit booster", Who::You, &[(Modified, "boosters/draft.toml")]),
    ];
    let days = days(&commits, utc);
    assert_eq!(
        summary(&days[0]),
        [
            (Group::Added, vec!["art styles/ash.toml"]),
            (
                Group::Changed,
                vec![
                    "card/elf.toml",
                    "lore/world.md",
                    "keywords/pack.toml",
                    "art styles/moss.toml",
                    "art styles/ink.toml",
                    "print runs/default.toml",
                    "boosters/draft.toml",
                ]
            ),
            (Group::Archived, vec!["art styles/noir.toml"]),
        ]
    );
    let changed = days[0].by_group()[1].1.clone();
    use ItemKind::*;
    let kinds: Vec<ItemKind> = changed.iter().map(|news| news.kind).collect();
    assert_eq!(kinds, [Card, Lore, Keyword, ArtStyle, ArtStyle, PrintRun, Booster]);
    assert_eq!(changed[3].renamed_from.as_deref(), Some("art styles/green.toml"));
    assert_eq!(ArtStyle.label(), "Art style");
    assert_eq!(days[0].also, Also { art: 0 }, "a style's reference image isn't card art");
}

#[test]
fn a_day_with_only_an_art_style_change_has_news() {
    let commits =
        [commit("1", TUE, "Edit art styles/ink.toml", Who::You, &[(Change::Modified, "art styles/ink.toml")])];
    let days = days(&commits, utc);
    assert_eq!(summary(&days[0]), [(Group::Changed, vec!["art styles/ink.toml"])]);
    assert_eq!(days[0].by_group()[0].1[0].kind, ItemKind::ArtStyle);
}

#[test]
fn art_styles_in_the_same_second_count_in_gits_order() {
    use Change::*;
    let commits = [
        commit("3", TUE + 60, "Archive art styles/noir.toml", Who::You, &[(Deleted, "art styles/noir.toml")]),
        commit("2", TUE + 60, "Edit art styles/ink.toml", Who::You, &[(Modified, "art styles/ink.toml")]),
        commit(
            "1",
            TUE + 60,
            "Edit 2 files",
            Who::You,
            &[(Modified, "art styles/ink.toml"), (Modified, "art styles/noir.toml")],
        ),
    ];
    let days = days(&commits, utc);
    assert_eq!(
        summary(&days[0]),
        [(Group::Changed, vec!["art styles/ink.toml"]), (Group::Archived, vec!["art styles/noir.toml"])]
    );
    let ink = days[0].by_group()[0].1[0].clone();
    assert_eq!((ink.first_id.as_str(), ink.last_id.as_str()), ("1", "2"));
}

#[test]
fn reads_art_style_fields_and_names_also_when_archived_or_renamed() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("art styles")).unwrap();
    let write = |file: &str, text: &str| std::fs::write(root.join(file), text).unwrap();
    let history = History::open(root).unwrap();
    write("art styles/ink.toml", "name = \"Ink\"\nprompt = \"Ink wash.\"\nmood = \"Calm.\"\n");
    write("art styles/noir.toml", "name = \"Noir\"\nprompt = \"Shadows.\"\n");
    write("art styles/green.toml", "name = \"Green\"\nprompt = \"Moss and fern, long enough to rename.\"\n");
    history.commit("Set up").unwrap();
    write("art styles/ink.toml", "name = \"Ink\"\nprompt = \"Sumi ink.\"\nmood = \"Still.\"\navoid = \"Text.\"\n");
    history.commit("Edit art styles/ink.toml").unwrap();
    std::fs::rename(root.join("art styles/green.toml"), root.join("art styles/moss.toml")).unwrap();
    history.commit("Rename art styles/green.toml").unwrap();
    write("art styles/ash.toml", "name = \"Ash Moor\"\nprompt = \"Gray.\"\n");
    history.commit_by("Agent: New art style: Ash Moor", crate::history::Author::Agent).unwrap();
    std::fs::remove_file(root.join("art styles/noir.toml")).unwrap();
    history.commit("Archive art styles/noir.toml").unwrap();

    let commits = load(&history, 0).unwrap();
    let edits: Vec<NewsCommit> = commits.into_iter().filter(|c| c.message != "Set up").collect();
    let mut news = days(&edits, utc);
    fill_fields(&history, &mut news);
    fill_titles(&history, &mut news);
    type Line<'a> = (Group, &'a str, Option<&'a str>, Option<&'a str>, Vec<String>);
    // By file: the commits may share a second, which orders by file.
    let groups = news[0].by_group();
    let mut lines: Vec<Line> = groups
        .iter()
        .flat_map(|(group, list)| {
            list.iter()
                .map(|n| (*group, n.file.as_str(), n.title.as_deref(), n.renamed_from.as_deref(), n.fields.clone()))
        })
        .collect();
    lines.sort_by_key(|line| line.1);
    let s = |items: &[&str]| items.iter().map(|item| item.to_string()).collect::<Vec<_>>();
    assert_eq!(
        lines,
        [
            (Group::Added, "art styles/ash.toml", Some("Ash Moor"), None, vec![]),
            (Group::Changed, "art styles/ink.toml", Some("Ink"), None, s(&["prompt", "mood", "avoid"])),
            (Group::Changed, "art styles/moss.toml", Some("Green"), Some("art styles/green.toml"), vec![]),
            (Group::Archived, "art styles/noir.toml", Some("Noir"), None, vec![]),
        ]
    );
}

fn card_now() -> i64 {
    crate::archive::now()
}

#[test]
fn a_day_lists_each_kind_with_its_own_groups() {
    use Change::*;
    // Forty card edits, a new keyword, an art style edited and a creature
    // type archived: newest first, as git lists them.
    let mut commits = vec![
        commit("s", TUE + 900, "Edit art styles/ink.toml", Who::You, &[(Modified, "art styles/ink.toml")]),
        commit("k", TUE + 800, "Agent: created keywords/ward.toml", Who::Agent, &[(Added, "keywords/ward.toml")]),
        commit(
            "t",
            TUE + 700,
            "Archive lore/creature types/elk.md",
            Who::You,
            &[(Deleted, "lore/creature types/elk.md")],
        ),
        commit("l", TUE + 600, "Edit lore/world.md", Who::You, &[(Modified, "lore/world.md")]),
    ];
    let files: Vec<String> = (0..40).map(|n| format!("card/c{n:02}.toml")).collect();
    for (n, file) in files.iter().enumerate() {
        commits.push(commit(&format!("c{n}"), TUE + n as i64, "Edit", Who::You, &[(Modified, file.as_str())]));
    }
    let days = days(&commits, utc);
    // Each kind: its heading, its count and its groups' counts.
    type Kind<'a> = (ItemKind, &'a str, usize, Vec<(Group, usize)>);
    let kinds: Vec<Kind> = days[0]
        .kinds
        .iter()
        .map(|k| (k.kind, k.kind.section_label(), k.len(), k.groups.iter().map(|(g, l)| (*g, l.len())).collect()))
        .collect();
    assert_eq!(
        kinds,
        [
            (ItemKind::Card, "Cards", 40, vec![(Group::Changed, 40)]),
            (ItemKind::Lore, "Lore", 2, vec![(Group::Changed, 1), (Group::Archived, 1)]),
            (ItemKind::Keyword, "Keywords", 1, vec![(Group::Added, 1)]),
            (ItemKind::ArtStyle, "Art styles", 1, vec![(Group::Changed, 1)]),
        ]
    );
    // The creature type is with the lore, still a creature type.
    assert_eq!(days[0].kinds[1].groups[1].1[0].kind, ItemKind::CreatureType);
    // Each kind's group collapses alone: 5 of the 40 cards, the style whole.
    let shows: Vec<usize> =
        days[0].kinds.iter().flat_map(|k| k.groups.iter().map(|(_, l)| shown(l.len(), false))).collect();
    assert_eq!(shows, [5, 1, 1, 1, 1]);
    assert_eq!(days[0].items().count(), 44, "the day counts every line");
}
