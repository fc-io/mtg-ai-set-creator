//! The News page's model: the set's history ([`crate::history`]) as days,
//! newest first, each listing the cards added, changed, archived and
//! restored that day, every card once, with who changed it, how often and
//! when last. Read from `git log --name-status` alone ([`load`]), which
//! needs no old file contents, so it is cheap in a partial clone too; which
//! fields changed ([`fill_fields`]) reads two versions of a card and is
//! only for sets whose history is all local.

use std::collections::HashMap;

use crate::archive::Kind;
use crate::history::{AGENT_NAME, DEFAULT_NAME, History};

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
    Agent,
    /// Someone else in a shared set: `@login` for a GitHub account, else
    /// their git name.
    Person(String),
}

impl Who {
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

    pub fn label(&self) -> &str {
        match self {
            Who::You => "You",
            Who::Agent => "Agent",
            Who::Person(name) => name,
        }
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

/// A card's line in a day's group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardNews {
    /// The card's file at the end of the day, relative to the set.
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
    /// The fields that changed over the day, when [`fill_fields`] read
    /// them; empty otherwise.
    pub fields: Vec<String>,
}

/// The other files a day touched, for its "also" line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Also {
    pub art: usize,
    pub lore: usize,
}

/// One day of news.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Day {
    /// Days since 1970-01-01, local time.
    pub day: i64,
    /// The groups with cards, in [`Group::ALL`]'s order, each newest
    /// change first.
    pub groups: Vec<(Group, Vec<CardNews>)>,
    pub also: Also,
}

/// How many of a group's `len` cards a day shows: all of them when there
/// are at most [`COLLAPSE_OVER`] or the group is `expanded`, else the first
/// [`COLLAPSED`].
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

fn is_lore(rel: &str) -> bool {
    rel.starts_with("lore/") && rel.ends_with(".md")
}

fn is_restore(message: &str) -> bool {
    message.starts_with("Restore ") && message.contains("from the archive")
}

/// A commit's renames git didn't see (a partial clone looks only for exact
/// ones): one card file gone and one new in a commit that neither archives
/// nor restores is that card renamed.
fn pair_renames(commit: &mut NewsCommit) {
    if commit.message.starts_with("Archive ") || is_restore(&commit.message) {
        return;
    }
    let of = |change: fn(&Change) -> bool| {
        let found: Vec<usize> =
            (0..commit.files.len()).filter(|&ix| change(&commit.files[ix].0) && is_card(&commit.files[ix].1)).collect();
        found
    };
    let (gone, new) = (of(|c| *c == Change::Deleted), of(|c| *c == Change::Added));
    if let ([gone], [new]) = (gone.as_slice(), new.as_slice()) {
        let from = commit.files[*gone].1.clone();
        commit.files[*new].0 = Change::Renamed { from };
        commit.files.remove(*gone);
    }
}

/// The card's news so far today, while [`days`] reads a day oldest first.
struct Pending {
    news: CardNews,
    group: Group,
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
    let mut cards: HashMap<String, Pending> = HashMap::new();
    let (mut art, mut lore) = (std::collections::HashSet::new(), std::collections::HashSet::new());
    for commit in commits.iter() {
        let mut commit = (*commit).clone();
        pair_renames(&mut commit);
        for (change, file) in &commit.files {
            if Kind::of(file) == Kind::Art && *change != Change::Deleted {
                art.insert(file.clone());
            } else if is_lore(file) {
                lore.insert(file.clone());
            }
            if !is_card(file) {
                continue;
            }
            let mut pending = match change {
                Change::Renamed { from } => cards.remove(from).map(|mut pending| {
                    pending.news.renamed_from.get_or_insert_with(|| from.clone());
                    pending
                }),
                _ => cards.remove(file),
            }
            .unwrap_or_else(|| Pending {
                news: CardNews {
                    file: file.clone(),
                    renamed_from: match change {
                        Change::Renamed { from } => Some(from.clone()),
                        _ => None,
                    },
                    edits: 0,
                    who: Vec::new(),
                    last: commit.time,
                    first_id: commit.id.clone(),
                    last_id: commit.id.clone(),
                    fields: Vec::new(),
                },
                group: Group::Changed,
            });
            // A card's last coming or going that day is its group; edits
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
            let news = &mut pending.news;
            news.file = file.clone();
            news.edits += 1;
            news.last = commit.time;
            news.last_id = commit.id.clone();
            if !news.who.contains(&commit.who) {
                news.who.push(commit.who.clone());
            }
            cards.insert(file.clone(), pending);
        }
    }
    let mut groups: Vec<(Group, Vec<CardNews>)> = Vec::new();
    for group in Group::ALL {
        let mut list: Vec<CardNews> =
            cards.values().filter(|pending| pending.group == group).map(|pending| pending.news.clone()).collect();
        list.sort_by(|a, b| b.last.cmp(&a.last).then_with(|| a.file.cmp(&b.file)));
        // A renamed card added that day is just added under its new name.
        if group != Group::Changed {
            list.iter_mut().for_each(|news| news.renamed_from = None);
        }
        if !list.is_empty() {
            groups.push((group, list));
        }
    }
    Day { day, groups, also: Also { art: art.len(), lore: lore.len() } }
}

/// The commits since `since` (Unix seconds), newest first, with the files
/// each changed: `git log --name-status`, which reads no file contents.
/// Renames are git's, exact ones only in a partial clone (finding others
/// would download old versions); [`days`] pairs the rest.
pub fn load(history: &History, since: i64) -> anyhow::Result<Vec<NewsCommit>> {
    let me = if history.is_shared() {
        history.git(&["config", "user.email"]).ok().map(|email| email.trim().to_string())
    } else {
        None
    };
    // git reads `@0` as no date at all.
    let since = format!("--since=@{}", since.max(1));
    let limit = format!("-n{MAX_COMMITS}");
    let renames = if history.is_partial() { "-M100%" } else { "-M" };
    let format = "--format=%x1e%H%x1f%at%x1f%an%x1f%ae%x1f%s%x1f";
    let out = history.log_output(&["log", &since, &limit, format, "--name-status", renames, "-z"])?;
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
            let mut parts = chunk.splitn(6, '\u{1f}');
            let id = parts.next()?.trim().to_string();
            let time = parts.next()?.parse().ok()?;
            let (name, email) = (parts.next()?, parts.next()?);
            let message = parts.next()?.to_string();
            let mut fields = parts.next().unwrap_or_default().split('\0').map(str::trim).filter(|f| !f.is_empty());
            let mut files = Vec::new();
            while let Some(status) = fields.next() {
                let change = match status.chars().next() {
                    Some('A') => Change::Added,
                    Some('D') => Change::Deleted,
                    Some('R') => {
                        let Some(from) = fields.next() else { break };
                        Change::Renamed { from: from.to_string() }
                    }
                    Some('C') => {
                        fields.next();
                        Change::Added
                    }
                    _ => Change::Modified,
                };
                let Some(path) = fields.next() else { break };
                files.push((change, path.to_string()));
            }
            Some(NewsCommit { id, time, message, who: Who::of(name, email, me), files })
        })
        .collect()
}

/// Fills in which fields the Changed cards' edits changed over each day,
/// reading the card before the day's first commit and after its last: at
/// most [`MAX_FIELD_DIFFS`] cards, newest first, and nothing in a partial
/// clone, whose old versions aren't local.
pub fn fill_fields(history: &History, days: &mut [Day]) {
    if history.is_partial() {
        return;
    }
    let changed = days
        .iter_mut()
        .flat_map(|day| day.groups.iter_mut())
        .filter(|(group, _)| *group == Group::Changed)
        .flat_map(|(_, list)| list.iter_mut())
        .filter(|news| news.renamed_from.is_none());
    for news in changed.take(MAX_FIELD_DIFFS) {
        let read = |id: &str| {
            let bytes = history.file_at(id, &news.file).ok().flatten()?;
            String::from_utf8(bytes).ok()?.parse::<toml::Table>().ok()
        };
        let (Some(before), Some(after)) = (read(&format!("{}^", news.first_id)), read(&news.last_id)) else {
            continue;
        };
        news.fields = changed_fields(&before, &after);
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
