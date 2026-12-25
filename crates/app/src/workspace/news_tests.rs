//! Set News in a headless workspace: its row with the other overviews, and
//! its tab listing a small history's days and groups.

use std::path::Path;
use std::sync::Arc;

use card::news::Group;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext};

use super::{TabItem, Workspace};
use crate::agent::AgentBackend;

/// The workspace on `root` in a new window, without the file watcher.
fn open_on<'a>(root: &Path, cx: &'a mut TestAppContext) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
    });
    let root = root.to_path_buf();
    let mut workspace = None;
    let window = cx.add_window(|window, cx| {
        let backend: Arc<dyn AgentBackend> = Arc::new(crate::agent::stub::StubBackend);
        let view = cx.new(|cx| {
            let mut this = Workspace::new(root, backend, window, cx);
            this._watcher = None;
            this._watch_task = None;
            this
        });
        workspace = Some(view.clone());
        gpui_kit::base::Root::new(view, window, cx)
    });
    let cx = VisualTestContext::from_window(window.into(), cx).into_mut();
    cx.run_until_parked();
    (workspace.unwrap(), cx)
}

/// Commits everything in the set's own history as you, `days_ago` days
/// back.
fn commit_back(root: &Path, message: &str, days_ago: i64) {
    let date = format!("@{} +0000", card::archive::now() - days_ago * 86_400);
    let git = |args: &[&str]| {
        let output = std::process::Command::new("git")
            .env("GIT_DIR", root.join(".mtg/history.git"))
            .env("GIT_WORK_TREE", root)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_DATE", &date)
            .env("GIT_COMMITTER_DATE", &date)
            .current_dir(root)
            .args(["-c", &format!("user.name={}", card::history::DEFAULT_NAME), "-c", "user.email=h@x.invalid"])
            .args(["-c", "commit.gpgSign=false"])
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    };
    git(&["add", "-A"]);
    git(&["commit", "-q", "-m", message]);
}

#[gpui_kit::test]
fn news_is_a_row_with_the_overviews_and_lists_the_days(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("set.toml"), "name = \"Test\"\ncode = \"TST\"\n").unwrap();
    std::fs::create_dir(root.join("card")).unwrap();
    std::fs::write(root.join("card/alpha.toml"), "name = \"Alpha\"\nrules_text = \"Flying\"\n").unwrap();
    std::fs::write(root.join("card/beta.toml"), "name = \"Beta\"\n").unwrap();
    card::history::History::open(root).unwrap();
    commit_back(root, "Set up", 2);

    let (workspace, cx) = open_on(root, cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    // With the overviews, by name: after Mana cost overview and Play Mode, before Set overview.
    let rows: Vec<_> = workspace.read_with(cx, |this, _| this.entries.iter().map(|e| e.path.clone()).collect());
    let mana = rows.iter().position(|path| *path == root.join(".mtg/mana-costs")).expect("Mana cost overview's row");
    assert_eq!(rows[mana + 1], root.join(crate::draft_view::TAB_FILE));
    let at = mana + 1;
    assert_eq!(rows[at + 1], root.join(".mtg/news"));
    assert_eq!(rows[at + 2], root.join(".set-overview"));

    // Today: Alpha edited, Beta archived.
    std::fs::write(root.join("card/alpha.toml"), "name = \"Alpha\"\nrules_text = \"Trample\"\n").unwrap();
    workspace.update(cx, |this, _| this.commit_history_now(Some("Edit card/alpha.toml")));
    std::fs::remove_file(root.join("card/beta.toml")).unwrap();
    workspace.update(cx, |this, _| this.commit_history_now(Some("Archive card/beta.toml")));

    workspace.update_in(cx, |this, window, cx| this.open_path(rows[at + 1].clone(), window, cx));
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    let view = workspace
        .read_with(cx, |this, _| {
            this.all_items().find_map(|tab| match tab {
                TabItem::News(view) => Some(view.clone()),
                _ => None,
            })
        })
        .expect("the Set News tab");
    type Line = (Group, Vec<String>, Vec<String>);
    let days: Vec<(i64, Vec<Line>)> = view.read_with(cx, |view, _| {
        let today = view.days().first().map_or(0, |day| day.day);
        view.days()
            .iter()
            .map(|day| {
                let groups = day
                    .by_group()
                    .iter()
                    .map(|(group, list)| {
                        let files = list.iter().map(|news| news.file.clone()).collect();
                        let fields = list.iter().flat_map(|news| news.fields.clone()).collect();
                        (*group, files, fields)
                    })
                    .collect();
                (today - day.day, groups)
            })
            .collect()
    });
    let s = |items: &[&str]| items.iter().map(|item| item.to_string()).collect::<Vec<_>>();
    assert_eq!(
        days,
        [
            (
                0,
                vec![
                    (Group::Changed, s(&["card/alpha.toml"]), s(&["rules_text"])),
                    (Group::Archived, s(&["card/beta.toml"]), s(&[])),
                ]
            ),
            (2, vec![(Group::Added, s(&["card/alpha.toml", "card/beta.toml"]), s(&[]))]),
        ]
    );
    assert!(!root.join(".mtg/news").exists(), "no file");

    // A commit reloads it.
    std::fs::write(root.join("card/gamma.toml"), "name = \"Gamma\"\n").unwrap();
    workspace.update(cx, |this, cx| {
        this.commit_history_now(Some("Agent: created card/gamma.toml"));
        this.load_timeline(cx);
    });
    cx.run_until_parked();
    let added = view.read_with(cx, |view, _| view.days()[0].by_group()[0].clone());
    assert_eq!((added.0, added.1[0].file.as_str()), (Group::Added, "card/gamma.toml"));
}

#[gpui_kit::test]
fn news_lists_ten_days_collapses_long_groups_and_loads_more(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("set.toml"), "name = \"Test\"\ncode = \"TST\"\n").unwrap();
    std::fs::create_dir(root.join("card")).unwrap();
    let card = |n: usize, rules: &str| {
        std::fs::write(root.join(format!("card/c{n:02}.toml")), format!("name = \"C{n}\"\nrules_text = \"{rules}\"\n"))
            .unwrap();
    };
    (0..12).for_each(|n| card(n, "Flying"));
    card::history::History::open(root).unwrap();
    commit_back(root, "Set up", 15);
    // A day whose commit changed no card.
    std::fs::write(root.join("set.toml"), "name = \"Test 2\"\ncode = \"TST\"\n").unwrap();
    commit_back(root, "Edit set.toml", 3);
    (0..12).for_each(|n| card(n, "Trample"));
    // And an art style, the same day: under a heading of its own.
    std::fs::create_dir(root.join("art styles")).unwrap();
    std::fs::write(root.join("art styles/ink.toml"), "name = \"Ink\"\nprompt = \"Ink.\"\n").unwrap();
    commit_back(root, "Edit the cards", 1);

    let (workspace, cx) = open_on(root, cx);
    workspace.update_in(cx, |this, window, cx| this.open_news(window, cx));
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    let view = workspace
        .read_with(cx, |this, _| {
            this.all_items().find_map(|tab| match tab {
                TabItem::News(view) => Some(view.clone()),
                _ => None,
            })
        })
        .expect("the Set News tab");
    let today = card::news::local_day(card::archive::now(), &crate::news_view::local_offset);
    let listed = |cx: &mut VisualTestContext| -> Vec<(i64, usize)> {
        view.read_with(cx, |view, _| view.days().iter().map(|day| (today - day.day, day.items().count())).collect())
    };
    // The last 10 days: the set-up 15 days ago isn't listed yet.
    assert_eq!(view.read_with(cx, |view, _| view.span), 10);
    assert_eq!(
        crate::news_view::subtitle(10, false),
        "Cards, lore, keywords, art styles, print runs and the template, day by day: the last 10 days"
    );
    assert_eq!(listed(cx), [(1, 13), (3, 0)]);
    let day = view.read_with(cx, |view, _| view.days()[0].day);
    // Each kind under its heading, with its own groups.
    let kinds = view.read_with(cx, |view, _| {
        view.days()[0].kinds.iter().map(|k| (k.kind.section_label(), k.len())).collect::<Vec<_>>()
    });
    assert_eq!(kinds, [("Cards", 12), ("Art styles", 1)]);

    // 12 cards changed: 5 show until expanded, then all, then 5 again;
    // the art style shows whatever the cards do.
    use card::news::ItemKind::{ArtStyle, Card};
    let shown = |cx: &mut VisualTestContext, day, kind, len| {
        view.read_with(cx, |view, _| view.shown(day, kind, Group::Changed, len))
    };
    assert_eq!((shown(cx, day, Card, 12), shown(cx, day, ArtStyle, 1)), (5, 1));
    view.update(cx, |view, cx| view.toggle(day, Card, Group::Changed, cx));
    cx.update(|window, cx| window.render_frame(cx));
    assert_eq!(shown(cx, day, Card, 12), 12);
    assert_eq!(shown(cx, day - 1, Card, 12), 5, "per day");
    assert_eq!(shown(cx, day, ArtStyle, 12), 5, "per kind");
    view.update(cx, |view, cx| view.toggle(day, Card, Group::Changed, cx));
    assert_eq!(shown(cx, day, Card, 12), 5);

    // "Show 10 more days" reaches the set-up.
    view.update(cx, |view, cx| view.show_more(cx));
    cx.run_until_parked();
    assert_eq!(view.read_with(cx, |view, _| view.span), 20);
    assert_eq!(listed(cx), [(1, 13), (3, 0), (15, 12)]);
}

#[gpui_kit::test]
fn news_lists_lore_keywords_runs_and_the_template_and_opens_them(cx: &mut TestAppContext) {
    use card::news::ItemKind;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let write = |file: &str, text: &str| {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("set.toml", "name = \"Test\"\ncode = \"TST\"\n");
    write("card/alpha.toml", "name = \"Alpha\"\n");
    write("lore/world.md", "# The World\n\nOne.\n");
    write("lore/a.md", "# The Keep\n\nA keep long enough to be found as a rename.\n");
    write("lore/old.md", "# Old Tales\n");
    write("keywords/pack.toml", "name = \"Pack\"\nreminder = \"Old.\"\n");
    write("print runs/default.toml", "name = \"Default\"\nseed = 1\n");
    card::history::History::open(root).unwrap();
    commit_back(root, "Set up", 3);
    // A day with only a lore edit.
    write("lore/world.md", "# The World\n\nOne.\nTwo.\n");
    commit_back(root, "Edit lore/world.md", 2);

    let (workspace, cx) = open_on(root, cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    let commit = |workspace: &Entity<Workspace>, cx: &mut VisualTestContext, message: &str| {
        workspace.update(cx, |this, _| this.commit_history_now(Some(message)));
    };
    // Today: a creature type added, a page renamed and one archived, a
    // keyword edited and one added, the run edited, the template copied in.
    write("lore/creature types/dragon.md", "# Dragons\n\nCreature type: Dragon\n");
    commit(&workspace, cx, "Agent: wrote lore/creature types/dragon.md");
    std::fs::rename(root.join("lore/a.md"), root.join("lore/b.md")).unwrap();
    commit(&workspace, cx, "Rename lore/a.md");
    std::fs::remove_file(root.join("lore/old.md")).unwrap();
    commit(&workspace, cx, "Archive lore/old.md");
    write("keywords/pack.toml", "name = \"Pack\"\nreminder = \"New.\"\n");
    write("keywords/ward.toml", "name = \"Ward\"\n");
    commit(&workspace, cx, "Edit 2 files");
    write("print runs/default.toml", "name = \"Default\"\nseed = 2\n");
    commit(&workspace, cx, "Edit print runs/default.toml");
    write("template/template.toml", "name = \"Mine\"\n");
    write("template/frame.png", "png");
    commit(&workspace, cx, "Copy Default Card Template into Set");

    workspace.update_in(cx, |this, window, cx| this.open_news(window, cx));
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    let view = workspace
        .read_with(cx, |this, _| {
            this.all_items().find_map(|tab| match tab {
                TabItem::News(view) => Some(view.clone()),
                _ => None,
            })
        })
        .expect("the Set News tab");
    type Line = (Group, ItemKind, String, Option<String>, Vec<String>);
    let days: Vec<Vec<Line>> = view.read_with(cx, |view, _| {
        view.days()
            .iter()
            .map(|day| {
                day.items()
                    .map(|(group, n)| (group, n.kind, n.file.clone(), n.title.clone(), n.fields.clone()))
                    .collect()
            })
            .collect()
    });
    let line = |group, kind, file: &str, title: Option<&str>, fields: &[&str]| -> Line {
        (group, kind, file.into(), title.map(String::from), fields.iter().map(|f| f.to_string()).collect())
    };
    use ItemKind::*;
    // By kind (creature types with the lore), each kind's groups in order.
    assert_eq!(
        days[0],
        [
            line(Group::Added, CreatureType, "lore/creature types/dragon.md", Some("Dragons"), &[]),
            line(Group::Changed, Lore, "lore/b.md", Some("The Keep"), &[]),
            line(Group::Archived, Lore, "lore/old.md", Some("Old Tales"), &[]),
            line(Group::Added, Keyword, "keywords/ward.toml", Some("Ward"), &[]),
            line(Group::Changed, Keyword, "keywords/pack.toml", Some("Pack"), &["reminder"]),
            line(Group::Changed, PrintRun, "print runs/default.toml", Some("Default"), &["seed"]),
            line(Group::Added, Template, card::news::TEMPLATE_FILE, None, &["frame.png, template.toml added"]),
        ]
    );
    assert_eq!(days[1], [line(Group::Changed, Lore, "lore/world.md", Some("The World"), &["+1 \u{2212}0 lines"])]);
    assert_eq!(days.len(), 3, "today, the lore edit and the set-up");
    let renamed = view.read_with(cx, |view, _| view.days()[0].kinds[0].groups[1].1[0].clone());
    assert_eq!(renamed.renamed_from.as_deref(), Some("lore/a.md"));

    // Clicking a page opens it on its History, the template its main file.
    let tab_paths = |cx: &mut VisualTestContext| -> Vec<std::path::PathBuf> {
        workspace.read_with(cx, |this, cx| {
            this.all_items()
                .filter_map(|tab| match tab {
                    TabItem::Card(tab) => Some(tab.read(cx).path().to_path_buf()),
                    _ => None,
                })
                .collect()
        })
    };
    let world = view.read_with(cx, |view, _| view.days()[1].kinds[0].groups[0].1[0].clone());
    view.update(cx, |view, cx| view.open(Group::Changed, &world, cx));
    cx.run_until_parked();
    assert_eq!(tab_paths(cx), [root.join("lore/world.md")]);
    let template = view.read_with(cx, |view, _| view.days()[0].kinds[3].groups[0].1[0].clone());
    view.update(cx, |view, cx| view.open(Group::Added, &template, cx));
    cx.run_until_parked();
    assert_eq!(tab_paths(cx), [root.join("lore/world.md"), root.join("template/template.toml")]);
}

#[gpui_kit::test]
fn news_lists_an_art_style_edit_and_opens_it_on_its_history(cx: &mut TestAppContext) {
    use card::news::ItemKind;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let write = |file: &str, text: &str| {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("set.toml", "name = \"Test\"\ncode = \"TST\"\n");
    write("art styles/ink.toml", "name = \"Ink Wash\"\nprompt = \"Ink.\"\n");
    card::history::History::open(root).unwrap();
    commit_back(root, "Set up", 3);

    let (workspace, cx) = open_on(root, cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    write("art styles/ink.toml", "name = \"Ink Wash\"\nprompt = \"Sumi ink.\"\nmood = \"Still.\"\n");
    workspace.update(cx, |this, _| this.commit_history_now(Some("Edit art styles/ink.toml")));

    workspace.update_in(cx, |this, window, cx| this.open_news(window, cx));
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    let view = workspace
        .read_with(cx, |this, _| {
            this.all_items().find_map(|tab| match tab {
                TabItem::News(view) => Some(view.clone()),
                _ => None,
            })
        })
        .expect("the Set News tab");
    let style = view.read_with(cx, |view, _| view.days()[0].kinds[0].groups[0].clone());
    assert_eq!(style.0, Group::Changed);
    let style = style.1[0].clone();
    assert_eq!(
        (style.kind, style.file.as_str(), style.title.as_deref(), style.fields.clone()),
        (ItemKind::ArtStyle, "art styles/ink.toml", Some("Ink Wash"), vec!["prompt".to_string(), "mood".to_string()])
    );

    // Clicking it opens the style on its History at the day's last version.
    view.update(cx, |view, cx| view.open(Group::Changed, &style, cx));
    cx.run_until_parked();
    let path = root.join("art styles/ink.toml");
    let tab = workspace.read_with(cx, |this, cx| this.card_tab_for(&path, cx)).expect("the style's tab");
    tab.read_with(cx, |tab, _| {
        assert_eq!(tab.view(), crate::card_tab::CardView::History);
        assert_eq!(tab.selected_version(), Some(style.last_id.as_str()));
    });
}

#[gpui_kit::test]
fn a_line_whose_file_went_outside_the_app_says_so(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("set.toml"), "name = \"Test\"\ncode = \"TST\"\n").unwrap();
    std::fs::create_dir(root.join("card")).unwrap();
    std::fs::write(root.join("card/alpha.toml"), "name = \"Alpha\"\n").unwrap();
    std::fs::write(root.join("card/beta.toml"), "name = \"Beta\"\n").unwrap();
    card::history::History::open(root).unwrap();
    commit_back(root, "Set up", 1);

    let (workspace, cx) = open_on(root, cx);
    let root = workspace.read_with(cx, |this, cx| this.root(cx));
    workspace.update_in(cx, |this, window, cx| this.open_path(root.join(".mtg/news"), window, cx));
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
    let view = workspace
        .read_with(cx, |this, _| {
            this.all_items().find_map(|tab| match tab {
                TabItem::News(view) => Some(view.clone()),
                _ => None,
            })
        })
        .expect("the Set News tab");
    let lines = |cx: &mut VisualTestContext| {
        let mut lines = view.read_with(cx, |view, cx| view.line_names(cx));
        lines.sort();
        lines
    };
    let line = |file: &str, name: &str, there: bool| (file.to_string(), (name.to_string(), there));
    assert_eq!(lines(cx), [line("card/alpha.toml", "Alpha", true), line("card/beta.toml", "Beta", true)]);

    // Beta deleted outside the app, nothing committed yet: its line says
    // it isn't in the set now; Alpha renamed shows its new name.
    std::fs::remove_file(root.join("card/beta.toml")).unwrap();
    std::fs::write(root.join("card/alpha.toml"), "name = \"Alpha Prime\"\n").unwrap();
    let changed = std::collections::HashSet::from([root.join("card/beta.toml"), root.join("card/alpha.toml")]);
    workspace.update_in(cx, |this, window, cx| this.files_changed(changed, window, cx));
    cx.run_until_parked();
    let now = lines(cx);
    assert_eq!(now[0], line("card/alpha.toml", "Alpha Prime", true));
    assert_eq!((now[1].0.as_str(), now[1].1.1), ("card/beta.toml", false));
    cx.update(|window, cx| window.render_frame(cx));
}
