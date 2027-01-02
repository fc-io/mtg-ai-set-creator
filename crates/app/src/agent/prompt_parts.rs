//! The request as a list of named parts with sizes and priorities
//! ([`Section`]), and the size budget that trims them ([`fit`]): when the
//! parts outgrow [`budget_chars`], the lowest priority goes first (a
//! smaller form of it when it has one, else a one-line note), never the
//! user's message, the thread or the cards the request is about.
//! `docs/agent.md`, "Choosing what goes in full", has the order and the
//! priorities; a context inspector can show [`Plan`] as it is.

use std::fmt::Write as _;

/// What a part is worth when the request is too big, highest first; the
/// budget trims from the bottom ([`Priority::Rest`]) up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Priority {
    /// (Above every part: the user's message and the thread, never
    /// trimmed, [`Plan::request_chars`].)
    /// The cards (and files) the request is about: the open card, the
    /// files referenced with @, the cards chosen for it in full, their
    /// earlier versions. Never trimmed.
    Relevant,
    /// set.toml, the card types, the keywords, the language, the facts.
    SetFacts,
    /// The goals and the biggest gaps.
    Goals,
    /// The lore pages marked `Agent: always`.
    LoreAlways,
    /// The lore pages the request is about, in full.
    LorePages,
    /// The card list: a line per card.
    SetMap,
    /// The list of lore pages.
    LoreDigest,
    /// Everything else: art styles, wording, print runs, other sets, the
    /// archive.
    Rest,
}

impl Priority {
    pub fn label(self) -> &'static str {
        match self {
            Priority::Relevant => "relevant cards",
            Priority::SetFacts => "set facts",
            Priority::Goals => "goals and gaps",
            Priority::LoreAlways => "lore always",
            Priority::LorePages => "lore pages",
            Priority::SetMap => "card list",
            Priority::LoreDigest => "lore digest",
            Priority::Rest => "the rest",
        }
    }

    /// Whether the budget may trim it.
    pub fn trimmable(self) -> bool {
        self > Priority::Relevant
    }
}

/// One part of the request context, as [`super::prompt::sections`] gives
/// them, in the prompt's order. A resumed session gets a section again
/// only when it changed ([`super::session::diff`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    /// Its name in a session's record of what it saw.
    pub key: &'static str,
    /// What it is, for the line that says it is unchanged.
    pub label: &'static str,
    pub text: String,
    /// What its hash is taken of when not `text`: the earlier versions
    /// without their times ("5 min ago"), which change by themselves.
    pub stable: Option<String>,
    /// Sent with every message, changed or not: the files referenced
    /// with @, the open card and its lints.
    pub always: bool,
    /// What it holds depends on the message (the styles it names, the
    /// archive, the cards it is about): empty, it says nothing about the
    /// copy the session has.
    pub per_message: bool,
    pub priority: Priority,
    /// Smaller forms of `text`, biggest first, for the budget to take
    /// before leaving the part out (the card list grouped by color and
    /// rarity, then names only).
    pub smaller: Vec<String>,
    /// What the budget did to it, when anything.
    pub trimmed: Option<Trimmed>,
    /// Left out on purpose for this request, and why: the setup of its
    /// kind ([`super::request_kind`], "translate") or a big job's round
    /// ("round"). A resumed session keeps its last copy of it, and isn't
    /// told it is gone ([`super::session::diff`]).
    pub skipped: Option<&'static str>,
    /// A resumed session got it as one line, "unchanged since your last
    /// message" ([`super::session::diff`]): what the context inspector
    /// shows.
    pub unchanged: bool,
}

/// What the budget did to a part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Trimmed {
    /// Its size before, in characters.
    pub from: usize,
    /// It went in a smaller form ([`Section::smaller`]), or was left out.
    pub left_out: bool,
}

impl Section {
    pub fn new(key: &'static str, label: &'static str, text: String) -> Self {
        Self {
            key,
            label,
            text,
            stable: None,
            always: false,
            per_message: false,
            priority: Priority::Rest,
            smaller: Vec::new(),
            trimmed: None,
            skipped: None,
            unchanged: false,
        }
    }

    /// Leaves it out of this request, for `why` ([`Section::skipped`]).
    pub fn skip(&mut self, why: &'static str) {
        if self.skipped.is_none() {
            self.skipped = Some(why);
        }
        self.text.clear();
        self.smaller.clear();
        self.stable = None;
    }

    pub fn always(self) -> Self {
        Self { always: true, ..self }
    }

    pub fn per_message(self) -> Self {
        Self { per_message: true, ..self }
    }

    pub fn priority(self, priority: Priority) -> Self {
        Self { priority, ..self }
    }

    pub fn smaller(self, smaller: Vec<String>) -> Self {
        Self { smaller, ..self }
    }

    /// Its size in characters.
    pub fn chars(&self) -> usize {
        self.text.chars().count()
    }

    /// A copy without its smaller forms, which only the budget reads.
    fn without_forms(&self) -> Section {
        Section {
            key: self.key,
            label: self.label,
            text: self.text.clone(),
            stable: self.stable.clone(),
            always: self.always,
            per_message: self.per_message,
            priority: self.priority,
            smaller: Vec::new(),
            trimmed: self.trimmed,
            skipped: self.skipped,
            unchanged: self.unchanged,
        }
    }
}

/// The request's parts after the budget: the context's sections in order,
/// what the thread and the message take, and the budget.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub sections: Vec<Section>,
    /// The thread and the message, in characters: never trimmed.
    pub request_chars: usize,
    pub budget: usize,
    /// The request's kind ([`super::request_kind::Kind::label`]).
    pub kind: &'static str,
    /// The reasoning effort its setup asks for when none was picked.
    pub effort: Option<&'static str>,
    /// It went on in the chat's CLI session: the thread was the
    /// session's, and the unchanged parts one line each.
    pub resumed: bool,
}

impl Plan {
    /// The characters the request takes in all.
    pub fn used(&self) -> usize {
        self.request_chars + self.sections.iter().map(Section::chars).sum::<usize>()
    }

    /// A line per part: key, priority, size and what the budget did; for
    /// a log or a context inspector.
    pub fn summary(&self) -> String {
        let mut out = format!("{} of {} characters\n", self.used(), self.budget);
        if !self.kind.is_empty() {
            let effort = self.effort.map_or(String::new(), |effort| format!(" (effort {effort})"));
            let _ = writeln!(out, "kind: {}{effort}", self.kind);
        }
        let _ = writeln!(out, "request (thread and message): {}", self.request_chars);
        for section in &self.sections {
            if let Some(why) = section.skipped {
                let _ = writeln!(out, "{} [{}]: skipped ({why})", section.key, section.priority.label());
                continue;
            }
            if section.text.is_empty() {
                continue;
            }
            let trimmed = match section.trimmed {
                Some(Trimmed { from, left_out: true }) => format!(" (left out; was {from})"),
                Some(Trimmed { from, left_out: false }) => format!(" (smaller; was {from})"),
                None => String::new(),
            };
            let _ = writeln!(out, "{} [{}]: {}{trimmed}", section.key, section.priority.label(), section.chars());
        }
        out
    }
}

/// The request context's size budget in characters (about four to a
/// token), by the set's size: [`BUDGET_BASE`] and [`BUDGET_PER_CARD`] a
/// card, at most [`BUDGET_MAX`]. The sample set's request takes about a
/// third of it; a set of a few thousand cards needs its card list
/// grouped.
pub fn budget_chars(cards: usize) -> usize {
    (BUDGET_BASE + BUDGET_PER_CARD * cards).min(BUDGET_MAX)
}

/// The budget of a set with no cards: room for the references a request
/// may carry ([`super::refs::MAX_TOTAL_CHARS`]) besides the set's parts.
pub const BUDGET_BASE: usize = 100_000;
/// What each card adds: about the size of its line in the card list.
pub const BUDGET_PER_CARD: usize = 250;
pub const BUDGET_MAX: usize = 400_000;

/// The note a part left out leaves in its place.
pub fn left_out_note(label: &str, chars: usize) -> String {
    format!(
        "\n# {label}: left out to fit the request's size ({chars} characters); ask for it, or name what you need, \
         if the request needs it.\n"
    )
}

/// `sections` within `budget` characters with `request_chars` for the
/// thread and the message: while over it, the lowest-priority part
/// (the last one in the prompt among equals) goes in its next smaller
/// form, then is left out with a note ([`left_out_note`]); parts of
/// [`Priority::Relevant`] and the thread and message stay as they are.
///
/// The plan's parts are copies without their smaller forms, of which only
/// the one the budget picks is copied, so a request's parts are planned as
/// often as needed (what it sends, its record) without copying every form
/// each time.
pub fn fit(sections: &[Section], request_chars: usize, budget: usize) -> Plan {
    let mut out: Vec<Section> = sections.iter().map(Section::without_forms).collect();
    let mut sizes: Vec<usize> = out.iter().map(Section::chars).collect();
    let mut order: Vec<usize> = (0..out.len()).filter(|&ix| out[ix].priority.trimmable()).collect();
    // Lowest priority first; among equals, the later in the prompt.
    order.sort_by(|&a, &b| out[b].priority.cmp(&out[a].priority).then(b.cmp(&a)));
    for ix in order {
        let total = request_chars + sizes.iter().sum::<usize>();
        if total <= budget {
            break;
        }
        let section = &mut out[ix];
        if section.text.is_empty() {
            continue;
        }
        let from = section.trimmed.map_or(sizes[ix], |trimmed| trimmed.from);
        // The biggest smaller form that fits, else the smallest.
        let room = budget.saturating_sub(total - sizes[ix]);
        let forms: Vec<(&String, usize)> =
            sections[ix].smaller.iter().map(|form| (form, form.chars().count())).collect();
        if let Some((form, size)) = forms.iter().find(|(_, size)| *size <= room).or(forms.last()) {
            section.text = (*form).clone();
            sizes[ix] = *size;
            section.trimmed = Some(Trimmed { from, left_out: false });
        }
        if sizes[ix] > room {
            section.text = left_out_note(section.label, from);
            sizes[ix] = section.chars();
            section.trimmed = Some(Trimmed { from, left_out: true });
        }
    }
    Plan { sections: out, request_chars, budget, kind: "", effort: None, resumed: false }
}
