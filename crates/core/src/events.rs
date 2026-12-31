//! Things typed into the calendar, such as "Volleyball 7 pm weekly".

use chrono::{DateTime, NaiveDate, TimeDelta, Utc};
use chrono_tz::America::Toronto;
use rusqlite::{params, types::Type, Connection, Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{changes, store, typed};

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

impl Event {
    /// Whether it is on this day.
    pub fn on(&self, day: NaiveDate) -> bool {
        let on = || match typed::again(&self.text, self.day) {
            Some(again) => again.on(self.day, day),
            None => day == self.day,
        };
        day >= self.day && !self.skips.contains(&day) && on()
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

pub fn find(db: &Connection, id: i64) -> Result<Option<Event>> {
    Ok(all(db)?.into_iter().find(|e| e.id == id))
}

fn save(db: &Connection, id: i64, after: Option<&Event>, now: DateTime<Utc>) -> Result<()> {
    store::atomically(db, || {
        let before = find(db, id)?;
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

/// Writes a line on a day, or on the one it names. Without an ID it is a new
/// one, and without text it goes. An ID that is gone brings it back. Gives its
/// ID.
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
    let before = find(db, id)?;
    let today = now.with_timezone(&Toronto).date_naive();
    let (named, text) = typed::place(text, day, today);
    let again = |text: &str, from| typed::again(text, from);
    let from = match (named, &before) {
        (Some(named), _) => named,
        // Editing a later week of a weekly one doesn't move its start.
        (None, Some(e)) if again(&text, e.day).is_some() || again(&e.text, e.day).is_none() => e.day,
        _ => day,
    };
    let event = Event {
        id,
        day: again(&text, from).map_or(from, |a| a.first(from)),
        text,
        skips: before.map(|e| e.skips).unwrap_or_default(),
    };
    save(db, id, Some(&event), now)?;
    Ok(Some(id))
}

/// What an event was before a change, or `None` if there was none.
pub type Was = (i64, Option<Event>);

/// Puts one on another day. Of something that comes again only this day goes
/// there, as an event of its own. Gives what was before, and the one it is now.
pub fn move_to(
    db: &Connection,
    id: i64,
    day: NaiveDate,
    to: NaiveDate,
    now: DateTime<Utc>,
) -> Result<Option<(Vec<Was>, Event)>> {
    let Some(before) = find(db, id)? else {
        return Ok(None);
    };
    store::atomically(db, || {
        if typed::again(&before.text, before.day).is_none() {
            let moved = Event {
                day: to,
                ..before.clone()
            };
            save(db, id, Some(&moved), now)?;
            return Ok(Some((vec![(id, Some(before))], moved)));
        }
        skip(db, id, day, true, now)?;
        let one = Event {
            id: store::next_id(db)?,
            text: typed::once(&before.text, before.day),
            day: to,
            skips: vec![],
        };
        save(db, one.id, Some(&one), now)?;
        Ok(Some((vec![(id, Some(before)), (one.id, None)], one)))
    })
}

pub fn put_back(db: &Connection, was: &[Was], now: DateTime<Utc>) -> Result<()> {
    store::atomically(db, || was.iter().try_for_each(|(id, e)| save(db, *id, e.as_ref(), now)))
}

/// One that you deleted, as it was, and the last day that it was for.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Gone {
    pub event: Event,
    pub last: Option<NaiveDate>,
}

/// Found among the changes, where nothing is lost.
pub fn deleted(db: &Connection) -> Result<Vec<Gone>> {
    let ids: Vec<String> = db
        .prepare(
            "SELECT item FROM changes WHERE kind = 'event' AND CAST(item AS INTEGER) NOT IN (SELECT id FROM events)
             GROUP BY item ORDER BY min(seq)",
        )?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_>>()?;
    let mut found = vec![];
    for id in ids {
        let (mut now, mut made, mut gone) = (Map::new(), None, None);
        for c in changes::of(db, "event", &id)? {
            if !c.field.is_empty() {
                made.get_or_insert(c.at);
                now.insert(c.field, c.value);
            } else if let Some(made) = made.take() {
                // One that was taken back at once never was.
                let was = std::mem::take(&mut now);
                gone = (c.at - made > TimeDelta::minutes(1)).then_some(was);
            }
        }
        let event = gone.and_then(|g| serde_json::from_value::<Event>(Value::Object(g)).ok());
        found.extend(event.map(|event| Gone {
            last: typed::again(&event.text, event.day).map_or(Some(event.day), |a| a.last()),
            event,
        }));
    }
    Ok(found)
}

/// Takes one week of a weekly event out, or puts it back.
pub fn skip(db: &Connection, id: i64, day: NaiveDate, out: bool, now: DateTime<Utc>) -> Result<()> {
    let Some(mut event) = find(db, id)? else {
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
    use chrono::NaiveTime;

    use super::*;
    use crate::typed::read;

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
        let t = read(text, "2027-02-04".parse().unwrap());
        let show = |t: Option<NaiveTime>| t.map(|t| t.format("%H:%M").to_string());
        (t.title, show(t.time), show(t.until), t.again.is_some())
    }

    /// What a line typed on Thursday, February 4 becomes: its title, first day
    /// and time, and how often it is.
    fn becomes(text: &str) -> String {
        let db = store::open(std::path::Path::new(":memory:"), &store::Key([0; 32])).unwrap();
        let now = "2027-02-04T19:10:00Z".parse().unwrap();
        set(&db, None, "2027-02-04".parse().unwrap(), text, now).unwrap();
        let e = all(&db).unwrap().remove(0);
        let t = read(&e.text, e.day);
        let clock = |t: NaiveTime| t.format("%H:%M").to_string();
        let mut is = format!("{} | {}", t.title, e.day.format("%a %b %-d"));
        if let Some(from) = t.time {
            is += &format!(" {}", clock(from));
        }
        if let Some(until) = t.until {
            is += &format!("-{}", clock(until));
        }
        t.again.map_or(is.clone(), |a| format!("{is} | {}", a.words()))
    }

    #[test]
    fn times_without_am_or_pm() {
        for (text, is) in [
            ("Office hours 1:30-2:30", "Office hours | Thu Feb 4 13:30-14:30"),
            ("Dinner 6:30", "Dinner | Thu Feb 4 18:30"),
            ("Dentist 9:15", "Dentist | Thu Feb 4 09:15"),
            ("Dentist 8:00", "Dentist | Thu Feb 4 08:00"),
            ("Movie 7:59", "Movie | Thu Feb 4 19:59"),
            ("Dentist 11:59", "Dentist | Thu Feb 4 11:59"),
            ("Lunch 12:15", "Lunch | Thu Feb 4 12:15"),
            // Written as on a clock of 24 hours.
            ("Run 07:30", "Run | Thu Feb 4 07:30"),
            ("Dinner 18:30-20:00", "Dinner | Thu Feb 4 18:30-20:00"),
            // What it is says which half of the day.
            ("Morning run 6:30", "Morning run | Thu Feb 4 06:30"),
            ("Breakfast 7:30", "Breakfast | Thu Feb 4 07:30"),
            ("Dinner at 8", "Dinner | Thu Feb 4 20:00"),
            ("Party 9-1", "Party | Thu Feb 4 21:00"),
            ("Night shift 11-7", "Night shift | Thu Feb 4 23:00"),
            // Only numbers.
            ("Study STAT 2-4", "Study STAT | Thu Feb 4 14:00-16:00"),
            ("Shift 9-5", "Shift | Thu Feb 4 09:00-17:00"),
            ("Shift 10 to 6", "Shift | Thu Feb 4 10:00-18:00"),
            ("Class 11-1", "Class | Thu Feb 4 11:00-13:00"),
            ("Lunch 12-1", "Lunch | Thu Feb 4 12:00-13:00"),
            ("Climbing 7:30-9", "Climbing | Thu Feb 4 19:30-21:00"),
            ("Shift 9 am-5", "Shift | Thu Feb 4 09:00-17:00"),
            ("Library 9 until 5", "Library | Thu Feb 4 09:00-17:00"),
            ("Dinner at 7", "Dinner | Thu Feb 4 19:00"),
            ("Dinner 7", "Dinner 7 | Thu Feb 4"),
            // By name.
            ("Lunch at noon", "Lunch | Thu Feb 4 12:00"),
            ("Lunch noon-1", "Lunch | Thu Feb 4 12:00-13:00"),
            ("Gym 10-noon", "Gym | Thu Feb 4 10:00-12:00"),
            ("Party midnight", "Party | Thu Feb 4 23:59"),
            ("Party 9 pm-midnight", "Party | Thu Feb 4 21:00-23:59"),
            ("Midnight snack 11 pm", "Midnight snack | Thu Feb 4 23:00"),
        ] {
            assert_eq!(becomes(text), is, "{text}");
        }
    }

    #[test]
    fn numbers_that_are_no_times() {
        for text in [
            "Read chapters 2-4",
            "Read ch. 3-5",
            "Problems 1-5",
            "Labs 2-4",
            "Pages 10-12 of the notes",
            "Study 2-3 hours",
            "Walk 5-10 km",
            "Dinner for 6-8 people",
            "Call 519-555-0100",
            "A1-3",
            "Read PHYS 121",
            "Lunch at 5 Main St",
            "Study until midnight",
        ] {
            assert_eq!(becomes(text), format!("{text} | Thu Feb 4"));
        }
        assert_eq!(becomes("1-1 with Ana 3 pm"), "1-1 with Ana | Thu Feb 4 15:00");
        assert_eq!(
            becomes("Read chapters 2-4 3-5"),
            "Read chapters 2-4 | Thu Feb 4 15:00-17:00"
        );
        assert_eq!(becomes("CS 241 2-4"), "CS 241 | Thu Feb 4 14:00-16:00");
    }

    #[test]
    fn a_day_in_the_words_is_where_it_goes() {
        for (text, is) in [
            ("Dentist friday 10am", "Dentist | Fri Feb 5 10:00"),
            ("Dentist Thu 10 am", "Dentist | Thu Feb 4 10:00"),
            ("Dentist Wed 10 am", "Dentist | Wed Feb 10 10:00"),
            ("Dentist next Friday 10am", "Dentist | Fri Feb 12 10:00"),
            ("Dentist tomorrow 10am", "Dentist | Fri Feb 5 10:00"),
            ("Movie tonight at 8", "Movie tonight | Thu Feb 4 20:00"),
            ("Dentist Feb 12 10 am", "Dentist | Fri Feb 12 10:00"),
            ("Dentist on Fri, Feb 12 at 10", "Dentist | Fri Feb 12 10:00"),
            ("Dentist 12 March 9:15", "Dentist | Fri Mar 12 09:15"),
            (
                "Dentist, Feb 12, 10 am, bring card",
                "Dentist, bring card | Fri Feb 12 10:00",
            ),
            ("Dentist the 12th at 10", "Dentist | Fri Feb 12 10:00"),
            ("Dentist Friday the 12th (10 am)", "Dentist | Fri Feb 12 10:00"),
            ("Dentist Friday 12th 10 am", "Dentist | Fri Feb 12 10:00"),
            ("Dentist on the 3rd", "Dentist | Wed Mar 3"),
            ("Sunday market 9-1", "Sunday market | Sun Feb 7 09:00-13:00"),
            ("Good Friday Mar 26", "Good Friday | Fri Mar 26"),
            ("Coffee with May 7 pm", "Coffee with May | Thu Feb 4 19:00"),
            ("Concert 2027-03-06 7-9 pm", "Concert | Sat Mar 6 19:00-21:00"),
            ("Call home by Sunday", "Call home | Sun Feb 7"),
            // A few days ago is likelier than next year.
            ("Haircut Feb 1", "Haircut | Mon Feb 1"),
            ("Flight Dec 20", "Flight | Mon Dec 20"),
            // Nothing else is in it.
            ("Friday", "Friday | Fri Feb 5"),
            // Not a day.
            ("Black Friday shopping", "Black Friday shopping | Thu Feb 4"),
            ("Dentist Feb 30", "Dentist Feb 30 | Thu Feb 4"),
            ("Meet on the 5th floor", "Meet on the 5th floor | Thu Feb 4"),
            ("3rd date", "3rd date | Thu Feb 4"),
            ("Marching band 7 pm", "Marching band | Thu Feb 4 19:00"),
            // The day is the last one, and the words say so.
            ("Exhibition until Apr 2", "Exhibition until Apr 2 | Fri Apr 2"),
        ] {
            assert_eq!(becomes(text), is, "{text}");
        }
    }

    #[test]
    fn what_comes_again() {
        for (text, is) in [
            ("Gym every tuesday 6pm", "Gym | Tue Feb 9 18:00 | weekly"),
            ("Gym Tuesdays 6pm", "Gym | Tue Feb 9 18:00 | weekly"),
            ("Gym Tuesday 6pm weekly", "Gym | Tue Feb 9 18:00 | weekly"),
            ("Gym weekly 6pm", "Gym | Thu Feb 4 18:00 | weekly"),
            ("Tutorial 4:30pm Tue/Thu", "Tutorial | Thu Feb 4 16:30 | Tue/Thu"),
            ("Gym Mon Wed Fri 7am", "Gym | Fri Feb 5 07:00 | Mon/Wed/Fri"),
            ("Gym MWF 7am", "Gym | Fri Feb 5 07:00 | Mon/Wed/Fri"),
            ("Gym Tuesdays and Thursdays 6 pm", "Gym | Thu Feb 4 18:00 | Tue/Thu"),
            ("Shift Mon-Fri 9-5", "Shift | Thu Feb 4 09:00-17:00 | weekdays"),
            ("Shift weekdays 9-5", "Shift | Thu Feb 4 09:00-17:00 | weekdays"),
            ("Gym Sunday mornings at 7", "Gym | Sun Feb 7 07:00 | weekly"),
            (
                "Intramurals Tue/Thu nights 9-11",
                "Intramurals | Thu Feb 4 21:00-23:00 | Tue/Thu",
            ),
            ("Run every morning at 7", "Run | Thu Feb 4 07:00 | daily"),
            ("Shift every weekend 9-5", "Shift | Sat Feb 6 09:00-17:00 | Sat/Sun"),
            ("Vitamins daily", "Vitamins | Thu Feb 4 | daily"),
            ("Vitamins every day 9 am", "Vitamins | Thu Feb 4 09:00 | daily"),
            ("Tutorial 4:30pm biweekly", "Tutorial | Thu Feb 4 16:30 | every 2 weeks"),
            ("Tutorial every 2 weeks", "Tutorial | Thu Feb 4 | every 2 weeks"),
            (
                "Tutorial every two weeks on Monday",
                "Tutorial | Mon Feb 8 | every 2 weeks",
            ),
            (
                "Tutorial every other Monday 3-4",
                "Tutorial | Mon Feb 8 15:00-16:00 | every 2 weeks",
            ),
            (
                "Water the plants every 3 days",
                "Water the plants | Thu Feb 4 | every 3 days",
            ),
            ("Budget monthly", "Budget | Thu Feb 4 | monthly"),
            ("Renew card every year", "Renew card | Thu Feb 4 | yearly"),
            ("Yoga weekly from Feb 12 6pm", "Yoga | Fri Feb 12 18:00 | weekly"),
            (
                "Yoga every Tuesday starting Mar 1 6pm",
                "Yoga | Tue Mar 2 18:00 | weekly",
            ),
            (
                "Group meeting 3pm weekly until Apr 2",
                "Group meeting | Thu Feb 4 15:00 | weekly until Apr 2",
            ),
            (
                "Gym every Tue and Thu until March 30, 6-7",
                "Gym | Thu Feb 4 18:00-19:00 | Tue/Thu until Mar 30",
            ),
            (
                "Piano Mondays 5pm for 6 weeks",
                "Piano | Mon Feb 8 17:00 | weekly until Mar 21",
            ),
            (
                "Exam prep daily until Friday 6pm",
                "Exam prep | Thu Feb 4 18:00 | until Feb 5",
            ),
            // From one day to another.
            ("Reading week Feb 15-19", "Reading week | Mon Feb 15 | until Feb 19"),
            ("Trip Mar 30 to Apr 2", "Trip | Tue Mar 30 | until Apr 2"),
            ("Trip 19-21 Feb", "Trip | Fri Feb 19 | until Feb 21"),
            ("Hackathon Fri-Sun", "Hackathon | Fri Feb 5 | until Feb 7"),
            ("Dinner Mar 6 - 7 pm", "Dinner | Sat Mar 6 19:00"),
        ] {
            assert_eq!(becomes(text), is, "{text}");
        }
    }

    #[test]
    fn the_days_of_what_comes_again() {
        let on = |text: &str, first: &str, days: &str| {
            let d = |d: &str| format!("2027-{d}").parse::<NaiveDate>().unwrap();
            let e = Event {
                id: 1,
                text: text.into(),
                day: d(first),
                skips: vec![],
            };
            let all: Vec<_> = d("01-25").iter_days().take(80).filter(|d| e.on(*d)).collect();
            let all: Vec<_> = all.iter().map(|d| d.format("%m-%d").to_string()).collect();
            assert_eq!(all.join(" "), days, "{text}");
        };
        on("Gym Tue/Thu until Feb 18", "02-04", "02-04 02-09 02-11 02-16 02-18");
        on("Lab biweekly until Mar 20", "02-04", "02-04 02-18 03-04 03-18");
        // The weeks count from Monday on.
        on(
            "Lab every other week Tue/Thu until Mar 6",
            "02-04",
            "02-04 02-16 02-18 03-02 03-04",
        );
        on("Prep daily until Feb 7", "02-04", "02-04 02-05 02-06 02-07");
        on("Plants every 3 days until Feb 14", "02-04", "02-04 02-07 02-10 02-13");
        on("Rent monthly", "01-31", "01-31 02-28 03-31");
        on("Trip Feb 19-21", "02-19", "02-19 02-20 02-21");
        // One that an older app put on the day it was typed.
        on("Gym every tuesday until Mar 1", "02-04", "02-09 02-16 02-23");
        on("Dentist friday 10am", "02-04", "02-04");
    }

    #[test]
    fn one_goes_to_another_day_and_back() {
        let db = store::open(std::path::Path::new(":memory:"), &store::Key([0; 32])).unwrap();
        let day = |d: &str| format!("2027-02-{d}").parse::<NaiveDate>().unwrap();
        let now = "2027-02-04T19:10:00Z".parse().unwrap();
        let days = |name: &str| {
            let all = all(&db).unwrap();
            let on = |d: &NaiveDate| all.iter().any(|e| e.text.starts_with(name) && e.on(*d));
            let days = day("01").iter_days().take(28).filter(on);
            days.map(|d| d.format("%d").to_string()).collect::<Vec<_>>().join(" ")
        };
        let id = set(&db, None, day("04"), "Dentist 10 am", now).unwrap().unwrap();
        let (was, _) = move_to(&db, id, day("04"), day("09"), now).unwrap().unwrap();
        assert_eq!(days("Dentist"), "09");
        put_back(&db, &was, now).unwrap();
        assert_eq!(days("Dentist"), "04");

        let id = set(&db, None, day("04"), "Volleyball 7 pm weekly", now)
            .unwrap()
            .unwrap();
        skip(&db, id, day("18"), true, now).unwrap();
        let (was, one) = move_to(&db, id, day("11"), day("12"), now).unwrap().unwrap();
        assert_eq!(
            (days("Volleyball").as_str(), one.text.as_str()),
            ("04 12 25", "Volleyball 7 pm")
        );
        put_back(&db, &was, now).unwrap();
        assert_eq!(days("Volleyball"), "04 11 25");
        assert_eq!(all(&db).unwrap().len(), 2, "nothing is left of the one that moved");

        // Deleted as a whole, it comes back without the skipped week.
        let was = [(id, find(&db, id).unwrap())];
        set(&db, Some(id), day("11"), "", now).unwrap();
        assert_eq!(days("Volleyball"), "");
        put_back(&db, &was, now).unwrap();
        assert_eq!(days("Volleyball"), "04 11 25");
        assert_eq!(move_to(&db, 5, day("11"), day("12"), now).unwrap(), None);
    }

    #[test]
    fn what_was_deleted_can_be_found() {
        let db = store::open(std::path::Path::new(":memory:"), &store::Key([0; 32])).unwrap();
        let day = |d: &str| format!("2027-02-{d}").parse::<NaiveDate>().unwrap();
        let at = |t: &str| format!("2027-02-04T{t}Z").parse::<DateTime<Utc>>().unwrap();
        let add = |text: &str, t: &str| set(&db, None, day("04"), text, at(t)).unwrap().unwrap();
        let delete = |id: i64, t: &str| set(&db, Some(id), day("04"), "", at(t)).unwrap();
        let weekly = add("Volleyball 7 pm weekly", "10:00:00");
        skip(&db, weekly, day("11"), true, at("10:01:00")).unwrap();
        add("Dentist 10 am", "10:02:00");
        let course = add("First aid daily until Feb 9", "10:03:00");
        assert_eq!(deleted(&db).unwrap(), []);
        delete(weekly, "12:00:00");
        delete(course, "12:00:01");
        // Taken back at once, so it never was.
        let wrong = add("Dentst 9 am", "12:30:00");
        delete(wrong, "12:30:05");
        let found = deleted(&db).unwrap();
        let said: Vec<_> = found.iter().map(|g| (g.event.text.as_str(), g.last)).collect();
        assert_eq!(
            said,
            [
                ("Volleyball 7 pm weekly", None),
                ("First aid daily until Feb 9", Some(day("09")))
            ]
        );
        assert_eq!(found[0].event.skips, [day("11")]);
        put_back(&db, &[(weekly, Some(found[0].event.clone()))], at("13:00:00")).unwrap();
        assert_eq!(deleted(&db).unwrap().len(), 1);
        assert_eq!(all(&db).unwrap().len(), 2);
        // Deleted on two devices.
        delete(weekly, "14:00:00");
        let mut again = changes::of(&db, "event", &weekly.to_string()).unwrap().pop().unwrap();
        (again.device, again.at) = ("other".into(), at("14:00:30"));
        changes::receive(&db, &again).unwrap();
        assert_eq!(deleted(&db).unwrap().len(), 2);
    }

    #[test]
    fn what_is_due_is_no_event() {
        use crate::term::Term;
        let day = |d: &str| format!("2027-{d}").parse::<NaiveDate>().unwrap();
        let courses = ["CS 241", "CS 246E", "ENGL 109", "PLAN 100"].map(String::from);
        let term = Term::from_code("1271").unwrap();
        let becomes = |text: &str| {
            let due = typed::due(text, day("02-04"), day("02-04"), &courses, term)?;
            let when = due.when.iter().map(|w| {
                let time = w.time.as_deref().unwrap_or_default();
                format!("{} {time}", w.day.format("%b %-d")).trim().to_owned()
            });
            let course = due.course.as_deref().unwrap_or("Other");
            Some(format!(
                "{course}: {} | {}",
                due.title,
                when.collect::<Vec<_>>().join(", ")
            ))
        };
        for (text, is) in [
            ("ENGL essay due 11:59pm", "ENGL 109: Essay | Feb 4 23:59"),
            ("ENGL 109 essay is due friday", "ENGL 109: Essay | Feb 5"),
            ("cs241 a3 due Feb 12 5 pm", "CS 241: A3 | Feb 12 17:00"),
            ("A3 due Friday at 5 CS 246e", "CS 246E: A3 | Feb 5 17:00"),
            ("Essay due midnight", "Other: Essay | Feb 4 23:59"),
            ("Library books due back Mar 1", "Other: Library books | Mar 1"),
            ("due Friday: lab report", "Other: Lab report | Feb 5"),
            // Two courses begin like that.
            ("CS essay due Friday", "Other: CS essay | Feb 5"),
            // A word, not a course.
            ("Plan trip, due Friday", "Other: Plan trip | Feb 5"),
            ("iClicker due", "Other: iClicker | Feb 4"),
            ("Deadline: scholarship Mar 1 noon", "Other: Scholarship | Mar 1 12:00"),
            ("Deadline for ENGL 109 topic Friday", "ENGL 109: Topic | Feb 5"),
            ("Drop deadline Feb 26", "Other: Drop deadline | Feb 26"),
            ("CS 241 due Friday", "CS 241: CS 241 | Feb 5"),
            (
                "Reflection due every Friday 5 pm until Feb 20",
                "Other: Reflection | Feb 5 17:00, Feb 12 17:00, Feb 19 17:00",
            ),
        ] {
            assert_eq!(becomes(text).as_deref(), Some(is), "{text}");
        }
        for text in [
            "Volleyball 7 pm weekly",
            "Overdue movie night",
            "No class due to snow",
            // It isn't in the term.
            "Passport renewal due Jun 3",
            "Vitamins due daily",
        ] {
            assert_eq!(becomes(text), None, "{text}");
        }
    }

    #[test]
    fn another_day_in_the_words_moves_it() {
        let db = store::open(std::path::Path::new(":memory:"), &store::Key([0; 32])).unwrap();
        let day = |d: &str| format!("2027-{d}").parse::<NaiveDate>().unwrap();
        let now = "2027-02-04T19:10:00Z".parse().unwrap();
        let is = || {
            let e = all(&db).unwrap().remove(0);
            (e.text.clone(), e.day)
        };
        let id = set(&db, None, day("02-04"), "Dentist 10 am", now).unwrap();
        set(&db, id, day("02-04"), "Dentist Friday 11 am", now).unwrap();
        assert_eq!(is(), ("Dentist 11 am".into(), day("02-05")));
        set(&db, id, day("02-05"), "Dentist 11:30 am", now).unwrap();
        assert_eq!(is(), ("Dentist 11:30 am".into(), day("02-05")));
        // Once more than once, its first day stays, or the first that fits.
        set(&db, id, day("02-05"), "Dentist 11:30 am weekly", now).unwrap();
        set(&db, id, day("02-19"), "Dentist Mondays 11:30 am", now).unwrap();
        assert_eq!(is(), ("Dentist Mondays 11:30 am".into(), day("02-08")));
        // Only once again: it is where you looked at it.
        set(&db, id, day("02-22"), "Dentist 11:30 am", now).unwrap();
        assert_eq!(is(), ("Dentist 11:30 am".into(), day("02-22")));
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
