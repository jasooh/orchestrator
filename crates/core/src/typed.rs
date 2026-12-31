//! Reads what is typed into the calendar, such as "Volleyball 7 pm weekly".

use std::ops::Range;
use std::sync::LazyLock;

use chrono::{Datelike, Days, Months, NaiveDate, NaiveTime, Timelike, Weekday};
use regex::{Captures, Regex};

use crate::lines;
use crate::own::When;
use crate::term::Term;

/// What a typed line means.
#[derive(Debug, Clone, PartialEq)]
pub struct Typed {
    pub title: String,
    pub time: Option<NaiveTime>,
    pub until: Option<NaiveTime>,
    /// `None` if it is only once.
    pub again: Option<Again>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Unit {
    Day,
    Week,
    Month,
}

/// How often something is.
#[derive(Debug, Clone, PartialEq)]
pub struct Again {
    every: u32,
    unit: Unit,
    /// Its weekdays, if the line names them.
    days: Vec<Weekday>,
    /// The first and last day, if it names those.
    start: Option<NaiveDate>,
    last: Option<NaiveDate>,
}

const WORK: [Weekday; 5] = [Weekday::Mon, Weekday::Tue, Weekday::Wed, Weekday::Thu, Weekday::Fri];

impl Again {
    /// Whether something that began on one day is on another too.
    pub fn on(&self, first: NaiveDate, day: NaiveDate) -> bool {
        let first = self.start.unwrap_or(first);
        if day < first || self.last.is_some_and(|l| day > l) {
            return false;
        }
        let every = i64::from(self.every);
        let monday = |d: NaiveDate| d - Days::new(d.weekday().num_days_from_monday().into());
        match self.unit {
            Unit::Day => (day - first).num_days() % every == 0,
            Unit::Week => {
                let named = match self.days.is_empty() {
                    true => day.weekday() == first.weekday(),
                    false => self.days.contains(&day.weekday()),
                };
                named && (monday(day) - monday(first)).num_weeks() % every == 0
            }
            // The 31st is the last day of a shorter month.
            Unit::Month => {
                let month = |d: NaiveDate| i64::from(d.year()) * 12 + i64::from(d.month());
                let gone = month(day) - month(first);
                gone % every == 0 && first.checked_add_months(Months::new(gone as u32)) == Some(day)
            }
        }
    }

    /// The first day from another on that it can be.
    pub(crate) fn first(&self, from: NaiveDate) -> NaiveDate {
        let named = |d: &NaiveDate| self.days.is_empty() || self.days.contains(&d.weekday());
        from.iter_days().take(7).find(named).unwrap_or(from)
    }

    pub(crate) fn last(&self) -> Option<NaiveDate> {
        self.last
    }

    /// Such as "weekly", "Tue/Thu" or "every 2 weeks".
    fn often(&self) -> String {
        match (self.unit, self.every) {
            (Unit::Day, 1) => "daily".into(),
            (Unit::Week, 1) if self.days == WORK => "weekdays".into(),
            (Unit::Week, 1) if self.days.len() > 1 => {
                let days: Vec<_> = self.days.iter().map(Weekday::to_string).collect();
                days.join("/")
            }
            (Unit::Week, 1) => "weekly".into(),
            (Unit::Month, 1) => "monthly".into(),
            (Unit::Month, 12) => "yearly".into(),
            (Unit::Day, n) => format!("every {n} days"),
            (Unit::Week, n) => format!("every {n} weeks"),
            (Unit::Month, n) => format!("every {n} months"),
        }
    }

    /// Such as "weekly until Apr 2".
    pub fn words(&self) -> String {
        let Some(last) = self.last.map(|l| l.format("until %b %-d").to_string()) else {
            return self.often();
        };
        match (self.unit, self.every) {
            (Unit::Day, 1) => last,
            _ => format!("{} {last}", self.often()),
        }
    }

    /// The same on a line of its own, without its end if it is on weeks.
    pub fn brief(&self) -> String {
        capital(&match (self.unit, self.every) {
            (Unit::Day, 1) => self.words(),
            _ => self.often(),
        })
    }
}

/// What a line means that is on the calendar from a day on.
pub fn read(text: &str, first: NaiveDate) -> Typed {
    let (rest, again) = often(text, first, first);
    let (title, time, until) = timed(&rest, text);
    Typed {
        title: if title.is_empty() { text.trim().into() } else { title },
        time,
        until,
        again,
    }
}

pub(crate) fn again(text: &str, first: NaiveDate) -> Option<Again> {
    often(text, first, first).1
}

/// The line without how often it is.
pub(crate) fn once(text: &str, first: NaiveDate) -> String {
    tidy(&often(text, first, first).0, text)
}

/// The day that a line names, seen from another, and the line as it is kept.
/// The day isn't said again there, so that it can be moved.
pub(crate) fn place(text: &str, day: NaiveDate, today: NaiveDate) -> (Option<NaiveDate>, String) {
    // A date of last month is likelier than one of next year.
    let since = day.min(today).checked_sub_months(Months::new(1)).unwrap_or(day);
    let (rest, again) = often(text, day, since);
    if let Some(start) = again.and_then(|a| a.start) {
        return (Some(start), text.trim().into());
    }
    match named(&rest, day, since, today) {
        Some((named, at)) => {
            let mut kept = text.to_owned();
            kept.replace_range(at.unwrap_or_default(), " ");
            (Some(named), tidy(&kept, text))
        }
        None => (None, text.trim().into()),
    }
}

/// Without the spaces and signs that are left where something was taken out.
fn tidy(rest: &str, text: &str) -> String {
    static SIGNS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\(\s*\)|\s*([,;:])(?:\s*[,;:])*(?:\s|$)").unwrap());
    let words = SIGNS.replace_all(rest, "$1 ");
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    match words.trim_matches([' ', ',', '-', '–', '—', ';', ':']) {
        "" => text.trim().into(),
        words => words.into(),
    }
}

/// Spaces instead of the words, so that the others stay where they are.
fn blank(text: &mut String, at: Range<usize>) {
    text.replace_range(at.clone(), &" ".repeat(at.len()));
}

const DAY: &str = r"(?:mon|tues?|wed(?:nes|s)?|thu(?:rs?)?|fri|sat(?:ur)?|sun)(?:days?)?\b\.?";

fn weekday(name: &str) -> Weekday {
    name[..3].parse().expect("one of the seven")
}

/// The next such weekday from a day on.
fn next(day: NaiveDate, weekday: Weekday) -> NaiveDate {
    day + Days::new(weekday.days_since(day.weekday()).into())
}

/// The line with spaces where it says how often it is, and that. Weekdays count
/// from `day`, and dates without a year from `since`.
fn often(text: &str, day: NaiveDate, since: NaiveDate) -> (String, Option<Again>) {
    let mut rest = text.to_owned();
    let each = interval(&mut rest);
    let named = weekdays(&mut rest, each, day);
    let row = match named {
        Some(Named::Row(first, last)) => Some((first, last)),
        _ => in_a_row(&rest, since).map(|(first, last, at)| {
            blank(&mut rest, at);
            (first, last)
        }),
    };
    let (every, unit, days) = match (each, named) {
        (Some((every, Unit::Week)), Some(Named::Again(_, days))) => (every, Unit::Week, days),
        (_, Some(Named::Again(every, days))) => (every, Unit::Week, days),
        (Some((every, unit)), _) => (every, unit, vec![]),
        (None, _) if row.is_some() => (1, Unit::Day, vec![]),
        _ => return (rest, None),
    };
    let last = row.map(|r| r.1).or_else(|| until(&mut rest, day));
    let again = Again {
        every,
        unit,
        days,
        start: row.map(|r| r.0),
        last,
    };
    (rest, Some(again))
}

fn count(word: &str) -> u32 {
    match word.to_lowercase().as_str() {
        "other" | "second" | "2nd" | "two" => 2,
        "third" | "3rd" | "three" => 3,
        "fourth" | "four" => 4,
        n => n.parse().unwrap_or(1).max(1),
    }
}

/// "Every 2 weeks", "biweekly" and the like.
fn interval(rest: &mut String) -> Option<(u32, Unit)> {
    static EVERY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:every|each)\s+(?:(other|second|2nd|two|third|3rd|three|fourth|four|\d{1,2})\s+)?(?:(week)|(month)|(year)|day|morning|afternoon|evening|night)s?\b").unwrap()
    });
    static WORD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:(daily|nightly)|(weekly)|(bi-?weekly|fortnightly)|(monthly)|(yearly|annually))\b")
            .unwrap()
    });
    let (said, at) = if let Some(c) = EVERY.captures(rest) {
        let every = c.get(1).map_or(1, |n| count(n.as_str()));
        let said = match (c.get(2), c.get(3), c.get(4)) {
            (Some(_), ..) => (every, Unit::Week),
            (_, Some(_), _) => (every, Unit::Month),
            (.., Some(_)) => (every * 12, Unit::Month),
            _ => (every, Unit::Day),
        };
        (said, c.get(0)?.range())
    } else {
        let c = WORD.captures(rest)?;
        let all = [
            (1, Unit::Day),
            (1, Unit::Week),
            (2, Unit::Week),
            (1, Unit::Month),
            (12, Unit::Month),
        ];
        let which = (1..=all.len()).find(|n| c.get(*n).is_some())?;
        (all[which - 1], c.get(0)?.range())
    };
    blank(rest, at);
    Some(said)
}

enum Named {
    /// Every so many weeks on these days.
    Again(u32, Vec<Weekday>),
    /// Once, from one day to another.
    Row(NaiveDate, NaiveDate),
}

/// Weekdays that something is on again and again, such as "Tuesdays", "Tue/Thu"
/// or "every other Monday". From one to another they are once, as in "Fri-Sun",
/// but not "Mon-Fri".
fn weekdays(rest: &mut String, each: Option<(u32, Unit)>, day: NaiveDate) -> Option<Named> {
    static LIST: LazyLock<Regex> = LazyLock::new(|| {
        let and = r"(?:\s*(?:/|,|&|\+|-|–|(?:and|to|through|thru)\b)\s*|\s+)";
        let several = r"(MTWThF|MWF|TTh|TuTh)";
        Regex::new(&format!(
            r"(?i)\b(?:(every|each)\s+(?:(other|second|2nd)\s+)?|on\s+)?(?:({DAY}(?:{and}{DAY})*)|(weekday|weekend)(s)?\b|(?-i:{several})\b)(?:\s+(mornings|afternoons|evenings|nights)\b)?"
        ))
        .unwrap()
    });
    let weekly = each.is_some_and(|e| e.1 == Unit::Week);
    let found = LIST.captures_iter(rest).find_map(|c| {
        let (mut days, plural, row) = match (c.get(3), c.get(4), c.get(6)) {
            (Some(list), ..) => listed(list.as_str()),
            (_, Some(half), _) if half.as_str().eq_ignore_ascii_case("weekend") => {
                (vec![Weekday::Sat, Weekday::Sun], c.get(5).is_some(), false)
            }
            (_, Some(_), _) => (WORK.into(), c.get(5).is_some(), false),
            (.., several) => match several.map_or("", |s| s.as_str()) {
                "MTWThF" => (WORK.into(), true, false),
                "MWF" => (vec![Weekday::Mon, Weekday::Wed, Weekday::Fri], true, false),
                _ => (vec![Weekday::Tue, Weekday::Thu], true, false),
            },
        };
        let again = weekly || plural || c.get(1).or(c.get(7)).is_some();
        let named = if row && !again && each.is_none() && days != WORK {
            let first = next(day, days[0]);
            Named::Row(first, first + Days::new(days.len() as u64 - 1))
        } else if again || (days.len() > 1 && c.get(4).is_none()) {
            days.sort_by_key(Weekday::num_days_from_monday);
            days.dedup();
            Named::Again(1 + u32::from(c.get(2).is_some()), days)
        } else {
            return None;
        };
        Some((named, c.get(0)?.range()))
    });
    let (named, at) = found?;
    blank(rest, at);
    Some(named)
}

/// The weekdays of a list, whether one has an "s" as in "Tuesdays", and whether
/// they are only the first and the last.
fn listed(list: &str) -> (Vec<Weekday>, bool, bool) {
    static ONE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(&format!(r"(?i)\b({DAY})|-|–|\b(?:to|through|thru)\b")).unwrap());
    let (mut days, mut plural, mut to): (Vec<Weekday>, _, _) = (vec![], false, false);
    let mut names = 0;
    for c in ONE.captures_iter(list) {
        let Some(name) = c.get(1).map(|n| n.as_str().to_lowercase()) else {
            to = true;
            continue;
        };
        let next = weekday(&name);
        if let Some(last) = days.last().copied().filter(|_| to) {
            days.extend((1..next.days_since(last)).map(|n| (0..n).fold(last, |d, _| d.succ())));
        }
        days.push(next);
        plural |= name.trim_end_matches('.').ends_with("days");
        names += 1;
    }
    (days, plural, to && names == 2)
}

/// Several days in a row that are written out, as in "Feb 19-21".
fn in_a_row(text: &str, since: NaiveDate) -> Option<(NaiveDate, NaiveDate, Range<usize>)> {
    static TO: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^\s*(?:-|–|—|(?:to|until|till?|through|thru)\b)\s*(?:(\d{1,2})(?:st|nd|rd|th)?\b)?").unwrap()
    });
    static FROM: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\b(\d{1,2})(?:st|nd|rd|th)?\s*(?:-|–|—|to\b)\s*$").unwrap());
    static CLOCK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^\s*(?:[ap]\.?m\b|:\d\d)").unwrap());
    let (day, at) = lines::date(text, since, false)?;
    let (day, before, after) = (day?, &text[..at.start], &text[at.end..]);
    // "19-21 Feb"
    if let Some(c) = FROM
        .captures(before)
        .filter(|_| text[at.start..].starts_with(|c: char| c.is_ascii_digit()))
    {
        let first: u32 = c[1].parse().ok()?;
        let first = (1..28).map(|n| day - Days::new(n)).find(|d| d.day() == first)?;
        return Some((first, day, ahead(text, c.get(0)?.start()..at.end)?));
    }
    let to = TO.captures(after)?;
    let end = to.get(0)?.end();
    let (last, end) = match to.get(1) {
        Some(_) if CLOCK.is_match(&after[end..]) => return None,
        Some(n) => {
            let last: u32 = n.as_str().parse().ok()?;
            (day.iter_days().skip(1).take(31).find(|d| d.day() == last)?, end)
        }
        None => {
            let (last, at) = lines::date(&after[end..], day, false)?;
            (last.filter(|_| at.start == 0)?, end + at.end)
        }
    };
    let at = ahead(text, at.start..at.end + end)?;
    (last > day).then_some((day, last, at))
}

/// The last day of something that comes again.
fn until(rest: &mut String, day: NaiveDate) -> Option<NaiveDate> {
    static UNTIL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(
            r"(?i)\b(?:until|till?|through|thru|ending|ends)\s+(?:on\s+)?({DAY})?"
        ))
        .unwrap()
    });
    static LONG: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\bfor\s+(?:the\s+next\s+)?(two|three|four|\d{1,2})\s+(?:(week)|(month)|day)s?\b").unwrap()
    });
    let (last, at) = if let Some(c) = LONG.captures(rest) {
        let n = count(&c[1]);
        let over = match (c.get(2), c.get(3)) {
            (Some(_), _) => day + Days::new(u64::from(n) * 7),
            (_, Some(_)) => day.checked_add_months(Months::new(n))?,
            _ => day + Days::new(n.into()),
        };
        (over - Days::new(1), c.get(0)?.range())
    } else {
        let c = UNTIL.captures(rest)?;
        let (start, end) = (c.get(0)?.start(), c.get(0)?.end());
        match (c.get(1), lines::date(&rest[end..], day, false)) {
            (_, Some((last, at))) if rest[end..][..at.start].trim_matches([' ', ',']).is_empty() => {
                (last?, start..end + at.end)
            }
            (Some(name), _) => (next(day, weekday(name.as_str())), start..end),
            _ => return None,
        }
    };
    blank(rest, at);
    Some(last)
}

/// Before a weekday that is only the name of a day.
static NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(?:black|good|easter|cyber)\s+$").unwrap());
const BEFORE: &str = r"(?:\b(?:on|by|from|for|starting|beginning)\s+)*";

/// With the small words and the weekday that stand before a date. `None` if it
/// is only the end of something, as in "until Apr 2".
fn ahead(text: &str, at: Range<usize>) -> Option<Range<usize>> {
    static WORDS: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"(?i){BEFORE}(?:\b{DAY},?\s+)?$")).unwrap());
    static END: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(?:until|till?|through|thru)\s+$").unwrap());
    let start = WORDS.find(&text[..at.start]).map_or(at.start, |m| m.start());
    let start = if NAME.is_match(&text[..start]) { at.start } else { start };
    (!END.is_match(&text[..start])).then_some(start..at.end)
}

/// The day a line names, and which words that are. Without them if they say
/// more than the day.
fn named(text: &str, day: NaiveDate, since: NaiveDate, today: NaiveDate) -> Option<(NaiveDate, Option<Range<usize>>)> {
    static NEAR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(today|tonight|tomorrow|tmrw?)\b").unwrap());
    // "Friday the 12th" and "the 12th", but not "the 5th floor".
    static NUMBER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(
            r"(?i){BEFORE}(?:\b({DAY}),?\s+(?:the\s+)?|\bthe\s+)(\d{{1,2}})(?:st|nd|rd|th)\b(\s+[a-z]+)?"
        ))
        .unwrap()
    });
    static ONE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(
            r"(?i){BEFORE}(?:\b(?:this|coming)\s+)?(?:\b(next)\s+)?\b({DAY})(\s+[a-z])?"
        ))
        .unwrap()
    });
    if let Some((found, at)) = lines::date(text, since, false) {
        return found.map(|d| (d, ahead(text, at)));
    }
    if let Some(c) = NUMBER.captures(text) {
        let after = c.get(3).map_or("", |w| w.as_str().trim());
        let end = c.get(3).map_or(c.get(0)?.end(), |w| w.start());
        let name = c.get(1).map(|d| weekday(d.as_str()));
        let days = || day.iter_days().take(62).filter(|d| c[2].parse() == Ok(d.day()));
        let found = days().find(|d| Some(d.weekday()) == name).or(days().next());
        let sure = name.is_some() || ["", "at", "from", "until", "till", "by"].contains(&after);
        if let Some(found) = found.filter(|_| sure) {
            return Some((found, ahead(text, c.get(0)?.start()..end)));
        }
    }
    if let Some(near) = NEAR.find(text) {
        // "Tonight" also says that 8 is in the evening.
        return Some(match near.as_str().to_lowercase().as_str() {
            "tonight" => (today, None),
            "today" => (today, Some(near.range())),
            _ => (today + Days::new(1), Some(near.range())),
        });
    }
    let whole = |c: &Captures| c.get(0).expect("the match").start();
    let c = ONE.captures_iter(text).find(|c| !NAME.is_match(&text[..whole(c)]))?;
    let monday = day - Days::new(day.weekday().num_days_from_monday().into());
    let from = if c.get(1).is_some() { monday + Days::new(7) } else { day };
    // "Sunday market" is a name too.
    let name = c.get(2)?.start() == 0 && c.get(3).is_some();
    let at = ahead(text, whole(&c)..c.get(2)?.end()).filter(|_| !name);
    Some((next(from, weekday(&c[2])), at))
}

/// A time as it is written.
#[derive(Clone, Copy)]
enum Clock {
    Is(NaiveTime),
    /// Without am or pm: both that it can be.
    Either(NaiveTime, NaiveTime),
}

/// The words without the time, and the time. `all` is the line with everything
/// that was taken out of it.
pub(crate) fn timed(text: &str, all: &str) -> (String, Option<NaiveTime>, Option<NaiveTime>) {
    static TIME: LazyLock<Regex> = LazyLock::new(|| {
        let clock = r"(?:\b(\d{1,2})(?:([:.])([0-5]\d))?(?:\s*([ap])\.?m\b\.?|\b)|\b(noon|midnight)\b)";
        Regex::new(&format!(
            r"(?i)(?:\b(?:(at|from|by)|(until|till?))\s+|(@)\s*)?{clock}(?:\s*(?:-|–|—|\b(?:to|until|till?)\b)\s*{clock})?"
        ))
        .unwrap()
    });
    /// Where the two times of `TIME` begin.
    const FROM: usize = 4;
    const TO: usize = 9;
    static EARLY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(?:mornings?|breakfast)\b").unwrap());
    static LATE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\b(?:evenings?|nights?|tonight|dinner|party)\b").unwrap());
    let (early, late) = (EARLY.is_match(all), LATE.is_match(all));
    let found = TIME.captures_iter(text).filter_map(|c| {
        let has = |n: usize| c.get(n).is_some();
        let range = has(TO) || has(TO + 4);
        let (start, end) = (clock(&c, FROM)?, clock(&c, TO));
        // The end alone doesn't say when it starts.
        if (range && end.is_none()) || (has(2) && !range) {
            return None;
        }
        let at = c.get(0)?.range();
        let (time, until) = both(start, end, early, late);
        let sure = |n: usize| has(n + 1) || has(n + 3);
        let rank = if sure(FROM) || sure(TO) {
            0
        } else if has(FROM + 4) || has(TO + 4) {
            1
        } else {
            // "7-1" is a score, and "1-1" a meeting.
            let hours = if range {
                until.is_some() || late
            } else {
                has(1) || has(3)
            };
            (hours && !counted(text, &at)).then_some(2)?
        };
        Some((rank, at, time, until))
    });
    // The first of those that are surest.
    match found.min_by_key(|f| f.0) {
        Some((_, at, time, until)) => {
            let mut rest = text.to_owned();
            rest.replace_range(at, " ");
            (tidy(&rest, ""), Some(time), until)
        }
        None => (tidy(text, ""), None, None),
    }
}

/// The time that begins with a group of `TIME`. `None` if there is no such.
fn clock(c: &Captures, at: usize) -> Option<Clock> {
    let time = |h: u32, m: u32| NaiveTime::from_hms_opt(h, m, 0);
    if let Some(name) = c.get(at + 4) {
        // The end of the day, not its start.
        return match name.as_str().to_lowercase().as_str() {
            "noon" => time(12, 0),
            _ => time(23, 59),
        }
        .map(Clock::Is);
    }
    let written = c.get(at)?.as_str();
    let hour: u32 = written.parse().ok()?;
    let minute = c.get(at + 2).map_or(Some(0), |m| m.as_str().parse().ok())?;
    let half = c.get(at + 3).map(|h| h.as_str().eq_ignore_ascii_case("p"));
    // "3.50" is a price.
    if half.is_none() && c.get(at + 1).is_some_and(|p| p.as_str() == ".") {
        return None;
    }
    let (am, pm) = (time(hour % 12, minute)?, time(hour % 12 + 12, minute)?);
    match half {
        Some(_) if !(1..=12).contains(&hour) => None,
        Some(true) => Some(Clock::Is(pm)),
        Some(false) => Some(Clock::Is(am)),
        // "19:15", "07:30" and "0:30" are written as on a clock of 24 hours.
        None if c.get(at + 2).is_some() && (hour > 12 || written.starts_with('0')) => time(hour, minute).map(Clock::Is),
        None if !(1..=12).contains(&hour) => None,
        None => Some(Clock::Either(am, pm)),
    }
}

/// When it starts and ends. Without am or pm, 1:00 to 7:59 is after noon and
/// 8:00 to 11:59 before it, unless the words say that it is early or late.
fn both(start: Clock, end: Option<Clock>, early: bool, late: bool) -> (NaiveTime, Option<NaiveTime>) {
    let start = match (start, end) {
        (Clock::Is(time), _) => time,
        // "7-9 pm": before noon only if it would be over otherwise.
        (Clock::Either(am, pm), Some(Clock::Is(end))) => {
            if am < end && pm >= end {
                am
            } else {
                pm
            }
        }
        (Clock::Either(am, pm), _) => match am.hour() {
            0 => pm,
            1..8 if early => am,
            1..8 => pm,
            _ if late => pm,
            _ => am,
        },
    };
    let until = match end {
        Some(Clock::Is(end)) => Some(end),
        Some(Clock::Either(am, pm)) => [am, pm].into_iter().find(|t| *t > start),
        None => None,
    };
    // One that goes on past midnight ends on another day.
    (start, until.filter(|u| *u > start))
}

/// Whether two numbers are pages, people or something else that is counted.
fn counted(text: &str, at: &Range<usize>) -> bool {
    static BEFORE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)(?:\b(?:ch|chs|chap|chapters?|pp?|pgs?|pages?|qs?|questions?|weeks?|wks?|units?|sections?|secs?|problems?|exercises?|exs?|parts?|modules?|topics?|levels?|steps?|slides?|verses?|episodes?|lectures|labs|tutorials|quizzes|assignments|tests|games|numbers?|nos?|of|about|for|score|won|lost)\.?\s*|[#§$]\s*|\d\s*[-–/]\s*)$",
        )
        .unwrap()
    });
    static AFTER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)^(?:\s*(?:hours?|hrs?|h|min(?:ute)?s?|days?|weeks?|months?|years?|km|k|m|miles?|laps?|sets?|reps?|x|times?|people|persons?|pages?|pgs?|chapters?|questions?|problems?|exercises?|games?|players?|guests?|friends?|slides?|videos?|episodes?|credits?|points?|pts?|kg|lbs?|percent)\b|\s*[%$°]|\s*[-–/]\s*\d|\s+\w+\s+(?:st|ave|rd|dr|street|avenue|road|drive)\b)",
        )
        .unwrap()
    });
    BEFORE.is_match(&text[..at.start]) || AFTER.is_match(&text[at.end..])
}

/// Something that a line says is due.
#[derive(Debug, Clone, PartialEq)]
pub struct Due {
    pub title: String,
    /// `None` if it names none of yours.
    pub course: Option<String>,
    /// More than one if it comes again.
    pub when: Vec<When>,
    pub again: Option<Again>,
}

/// What is due, if a line says that something is. `None` too if it isn't in
/// the term, or due on every day.
pub fn due(text: &str, day: NaiveDate, today: NaiveDate, courses: &[String], term: Term) -> Option<Due> {
    static DUE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^\s*deadline\s*(?:for\b|:|-|–)?|\b(?:(?:is|are)\s+)?due\b(?:\s+(?:(to)|back)\b)?:?").unwrap()
    });
    static DEADLINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\bdeadline\b").unwrap());
    let mut rest = text.to_owned();
    match DUE.captures_iter(text).find(|c| c.get(1).is_none()) {
        Some(c) => blank(&mut rest, c.get(0).expect("the match").range()),
        None if DEADLINE.is_match(text) => {}
        None => return None,
    }
    let (first, kept) = place(&rest, day, today);
    let first = first.unwrap_or(day);
    let typed = read(&kept, first);
    let days: Vec<NaiveDate> = match &typed.again {
        None => vec![first],
        Some(a) if a.unit == Unit::Day => return None,
        Some(a) => first
            .iter_days()
            .take_while(|d| *d <= term.last())
            .filter(|d| a.on(a.first(first), *d))
            .collect(),
    };
    if days.is_empty() || !days.iter().all(|d| term.contains(*d)) {
        return None;
    }
    let clock = |t: Option<NaiveTime>| t.map(|t| t.format("%H:%M").to_string());
    let (course, title) = of_course(&typed.title, courses);
    Some(Due {
        title,
        course,
        when: days
            .into_iter()
            .map(|day| When {
                day,
                time: clock(typed.time),
                until: None,
            })
            .collect(),
        again: typed.again,
    })
}

/// The course that a name begins with or has in it, and the rest of the name.
/// "ENGL" is enough if only one course has it.
fn of_course(title: &str, courses: &[String]) -> (Option<String>, String) {
    let find = |words: String| {
        Regex::new(&format!(r"\b{words}\b"))
            .ok()?
            .find(title)
            .map(|m| m.range())
    };
    let by_code = courses.iter().find_map(|c| {
        let (subject, number) = c.split_once(' ')?;
        let at = find(format!(
            r"(?i:{})\s*-?\s*(?i:{})",
            regex::escape(subject),
            regex::escape(number)
        ))?;
        Some((c, at))
    });
    let by_subject = || {
        courses.iter().find_map(|c| {
            let subject = c.split_once(' ')?.0;
            let only = courses
                .iter()
                .filter(|o| o.split_once(' ').is_some_and(|o| o.0 == subject))
                .count()
                == 1;
            let at = find(regex::escape(subject)).filter(|_| only)?;
            Some((c, at))
        })
    };
    let (course, name) = match by_code.or_else(by_subject) {
        Some((course, at)) => {
            let mut name = title.to_owned();
            name.replace_range(at, " ");
            (Some(course.clone()), tidy(&name, title))
        }
        None => (None, title.to_owned()),
    };
    (course, capital(&name))
}

/// "essay" as "Essay", but "iClicker" as it is.
fn capital(name: &str) -> String {
    let word = name.split_whitespace().next().unwrap_or_default();
    let mut letters = name.chars();
    match letters.next() {
        Some(first) if word == word.to_lowercase() => first.to_uppercase().chain(letters).collect(),
        _ => name.into(),
    }
}
