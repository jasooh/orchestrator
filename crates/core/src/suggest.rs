//! Dates and a name to offer for a line the app could not read for certain.
//! These are only ever offered. The student picks one, or none.

use std::ops::Range;
use std::sync::LazyLock;

use chrono::{Datelike, Days, NaiveDate, Weekday};
use regex::Regex;
use serde::Serialize;

use crate::outline::{named_day, take_time, ANY_DATE, DATES, TASK};
use crate::term::Term;

/// A date to offer. The time is there only if the line gives a clear one.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Suggestion {
    pub day: NaiveDate,
    /// Such as "23:59".
    pub time: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub until: Option<String>,
}

/// The dates in a line. Each inner list is one date, or the days of one range.
pub fn dates(text: &str, term: Term) -> Vec<Vec<Suggestion>> {
    let mut text = text
        .to_lowercase()
        .replace("a.m.", "am")
        .replace("p.m.", "pm")
        .replace(['–', '—'], "-");
    let mut found = named(&text, term, true);
    if found.is_empty() {
        found = slashed(&text, term);
    }
    for (range, _) in &found {
        text.replace_range(range.clone(), &" ".repeat(range.len()));
    }
    // With several dates or times, nothing says which belong together.
    if text.contains("midnight") && !text.contains("11:59") && found.len() == 1 {
        // The night before, or the end of the day?
        let nights = found
            .iter()
            .flat_map(|(_, days)| days)
            .flat_map(|d| [*d - Days::new(1), *d]);
        let nights = nights.filter(|d| term.contains(*d)).map(|day| Suggestion {
            day,
            time: Some("23:59".into()),
            until: None,
        });
        return vec![nights.collect()];
    }
    text = text.replace("midnight", " ");
    let mut time = take_time(&mut text).filter(|_| found.len() == 1).flatten();
    if take_time(&mut text).is_some() {
        time = None;
    }
    let time = time.map(|t| t.format("%H:%M").to_string());
    let offer = |day| Suggestion {
        day,
        time: time.clone(),
        until: None,
    };
    found
        .into_iter()
        .map(|(_, days)| days.into_iter().map(offer).collect())
        .collect()
}

/// The same for a line with the year of another semester, as if it were this
/// one. Outlines are used again, and the year is forgotten.
pub fn of_another_year(text: &str, term: Term) -> Vec<Vec<Suggestion>> {
    static YEAR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b20\d\d\b").unwrap());
    dates(&YEAR.replace_all(text, term.year().to_string()), term)
}

type Found = Vec<(Range<usize>, Vec<NaiveDate>)>;

/// Dates with the name of a month, or like "2026-10-05". "Feb 3 to Feb 5" is
/// one range, unless something moves "from Feb 3 to Feb 5".
pub(crate) fn named(text: &str, term: Term, ranges: bool) -> Found {
    static JOINED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*(?:-|to|until|through)\s*$").unwrap());
    static LAST: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\s*(?:-|to)\s*(\d{1,2})(?:st|nd|rd|th)?\b(\s*(?:[:%]|am\b|pm\b))?").unwrap());
    static FIRST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(\d{1,2})(?:st|nd|rd|th)?(?:-| to )$").unwrap());

    static ALSO: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"^(?:st|nd|rd|th)?\s*(?:,|,? ?and|,? ?or|&|/)\s*(\d{1,2})(?:st|nd|rd|th)?",
            r"(?:$|[.;)]|,? (?:at|in|from|during|for|on|will|are|is|and|or)\b|, ?\d{1,2}\b)",
        ))
        .unwrap()
    });
    static BEFORE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\b(\d{1,2})(?:st|nd|rd|th)?(?:,|,? and|,? or| &|/) ?$").unwrap());
    static WEEK: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\bweek (?:of|starting|beginning)(?: on)?(?: (?:the|monday),?)? $").unwrap());
    // "Quiz 3 Mar 2" is March 2, but "3 Mar 10 am" is March 3.
    static NUMBER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\.?\s*\d{1,2}(?:st|nd|rd|th)?\b(?P<not>\s*(?:[:%/]|am\b|pm\b))?").unwrap());

    let in_term = |day: &NaiveDate| day.year() == term.year() && term.months().contains(&day.month());
    let mut found: Found = vec![];
    // Where a range that could still go on ends, and its first day.
    let mut open: Option<(usize, NaiveDate)> = None;
    let mut at = 0;
    while let Some(date) = ANY_DATE.find_at(text, at) {
        at = date.end();
        if date.as_str().starts_with(|c: char| c.is_ascii_digit())
            && NUMBER.captures(&text[at..]).is_some_and(|c| c.name("not").is_none())
        {
            if let Some(month) = date.as_str().find(|c: char| c.is_ascii_alphabetic()) {
                // After "3rd" stands the month, too.
                let month = date.as_str()[month..]
                    .rfind(' ')
                    .map_or(month, |space| month + space + 1);
                at = date.start() + month;
                continue;
            }
        }
        let captures = DATES.iter().find_map(|r| r.captures(date.as_str()));
        let day = captures
            .and_then(|c| named_day(&c, term.year(), &term.months()))
            .filter(in_term);
        let Some(day) = day else {
            open = None;
            continue;
        };
        let joined = |end: usize| {
            let between = &text[end..date.start()];
            JOINED.is_match(between) && (ranges || between.trim() == "-")
        };
        if let Some((_, start)) = open.filter(|(end, start)| joined(*end) && *start < day) {
            let (range, days) = found.last_mut().expect("a range starts with a date");
            *range = range.start..date.end();
            *days = span(start, day);
            open = None;
            continue;
        }

        let number_of = |c: &regex::Captures| c[1].parse().ok().and_then(|d| day.with_day(d));
        let number = |c: regex::Captures| number_of(&c);
        let day_first = date.as_str().starts_with(|c: char| c.is_ascii_digit());
        let before = FIRST
            .captures(&text[..date.start()])
            .filter(|_| day_first && !date.as_str().contains('-'));
        let after = LAST
            .captures(&text[date.end()..])
            .filter(|c| !day_first && c.get(2).is_none());
        let before = before.map(|c| (c[0].len(), number(c)));
        let after = after.map(|c| (c[0].len(), number(c)));
        let week = WEEK.is_match(&text[..date.start()]) && before.is_none() && after.is_none();
        let entry = match (before, after) {
            _ if week => (
                date.range(),
                span(day, day + Days::new(4)).into_iter().filter(in_term).collect(),
            ),
            (Some((len, Some(first))), _) if first < day => (date.start() - len..date.end(), span(first, day)),
            (_, Some((len, Some(last)))) if last > day => (date.start()..date.end() + len, span(day, last)),
            _ => {
                open = Some((date.end(), day));
                (date.range(), vec![day])
            }
        };
        if entry.1.len() > 1 {
            open = None;
        }
        // "March 10, 11 and 12" are three days.
        let mut others: Vec<Found> = vec![];
        if day_first {
            let mut start = entry.0.start;
            while let Some(c) = BEFORE.captures(&text[..start]).filter(|_| entry.1.len() == 1) {
                let Some(other) = number_of(&c).filter(|d| *d < day) else {
                    break;
                };
                start -= c[0].len();
                others.push(vec![(start..start + c[1].len(), vec![other])]);
            }
            others.reverse();
        }
        let mut end = entry.0.end;
        found.extend(others.concat());
        found.push(entry);
        while let Some(c) = ALSO.captures(&text[end..]).filter(|_| !day_first) {
            let Some(other) = number_of(&c).filter(|d| *d > day) else {
                break;
            };
            let at = c.get(1).expect("a match").range();
            found.push((end + at.start..end + at.end, vec![other]));
            end += at.end;
            open = None;
        }
    }
    let mut seen: Vec<Vec<NaiveDate>> = vec![];
    found.retain(|(_, days)| {
        let new = !seen.contains(days);
        seen.push(days.clone());
        new
    });
    found
}

/// Dates like "10/5", which may be the 10th of May or October 5.
pub(crate) fn slashed(text: &str, term: Term) -> Found {
    static SLASHED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(\d{1,2})/(\d{1,2})\b").unwrap());
    let days = SLASHED.captures_iter(text).filter_map(|c| {
        let (a, b): (u32, u32) = (c[1].parse().ok()?, c[2].parse().ok()?);
        let read = |month, day| {
            term.months()
                .contains(&month)
                .then(|| NaiveDate::from_ymd_opt(term.year(), month, day))
                .flatten()
        };
        let mut days: Vec<_> = [read(a, b), read(b, a)].into_iter().flatten().collect();
        days.sort();
        days.dedup();
        (!days.is_empty()).then(|| (c.get(0).unwrap().range(), days))
    });
    days.collect()
}

/// The first and last day, and the weekdays between if it is about a week.
fn span(first: NaiveDate, last: NaiveDate) -> Vec<NaiveDate> {
    if (last - first).num_days() > 7 {
        return vec![first, last];
    }
    let weekend = |d: &NaiveDate| matches!(d.weekday(), Weekday::Sat | Weekday::Sun);
    first
        .iter_days()
        .take_while(|d| *d <= last)
        .filter(|d| *d == first || *d == last || !weekend(d))
        .collect()
}

/// What the line seems to be about, such as "Lab 3".
pub fn title(line: &str) -> Option<String> {
    let names = named_work(line);
    let (_, name) = names.iter().find(|(numbered, _)| *numbered).or(names.first())?;
    let name = name.replace("- ", "-");
    let mut letters = name.chars();
    let first = letters.next()?;
    Some(first.to_uppercase().chain(letters).collect())
}

/// Every piece of work that the line names.
pub fn names(line: &str) -> Vec<String> {
    named_work(line).into_iter().map(|(_, name)| name).collect()
}

/// The same, and whether each has a number.
fn named_work(line: &str) -> Vec<(bool, String)> {
    static NAME: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(
            r"(?-i:\b(?:A|HW|PS)\d{{1,2}}\b)|(?i)\b(?:mini-\s?)?{TASK}\b(?P<n>\s*#?\s*\d{{1,2}}\b(?P<not>\s*(?:[:/%]\d?|am\b|pm\b))?)?"
        ))
        .unwrap()
    });
    let names = NAME.captures_iter(line).map(|c| {
        let number = c
            .name("n")
            .filter(|_| c.name("not").is_none_or(|n| n.as_str().trim() == ":"));
        let end = number.map_or(c.name("n").map_or(c[0].len(), |n| c[0].len() - n.len()), |_| {
            c[0].len() - c.name("not").map_or(0, |n| n.len())
        });
        // "A3" is a number by itself.
        let short = c.name("n").is_none() && c[0].ends_with(|l: char| l.is_ascii_digit());
        (number.is_some() || short, c[0][..end].to_owned())
    });
    names.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "Oct 5 | Oct 6 23:59", with "/" between separate dates.
    fn offered(text: &str) -> String {
        let show = |s: &Suggestion| {
            let time = s.time.as_ref().map(|t| format!(" {t}")).unwrap_or_default();
            format!("{}{time}", s.day.format("%b %-d"))
        };
        let found = dates(text, Term::from_code("1269").unwrap());
        found
            .iter()
            .map(|g| g.iter().map(show).collect::<Vec<_>>().join(" | "))
            .collect::<Vec<_>>()
            .join(" / ")
    }

    #[test]
    fn short_names_are_names() {
        assert_eq!(names("A3 is due before quiz 2"), ["A3", "quiz 2"]);
        assert_eq!(title("The final A3 is due").as_deref(), Some("A3"));
        assert_eq!(names("a 3 page essay"), ["essay"]);
    }

    #[test]
    fn dates_in_a_line_are_offered() {
        for (line, expected) in [
            ("Hand in the lab 1 report on Sept 18.", "Sep 18"),
            ("Report due Oct. 5th at 11:59 p.m.", "Oct 5 23:59"),
            ("Midterms are on Oct 5 and Nov 9", "Oct 5 / Nov 9"),
            ("Submit by 2026-10-05, not 2026-10-05", "Oct 5"),
            ("Report due 10/5", "Oct 5"),
            ("Report due 10/11", "Oct 11 | Nov 10"),
            // Morning or evening?
            ("Test on Oct 5 at 7:00", "Oct 5"),
            // The night before, or the end of the day?
            ("Report due Oct 5 at midnight", "Oct 4 23:59 | Oct 5 23:59"),
            ("Report due Oct 5, 12:00 midnight", "Oct 4 23:59 | Oct 5 23:59"),
            ("Reports due Oct 5 and Nov 9 at midnight", "Oct 5 / Nov 9"),
            ("Report due Sept 1 at midnight", "Sep 1 23:59"),
            ("Report due Oct 5, 11:59 pm (midnight)", "Oct 5 23:59"),
            // Which date is the time for?
            ("Tests on Oct 5 and Nov 9 at 7 pm", "Oct 5 / Nov 9"),
            ("Two tests on Oct 5, 9 am and 7 pm", "Oct 5"),
            // Not in this semester, so the year would be a guess.
            ("Essay due Jan 5", ""),
            ("Essay due October 5, 2025", ""),
            ("Labs are due every Friday", ""),
            ("Feb 30 and Nov 31", ""),
            // A table that lost its lines, as in a PDF.
            ("Quiz 3 Nov 2 10%", "Nov 2"),
            ("Week 5 Oct 5-9 Trees Quiz 2", "Oct 5 | Oct 6 | Oct 7 | Oct 8 | Oct 9"),
            ("Quiz 3 on 2 Nov 10 am", "Nov 2 10:00"),
            ("Quiz 3rd Nov 7:00 pm", "Nov 3 19:00"),
            // Several days of one month.
            ("Tests on Oct 5 and 7", "Oct 5 / Oct 7"),
            ("Demos on October 5th, 6th and 7th in class", "Oct 5 / Oct 6 / Oct 7"),
            ("Demos on 5, 6 and 7 October", "Oct 5 / Oct 6 / Oct 7"),
            ("Quiz on Oct 5 or 7 at 7 pm", "Oct 5 / Oct 7"),
            ("Quiz on Oct 5 and 3 labs", "Oct 5"),
            ("Quiz on Oct 5, 10 questions", "Oct 5"),
            ("Labs 2 and 3 Oct 5", "Oct 5"),
        ] {
            assert_eq!(offered(line), expected, "{line}");
        }
    }

    #[test]
    fn a_week_offers_its_school_days() {
        let week = "Oct 5 | Oct 6 | Oct 7 | Oct 8 | Oct 9";
        for line in [
            "Week 5, Oct 5-9, Quiz 2",
            "Week 5, Oct 5 – Oct 9, Quiz 2",
            "Quiz 2 in the week of October 5 to 9",
            "5-9 October, Quiz 2",
            "Quiz 2, the week of October 5",
            "Quiz 2 in the week of Monday, Oct 5, in class",
            "Oct 5 - 11, Quiz 2",
        ] {
            let expected = if line.contains("11") {
                format!("{week} | Oct 11")
            } else {
                week.to_owned()
            };
            assert_eq!(offered(line), expected, "{line}");
        }
        assert_eq!(offered("Sept 28 - Oct 2"), "Sep 28 | Sep 29 | Sep 30 | Oct 1 | Oct 2");
        assert_eq!(offered("Project, Oct 5 - Nov 20"), "Oct 5 | Nov 20", "too long to list");
        assert_eq!(offered("Quiz on Oct 5 - 10%"), "Oct 5");
        assert_eq!(offered("Test on Oct 5 - 7:00 pm"), "Oct 5 19:00");
        assert_eq!(offered("Test on Oct 5 - 7 pm"), "Oct 5 19:00");
    }

    #[test]
    fn a_day_of_another_year_is_offered_in_this_one() {
        let term = Term::from_code("1269").unwrap();
        let days = |text: &str| -> Vec<String> {
            let found = of_another_year(text, term).concat();
            found
                .iter()
                .map(|s| format!("{} {}", s.day, s.time.as_deref().unwrap_or("-")))
                .collect()
        };
        assert_eq!(days("Tuesday, October 6, 2025"), ["2026-10-06 -"]);
        assert_eq!(days("Due 2025-10-06 at 6 pm"), ["2026-10-06 18:00"]);
        assert_eq!(days("January 6, 2027"), Vec::<String>::new());
    }

    #[test]
    fn a_name_is_offered() {
        for (line, expected) in [
            ("Hand in the lab 1 report on Sept 18.", Some("Lab 1")),
            ("We expect quiz 2 on Sept 18.", Some("Quiz 2")),
            ("Assignments: assignment #3 is due Oct 5", Some("Assignment #3")),
            ("The final exam is on Dec 10", Some("Final exam")),
            ("Your project is due Oct 5", Some("Project")),
            ("Present Mini- Project 2, start next", Some("Mini-Project 2")),
            ("Midterm 20%, Oct 5", Some("Midterm")),
            ("Hand everything in by Oct 5", None),
            ("The latest protest was on Oct 5", None),
        ] {
            assert_eq!(title(line).as_deref(), expected, "{line}");
        }
    }
}
