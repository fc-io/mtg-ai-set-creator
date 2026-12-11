use super::*;

const DAY: i64 = 86_400;
/// 2026-12-08 00:00 UTC, a Tuesday.
const TUE: i64 = 1_796_688_000;

fn commit(id: &str, time: i64, message: &str, who: Who, files: &[(Change, &str)]) -> NewsCommit {
    NewsCommit {
        id: id.into(),
        time,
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
    day.groups.iter().map(|(group, list)| (*group, list.iter().map(|news| news.file.as_str()).collect())).collect()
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
            (Group::Changed, vec!["card/b.toml"]),
            (Group::Archived, vec!["card/d.toml"]),
            (Group::Restored, vec!["card/c.toml"]),
        ]
    );
    assert_eq!(days[0].also, Also { art: 1, lore: 1 });
    assert_eq!(days[0].groups[0].1[0].who, [Who::Agent]);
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
    let alpha = &days[0].groups[0].1[0];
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
    let (group, list) = &days[0].groups[0];
    assert_eq!((*group, list.len()), (Group::Changed, 1));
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
    assert_eq!(days[0].groups[0].1[0].edits, 2);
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
    let changed = &days[0].groups[0];
    assert_eq!(changed.0, Group::Changed);
    let lines: Vec<(&str, Option<&str>, usize)> =
        changed.1.iter().map(|n| (n.file.as_str(), n.renamed_from.as_deref(), n.edits)).collect();
    assert_eq!(lines, [("card/c.toml", Some("card/b.toml"), 2), ("card/z.toml", Some("card/a.toml"), 1)]);
    assert_eq!(days[0].groups.len(), 1, "no Added or Archived for a rename");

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
        days(&commits, offset).iter().map(|day| (day.day - TUE / DAY, day.groups[0].1[0].edits)).collect()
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
    history.commit_by("Agent: created card/a.toml, card/b.toml", crate::history::Author::Agent).unwrap();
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
    assert_eq!(files[3].1, Who::Agent);
    assert_eq!(files[2].1, Who::You);
    assert!(load(&history, card_now() + DAY).unwrap().is_empty(), "nothing since tomorrow");
    assert!(has_older(&history, card_now() + DAY));
    assert!(!has_older(&history, card_now() - DAY), "nothing before yesterday");

    // The edit to a, read from the versions before and after it.
    let edit = &commits[2];
    let news = CardNews {
        file: "card/a.toml".into(),
        renamed_from: None,
        edits: 1,
        who: vec![Who::You],
        last: edit.time,
        first_id: edit.id.clone(),
        last_id: edit.id.clone(),
        fields: Vec::new(),
    };
    let mut days = vec![Day { day: 0, groups: vec![(Group::Changed, vec![news])], also: Also::default() }];
    fill_fields(&history, &mut days);
    assert_eq!(days[0].groups[0].1[0].fields, ["rules"]);
}

fn card_now() -> i64 {
    crate::archive::now()
}
