//! What a clone is doing ([`crate::clone`]), read from git's
//! `--progress` output on stderr as it comes ("Receiving objects:  42%
//! (1974/4700), 850.12 MiB | 12.30 MiB/s"), for the Open from GitHub
//! dialog's step and bar. Lines end in `\r` (updated in place) or `\n`.

/// What one line of git's progress says.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub kind: Kind,
    /// git's percentage (of objects or files, not of bytes).
    pub percent: Option<u8>,
    /// Bytes downloaded so far ([`Kind::Receiving`]).
    pub received: Option<u64>,
    /// Bytes a second ([`Kind::Receiving`]).
    pub speed: Option<u64>,
}

/// The kind of a progress line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// GitHub enumerating, counting or compressing what to send.
    Preparing,
    Receiving,
    /// Resolving deltas.
    Resolving,
    /// Writing files (the checkout).
    Updating,
}

/// A clone's steps, in order: its history (commits and folders, without
/// the files' contents), the newest version's files, writing them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    History,
    Files,
    Checkout,
}

/// What the dialog shows of a clone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    /// Before git says anything: reaching GitHub.
    Connecting,
    /// Downloading the history (small: no files' contents).
    History,
    /// GitHub getting the files ready to send.
    Preparing,
    /// Downloading the files.
    Receiving,
    /// Resolving deltas: unpacking what came.
    Unpacking,
    /// Writing the files into the folder.
    Writing,
}

/// Where a clone is: its phase, with what git says of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Progress {
    pub phase: Phase,
    pub percent: Option<u8>,
    pub received: Option<u64>,
    pub speed: Option<u64>,
}

impl Progress {
    pub const CONNECTING: Progress = Progress { phase: Phase::Connecting, percent: None, received: None, speed: None };

    /// `line` in `step`.
    pub fn of(step: Step, line: Line) -> Progress {
        let phase = match (step, line.kind) {
            (Step::History, _) => Phase::History,
            (Step::Files, Kind::Preparing) => Phase::Preparing,
            (Step::Files, Kind::Receiving) => Phase::Receiving,
            (Step::Files, _) => Phase::Unpacking,
            (Step::Checkout, _) => Phase::Writing,
        };
        let percent = match (step, line.kind) {
            (Step::History, Kind::Receiving) | (Step::Files | Step::Checkout, _) => line.percent,
            _ => None,
        };
        Progress { phase, percent, received: line.received, speed: line.speed }
    }

    /// The step as the dialog says it: "Receiving files 42 % · 850 MB ·
    /// 12 MB/s". git's percentage is of files, not bytes, and the total
    /// size isn't known before, so there's no "of …".
    pub fn label(&self) -> String {
        let percent = self.percent.map(|p| format!(" {p} %")).unwrap_or_default();
        match self.phase {
            Phase::Connecting => "Connecting…".into(),
            Phase::History => format!("Downloading the history{percent}"),
            Phase::Preparing => "GitHub is getting the files ready…".into(),
            Phase::Receiving => {
                let mut label = format!("Receiving files{percent}");
                if let Some(received) = self.received {
                    label.push_str(&format!(" · {}", megabytes(received)));
                }
                if let Some(speed) = self.speed {
                    label.push_str(&format!(" · {}/s", megabytes(speed)));
                }
                label
            }
            Phase::Unpacking => "Unpacking…".into(),
            Phase::Writing => format!("Writing files{percent}"),
        }
    }

    /// How far along the bar is, 0 to 1: receiving the files fills most
    /// of it.
    pub fn fraction(&self) -> f32 {
        let p = f32::from(self.percent.unwrap_or(0)) / 100.;
        match self.phase {
            Phase::Connecting => 0.,
            Phase::History => 0.01 + 0.04 * p,
            Phase::Preparing => 0.05,
            Phase::Receiving => 0.06 + 0.84 * p,
            Phase::Unpacking => 0.9 + 0.03 * p,
            Phase::Writing => 0.93 + 0.07 * p,
        }
    }
}

/// "850 MB", "12 MB", "2.0 GB" (decimal units, as Finder shows).
pub fn megabytes(bytes: u64) -> String {
    let mb = bytes as f64 / 1e6;
    if mb >= 1000. {
        format!("{:.1} GB", mb / 1000.)
    } else if mb >= 10. {
        format!("{mb:.0} MB")
    } else {
        format!("{mb:.1} MB")
    }
}

/// One line of git's progress, if it is one.
pub fn parse_line(line: &str) -> Option<Line> {
    let line = line.trim();
    let line = line.strip_prefix("remote:").map(str::trim).unwrap_or(line);
    let (what, rest) = line.split_once(':')?;
    let kind = match what.trim() {
        "Enumerating objects" | "Counting objects" | "Compressing objects" | "Finding sources" => Kind::Preparing,
        "Receiving objects" => Kind::Receiving,
        "Resolving deltas" => Kind::Resolving,
        "Updating files" | "Checking out files" => Kind::Updating,
        _ => return None,
    };
    let rest = rest.trim();
    let percent = rest.split_once('%').and_then(|(p, _)| p.trim().parse::<u8>().ok());
    let (mut received, mut speed) = (None, None);
    if kind == Kind::Receiving {
        // ", 850.12 MiB | 12.30 MiB/s" after the counts.
        if let Some((_, sizes)) = rest.split_once("),") {
            let mut parts = sizes.split('|');
            received = parts.next().and_then(size);
            speed = parts.next().and_then(|s| size(s.trim().trim_end_matches(", done.").trim_end_matches("/s")));
        }
    }
    Some(Line { kind, percent, received, speed })
}

/// "850.12 MiB" in bytes.
fn size(text: &str) -> Option<u64> {
    let mut words = text.split_whitespace();
    let number: f64 = words.next()?.parse().ok()?;
    let unit = match words.next()?.trim_end_matches(',') {
        "bytes" | "B" => 1.,
        "KiB" => 1024.,
        "MiB" => 1024. * 1024.,
        "GiB" => 1024. * 1024. * 1024.,
        _ => return None,
    };
    Some((number * unit) as u64)
}

/// Splits git's stderr, as it comes in chunks, into lines on `\r` and
/// `\n`; keeps the last few for an error message.
#[derive(Default)]
pub struct Lines {
    partial: String,
    /// The last lines that weren't progress (for an error).
    pub other: Vec<String>,
}

impl Lines {
    /// Takes in `chunk`; each whole progress line.
    pub fn push(&mut self, chunk: &[u8]) -> Vec<Line> {
        self.partial.push_str(&String::from_utf8_lossy(chunk));
        let mut out = Vec::new();
        while let Some(end) = self.partial.find(['\r', '\n']) {
            let line: String = self.partial.drain(..=end).collect();
            match parse_line(&line) {
                Some(progress) => out.push(progress),
                None if !line.trim().is_empty() => {
                    self.other.push(line.trim().to_string());
                    if self.other.len() > 20 {
                        self.other.remove(0);
                    }
                }
                None => {}
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: f64 = 1024. * 1024.;

    #[test]
    fn reads_receiving_with_sizes_and_speed() {
        let line = parse_line("Receiving objects:  42% (1974/4700), 850.12 MiB | 12.30 MiB/s").unwrap();
        assert_eq!(line.kind, Kind::Receiving);
        assert_eq!(line.percent, Some(42));
        assert_eq!(line.received, Some((850.12 * MIB) as u64));
        assert_eq!(line.speed, Some((12.30 * MIB) as u64));
        let progress = Progress::of(Step::Files, line);
        assert_eq!(progress.label(), "Receiving files 42 % · 891 MB · 13 MB/s");

        let line = parse_line("Receiving objects:   3% (141/4700), 512.00 KiB | 1006.00 KiB/s").unwrap();
        assert_eq!((line.received, line.speed), (Some(512 * 1024), Some(1006 * 1024)));
        let line = parse_line("Receiving objects: 100% (4700/4700), 1.86 GiB | 20.07 MiB/s, done.").unwrap();
        assert_eq!(line.percent, Some(100));
        assert_eq!(line.received, Some((1.86 * 1024. * MIB) as u64));
        assert_eq!(line.speed, Some((20.07 * MIB) as u64));
        assert_eq!(Progress::of(Step::Files, line).label(), "Receiving files 100 % · 2.0 GB · 21 MB/s");
        // Before the first size.
        let line = parse_line("Receiving objects:   0% (1/4700)").unwrap();
        assert_eq!((line.percent, line.received, line.speed), (Some(0), None, None));
        assert_eq!(Progress::of(Step::Files, line).label(), "Receiving files 0 %");
        let line = parse_line("Receiving objects:  50% (3/6), 340 bytes | 340.00 KiB/s").unwrap();
        assert_eq!(line.received, Some(340));
    }

    #[test]
    fn reads_the_other_lines() {
        let line = parse_line("remote: Counting objects:  66% (4/6)        ").unwrap();
        assert_eq!((line.kind, line.percent), (Kind::Preparing, Some(66)));
        assert_eq!(parse_line("remote: Enumerating objects: 4700, done.").unwrap().kind, Kind::Preparing);
        assert_eq!(parse_line("remote: Compressing objects: 100% (6/6), done.").unwrap().percent, Some(100));
        let line = parse_line("Resolving deltas:  37% (300/810)").unwrap();
        assert_eq!(line.kind, Kind::Resolving);
        assert_eq!(Progress::of(Step::Files, line).label(), "Unpacking…");
        let line = parse_line("Updating files:  63% (290/460)").unwrap();
        assert_eq!(Progress::of(Step::Checkout, line).label(), "Writing files 63 %");
        assert_eq!(parse_line("remote: Total 6 (delta 0), reused 0 (delta 0), pack-reused 0"), None);
        assert_eq!(parse_line("Cloning into 'swe'..."), None);
        assert_eq!(Progress::CONNECTING.label(), "Connecting…");
    }

    #[test]
    fn names_the_history_step_by_what_it_downloads() {
        let counting = parse_line("remote: Counting objects:  66% (4/6)").unwrap();
        assert_eq!(Progress::of(Step::History, counting).label(), "Downloading the history");
        let receiving = parse_line("Receiving objects:  16% (1/6)").unwrap();
        assert_eq!(Progress::of(Step::History, receiving).label(), "Downloading the history 16 %");
        let counting = parse_line("remote: Counting objects:  66% (4/6)").unwrap();
        assert_eq!(Progress::of(Step::Files, counting).label(), "GitHub is getting the files ready…");
    }

    #[test]
    fn the_bar_only_moves_forward_through_the_steps() {
        let line = |text| parse_line(text).unwrap();
        let steps = [
            Progress::CONNECTING,
            Progress::of(Step::History, line("Receiving objects:  50% (3/6)")),
            Progress::of(Step::Files, line("remote: Counting objects: 50% (3/6)")),
            Progress::of(Step::Files, line("Receiving objects:  42% (1974/4700), 850.12 MiB | 12.30 MiB/s")),
            Progress::of(Step::Files, line("Resolving deltas:  37% (300/810)")),
            Progress::of(Step::Checkout, line("Updating files:  63% (290/460)")),
        ];
        assert!(steps.windows(2).all(|pair| pair[0].fraction() < pair[1].fraction()));
    }

    #[test]
    fn splits_chunks_on_carriage_returns_and_newlines() {
        let mut lines = Lines::default();
        assert!(lines.push(b"Cloning into 'swe'...\nremote: Enumerating obj").is_empty());
        let got = lines.push(b"ects: 6, done.\nReceiving objects:  16% (1/6)\rReceiving objects:  33% (2/6)\r");
        assert_eq!(got.iter().map(|line| line.percent).collect::<Vec<_>>(), [None, Some(16), Some(33)]);
        assert!(lines.push(b"fatal: repository not found\n").is_empty());
        assert_eq!(lines.other, ["Cloning into 'swe'...", "fatal: repository not found"]);
    }

    #[test]
    fn sizes_in_decimal_units() {
        assert_eq!(megabytes(850_000_000), "850 MB");
        assert_eq!(megabytes(2_000_000_000), "2.0 GB");
        assert_eq!(megabytes(3_400_000), "3.4 MB");
    }
}
