//! The News page's model: the set's history ([`crate::history`]) as days,
//! newest first, each listing by kind ([`KindNews`]: cards, lore pages,
//! keywords, art styles, print runs, boosters, the card template) what was
//! added, changed, archived and restored that day, each once, with who
//! changed it, how often and when last. Each kind has its own groups, so
//! many card changes never hide an art style's. Read from `git log --name-status` alone ([`load`]), which
//! needs no old file contents, so it is cheap in a partial clone too; which
//! fields changed ([`fill_fields`]) reads two versions of a card and is
//! only for sets whose history is all local.

use std::collections::HashMap;

use crate::archive::Kind;
use crate::attribution::{AgentMark, TRAILERS_FORMAT};
use crate::history::{AGENT_NAME, DEFAULT_NAME, History, in_set};

/// How many days the page lists at first, and how many more each "Show 10
/// more days" adds.
pub const DAYS: i64 = 10;
/// A day's group with more cards than this shows only the first
/// [`COLLAPSED`] until it is expanded.
pub const COLLAPSE_OVER: usize = 10;
pub const COLLAPSED: usize = 5;
/// The most commits [`load`] lists, however many days.
const MAX_COMMITS: usize = 20_000;
/// The most cards [`fill_fields`] reads versions of in one go.
pub const MAX_FIELD_DIFFS: usize = 100;
const SECONDS_PER_DAY: i64 = 86_400;

/// Who made a commit.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Who {
    You,
    /// An agent change from before they recorded who asked and which AI.
    Agent,
    /// Someone else in a shared set: `@login` for a GitHub account, else
    /// their git name.
    Person(String),
    /// An agent change `by` asked for (you or someone else), with the AI
    /// that made it ([`crate::attribution`]).
    ViaAgent {
        by: Box<Who>,
        mark: AgentMark,
    },
}

impl Who {
    /// [`Self::of`], an agent change when the commit's `trailers`
    /// ([`TRAILERS_FORMAT`]) say so. The person is the commit's author;
    /// one by the app's own name in a shared set (made before it was
    /// shared) is the GitHub account its `Requested-by` names, if any.
    pub fn of_commit(name: &str, email: &str, me: Option<&str>, trailers: &str) -> Who {
        let Some(mark) = AgentMark::parse(trailers) else { return Who::of(name, email, me) };
        let mut by = Who::of(name, email, me);
        if name == DEFAULT_NAME
            && me.is_some()
            && let Some((asked, address)) = mark.requested_by.rsplit_once('<')
        {
            let address = address.trim_end_matches('>');
            if github_login(address).is_some() {
                by = Who::of(asked.trim(), address, me);
            }
        }
        if by == Who::Agent {
            by = Who::You;
        }
        Who::ViaAgent { by: Box::new(by), mark }
    }

    /// The commit's author from git's name and email, `me` being the set's
    /// own `user.email` (a shared set's GitHub account), if any.
    pub fn of(name: &str, email: &str, me: Option<&str>) -> Who {
        if name == AGENT_NAME {
            Who::Agent
        } else if name == DEFAULT_NAME || me.is_some_and(|me| me.eq_ignore_ascii_case(email)) {
            Who::You
        } else if let Some(login) = github_login(email) {
            Who::Person(format!("@{login}"))
        } else {
            Who::Person(name.to_string())
        }
    }

    /// "You", "Agent", "@anna-b", "You via Agent (Codex gpt-5.2-codex · high)".
    pub fn label(&self) -> String {
        match self {
            Who::You => "You".into(),
            Who::Agent => "Agent".into(),
            Who::Person(name) => name.clone(),
            Who::ViaAgent { by, mark } => format!("{} via Agent ({})", by.label(), mark.ai()),
        }
    }

    /// An agent change's tooltip: who asked, the AI with its reasoning,
    /// what was asked ([`AgentMark::detail`]); `None` for others.
    pub fn detail(&self) -> Option<String> {
        match self {
            Who::ViaAgent { mark, .. } => Some(mark.detail()),
            _ => None,
        }
    }

    /// Whether the agent made it, old or new.
    pub fn is_agent(&self) -> bool {
        matches!(self, Who::Agent | Who::ViaAgent { .. })
    }
}

/// `1234+anna-b@users.noreply.github.com` → `anna-b`.
fn github_login(email: &str) -> Option<&str> {
    let local = email.strip_suffix("@users.noreply.github.com")?;
    let login = local.split_once('+').map_or(local, |(_, login)| login);
    (!login.is_empty()).then_some(login)
}

/// What a commit did to a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Added,
    Modified,
    Deleted,
    /// Moved here from `from` (relative to the set).
    Renamed {
        from: String,
    },
}

/// A commit as the News page reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewsCommit {
    pub id: String,
    /// The author's time, Unix seconds.
    pub time: i64,
    /// The committer's time, Unix seconds: what `git log --since` goes by.
    pub committed: i64,
    pub message: String,
    pub who: Who,
    /// The files it changed, relative to the set.
    pub files: Vec<(Change, String)>,
}

/// The groups a day lists, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    Added,
    Changed,
    Archived,
    Restored,
}

impl Group {
    pub const ALL: [Group; 4] = [Group::Added, Group::Changed, Group::Archived, Group::Restored];

    pub fn label(self) -> &'static str {
        match self {
            Group::Added => "Added",
            Group::Changed => "Changed",
            Group::Archived => "Archived",
            Group::Restored => "Restored",
        }
    }
}

/// The folder of the set's card template (`Kind::Template`).
const TEMPLATE_DIR: &str = "template";
/// The template's main file, which its line opens.
pub const TEMPLATE_FILE: &str = "template/template.toml";

/// What a line in a day's group is about, in the order a group lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ItemKind {
    Card,
    Lore,
    /// A lore page in `lore/creature types/`.
    CreatureType,
    Keyword,
    /// A style file in `art styles/` (not its `references/` images, which
    /// the style's `references` field lists, nor the folder's README).
    ArtStyle,
    PrintRun,
    Booster,
    /// The set's `template/` folder: one line a day, whatever files changed.
    Template,
}

impl ItemKind {
    /// What the file at `rel` (relative to the set, with `/`) is a line
    /// about, if News lists it.
    pub fn of(rel: &str) -> Option<ItemKind> {
        use crate::art_styles::REFERENCES_DIR;
        use crate::folders::{ART_STYLES_DIR, CREATURE_TYPES_DIR, KEYWORDS_DIR, LORE_DIR};
        use crate::print_run::{BOOSTERS_DIR, RUNS_DIR};
        if rel.split('/').any(|part| part.starts_with('.')) {
            return None;
        }
        let under_dir = |rel: &str, dir: &str| rel.strip_prefix(dir).is_some_and(|rest| rest.starts_with('/'));
        let under = |dir: &str| rel.strip_prefix(dir).and_then(|rest| rest.strip_prefix('/'));
        let toml = |dir: &str| under(dir).is_some_and(|rest| rest.ends_with(".toml"));
        if is_card(rel) {
            Some(ItemKind::Card)
        } else if let Some(page) = under(LORE_DIR).filter(|page| page.ends_with(".md")) {
            let creature_type = page.strip_prefix(CREATURE_TYPES_DIR).is_some_and(|rest| rest.starts_with('/'));
            Some(if creature_type { ItemKind::CreatureType } else { ItemKind::Lore })
        } else if toml(KEYWORDS_DIR) {
            Some(ItemKind::Keyword)
        } else if toml(ART_STYLES_DIR) && !under(ART_STYLES_DIR).is_some_and(|rest| under_dir(rest, REFERENCES_DIR)) {
            Some(ItemKind::ArtStyle)
        } else if toml(RUNS_DIR) {
            Some(ItemKind::PrintRun)
        } else if toml(BOOSTERS_DIR) {
            Some(ItemKind::Booster)
        } else if under(TEMPLATE_DIR).is_some() {
            Some(ItemKind::Template)
        } else {
            None
        }
    }

    /// Its tag on the page.
    pub fn label(self) -> &'static str {
        match self {
            ItemKind::Card => "Card",
            ItemKind::Lore => "Lore",
            ItemKind::CreatureType => "Creature type",
            ItemKind::Keyword => "Keyword",
            ItemKind::ArtStyle => "Art style",
            ItemKind::PrintRun => "Print run",
            ItemKind::Booster => "Booster",
            ItemKind::Template => "Template",
        }
    }

    /// Kinds a file can be renamed between (a lore page moved into
    /// `creature types/` is the same page), and the kind a day lists it
    /// under ([`KindNews`]: creature types with the lore).
    pub fn family(self) -> ItemKind {
        match self {
            ItemKind::CreatureType => ItemKind::Lore,
            kind => kind,
        }
    }

    /// Its heading on a day ([`KindNews`]).
    pub fn section_label(self) -> &'static str {
        match self.family() {
            ItemKind::Card => "Cards",
            ItemKind::Lore | ItemKind::CreatureType => "Lore",
            ItemKind::Keyword => "Keywords",
            ItemKind::ArtStyle => "Art styles",
            ItemKind::PrintRun => "Print runs",
            ItemKind::Booster => "Boosters",
            ItemKind::Template => "Template",
        }
    }
}

/// A line in a day's group: a card, lore page, keyword, art style, print
/// run, booster or the card template.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewsItem {
    pub kind: ItemKind,
    /// The file at the end of the day, relative to the set (the template's
    /// [`TEMPLATE_FILE`]).
    pub file: String,
    /// Its file at the start of the day, when it was renamed since.
    pub renamed_from: Option<String>,
    /// The commits that changed it that day.
    pub edits: usize,
    /// Who changed it, each once, in the order they first did that day.
    pub who: Vec<Who>,
    /// The time of the day's last change.
    pub last: i64,
    /// The day's first and last commits on it, for [`fill_fields`].
    pub first_id: String,
    pub last_id: String,
    /// What changed over the day, when [`fill_fields`] read it (empty
    /// otherwise): a card's, keyword's, style's or run's fields, a lore page's
    /// "+12 −3 lines"; the template's files ("frame.png, m15.toml
    /// changed"), always.
    pub fields: Vec<String>,
    /// A lore page's title, a keyword's, style's, run's or booster's name, when
    /// [`fill_titles`] read it; cards are named by the app.
    pub title: Option<String>,
}

/// The other files a day touched, for its "also" line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Also {
    pub art: usize,
}

/// One kind's news on a day: its groups with lines, in [`Group::ALL`]'s
/// order, each newest change first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KindNews {
    /// The kind ([`ItemKind::family`]: lore takes the creature types).
    pub kind: ItemKind,
    pub groups: Vec<(Group, Vec<NewsItem>)>,
}

impl KindNews {
    /// How many lines it has.
    pub fn len(&self) -> usize {
        self.groups.iter().map(|(_, list)| list.len()).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// One day of news.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Day {
    /// Days since 1970-01-01, local time.
    pub day: i64,
    /// The kinds with lines, in [`ItemKind`]'s order (cards first).
    pub kinds: Vec<KindNews>,
    pub also: Also,
}

impl Day {
    /// Every line, in the page's order, with its group.
    pub fn items(&self) -> impl Iterator<Item = (Group, &NewsItem)> {
        self.kinds.iter().flat_map(|kind| kind.groups.iter()).flat_map(|(group, list)| list.iter().map(|n| (*group, n)))
    }

    fn items_mut(&mut self) -> impl Iterator<Item = (Group, &mut NewsItem)> {
        self.kinds
            .iter_mut()
            .flat_map(|kind| kind.groups.iter_mut())
            .flat_map(|(group, list)| list.iter_mut().map(|news| (*group, news)))
    }

    /// The lines by group alone, across kinds, in [`Group::ALL`]'s order
    /// and kinds' order within each.
    pub fn by_group(&self) -> Vec<(Group, Vec<NewsItem>)> {
        Group::ALL
            .into_iter()
            .map(|group| (group, self.items().filter(|(g, _)| *g == group).map(|(_, n)| n.clone()).collect::<Vec<_>>()))
            .filter(|(_, list)| !list.is_empty())
            .collect()
    }
}

/// How many of a kind's group's `len` lines a day shows: all of them when
/// there are at most [`COLLAPSE_OVER`] or the group is `expanded`, else the
/// first [`COLLAPSED`].
pub fn shown(len: usize, expanded: bool) -> usize {
    if expanded || len <= COLLAPSE_OVER { len } else { COLLAPSED }
}

/// The local day `time` falls on, `offset` giving the local offset from
/// UTC in seconds at a time.
pub fn local_day(time: i64, offset: &impl Fn(i64) -> i64) -> i64 {
    (time + offset(time)).div_euclid(SECONDS_PER_DAY)
}

/// "14:05", local time.
pub fn clock(time: i64, offset: &impl Fn(i64) -> i64) -> String {
    let seconds = (time + offset(time)).rem_euclid(SECONDS_PER_DAY);
    format!("{:02}:{:02}", seconds / 3600, seconds % 3600 / 60)
}

/// A day's heading: "Today", "Yesterday", else "Mon 8 Dec", with the year
/// when it isn't `today`'s.
pub fn day_label(day: i64, today: i64) -> String {
    match today - day {
        0 => return "Today".into(),
        1 => return "Yesterday".into(),
        _ => {}
    }
    const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let (year, month, date) = civil(day);
    let weekday = WEEKDAYS[(day + 4).rem_euclid(7) as usize];
    let label = format!("{weekday} {date} {}", MONTHS[month as usize - 1]);
    if year == civil(today).0 { label } else { format!("{label} {year}") }
}

/// Days since 1970-01-01 → (year, month, day): Howard Hinnant's
/// `civil_from_days`.
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

fn is_card(rel: &str) -> bool {
    Kind::of(rel) == Kind::Card
}

fn is_restore(message: &str) -> bool {
    message.starts_with("Restore ") && message.contains("from the archive")
}

/// A commit's renames git didn't see (a partial clone looks only for exact
/// ones): one card file gone and one new in a commit that neither archives
/// nor restores is that card renamed; the same for lore pages, keywords,
/// art styles, runs and boosters.
fn pair_renames(commit: &mut NewsCommit) {
    if commit.message.starts_with("Archive ") || is_restore(&commit.message) {
        return;
    }
    let families =
        [ItemKind::Card, ItemKind::Lore, ItemKind::Keyword, ItemKind::ArtStyle, ItemKind::PrintRun, ItemKind::Booster];
    for family in families {
        let of = |change: fn(&Change) -> bool| {
            let found: Vec<usize> = (0..commit.files.len())
                .filter(|&ix| {
                    let (c, file) = &commit.files[ix];
                    change(c) && ItemKind::of(file).map(ItemKind::family) == Some(family)
                })
                .collect();
            found
        };
        let (gone, new) = (of(|c| *c == Change::Deleted), of(|c| *c == Change::Added));
        if let ([gone], [new]) = (gone.as_slice(), new.as_slice()) {
            let from = commit.files[*gone].1.clone();
            commit.files[*new].0 = Change::Renamed { from };
            commit.files.remove(*gone);
        }
    }
}

/// A line's news so far today, while [`days`] reads a day oldest first.
struct Pending {
    news: NewsItem,
    group: Group,
}

/// The template's files touched so far today: whether each was there
/// before the day and is after it.
#[derive(Default)]
struct TemplateFiles {
    files: std::collections::BTreeMap<String, (bool, bool)>,
}

impl TemplateFiles {
    fn touch(&mut self, change: &Change, file: &str) {
        if let Change::Renamed { from } = change {
            self.touch(&Change::Deleted, from);
            return self.touch(&Change::Added, file);
        }
        let entry = self.files.entry(file.to_string()).or_insert((*change != Change::Added, true));
        entry.1 = *change != Change::Deleted;
    }

    /// The day's group for the template and its files' summary: "frame.png,
    /// m15.toml changed", "back.png added", "old.png removed"; None if
    /// every file it touched was added and removed again.
    fn summary(&self) -> Option<(Group, Vec<String>)> {
        let names = |want: (bool, bool)| -> Vec<&str> {
            self.files
                .iter()
                .filter(|(_, net)| **net == want)
                .map(|(file, _)| file.strip_prefix(TEMPLATE_DIR).map_or(file.as_str(), |f| f.trim_start_matches('/')))
                .collect()
        };
        let (changed, added, removed) = (names((true, true)), names((false, true)), names((true, false)));
        let group = match (changed.is_empty(), added.is_empty(), removed.is_empty()) {
            (true, true, true) => return None,
            (true, false, true) => Group::Added,
            (true, true, false) => Group::Archived,
            _ => Group::Changed,
        };
        let line = |files: &[&str], verb: &str| match files.len() {
            0 => None,
            n if n > 4 => Some(format!("{} +{} {verb}", files[..3].join(", "), n - 3)),
            _ => Some(format!("{} {verb}", files.join(", "))),
        };
        let lines = [line(&changed, "changed"), line(&added, "added"), line(&removed, "removed")];
        Some((group, lines.into_iter().flatten().collect()))
    }
}

/// `commits` (newest first, as git lists them) as days, newest first.
pub fn days(commits: &[NewsCommit], offset: impl Fn(i64) -> i64) -> Vec<Day> {
    let mut by_day: Vec<(i64, Vec<&NewsCommit>)> = Vec::new();
    // Oldest first, so commits in the same second (times are whole
    // seconds) keep git's order when [`one_day`] sorts them by time.
    for commit in commits.iter().rev() {
        let day = local_day(commit.time, &offset);
        match by_day.iter_mut().find(|(d, _)| *d == day) {
            Some((_, list)) => list.push(commit),
            None => by_day.push((day, vec![commit])),
        }
    }
    by_day.sort_by_key(|(day, _)| std::cmp::Reverse(*day));
    by_day.into_iter().map(|(day, mut list)| one_day(day, &mut list)).collect()
}

/// A day's news from its `commits`, given oldest first.
fn one_day(day: i64, commits: &mut [&NewsCommit]) -> Day {
    // Stable: a tie stays in the order given.
    commits.sort_by_key(|commit| commit.time);
    let mut items: HashMap<String, Pending> = HashMap::new();
    let mut art = std::collections::HashSet::new();
    let (mut template, mut template_news) = (TemplateFiles::default(), None::<NewsItem>);
    for commit in commits.iter() {
        let mut commit = (*commit).clone();
        pair_renames(&mut commit);
        let mut touched_template = false;
        for (change, file) in &commit.files {
            if Kind::of(file) == Kind::Art && *change != Change::Deleted {
                art.insert(file.clone());
            }
            let Some(kind) = ItemKind::of(file) else { continue };
            if kind == ItemKind::Template {
                template.touch(change, file);
                touched_template = true;
                continue;
            }
            let mut pending = match change {
                Change::Renamed { from } => items.remove(from).map(|mut pending| {
                    pending.news.renamed_from.get_or_insert_with(|| from.clone());
                    pending
                }),
                _ => items.remove(file),
            }
            .unwrap_or_else(|| Pending {
                news: NewsItem {
                    renamed_from: match change {
                        Change::Renamed { from } => Some(from.clone()),
                        _ => None,
                    },
                    ..NewsItem::new(kind, file, &commit)
                },
                group: Group::Changed,
            });
            // A line's last coming or going that day is its group; edits
            // alone leave it Changed, or Added if it was added that day.
            match change {
                Change::Added if is_restore(&commit.message) => pending.group = Group::Restored,
                Change::Added => pending.group = Group::Added,
                Change::Deleted => pending.group = Group::Archived,
                Change::Modified | Change::Renamed { .. } => {
                    if pending.group == Group::Archived {
                        pending.group = Group::Changed;
                    }
                }
            }
            pending.news.kind = kind;
            pending.news.file = file.clone();
            pending.news.count(&commit);
            items.insert(file.clone(), pending);
        }
        if touched_template {
            template_news
                .get_or_insert_with(|| NewsItem::new(ItemKind::Template, TEMPLATE_FILE, &commit))
                .count(&commit);
        }
    }
    let mut pending: Vec<Pending> = items.into_values().collect();
    if let (Some(mut news), Some((group, files))) = (template_news, template.summary()) {
        news.fields = files;
        pending.push(Pending { news, group });
    }
    let mut kinds: Vec<KindNews> = Vec::new();
    for group in Group::ALL {
        let mut list: Vec<NewsItem> =
            pending.iter().filter(|pending| pending.group == group).map(|pending| pending.news.clone()).collect();
        list.sort_by(|a, b| a.kind.cmp(&b.kind).then(b.last.cmp(&a.last)).then_with(|| a.file.cmp(&b.file)));
        // A renamed line added that day is just added under its new name.
        if group != Group::Changed {
            list.iter_mut().for_each(|news| news.renamed_from = None);
        }
        // Each to its kind's own group.
        for news in list {
            let kind = news.kind.family();
            let at = match kinds.iter().position(|k| k.kind == kind) {
                Some(at) => at,
                None => {
                    kinds.push(KindNews { kind, groups: Vec::new() });
                    kinds.len() - 1
                }
            };
            match kinds[at].groups.last_mut().filter(|(g, _)| *g == group) {
                Some((_, lines)) => lines.push(news),
                None => kinds[at].groups.push((group, vec![news])),
            }
        }
    }
    kinds.sort_by_key(|kind| kind.kind);
    Day { day, kinds, also: Also { art: art.len() } }
}

impl NewsItem {
    /// A line first changed by `commit`, before [`Self::count`]s it.
    fn new(kind: ItemKind, file: &str, commit: &NewsCommit) -> NewsItem {
        NewsItem {
            kind,
            file: file.to_string(),
            renamed_from: None,
            edits: 0,
            who: Vec::new(),
            last: commit.time,
            first_id: commit.id.clone(),
            last_id: commit.id.clone(),
            fields: Vec::new(),
            title: None,
        }
    }

    /// Counts `commit`, the line's latest, as one of its edits.
    fn count(&mut self, commit: &NewsCommit) {
        self.edits += 1;
        self.last = commit.time;
        self.last_id = commit.id.clone();
        // Each once as the page says it: two requests to the same AI
        // are one "You via Agent (…)".
        let label = commit.who.label();
        if !self.who.iter().any(|who| who.label() == label) {
            self.who.push(commit.who.clone());
        }
    }
}

/// The commits of `commits` (as [`load`] gives them) that a [`load`]
/// since the later `since` gives: those before the first one committed
/// before it, since `git log --since` stops there.
pub fn since(commits: &[NewsCommit], since: i64) -> &[NewsCommit] {
    let since = since.max(1);
    let end = commits.iter().position(|commit| commit.committed < since).unwrap_or(commits.len());
    &commits[..end]
}

/// The commits since `since` (Unix seconds), newest first, with the files
/// each changed: `git log --name-status`, which reads no file contents.
/// Renames are git's, exact ones only in a partial clone (finding others
/// would download old versions); [`days`] pairs the rest.
pub fn load(history: &History, since: i64) -> anyhow::Result<Vec<NewsCommit>> {
    let me = history.me();
    // git reads `@0` as no date at all.
    let since = format!("--since=@{}", since.max(1));
    let limit = format!("-n{MAX_COMMITS}");
    let renames = if history.is_partial() { "-M100%" } else { "-M" };
    let format = format!("--format=%x1e%H%x1f%at%x1f%ct%x1f%an%x1f%ae%x1f{TRAILERS_FORMAT}%x1f%s%x1f");
    let out = history.log_output(&["log", &since, &limit, &format, "--name-status", renames, "-z"])?;
    Ok(parse(&out, me.as_deref()))
}

/// Whether the history has commits before `since` (Unix seconds): for
/// "Show 10 more days".
pub fn has_older(history: &History, since: i64) -> bool {
    let until = format!("--until=@{}", since.max(1));
    history.log_output(&["log", "-n1", "--format=%H", &until]).is_ok_and(|out| !out.trim().is_empty())
}

/// [`load`]'s `git log` output: each commit starts with `\x1e`, its fields
/// end in `\x1f`, then its files follow as `status\0path\0` (a rename's
/// `R<score>\0from\0to\0`).
fn parse(out: &str, me: Option<&str>) -> Vec<NewsCommit> {
    out.split('\u{1e}')
        .filter_map(|chunk| {
            let mut parts = chunk.splitn(8, '\u{1f}');
            let id = parts.next()?.trim().to_string();
            let time = parts.next()?.parse().ok()?;
            let committed = parts.next()?.parse().ok()?;
            let (name, email, trailers) = (parts.next()?, parts.next()?, parts.next()?);
            let message = parts.next()?.to_string();
            let mut fields = parts.next().unwrap_or_default().split('\0').map(str::trim).filter(|f| !f.is_empty());
            let mut files = Vec::new();
            while let Some(status) = fields.next() {
                let change = match status.chars().next() {
                    Some('A') => Change::Added,
                    Some('D') => Change::Deleted,
                    Some('R') => {
                        let Some(from) = fields.next() else { break };
                        // From outside the set: as if new.
                        if in_set(from) { Change::Renamed { from: from.to_string() } } else { Change::Added }
                    }
                    Some('C') => {
                        fields.next();
                        Change::Added
                    }
                    _ => Change::Modified,
                };
                let Some(path) = fields.next() else { break };
                // Never a path outside the set (`history::in_set`).
                if in_set(path) {
                    files.push((change, path.to_string()));
                }
            }
            Some(NewsCommit { id, time, committed, message, who: Who::of_commit(name, email, me, trailers), files })
        })
        .collect()
}

/// Fills in what changed over each day in the Changed lines (not the
/// template's, which [`days`] lists): a card's, keyword's, art style's,
/// run's or booster's fields, a lore page's lines added and removed, reading it
/// before the day's first commit and after its last: at most
/// [`MAX_FIELD_DIFFS`] lines, newest first, and nothing in a partial clone,
/// whose old versions aren't local.
pub fn fill_fields(history: &History, days: &mut [Day]) {
    if history.is_partial() {
        return;
    }
    let changed = days
        .iter_mut()
        .flat_map(|day| day.items_mut())
        .filter(|(group, _)| *group == Group::Changed)
        .map(|(_, news)| news)
        .filter(|news| news.renamed_from.is_none() && news.kind != ItemKind::Template);
    for news in changed.take(MAX_FIELD_DIFFS) {
        let read = |id: &str| String::from_utf8(history.file_at(id, &news.file).ok().flatten()?).ok();
        let (Some(before), Some(after)) = (read(&format!("{}^", news.first_id)), read(&news.last_id)) else {
            continue;
        };
        news.fields = match news.kind {
            ItemKind::Lore | ItemKind::CreatureType => {
                let (added, removed) = crate::diff::counts(&crate::diff::lines(&before, &after));
                vec![format!("+{added} \u{2212}{removed} lines")]
            }
            _ => match (before.parse::<toml::Table>(), after.parse::<toml::Table>()) {
                (Ok(before), Ok(after)) => changed_fields(&before, &after),
                _ => continue,
            },
        };
    }
}

/// Fills in the lore pages' titles (their `# ` line) and the keywords',
/// art styles', runs' and boosters' names, read from the set's files, else (for a file
/// gone since) from the history, unless it's a partial clone.
pub fn fill_titles(history: &History, days: &mut [Day]) {
    let root = history.root();
    let items = days.iter_mut().flat_map(|day| day.items_mut()).map(|(_, news)| news);
    for news in items.filter(|news| !matches!(news.kind, ItemKind::Card | ItemKind::Template)) {
        let at = |id: String| {
            let bytes = history.file_at(&id, &news.file).ok().flatten()?;
            String::from_utf8(bytes).ok()
        };
        let text = std::fs::read_to_string(root.join(&news.file)).ok().or_else(|| {
            (!history.is_partial())
                .then(|| at(news.last_id.clone()).or_else(|| at(format!("{}^", news.last_id))))
                .flatten()
        });
        let Some(text) = text else { continue };
        news.title = title(news.kind, &news.file, &text);
    }
}

/// A lore page's title, or the `name` in a keyword's, art style's, run's or
/// booster's file.
fn title(kind: ItemKind, file: &str, text: &str) -> Option<String> {
    match kind {
        ItemKind::Lore | ItemKind::CreatureType => {
            let id = file.strip_prefix("lore/").unwrap_or(file).trim_end_matches(".md").to_string();
            Some(crate::lore::Page::new(file.into(), id, text.to_string()).title)
        }
        _ => {
            let table = text.parse::<toml::Table>().ok()?;
            let name = table.get("name")?.as_str()?.trim();
            (!name.is_empty()).then(|| name.to_string())
        }
    }
}

/// The fields that differ between two versions of a card, in the order the
/// newer has them (then the removed ones): its top-level keys, and a
/// table's keys one level down (`lang.sv`).
pub fn changed_fields(before: &toml::Table, after: &toml::Table) -> Vec<String> {
    let mut fields = Vec::new();
    let keys = after.keys().chain(before.keys().filter(|key| !after.contains_key(*key)));
    for key in keys {
        match (before.get(key), after.get(key)) {
            (Some(a), Some(b)) if a == b => {}
            (Some(toml::Value::Table(a)), Some(toml::Value::Table(b))) => {
                let inner = b.keys().chain(a.keys().filter(|inner| !b.contains_key(*inner)));
                for inner in inner {
                    if a.get(inner) != b.get(inner) {
                        fields.push(format!("{key}.{inner}"));
                    }
                }
            }
            _ => fields.push(key.clone()),
        }
    }
    fields
}

#[cfg(test)]
#[path = "news_tests.rs"]
mod tests;
