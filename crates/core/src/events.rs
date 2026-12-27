//! Things typed into the calendar, such as "Volleyball 7 pm weekly".

use std::sync::LazyLock;

use chrono::{DateTime, Datelike, NaiveDate, NaiveTime, Utc};
use regex::Regex;
use rusqlite::{params, types::Type, Connection, Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{changes, store};

/// What a typed line means.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Typed {
    pub title: String,
    pub time: Option<NaiveTime>,
    pub until: Option<NaiveTime>,
    pub weekly: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub id: i64,
    /// Exactly as it was typed.
    pub text: String,
    /// The first day, if it is weekly.
    pub day: NaiveDate,
    /// Weeks that were taken out.
    #[serde(default)]
    pub skips: Vec<NaiveDate>,
}

pub fn read(text: &str) -> Typed {
    // Either "7", "7:30" with am or pm, or "19:15".
    static TIME: LazyLock<Regex> = LazyLock::new(|| {
        let clock = r"(\d{1,2})(?::([0-5]\d))?(?:\s*([ap])\.?m\b\.?)?";
        Regex::new(&format!(
            r"(?i)(?:\b(?:at|from)\s+)?\b{clock}(?:\s*(?:-|–|to)\s*{clock})?"
        ))
        .unwrap()
    });
    static WEEKLY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(?:weekly|every week)\b").unwrap());

    let weekly = WEEKLY.is_match(text);
    let mut title = WEEKLY.replace_all(text, " ").into_owned();
    let (mut time, mut until) = (None, None);
    for found in TIME.captures_iter(&title.clone()) {
        let part = |n: usize| found.get(n).map(|m| m.as_str());
        let half = |n: usize| part(n).map(|h| h.eq_ignore_ascii_case("p"));
        let end = part(4).and_then(|h| clock(h, part(5), half(6)));
        let start = match (part(4), half(3), half(6)) {
            // "7-9 pm": the first half of the day only if the second would be
            // over before it began, as in "11-1 pm".
            (Some(_), None, Some(pm)) => {
                let same = clock(&found[1], part(2), Some(pm));
                same.filter(|s| end.is_some_and(|e| *s < e))
                    .or(clock(&found[1], part(2), Some(!pm)))
            }
            (_, half, _) => clock(&found[1], part(2), half),
        };
        // One that goes on past midnight ends on another day.
        if let (Some(start), true) = (start, part(4).is_none() || end.is_some()) {
            (time, until) = (Some(start), end.filter(|e| *e > start));
            title.replace_range(found.get(0).expect("the match").range(), " ");
            break;
        }
    }
    let words = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let name = words.trim_matches([' ', ',', '-', '–', ';', ':']);
    Typed {
        title: if name.is_empty() { text.trim() } else { name }.to_owned(),
        time,
        until,
        weekly,
    }
}

/// `None` if there is no such time, or it is only a number.
fn clock(hour: &str, minute: Option<&str>, pm: Option<bool>) -> Option<NaiveTime> {
    let hour: u32 = hour.parse().ok()?;
    let hour = match pm {
        Some(pm) if (1..=12).contains(&hour) => hour % 12 + if pm { 12 } else { 0 },
        Some(_) => return None,
        None => minute.map(|_| hour)?,
    };
    NaiveTime::from_hms_opt(hour, minute.map_or(Some(0), |m| m.parse().ok())?, 0)
}

impl Event {
    /// Whether it is on this day.
    pub fn on(&self, day: NaiveDate) -> bool {
        let again = || day > self.day && day.weekday() == self.day.weekday() && read(&self.text).weekly;
        (day == self.day || again()) && !self.skips.contains(&day)
    }
}

pub(crate) const TABLE: &str = "CREATE TABLE IF NOT EXISTS events (id INTEGER PRIMARY KEY, data TEXT NOT NULL);";

fn json(e: &Event) -> Value {
    serde_json::to_value(e).expect("an event is plain data")
}

pub fn all(db: &Connection) -> Result<Vec<Event>> {
    db.prepare("SELECT data FROM events ORDER BY rowid")?
        .query_map([], |r| {
            let text: String = r.get(0)?;
            serde_json::from_str(&text).map_err(|e| Error::FromSqlConversionFailure(0, Type::Text, e.into()))
        })?
        .collect()
}

fn save(db: &Connection, id: i64, after: Option<&Event>, now: DateTime<Utc>) -> Result<()> {
    store::atomically(db, || {
        let before = all(db)?.into_iter().find(|e| e.id == id);
        match after {
            Some(e) => db.execute(
                "INSERT OR REPLACE INTO events (id, data) VALUES (?1, ?2)",
                params![id, json(e).to_string()],
            )?,
            None => db.execute("DELETE FROM events WHERE id = ?1", [id])?,
        };
        let (before, after) = (before.as_ref().map(json), after.map(json));
        changes::record(db, "event", &id.to_string(), before.as_ref(), after.as_ref(), now)
    })
}

/// Writes a line. Without an ID it is a new one, and without text it goes. An
/// ID that is gone brings it back. Gives its ID.
pub fn set(db: &Connection, id: Option<i64>, day: NaiveDate, text: &str, now: DateTime<Utc>) -> Result<Option<i64>> {
    let text = text.trim();
    let id = match id {
        Some(id) => id,
        None if text.is_empty() => return Ok(None),
        None => store::next_id(db)?,
    };
    if text.is_empty() {
        save(db, id, None, now)?;
        return Ok(None);
    }
    let before = all(db)?.into_iter().find(|e| e.id == id);
    let event = Event {
        id,
        text: text.into(),
        // Editing a later week of a weekly one doesn't move its start.
        day: before.as_ref().map_or(day, |e| e.day),
        skips: before.map(|e| e.skips).unwrap_or_default(),
    };
    save(db, id, Some(&event), now)?;
    Ok(Some(id))
}

/// Takes one week of a weekly event out, or puts it back.
pub fn skip(db: &Connection, id: i64, day: NaiveDate, out: bool, now: DateTime<Utc>) -> Result<()> {
    let Some(mut event) = all(db)?.into_iter().find(|e| e.id == id) else {
        return Ok(());
    };
    event.skips.retain(|d| *d != day);
    if out {
        event.skips.push(day);
    }
    save(db, id, Some(&event), now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_are_written_changed_taken_out_and_brought_back() {
        let db = store::open(std::path::Path::new(":memory:"), &store::Key([0; 32])).unwrap();
        let day = |d: &str| format!("2027-02-{d}").parse::<NaiveDate>().unwrap();
        let now = "2027-02-01T12:00:00Z".parse().unwrap();
        assert_eq!(set(&db, None, day("11"), "  ", now).unwrap(), None);
        let id = set(&db, None, day("11"), "Volleyball 7 pm weekly ", now)
            .unwrap()
            .unwrap();
        skip(&db, id, day("18"), true, now).unwrap();
        // Edited where it shows on the 25th.
        set(&db, Some(id), day("25"), "Volleyball 8 pm weekly", now).unwrap();
        let e = all(&db).unwrap().remove(0);
        assert_eq!(
            (e.text.as_str(), e.day, e.skips.as_slice()),
            ("Volleyball 8 pm weekly", day("11"), &[day("18")][..])
        );
        skip(&db, id, day("18"), false, now).unwrap();
        assert!(all(&db).unwrap()[0].on(day("18")));
        set(&db, Some(id), day("11"), "", now).unwrap();
        assert_eq!(all(&db).unwrap(), []);
        set(&db, Some(id), day("11"), "Volleyball 8 pm weekly", now).unwrap();
        assert_eq!(all(&db).unwrap()[0].id, id);
        assert!(changes::since(&db, 0)
            .unwrap()
            .iter()
            .any(|c| c.kind == "event" && c.field.is_empty()));
    }

    fn said(text: &str) -> (String, Option<String>, Option<String>, bool) {
        let t = read(text);
        let show = |t: Option<NaiveTime>| t.map(|t| t.format("%H:%M").to_string());
        (t.title, show(t.time), show(t.until), t.weekly)
    }

    #[test]
    fn a_line_is_a_name_and_maybe_a_time() {
        for (text, title, time, weekly) in [
            ("Volleyball 7 pm weekly", "Volleyball", Some("19:00"), true),
            ("9man tryouts 10 am", "9man tryouts", Some("10:00"), false),
            ("Drop-in 2:30pm", "Drop-in", Some("14:30"), false),
            ("Dentist 19:15", "Dentist", Some("19:15"), false),
            ("Reading week", "Reading week", None, false),
            ("Lunch 12 pm", "Lunch", Some("12:00"), false),
            ("Lunch 12 am", "Lunch", Some("00:00"), false),
            ("Party 13 pm", "Party 13 pm", None, false),
            ("7 PM gym, every week", "gym", Some("19:00"), true),
            ("Dinner at 6 p.m.", "Dinner", Some("18:00"), false),
            ("Score 3:75", "Score 3:75", None, false),
            ("7 pm", "7 pm", Some("19:00"), false),
        ] {
            assert_eq!(said(text), (title.into(), time.map(Into::into), None, weekly), "{text}");
        }
    }

    #[test]
    fn it_can_have_an_end() {
        for (text, from, until) in [
            ("Volleyball 7-9 pm", "19:00", Some("21:00")),
            ("Volleyball 7:30 pm - 9 pm", "19:30", Some("21:00")),
            ("Volleyball 11 am-1 pm", "11:00", Some("13:00")),
            ("Volleyball 11-1 pm", "11:00", Some("13:00")),
            ("Volleyball 19:00-21:00", "19:00", Some("21:00")),
            ("Volleyball 9 pm-1 am", "21:00", None),
        ] {
            assert_eq!(
                said(text),
                ("Volleyball".into(), Some(from.into()), until.map(Into::into), false),
                "{text}"
            );
        }
    }

    #[test]
    fn weekly_goes_on_except_where_it_was_taken_out() {
        let day = |d: &str| d.parse::<NaiveDate>().unwrap();
        let mut e = Event {
            id: 1,
            text: "Volleyball 7 pm weekly".into(),
            day: day("2027-03-04"),
            skips: vec![day("2027-03-18")],
        };
        // The clocks change on March 14.
        let on = |e: &Event| {
            ["02-25", "03-04", "03-05", "03-11", "03-18", "03-25"]
                .into_iter()
                .filter(|d| e.on(day(&format!("2027-{d}"))))
                .collect::<Vec<_>>()
        };
        assert_eq!(on(&e), ["03-04", "03-11", "03-25"]);
        e.text = "Volleyball 7 pm".into();
        assert_eq!(on(&e), ["03-04"]);
    }
}
