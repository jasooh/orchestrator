//! One day in order: classes, what is due, events and the time between.

use chrono::{Datelike, NaiveDate, NaiveTime, TimeDelta};
use serde::Serialize;

use crate::events::Event;
use crate::lessons::Lesson;
use crate::lines::{Again, Line};
use crate::own::Entry;
use crate::typed;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Class,
    Due,
    Exam,
    Event,
    /// From the Relationship screen.
    Date,
    /// Something of the Money screen. Never says what.
    Money,
    /// The same, if it should have been paid before.
    Late,
    /// Something that a site may mean this day for. You haven't confirmed it.
    Maybe,
    Free,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Item {
    pub kind: Kind,
    /// Such as "19:00". Without one it is for the whole day.
    pub start: Option<String>,
    pub end: Option<String>,
    pub title: String,
    pub course: Option<String>,
    pub place: Option<String>,
    /// The entry or event it is.
    pub id: Option<String>,
    pub done: bool,
    /// Such as "Weekly", if it comes again.
    pub often: Option<String>,
    /// Its site stops taking it then.
    pub closes: bool,
    /// What isn't confirmed is an exam.
    pub exam: bool,
}

/// Shorter gaps than this are not worth showing.
const SHORT: TimeDelta = TimeDelta::minutes(30);

pub fn items(day: NaiveDate, entries: &[Entry], lessons: &[Lesson], events: &[Event], dates: &[Line]) -> Vec<Item> {
    let mut all: Vec<Item> = vec![];
    for l in lessons.iter().filter(|l| meets(l, day)) {
        let m = &l.meeting;
        let kind = match m.kind.as_str() {
            "LEC" => "lecture",
            "TUT" => "tutorial",
            "LAB" => "lab",
            "SEM" => "seminar",
            _ => "class",
        };
        all.push(Item {
            start: Some(m.from.clone()),
            end: Some(m.until.clone()),
            title: format!("{} {kind}", l.course),
            course: Some(l.course.clone()),
            place: m.room.clone(),
            ..Item::new(Kind::Class)
        });
    }
    for e in entries.iter().filter(|e| !e.gone) {
        let Some(when) = e.by().filter(|w| w.day == day) else {
            continue;
        };
        all.push(Item {
            start: when.time.clone(),
            end: when.until.clone(),
            title: e.title.clone(),
            course: Some(e.course.clone()),
            place: e.room.clone(),
            id: Some(e.id.clone()),
            done: e.done,
            closes: e.closing,
            ..Item::new(if e.is_exam() { Kind::Exam } else { Kind::Due })
        });
    }
    for e in entries.iter().filter(|e| !e.gone && !e.done) {
        let other = e.maybe.iter().find(|m| m.when.day == day);
        // An announcement may have put it off until then.
        let known = e.by().is_some_and(|w| w.day == day);
        let mut told = e.told.iter().flat_map(|t| &t.days);
        let moved = told.find(|w| w.day == day).filter(|_| !known);
        let Some(when) = other.map(|m| &m.when).or(moved) else {
            continue;
        };
        let words = e.need.as_ref().and_then(|n| n.says.as_ref());
        all.push(Item {
            start: when.time.clone(),
            title: words.filter(|_| e.title.is_empty()).unwrap_or(&e.title).clone(),
            course: Some(e.course.clone()),
            place: other.and_then(|m| m.room.clone()),
            id: Some(e.id.clone()),
            exam: e.test,
            ..Item::new(Kind::Maybe)
        });
    }
    for e in events.iter().filter(|e| e.on(day)) {
        let typed = typed::read(&e.text, e.day);
        let show = |t: NaiveTime| t.format("%H:%M").to_string();
        all.push(Item {
            start: typed.time.map(show),
            end: typed.until.map(show),
            title: typed.title,
            id: Some(e.id.to_string()),
            often: typed.again.map(|a| a.brief()),
            ..Item::new(Kind::Event)
        });
    }
    for line in dates.iter().filter(|l| l.on(day)) {
        let typed = line.read();
        let show = |t: NaiveTime| t.format("%H:%M").to_string();
        all.push(Item {
            start: typed.time.map(show),
            end: typed.until.map(show),
            title: typed.title,
            id: Some(line.id.to_string()),
            often: (typed.again == Again::Week).then(|| "Weekly".into()),
            ..Item::new(Kind::Date)
        });
    }
    if all.iter().all(|i| i.kind != Kind::Maybe) {
        all.extend(free(&all));
    }
    sort(&mut all);
    all
}

/// Puts bills and paydays into a day.
pub fn add_money(all: &mut Vec<Item>, money: impl Iterator<Item = (&'static str, bool)>) {
    all.extend(money.map(|(title, done)| Item {
        title: title.into(),
        done,
        ..Item::new(if title.ends_with(" late") {
            Kind::Late
        } else {
            Kind::Money
        })
    }));
    sort(all);
}

fn sort(all: &mut [Item]) {
    // "HH:MM" sorts as text, and what has no time comes first.
    all.sort_by(|a, b| (&a.start, a.kind != Kind::Free, &a.title).cmp(&(&b.start, b.kind != Kind::Free, &b.title)));
}

impl Item {
    fn new(kind: Kind) -> Item {
        Item {
            kind,
            start: None,
            end: None,
            title: String::new(),
            course: None,
            place: None,
            id: None,
            done: false,
            often: None,
            closes: false,
            exam: false,
        }
    }
}

fn meets(l: &Lesson, day: NaiveDate) -> bool {
    let weekday = l.meeting.days.contains(&(day.weekday().number_from_monday() as u8));
    let mut dates = l.meeting.dates.iter();
    dates.any(|&(first, last)| (first..=last).contains(&day) && (weekday || first == last))
}

/// The time between two things that take time. A deadline takes none.
fn free(all: &[Item]) -> Vec<Item> {
    let mut busy: Vec<_> = all
        .iter()
        .filter(|i| i.kind != Kind::Due && i.start.is_some())
        .collect();
    busy.sort_by_key(|i| &i.start);
    let clock = |t: &str| NaiveTime::parse_from_str(t, "%H:%M").ok();
    let mut found = vec![];
    // When everything so far is over, or `None` if nobody knows.
    let mut over: Option<&String> = None;
    for (n, item) in busy.iter().enumerate() {
        let start = item.start.as_ref().expect("only those with a time");
        if let Some(end) = over.filter(|end| *end < start) {
            if clock(start).zip(clock(end)).is_some_and(|(s, e)| s - e >= SHORT) {
                found.push(Item {
                    start: Some(end.clone()),
                    end: Some(start.clone()),
                    title: "Free".into(),
                    ..Item::new(Kind::Free)
                });
            }
        }
        over = match (&item.end, over) {
            (None, _) => None,
            (Some(end), _) if n == 0 => Some(end),
            // It started after the unknown one, which may still be going on.
            (Some(end), None) => Some(end),
            (Some(end), Some(before)) => Some(end.max(before)),
        };
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lessons::Meeting;
    use crate::own::{Maybe, Need, Told, When};

    fn d(text: &str) -> NaiveDate {
        format!("2027-{text}").parse().unwrap()
    }

    fn class(course: &str, from: &str, until: &str) -> Lesson {
        Lesson {
            course: course.into(),
            meeting: Meeting {
                section: "001".into(),
                kind: "LEC".into(),
                days: vec![2, 4],
                dates: vec![(d("01-05"), d("02-12")), (d("02-22"), d("04-06"))],
                from: from.into(),
                until: until.into(),
                room: Some("MC 4021".into()),
            },
        }
    }

    fn event(id: i64, text: &str, day: &str) -> Event {
        Event {
            id,
            text: text.into(),
            day: d(day),
            skips: vec![],
        }
    }

    fn entry(title: &str, day: &str, time: Option<&str>, test: bool) -> Entry {
        let mut e = Entry::default();
        e.id = title.into();
        e.course = "CS 136".into();
        e.title = title.into();
        e.test = test;
        e.when = Some(When {
            day: d(day),
            time: time.map(Into::into),
            until: None,
        });
        e
    }

    fn brief(items: &[Item]) -> Vec<String> {
        let or = |t: &Option<String>| t.clone().unwrap_or_default();
        items
            .iter()
            .map(|i| format!("{}-{} {}", or(&i.start), or(&i.end), i.title))
            .collect()
    }

    #[test]
    fn day_order() {
        let lessons = [class("STAT 230", "14:30", "15:50"), class("CS 136", "10:00", "11:20")];
        let events = [
            event(1, "Volleyball 7 pm weekly", "01-07"),
            event(2, "Reading week", "02-04"),
        ];
        let entries = [
            entry("A3", "02-04", Some("23:59"), false),
            entry("A4", "02-05", None, false),
        ];
        assert_eq!(
            brief(&items(d("02-04"), &entries, &lessons, &events, &[])),
            [
                "- Reading week",
                "10:00-11:20 CS 136 lecture",
                "11:20-14:30 Free",
                "14:30-15:50 STAT 230 lecture",
                "15:50-19:00 Free",
                "19:00- Volleyball",
                "23:59- A3"
            ]
        );
    }

    #[test]
    fn what_only_closes_is_on_that_day() {
        let mut e = entry("Reflection 2", "02-04", Some("23:59"), false);
        e.closes = e.when.take();
        e.closing = true;
        let found = items(d("02-04"), &[e.clone()], &[], &[], &[]);
        let item = found.iter().find(|i| i.kind == Kind::Due).unwrap();
        assert_eq!((item.start.as_deref(), item.closes), (Some("23:59"), true));
        // It closes before the day that another site has.
        e.when = Some(When {
            day: d("02-06"),
            time: None,
            until: None,
        });
        assert_eq!(items(d("02-06"), &[e], &[], &[], &[]), []);
    }

    #[test]
    fn a_deadline_does_not_end_a_gap() {
        let lessons = [class("STAT 230", "14:30", "15:50"), class("CS 136", "10:00", "11:20")];
        let entries = [entry("A3", "02-04", Some("12:00"), false)];
        assert_eq!(
            brief(&items(d("02-04"), &entries, &lessons, &[], &[])),
            [
                "10:00-11:20 CS 136 lecture",
                "11:20-14:30 Free",
                "12:00- A3",
                "14:30-15:50 STAT 230 lecture"
            ]
        );
    }

    #[test]
    fn short_or_unknown_gaps_are_not_free() {
        let close = [class("CS 136", "10:00", "11:20"), class("STAT 230", "11:30", "12:20")];
        assert_eq!(items(d("02-04"), &[], &close, &[], &[]).len(), 2);
        // Nobody knows when an event without an end is over.
        let events = [event(1, "Gym 8 am", "02-04")];
        assert_eq!(items(d("02-04"), &[], &close, &events, &[]).len(), 3);
        // Two things at once: the longer one counts.
        let both = [
            class("CS 136", "10:00", "13:00"),
            class("STAT 230", "11:00", "11:30"),
            class("ENGL 119", "13:10", "14:00"),
        ];
        assert_eq!(items(d("02-04"), &[], &both, &[], &[]).len(), 3);
    }

    #[test]
    fn cancelled_class_dates_are_respected() {
        let lessons = [class("CS 136", "10:00", "11:20")];
        assert_eq!(items(d("02-16"), &[], &lessons, &[], &[]), []);
        assert_eq!(items(d("02-23"), &[], &lessons, &[], &[]).len(), 1);
        assert_eq!(
            items(d("02-24"), &[], &lessons, &[], &[]),
            [],
            "not a Tuesday or Thursday"
        );
    }

    #[test]
    fn exams_have_a_place_and_deleted_things_are_gone() {
        let mut exam = entry("Midterm", "02-10", Some("19:00"), true);
        exam.room = Some("MC 4021".into());
        exam.when.as_mut().unwrap().until = Some("20:50".into());
        let mut gone = entry("A3", "02-10", None, false);
        gone.gone = true;
        let all = items(d("02-10"), &[exam, gone], &[], &[], &[]);
        assert_eq!(all.len(), 1);
        assert_eq!(
            (all[0].kind, all[0].place.as_deref(), all[0].end.as_deref()),
            (Kind::Exam, Some("MC 4021"), Some("20:50"))
        );
    }

    #[test]
    fn a_day_with_something_unconfirmed_is_not_free() {
        let lessons = [class("STAT 230", "14:30", "15:50"), class("CS 136", "10:00", "11:20")];
        let mut test = entry("Test", "02-04", None, false);
        test.when = None;
        let may = |day: &str| Maybe {
            when: When {
                day: d(day),
                time: Some("16:30".into()),
                until: None,
            },
            room: Some("STC 0010".into()),
            seat: None,
        };
        test.maybe = ["02-04", "02-09"].map(may).into();
        test.need = Some(Need {
            says: Some("The test is on Feb 4 or Feb 9 at 4:30 pm".into()),
            days: vec![],
            later: true,
            old: false,
            line: true,
            noted: vec![],
            each: false,
            made: 0,
        });
        let on = |e: &Entry| brief(&items(d("02-04"), std::slice::from_ref(e), &lessons, &[], &[]));
        let classes = "10:00-11:20 CS 136 lecture, 14:30-15:50 STAT 230 lecture";
        assert_eq!(on(&test).join(", "), format!("{classes}, 16:30- Test"));
        let only = |e: &Entry| items(d("02-09"), std::slice::from_ref(e), &[], &[], &[]).remove(0);
        assert_eq!((only(&test).kind, only(&test).exam), (Kind::Maybe, false));
        test.test = true;
        assert_eq!((only(&test).kind, only(&test).exam), (Kind::Maybe, true));
        assert_eq!(only(&test).place.as_deref(), Some("STC 0010"));
        // It is on this day, and may be on another.
        let mut two = test.clone();
        two.when = Some(two.maybe.remove(0).when);
        assert_eq!(only(&two).kind, Kind::Maybe);
        assert_eq!(on(&two).iter().filter(|i| i.ends_with("Test")).count(), 1);
        // Without a name it goes by its words.
        test.title.clear();
        assert!(on(&test)[2].ends_with("The test is on Feb 4 or Feb 9 at 4:30 pm"));
        let free = "10:00-11:20 CS 136 lecture, 11:20-14:30 Free, 14:30-15:50 STAT 230 lecture";
        let answered: [fn(&mut Entry); 3] = [|e| e.maybe.clear(), |e| e.gone = true, |e| e.done = true];
        for answer in answered {
            let mut e = test.clone();
            answer(&mut e);
            assert_eq!(on(&e).join(", "), free);
        }
        // Another time of the day that it is on.
        test.when = Some(When {
            time: Some("19:00".into()),
            ..may("02-04").when
        });
        assert_eq!(on(&test).len(), 4);
    }

    #[test]
    fn a_day_that_an_exam_may_have_moved_to_is_not_free() {
        let lessons = [class("STAT 230", "14:30", "15:50"), class("CS 136", "10:00", "11:20")];
        let mut midterm = entry("Midterm", "02-11", Some("19:00"), true);
        let mut said = Told::default();
        said.days = ["02-04", "02-11"]
            .map(|day| When {
                day: d(day),
                time: Some("16:30".into()),
                until: None,
            })
            .into();
        midterm.told = vec![said];
        let on = |e: &Entry, day: &str| {
            let all = items(d(day), std::slice::from_ref(e), &lessons, &[], &[]);
            all.iter().map(|i| (i.kind, i.title.clone())).collect::<Vec<_>>()
        };
        let there = on(&midterm, "02-04");
        assert_eq!(there.last().unwrap(), &(Kind::Maybe, "Midterm".to_string()));
        assert!(!there.iter().any(|(kind, _)| *kind == Kind::Free));
        // On its own day it is there already.
        assert!(!on(&midterm, "02-11").iter().any(|(kind, _)| *kind == Kind::Maybe));
        midterm.gone = true;
        assert!(!on(&midterm, "02-04").iter().any(|(kind, _)| *kind == Kind::Maybe));
    }

    #[test]
    fn birthdays_are_there_every_year() {
        let line = |text: &str| Line {
            id: 7,
            kind: crate::lines::Kind::Date,
            text: text.into(),
            made: "2027-02-04T12:00:00Z".parse().unwrap(),
            typed: d("02-04"),
            remind: None,
            gone: false,
        };
        let dates = [line("Birthday Sep 23"), line("Dinner Sep 23 7-9 pm")];
        let on = |day: &str| items(day.parse().unwrap(), &[], &[], &[], &dates);
        let all = on("2027-09-23");
        let show: Vec<_> = all
            .iter()
            .map(|i| (i.kind, i.title.as_str(), i.end.as_deref()))
            .collect();
        assert_eq!(
            show,
            [(Kind::Date, "Birthday", None), (Kind::Date, "Dinner", Some("21:00"))]
        );
        assert_eq!(on("2028-09-23").len(), 1);
    }
}
