//! Sentences of announcements and PDFs that say when something is due. They
//! are only ever asked about: nothing here moves a date.

use std::sync::LazyLock;

use chrono::NaiveDate;
use regex::Regex;

use crate::exam::alike;
use crate::merge::normal_title;
use crate::term::Term;
use crate::told::{self, Part};

/// What an announcement says about work and its days, sentence by sentence. A
/// sentence that leaves out which work it is about is kept together with the
/// one before it, or with the title.
pub fn post(title: &str, text: &str, posted: NaiveDate, term: Term) -> Vec<String> {
    let read = |text: &str| told::read(text, Some(posted), term);
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let named = told::names_work(&title, term);
    let mut found: Vec<(String, Vec<Part>)> = vec![];
    let mut keep = |text: String, instead_of: Option<&str>| {
        let told = read(&text);
        found.retain(|(t, _)| Some(t.as_str()) != instead_of && *t != text);
        found.push((text, told));
    };
    if is_sentence(&title, term) && !read(&title).is_empty() {
        keep(title.clone(), None);
    }
    // The last sentence that names work, and its line.
    let mut last: Option<(usize, String)> = None;
    for (n, line) in text.lines().enumerate() {
        for s in sentences(line).into_iter().filter(|s| is_sentence(s, term)) {
            if told::names_work(&s, term) {
                if !read(&s).is_empty() {
                    keep(s.clone(), None);
                }
                last = Some((n, s));
                continue;
            }
            let before = last
                .as_ref()
                .filter(|(at, _)| *at == n || !named)
                .map(|(_, s)| s.clone());
            let whole = match &before {
                Some(before) => format!("{before} {s}"),
                None if named => format!("{title}: {s}"),
                None => s.clone(),
            };
            let new = whole != s && told::goes_on(&s, Some(posted), term) && {
                let told = read(&whole);
                !told.is_empty() && told != read(before.as_deref().unwrap_or(&title))
            };
            if new {
                keep(whole, before.as_deref());
            } else if !read(&s).is_empty() {
                keep(s, None);
            }
        }
    }
    // The title often says the same, but not all of it.
    let more = |i: usize| (0..found.len()).any(|j| i != j && says_less(&found[i].1, &found[j].1, i < j));
    let kept: Vec<bool> = (0..found.len()).map(|i| !more(i)).collect();
    let kept = found.into_iter().zip(kept).filter(|(_, k)| *k);
    kept.map(|((text, _), _)| text).collect()
}

/// Whether all that the first says is in the second too. If both say the same,
/// it is the later one that stays.
fn says_less(a: &[Part], b: &[Part], earlier: bool) -> bool {
    let keys = |t: &Part| t.names.iter().map(|n| normal_title(n)).collect::<Vec<_>>();
    // "Class test on Monday" is the "in-class test on Monday, February 8".
    let same = |x: &Part, y: &Part| {
        let tests = matches!((&x.names[..], &y.names[..]), ([a], [b]) if alike(a, b));
        keys(x) == keys(y) || (tests && !x.days.is_empty())
    };
    let covers = |x: &Part, y: &Part| {
        same(x, y)
            && x.days.iter().all(|d| y.days.iter().any(|o| o.days == d.days))
            && (x.room.is_none() || x.room == y.room)
            && (x.change.is_none() || !y.days.is_empty() || x.change <= y.change)
            && (x.time.is_none() || !y.days.is_empty() || x.time == y.time)
    };
    let within = |a: &[Part], b: &[Part]| !a.is_empty() && a.iter().all(|x| b.iter().any(|y| covers(x, y)));
    within(a, b) && (earlier || !within(b, a))
}

/// The sentences of a PDF that say something about work and its days.
pub fn lines(title: &str, text: &str, term: Term) -> Vec<String> {
    let mut found: Vec<String> = vec![];
    for s in text.lines().flat_map(sentences).filter(|s| is_sentence(s, term)) {
        // "Due February 5" in the PDF of an assignment.
        let due = || told::is_due(&s, term) && !told::read(&format!("{title}: {s}"), None, term).is_empty();
        if (!told::read(&s, None, term).is_empty() || due()) && !found.contains(&s) {
            found.push(s);
        }
    }
    found
}

/// Whether it is short enough, and not about another year.
fn is_sentence(text: &str, term: Term) -> bool {
    static YEAR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b20\d\d\b").unwrap());
    let this = term.year().to_string();
    let years: Vec<&str> = YEAR.find_iter(text).map(|m| m.as_str()).collect();
    text.len() <= LONGEST && (years.is_empty() || years.contains(&this.as_str()))
}

/// Longer than this is not a sentence but a page that lost its line breaks.
const LONGEST: usize = 400;

/// Splits a line where a sentence ends, but not after "Feb." or "p.m.".
fn sentences(line: &str) -> Vec<String> {
    static STOP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[.!?]\s+").unwrap());
    static SHORT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:jan|feb|mar|apr|jun|jul|aug|sept?|oct|nov|dec|mon|tues?|wed|thu(?:rs?)?|fri|sat|sun|no|ch|sec|dr|prof|mr|mrs|ms|vs|e\.g|i\.e|etc|[ap]\.m)\.$").unwrap()
    });
    let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
    let (mut all, mut start) = (vec![], 0);
    for stop in STOP.find_iter(&line) {
        let next_is_new = line[stop.end()..].starts_with(|c: char| c.is_uppercase() || c.is_ascii_digit());
        let end = stop.start() + 1;
        if next_is_new && !SHORT.is_match(&line[start..end]) {
            all.push(line[start..end].to_owned());
            start = stop.end();
        }
    }
    all.push(line[start..].to_owned());
    all.retain(|s| !s.is_empty());
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Vec<String> {
        lines("Week 5", text, Term::from_code("1271").unwrap())
    }

    #[test]
    fn a_sentence_needs_both_work_and_a_day() {
        assert_eq!(
            read("Hi all. A3 is now due Friday, February 5 at 5pm. Good luck!"),
            ["A3 is now due Friday, February 5 at 5pm."]
        );
        assert!(read("I was away February 5.").is_empty());
        assert!(read("The midterm covers chapters 1 to 4.").is_empty());
        assert!(read("Quiz due October 5.").is_empty());
    }

    #[test]
    fn short_forms_do_not_end_a_sentence() {
        assert_eq!(
            read("The quiz moved to Feb. 9 at 5 p.m. in MC 4021. Bring a pencil."),
            ["The quiz moved to Feb. 9 at 5 p.m. in MC 4021."]
        );
    }

    #[test]
    fn each_line_stands_alone() {
        assert_eq!(
            read("Quiz 2: Feb 9\nReading\n  Quiz 3:   Mar 2 \n"),
            ["Quiz 2: Feb 9", "Quiz 3: Mar 2"]
        );
    }

    #[test]
    fn another_year_is_not_this_term() {
        assert!(read("Final exam, February 5, 2025").is_empty());
        assert_eq!(read("Test on February 5, 2027").len(), 1);
    }

    #[test]
    fn the_same_sentence_twice_is_one() {
        assert_eq!(read("Quiz 2: Feb 9\nQuiz 2: Feb 9").len(), 1);
    }

    #[test]
    fn a_whole_page_without_stops_is_not_a_sentence() {
        assert!(read(&format!("quiz Feb 9 {}", "word ".repeat(200))).is_empty());
    }
}
