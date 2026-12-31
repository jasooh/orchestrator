//! What is typed on the Relationship screen: lines to watch out for, dates
//! such as "Birthday Sep 23", and one page of notes.

use std::ops::Range;
use std::sync::LazyLock;

use chrono::{DateTime, Datelike, Days, NaiveDate, NaiveTime, TimeDelta, Utc, Weekday};
use regex::{Captures, Regex};
use rusqlite::{params, types::Type, Connection, Error, OptionalExtension, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{changes, store, typed};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Watch,
    Date,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Again {
    Never,
    Week,
    Year,
}

/// What a typed date means.
#[derive(Debug, Clone, PartialEq)]
pub struct Read {
    pub title: String,
    /// The first time it is, or `None` if no date is in it.
    pub first: Option<NaiveDate>,
    pub again: Again,
    pub time: Option<NaiveTime>,
    pub until: Option<NaiveTime>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub id: i64,
    pub kind: Kind,
    /// Exactly as it was typed.
    pub text: String,
    /// When it was first written, which keeps the order.
    pub made: DateTime<Utc>,
    /// The day it was typed on. "Mar 6" is the next one from there.
    pub typed: NaiveDate,
    /// `None` until the bell is pressed.
    #[serde(default)]
    pub remind: Option<bool>,
    #[serde(default)]
    pub gone: bool,
}

/// The first date that is written out, and where. It is the next one from a day
/// on if it has no year, and `None` if there is no such day.
pub(crate) fn date(text: &str, from: NaiveDate, yearly: bool) -> Option<(Option<NaiveDate>, Range<usize>)> {
    const MONTH: &str = r"(jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|june?|july?|aug(?:ust)?|sept?(?:ember)?|oct(?:ober)?|nov(?:ember)?|dec(?:ember)?)\b\.?";
    static FULL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(20\d\d)-(\d\d)-(\d\d)\b").unwrap());
    static MONTH_DAY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(
            r"(?i)\b(?:on\s+)?{MONTH}\s+(\d{{1,2}})(?:st|nd|rd|th)?\b(?:,?\s+((?:19|20)\d\d)\b)?"
        ))
        .unwrap()
    });
    static DAY_MONTH: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(
            r"(?i)\b(?:on\s+)?(\d{{1,2}})(?:st|nd|rd|th)?\s+{MONTH}(?:,?\s+((?:19|20)\d\d)\b)?"
        ))
        .unwrap()
    });
    // "Coffee with May 7 pm"
    static CLOCK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^\s*(?:[ap]\.?m\b|:\d\d)").unwrap());
    let a_time = |c: &Captures| c.get(0).is_some_and(|m| CLOCK.is_match(&text[m.end()..]));
    let full = FULL.captures(text).map(|c| (c, [1, 2, 3]));
    let (c, [year, month, day]) = full
        .or_else(|| {
            MONTH_DAY
                .captures_iter(text)
                .find(|c| !a_time(c))
                .map(|c| (c, [3, 1, 2]))
        })
        .or_else(|| DAY_MONTH.captures(text).map(|c| (c, [3, 2, 1])))?;
    let month = c[month].parse().unwrap_or_else(|_| number(&c[month]));
    let day: u32 = c[day].parse().unwrap_or(0);
    let found = match c.get(year) {
        Some(y) => {
            let year = y.as_str().parse().ok();
            year.and_then(|y| NaiveDate::from_ymd_opt(y, month, day))
        }
        None => coming(month, day, from, yearly),
    };
    Some((found, c.get(0)?.range()))
}

pub fn read(text: &str, typed: NaiveDate) -> Read {
    static WEEKDAY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)\b(?:(every)\s+|on\s+)?(mon|tue(?:s)?|wed(?:nes)?|thu(?:rs?)?|fri|sat(?:ur)?|sun)(?:day(s)?)?\b",
        )
        .unwrap()
    });
    static YEARLY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(?:every year|yearly)\b").unwrap());
    static WEEKLY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(?:weekly|every week)\b").unwrap());
    static EVERY_YEAR: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)birthday|\bbday\b|anniversary|valentine|christmas").unwrap());

    let mut rest = YEARLY.replace_all(text, " ").into_owned();
    let mut again = if rest != text || EVERY_YEAR.is_match(text) {
        Again::Year
    } else {
        Again::Never
    };
    let mut first = None;
    if let Some((found, at)) = date(&rest, typed, again == Again::Year) {
        first = found;
        if first.is_some() {
            rest.replace_range(at, " ");
        }
    } else if let Some(c) = WEEKDAY.captures(&rest) {
        let weekday: Weekday = c[2][..3].parse().expect("one of the seven");
        first = typed.iter_days().take(7).find(|d| d.weekday() == weekday);
        if c.get(1).or(c.get(3)).is_some() {
            again = Again::Week;
        }
        rest.replace_range(c.get(0).expect("the match").range(), " ");
    }
    if first.is_none() {
        return Read {
            title: text.trim().into(),
            first,
            again: Again::Never,
            time: None,
            until: None,
        };
    }
    let said = rest.trim().to_owned();
    if WEEKLY.is_match(&rest) {
        again = Again::Week;
        rest = WEEKLY.replace_all(&rest, " ").into_owned();
    }
    let (title, time, until) = typed::timed(&rest, text);
    let title = match (title.is_empty(), said.is_empty()) {
        (_, true) => text.trim().into(),
        (true, _) => said,
        _ => title,
    };
    Read {
        title,
        first,
        again,
        time,
        until,
    }
}

fn number(month: &str) -> u32 {
    let month: chrono::Month = month[..3].parse().expect("one of the twelve");
    month.number_from_month()
}

/// In a year without it, Feb 29 is a day early.
fn in_year(year: i32, month: u32, day: u32) -> Option<NaiveDate> {
    let eve = || NaiveDate::from_ymd_opt(year, 2, 28).filter(|_| (month, day) == (2, 29));
    NaiveDate::from_ymd_opt(year, month, day).or_else(eve)
}

/// The next one from a day on.
fn coming(month: u32, day: u32, from: NaiveDate, yearly: bool) -> Option<NaiveDate> {
    // Eight years can go by between two of Feb 29.
    let mut years = from.year()..from.year() + 9;
    years.find_map(|y| {
        let day = if yearly {
            in_year(y, month, day)
        } else {
            NaiveDate::from_ymd_opt(y, month, day)
        };
        day.filter(|d| *d >= from)
    })
}

impl Line {
    pub fn read(&self) -> Read {
        read(&self.text, self.typed)
    }

    /// The next time it is, today included.
    pub fn next(&self, today: NaiveDate) -> Option<NaiveDate> {
        let r = self.read();
        let first = r.first?;
        if first >= today {
            return Some(first);
        }
        match r.again {
            Again::Never => None,
            Again::Week => today.checked_add_days(Days::new((first - today).num_days().rem_euclid(7) as u64)),
            Again::Year => {
                // Feb 28 may stand for Feb 29, which only the text knows.
                let leap = NaiveDate::from_ymd_opt(2028, 1, 1).map(|d| read(&self.text, d).first);
                let leap = leap
                    .flatten()
                    .filter(|d| (d.month(), d.day()) == (2, 29))
                    .unwrap_or(first);
                coming(leap.month(), leap.day(), today, true)
            }
        }
    }

    pub fn on(&self, day: NaiveDate) -> bool {
        self.next(day) == Some(day)
    }

    /// Yearly ones do, until the bell says otherwise.
    pub fn reminds(&self) -> bool {
        let r = self.read();
        r.first.is_some() && self.remind.unwrap_or(r.again == Again::Year)
    }
}

pub(crate) const TABLE: &str = "
    CREATE TABLE IF NOT EXISTS lines (id INTEGER PRIMARY KEY, data TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS notes (id INTEGER PRIMARY KEY, text TEXT NOT NULL);";

fn every(db: &Connection) -> Result<Vec<Line>> {
    let mut all: Vec<Line> = db
        .prepare("SELECT data FROM lines")?
        .query_map([], |r| {
            let text: String = r.get(0)?;
            serde_json::from_str(&text).map_err(|e| Error::FromSqlConversionFailure(0, Type::Text, e.into()))
        })?
        .collect::<Result<_>>()?;
    all.sort_by_key(|l| (l.made, l.id));
    Ok(all)
}

pub fn all(db: &Connection, kind: Kind) -> Result<Vec<Line>> {
    let lines = every(db)?.into_iter();
    Ok(lines.filter(|l| l.kind == kind && !l.gone).collect())
}

fn value(line: &Line) -> Value {
    serde_json::to_value(line).expect("a line is plain data")
}

fn save(db: &Connection, before: Option<&Line>, line: &Line, now: DateTime<Utc>) -> Result<()> {
    store::atomically(db, || {
        db.execute(
            "INSERT OR REPLACE INTO lines (id, data) VALUES (?1, ?2)",
            params![line.id, value(line).to_string()],
        )?;
        let before = before.map(value);
        changes::record(
            db,
            "line",
            &line.id.to_string(),
            before.as_ref(),
            Some(&value(line)),
            now,
        )
    })
}

/// Writes a line. Without an ID it is a new one. Without text it goes, and with
/// text again it is back where it was. `today` is what "Mar 6" is read from.
pub fn write(
    db: &Connection,
    kind: Kind,
    id: Option<i64>,
    text: &str,
    today: NaiveDate,
    now: DateTime<Utc>,
) -> Result<()> {
    let text = text.trim();
    let before = every(db)?.into_iter().find(|l| Some(l.id) == id);
    let line = match (&before, text.is_empty()) {
        (None, true) => return Ok(()),
        (None, false) => Line {
            id: store::next_id(db)?,
            kind,
            text: text.into(),
            made: now,
            typed: today,
            remind: None,
            gone: false,
        },
        (Some(l), true) => Line {
            gone: true,
            ..l.clone()
        },
        (Some(l), false) => Line {
            text: text.into(),
            typed: if l.text == text { l.typed } else { today },
            gone: false,
            ..l.clone()
        },
    };
    save(db, before.as_ref(), &line, now)
}

pub fn remind(db: &Connection, id: i64, on: bool, now: DateTime<Utc>) -> Result<()> {
    let Some(before) = every(db)?.into_iter().find(|l| l.id == id) else {
        return Ok(());
    };
    let line = Line {
        remind: Some(on),
        ..before.clone()
    };
    save(db, Some(&before), &line, now)
}

/// Text with a few tags, as the editor writes it. The editor also decides what
/// it takes back in.
pub fn note(db: &Connection) -> Result<String> {
    let text = db.query_row("SELECT text FROM notes WHERE id = 1", [], |r| r.get(0));
    Ok(text.optional()?.unwrap_or_default())
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Version {
    pub at: DateTime<Utc>,
    pub text: String,
}

/// What the page said before, the newest first.
pub fn note_versions(db: &Connection) -> Result<Vec<Version>> {
    let mut last = note(db)?;
    let mut old = vec![];
    for c in changes::of(db, "note", "1")?.into_iter().rev() {
        let text = c.value.as_str().unwrap_or_default().to_owned();
        if c.field == "text" && text != last && !text.is_empty() {
            last.clone_from(&text);
            old.push(Version { at: c.at, text });
        }
    }
    Ok(old)
}

pub fn set_note(db: &Connection, text: &str, now: DateTime<Utc>) -> Result<()> {
    store::atomically(db, || {
        let before = json!({ "text": note(db)? });
        if before["text"] == text {
            return Ok(());
        }
        db.execute("INSERT OR REPLACE INTO notes (id, text) VALUES (1, ?1)", [text])?;
        changes::replace_recent(db, "note", "1", now - TimeDelta::minutes(10))?;
        changes::record(db, "note", "1", Some(&before), Some(&json!({ "text": text })), now)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    const TODAY: &str = "2027-02-04";

    #[test]
    fn a_line_is_a_name_and_maybe_a_date() {
        use Again::*;
        for (text, title, first, again) in [
            ("Valentine’s Day Feb 14", "Valentine’s Day", Some("2027-02-14"), Year),
            ("Concert Mar 6", "Concert", Some("2027-03-06"), Never),
            ("Concert March 6th, 2028", "Concert", Some("2028-03-06"), Never),
            ("Anniversary 12 June", "Anniversary", Some("2027-06-12"), Year),
            ("Birthday Sep 23", "Birthday", Some("2027-09-23"), Year),
            ("Bday: Jan 3", "Bday", Some("2028-01-03"), Year),
            ("Anniversary Jun 12 2024", "Anniversary", Some("2024-06-12"), Year),
            ("Trip 2027-05-01", "Trip", Some("2027-05-01"), Never),
            ("Market May 1 every year", "Market", Some("2027-05-01"), Year),
            ("Dinner Friday", "Dinner", Some("2027-02-05"), Never),
            ("Dinner Thu", "Dinner", Some("2027-02-04"), Never),
            ("Call every Sunday", "Call", Some("2027-02-07"), Week),
            ("Call Sundays", "Call", Some("2027-02-07"), Week),
            ("Dentist Feb 30", "Dentist Feb 30", None, Never),
            ("Tulips, not roses", "Tulips, not roses", None, Never),
            ("Marching 4 miles", "Marching 4 miles", None, Never),
            ("Monet show", "Monet show", None, Never),
            ("Feb 14", "Feb 14", Some("2027-02-14"), Never),
        ] {
            let r = read(text, d(TODAY));
            assert_eq!(
                (r.title.as_str(), r.first, r.again),
                (title, first.map(d), again),
                "{text}"
            );
        }
        let r = read("Dinner Mar 6 7-9 pm", d(TODAY));
        let time = |h| NaiveTime::from_hms_opt(h, 0, 0);
        assert_eq!((r.title.as_str(), r.time, r.until), ("Dinner", time(19), time(21)));
    }

    fn line(text: &str) -> Line {
        Line {
            id: 1,
            kind: Kind::Date,
            text: text.into(),
            made: "2027-02-04T12:00:00Z".parse().unwrap(),
            typed: d(TODAY),
            remind: None,
            gone: false,
        }
    }

    #[test]
    fn the_next_one() {
        let next = |text: &str, today: &str| line(text).next(d(today)).map(|d| d.to_string());
        assert_eq!(next("Birthday Sep 23", "2027-09-23").as_deref(), Some("2027-09-23"));
        assert_eq!(next("Birthday Sep 23", "2027-09-24").as_deref(), Some("2028-09-23"));
        assert_eq!(next("Anniversary Jun 12 2024", TODAY).as_deref(), Some("2027-06-12"));
        assert_eq!(next("Concert Mar 6", "2027-03-07"), None, "over");
        assert_eq!(next("Call every Sunday", "2027-03-01").as_deref(), Some("2027-03-07"));
        assert_eq!(next("Nothing", TODAY), None);
        // Three years out of four have no Feb 29.
        let leap = "Birthday Feb 29";
        assert_eq!(next(leap, TODAY).as_deref(), Some("2027-02-28"));
        assert_eq!(next(leap, "2027-03-01").as_deref(), Some("2028-02-29"));
        assert_eq!(next("Birthday Feb 29 2004", TODAY).as_deref(), Some("2027-02-28"));
        assert!(line(leap).on(d("2027-02-28")) && !line(leap).on(d("2028-02-28")));
    }

    #[test]
    fn yearly_ones_remind_until_told_not_to() {
        assert!(line("Birthday Sep 23").reminds() && !line("Concert Mar 6").reminds());
        let told = |text: &str, on| Line {
            remind: Some(on),
            ..line(text)
        };
        assert!(told("Concert Mar 6", true).reminds() && !told("Birthday Sep 23", false).reminds());
        assert!(!told("Concert", true).reminds(), "of what?");
    }

    #[test]
    fn lines_keep_their_place_and_are_recorded() {
        let db = store::open(std::path::Path::new(":memory:"), &store::Key([0; 32])).unwrap();
        let now = |s: u32| format!("2027-02-04T12:00:{s:02}Z").parse().unwrap();
        let put = |id, text: &str, s| write(&db, Kind::Watch, id, text, d(TODAY), now(s)).unwrap();
        let texts = || {
            let all = all(&db, Kind::Watch).unwrap();
            all.into_iter().map(|l| l.text).collect::<Vec<_>>()
        };
        for (s, text) in ["Peanuts", " ", "Being late ", "Surprises"].iter().enumerate() {
            put(None, text, s as u32);
        }
        assert_eq!(texts(), ["Peanuts", "Being late", "Surprises"]);
        let late = all(&db, Kind::Watch).unwrap()[1].id;
        put(Some(late), "", 5);
        assert_eq!(texts(), ["Peanuts", "Surprises"]);
        put(Some(late), "Being late", 6);
        assert_eq!(texts(), ["Peanuts", "Being late", "Surprises"]);
        assert_eq!(all(&db, Kind::Date).unwrap(), []);

        assert_eq!(note(&db).unwrap(), "");
        set_note(&db, "<p>Coffee</p>", now(7)).unwrap();
        assert_eq!(note(&db).unwrap(), "<p>Coffee</p>");
        let kinds: Vec<_> = changes::since(&db, 0).unwrap().into_iter().map(|c| c.kind).collect();
        assert!(kinds.contains(&"line".to_owned()) && kinds.contains(&"note".to_owned()));
    }

    #[test]
    fn typing_a_note_is_one_change_at_a_time() {
        let db = store::open(std::path::Path::new(":memory:"), &store::Key([0; 32])).unwrap();
        let at = |m: u32| format!("2027-02-04T12:{m:02}:00Z").parse().unwrap();
        for (m, text) in [(0, "T"), (1, "Tu"), (4, "Tulips"), (30, "Tulips!")] {
            set_note(&db, text, at(m)).unwrap();
        }
        let kept: Vec<_> = changes::since(&db, 0).unwrap().into_iter().map(|c| c.value).collect();
        assert_eq!(kept, [json!("Tulips"), json!("Tulips!")]);
    }

    #[test]
    fn an_edited_date_is_read_from_the_day_of_the_edit() {
        let db = store::open(std::path::Path::new(":memory:"), &store::Key([0; 32])).unwrap();
        let now = "2027-02-04T12:00:00Z".parse().unwrap();
        write(&db, Kind::Date, None, "Concert Mar 6", d(TODAY), now).unwrap();
        let id = all(&db, Kind::Date).unwrap()[0].id;
        write(&db, Kind::Date, Some(id), "Concert Feb 6", d("2027-05-01"), now).unwrap();
        let first = || all(&db, Kind::Date).unwrap()[0].read().first;
        assert_eq!(first(), Some(d("2028-02-06")));
    }
}
