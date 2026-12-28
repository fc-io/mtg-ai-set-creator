//! The tables of `docs/shortcuts.md`, between its two marks: written from
//! [`SECTIONS`] with `UPDATE_SHORTCUTS=1 cargo test -p app
//! shortcuts`, and held to it by the test.
use super::{Row, SECTIONS, System};

pub const START: &str =
    "<!-- The table below is written from crates/app/src/shortcuts/table.rs: change it there. -->\n";
pub const END: &str = "<!-- End of the table. -->\n";

/// The file's text with its tables as they are now; none without the marks.
pub fn updated(file: &str) -> Option<String> {
    let (before, rest) = file.split_once(START)?;
    let (_, after) = rest.split_once(END)?;
    Some(format!("{before}{START}\n{}{END}{after}", tables()))
}

fn tables() -> String {
    let mut out = String::new();
    for section in &SECTIONS {
        out += &format!("## {}\n\n", section.title);
        for group in section.groups {
            out += &format!("### {}\n\n", group.title);
            if !group.note.is_empty() {
                out += &format!("{}\n\n", group.note);
            }
            out += "| Action | macOS | Windows and Linux |\n| --- | --- | --- |\n";
            for row in group.rows {
                let note = if row.note.is_empty() { String::new() } else { format!(" ({})", row.note) };
                out += &format!("| {}{note} | {} | {} |\n", row.what, keys(row, System::Mac), others(row));
            }
            out.push('\n');
        }
    }
    out
}

/// Windows' and Linux's keys, told apart where they differ.
fn others(row: &Row) -> String {
    let (windows, linux) = (keys(row, System::Windows), keys(row, System::Linux));
    if windows == linux { windows } else { format!("{windows} (Windows), {linux} (Linux)") }
}

fn keys(row: &Row, system: System) -> String {
    let mut labels: Vec<String> = Vec::new();
    for label in row.labels(system) {
        let label = format!("`{label}`");
        if !labels.contains(&label) {
            labels.push(label);
        }
    }
    labels.join(", ")
}
