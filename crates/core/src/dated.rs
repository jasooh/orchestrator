//! Sentences of announcements and PDFs that say when something is due. They
//! are only ever asked about: nothing here moves a date.

use std::sync::LazyLock;

use regex::Regex;

use crate::suggest;
use crate::term::Term;

/// Sentences that name a piece of work and a day of this term.
pub fn lines(text: &str, term: Term) -> Vec<String> {
    static WORK: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)\b(?:due|deadlines?|submit|submissions?|quiz(?:zes)?|tests?|mid-?terms?|exams?|finals?|moved|extended|extension|postponed|rescheduled|cancell?ed)\b",
        )
        .unwrap()
    });
    static YEAR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b20\d\d\b").unwrap());
    let this = term.year().to_string();
    let mut found: Vec<String> = vec![];
    for line in text.lines().flat_map(sentences) {
        let years: Vec<&str> = YEAR.find_iter(&line).map(|m| m.as_str()).collect();
        let of_this_year = years.is_empty() || years.contains(&this.as_str());
        if line.len() <= LONGEST
            && of_this_year
            && WORK.is_match(&line)
            && !suggest::dates(&line, term).is_empty()
            && !found.contains(&line)
        {
            found.push(line);
        }
    }
    found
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
        lines(text, Term::from_code("1271").unwrap())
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
