use std::sync::LazyLock;

use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::America::Toronto;
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::term::Term;

/// Where a deadline came from. Order is trust order: Odyssey, then LEARN, and the
/// outline last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Source {
    /// The university's own exam schedule.
    Odyssey,
    LearnDropbox,
    LearnQuiz,
    /// Dated items in a course's content.
    LearnContent,
    LearnCalendar,
    Crowdmark,
    Outline,
}

impl Source {
    /// The site, as the student knows it.
    pub fn site(self) -> &'static str {
        match self {
            Source::Odyssey => "Odyssey",
            Source::Crowdmark => "Crowdmark",
            Source::Outline => "Outline",
            _ => "LEARN",
        }
    }
}

/// What isn't for a class.
pub const OTHER: &str = "Other";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Deadline {
    pub source: Source,
    /// Stable ID from the source.
    pub source_id: String,
    /// For example "CS 136".
    pub course: String,
    pub title: String,
    /// `None` means "date needed". Never fill this with a guess.
    pub due_at: Option<DateTime<Utc>>,
    /// If true, `due_at` is midnight in Toronto at the start of the day.
    pub all_day: bool,
    /// When it stops accepting work. Never shown as the due date.
    pub closes_at: Option<DateTime<Utc>>,
    /// The outline's own wording, for example "20%".
    pub weight: Option<String>,
    /// What the outline says about the date, when `due_at` leaves some of it out.
    pub date_text: Option<String>,
    /// Where to go, for an assessment written in person.
    pub sitting: Option<Sitting>,
    /// The student has handed something in.
    #[serde(default)]
    pub submitted: bool,
}

impl Deadline {
    /// A date from before the semester, or after it if `later_too`, is not when
    /// this is due: the page has been used before. It is kept as words.
    pub fn take_out_old(&mut self, term: Term, later_too: bool) {
        // It may stay open for longer.
        let later_too = later_too && self.due_at.is_some();
        let outside = |day: &NaiveDate| *day < term.first() || (later_too && *day > term.last());
        let given = self.due_at.or(self.closes_at);
        let Some(day) = given.map(|t| t.with_timezone(&Toronto).date_naive()).filter(outside) else {
            return;
        };
        self.date_text = Some(old_date(self.source.site(), day));
        (self.due_at, self.all_day) = (None, false);
    }
}

/// The words of an entry that someone typed into LEARN's calendar and that may be
/// nothing to do. Its date counts once you say that it is.
pub const UNSURE: &str = "LEARN calendar";

/// "LEARN: Jan 19, 2026"
pub fn old_date(site: &str, day: NaiveDate) -> String {
    format!("{site}: {}", day.format("%b %-d, %Y"))
}

/// Splits that again. `None` for any other words.
pub fn split_old_date(words: &str) -> Option<(&str, &str)> {
    static OLD: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(LEARN|Crowdmark): ([A-Z][a-z]{2} \d{1,2}, \d{4})$").unwrap());
    let found = OLD.captures(words)?;
    Some((found.get(1)?.as_str(), found.get(2)?.as_str()))
}

/// Whatever is not known yet is empty. Seats are given out a few days before.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sitting {
    pub ends_at: Option<DateTime<Utc>>,
    pub room: Option<String>,
    pub seat: Option<String>,
    /// The number of the paper, such as "Xy12".
    pub sequence: Option<String>,
    /// How to find the seat, when it is not only a room and a seat.
    pub directions: Vec<String>,
}

/// Finds the first "CS 136" or "CS136L" and writes it with one space.
pub fn course_code(text: &str) -> Option<String> {
    course_codes(text).into_iter().next()
}

/// Every course code in the text, in order. One with two digits, such as
/// "PD 11", only counts at the start: elsewhere it is a week or a room.
pub fn course_codes(text: &str) -> Vec<String> {
    static CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b([A-Z]{2,8}) ?(\d{3}[A-Z]?)\b").unwrap());
    static SHORT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*([A-Z]{2,5}) ?(\d{1,2})\b").unwrap());
    const OTHER: [&str; 24] = [
        "FALL", "WEEK", "TERM", "YEAR", "CLASS", "GROUP", "TEAM", "UNIT", "PART", "TOPIC", "SEC", "LEC", "LAB", "TUT",
        "SEM", "ROOM", "QUIZ", "TEST", "EXAM", "FINAL", "ESSAY", "TASK", "HW", "PS",
    ];
    let short = SHORT.captures(text).filter(|c| !OTHER.contains(&&c[1]));
    short
        .into_iter()
        .chain(CODE.captures_iter(text))
        .map(|c| format!("{} {}", &c[1], &c[2]))
        .collect()
}

/// What a calendar entry's time means.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EntryKind {
    Due,
    Closes,
    Opens,
    /// Made by hand, for example an exam or a lecture.
    Other,
}

/// Splits "Quiz 1 - Availability Ends" into its title and what the time means.
pub fn entry_kind(title: &str) -> (&str, EntryKind) {
    for (ending, kind) in [
        (" - Due", EntryKind::Due),
        (" - Availability Ends", EntryKind::Closes),
        (" - Available", EntryKind::Opens),
        (" - Availability Starts", EntryKind::Opens),
    ] {
        if let Some(rest) = title.strip_suffix(ending) {
            return (rest, kind);
        }
    }
    (title, EntryKind::Other)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_after_the_term_is_no_old_date() {
        let term = Term::from_code("1271").unwrap();
        let taken = |due: Option<&str>, closes: Option<&str>| {
            let at = |t: &str| t.parse().unwrap();
            let mut d = Deadline {
                source: Source::LearnQuiz,
                source_id: "1".into(),
                course: "CS 136".into(),
                title: "Quiz 1".into(),
                due_at: due.map(at),
                all_day: false,
                closes_at: closes.map(at),
                weight: None,
                date_text: None,
                sitting: None,
                submitted: false,
            };
            d.take_out_old(term, true);
            d.date_text
        };
        let (last_year, in_may) = (Some("2026-02-04T17:00:00Z"), Some("2027-05-05T17:00:00Z"));
        assert_eq!(taken(None, in_may), None);
        assert_eq!(taken(None, last_year).as_deref(), Some("LEARN: Feb 4, 2026"));
        assert_eq!(taken(in_may, None).as_deref(), Some("LEARN: May 5, 2027"));
    }

    #[test]
    fn course_codes_can_have_two_digits() {
        for (text, codes) in [
            ("PD 11 - Winter 2027", &["PD 11"][..]),
            ("PD11", &["PD 11"]),
            ("CO 1: Career Basics", &["CO 1"]),
            ("CS 136L/CS 135", &["CS 136L", "CS 135"]),
            // Not a course's.
            ("CS 136 in MC 40, LEC 1", &["CS 136"]),
            ("WEEK 3", &[]),
            ("FALL 26 Orientation", &[]),
            ("LAB 2", &[]),
            ("SE 2027 Class", &[]),
            ("Reading for PD 11", &[]),
        ] {
            assert_eq!(course_codes(text), codes, "{text}");
        }
    }
}
