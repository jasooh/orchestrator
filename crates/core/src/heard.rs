//! Which thing on the calendar a sentence of an announcement or a PDF is
//! about, and whether it says anything new of it. A sentence that fits more
//! than one thing, or none, is about nothing here and is asked about by itself.

use chrono::{NaiveDate, TimeDelta};

use crate::exam::{alike, kind, Kind};
use crate::merge::key_of;
use crate::noted::{is_named, is_number, known, words, STEP};
use crate::own::{Entry, When};
use crate::term::Term;
use crate::told::{is_many, Change, Part};

/// What a sentence says of a thing that the calendar doesn't.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Offer {
    /// Empty if it changes, but nothing says to which day.
    pub days: Vec<When>,
    pub room: Option<String>,
    pub cancelled: bool,
}

/// Work that comes in rows, where "the quiz" may be any of them.
static ROWS: [&str; 14] = [
    "assignment",
    "asst",
    "asn",
    "homework",
    "set",
    "quiz",
    "lab",
    "webwork",
    "worksheet",
    "reflection",
    "survey",
    "log",
    "post",
    "exercise",
];
/// Says nothing about which project or paper it is, if there is only one.
static LOOSE: [&str; 6] = ["final", "term", "course", "class", "main", "major"];
static TEST: [&str; 10] = [
    "midterm", "mid", "term", "exam", "test", "final", "quiz", "in", "class", "written",
];

/// The one thing that this is about. `None` if there is any doubt. A sentence
/// that says only "the quiz" is about the one of the day that it gives.
pub fn thing<'a>(part: &Part, all: &[&'a Entry], posted: Option<NaiveDate>) -> Option<&'a Entry> {
    let [name] = &part.names[..] else {
        return None;
    };
    let wanted = words(name);
    let numbers = |w: &[String]| w.iter().filter(|w| is_number(w)).cloned().collect::<Vec<_>>();
    if part.beside || (is_many(name) && wanted.len() < 2) {
        return None;
    }
    let day = |e: &Entry| e.when.as_ref().map(|w| w.day);
    let was = |e: &Entry| day(e).is_some_and(|d| part.old.contains(&d));
    let given = |e: &Entry| day(e).is_some_and(|d| part.days.iter().flat_map(|g| &g.days).any(|s| s.day == d));
    // The quiz of last week is not the one that is announced now.
    let over = |e: &Entry| {
        let test = numbers(&wanted).is_empty() && kind(&e.title).is_some();
        test && !was(e) && day(e).zip(posted).is_some_and(|(d, p)| d < p)
    };
    let ahead: Vec<&Entry> = all.iter().filter(|e| !over(e)).copied().collect();
    let only = |found: Vec<&'a Entry>| {
        let mut one = [
            found.iter().filter(|e| was(e)).copied().collect::<Vec<_>>(),
            found.iter().filter(|e| given(e)).copied().collect(),
            found,
        ]
        .into_iter()
        .filter(|f| !f.is_empty());
        one.next().filter(|f| f.len() == 1).map(|f| f[0])
    };

    let is_it = |e: &Entry, title: &str| is_named(title, &wanted) || words(&key_of(&e.course, title).1) == wanted;
    let exact: Vec<_> = ahead
        .iter()
        .filter(|e| titles(e).any(|t| is_it(e, t)))
        .copied()
        .collect();
    if !exact.is_empty() {
        return only(exact);
    }

    // Under a slightly different name, and only if it can't be anything else.
    let is_test = |w: &[String]| w.iter().all(|w| is_number(w) || TEST.contains(&w.as_str()));
    let base = |w: &[String]| {
        let plain = w.iter().filter(|w| !is_number(w) && !LOOSE.contains(&w.as_str()));
        plain.cloned().collect::<Vec<_>>()
    };
    let fits = |title: &str| {
        let here = words(title);
        let (a, b) = (numbers(&here), numbers(&wanted));
        if kind(name).is_some() {
            return is_test(&wanted) && is_test(&here) && alike(title, name);
        }
        (a.is_empty() || b.is_empty()) && !STEP.is_match(title) && base(&here) == base(&wanted)
    };
    let close: Vec<&Entry> = ahead.iter().filter(|e| titles(e).any(fits)).copied().collect();
    let on_day: Vec<&Entry> = close.iter().filter(|e| was(e) || given(e)).copied().collect();
    if !on_day.is_empty() {
        return only(on_day);
    }
    let vague = wanted.iter().any(|w| ROWS.contains(&w.as_str())) || kind(name) == Some(Kind::Any);
    let certain = part.old.is_empty() && (!vague || part.change.is_some());
    let ahead_of = |e: &&Entry| day(e).zip(posted).is_none_or(|(d, p)| d >= p);
    let left: Vec<&Entry> = close.into_iter().filter(ahead_of).filter(|_| certain).collect();
    let tests: Vec<&Entry> = left.iter().filter(|e| e.test).copied().collect();
    let any = kind(name) == Some(Kind::Any);
    only(if any { tests } else { left })
}

/// Its name, and the one that its site gives it if you changed it.
fn titles(e: &Entry) -> impl Iterator<Item = &str> {
    let before = e.was.iter().map(|w| &w.title[..]);
    [&e.title[..]].into_iter().chain(before)
}

/// What is new about it. `None` if the calendar has it already.
pub fn offer(part: &Part, e: &Entry, term: Term) -> Option<Offer> {
    let changed = part.change.is_some();
    if part.change == Some(Change::Off) {
        return Some(Offer {
            cancelled: true,
            ..Offer::default()
        });
    }
    // An extension of yours doesn't make the day of all others news.
    let dates: Vec<&When> = if changed {
        e.when.iter().chain(&e.ext).collect()
    } else {
        known(e)
    };
    let has = |w: &When| {
        dates
            .iter()
            .any(|d| d.day == w.day && (w.time.is_none() || d.time == w.time))
    };

    let mut days: Vec<When> = vec![];
    for given in &part.days {
        let mut options: Vec<When> = given
            .days
            .iter()
            .map(|s| When {
                day: s.day,
                time: s.time.clone(),
                until: s.until.clone(),
            })
            .collect();
        if let (true, Some(now)) = (part.same_time, &e.when) {
            for o in options.iter_mut().filter(|o| o.time.is_none()) {
                (o.time, o.until) = (now.time.clone(), now.until.clone());
            }
        }
        // "Next Friday" can be either of two. If it has moved, it is the other.
        let either = matches!(&options[..], [a, b] if b.day - a.day == TimeDelta::days(7));
        if options.iter().any(&has) && !(changed && either) {
            continue;
        }
        // "Now due Wednesday" is rarely before it was due.
        if let (true, true, [only], Some(now)) = (changed, given.weekday, &options[..], &e.when) {
            let later = When {
                day: only.day + TimeDelta::days(7),
                ..only.clone()
            };
            options.extend(Some(later).filter(|w| only.day < now.day && term.contains(w.day)));
        }
        options.retain(|o| !has(o));
        if let (true, Some(now)) = (part.later, &e.when) {
            let after = |o: &&When| (o.day, &o.time) > (now.day, &now.time);
            let later: Vec<When> = options.iter().filter(after).cloned().collect();
            if !later.is_empty() {
                options = later;
            }
        }
        days.extend(options.into_iter().filter(|o| !days.contains(o)).collect::<Vec<_>>());
    }
    if let (true, Some((time, until)), Some(now)) = (part.days.is_empty(), &part.time, &e.when) {
        let new = When {
            day: now.day,
            time: Some(time.clone()),
            until: until.clone(),
        };
        days.extend(Some(new).filter(|n| !has(n)));
    }
    let room = part.room.clone().filter(|r| e.test && !same_room(e.room.as_deref(), r));
    if days.is_empty() && room.is_some() {
        days.extend(e.when.clone());
    }
    if !days.is_empty() {
        return Some(Offer {
            days,
            room,
            cancelled: false,
        });
    }
    // It says only that something changes, and not that it is as it is now.
    let left = |now: &When| !part.old.is_empty() && !part.old.contains(&now.day);
    let says_it = !part.days.is_empty()
        || (part.time.is_some() && e.when.is_some())
        || (part.room.is_some() && e.test)
        || e.when.as_ref().is_some_and(left);
    (changed && !says_it).then(Offer::default)
}

/// "PAC" is where "PAC 7, 8" is.
fn same_room(known: Option<&str>, told: &str) -> bool {
    let plain = |t: &str| {
        let letters = t.chars().filter(|c| c.is_alphanumeric());
        letters.collect::<String>().to_uppercase()
    };
    let (known, told) = (plain(known.unwrap_or_default()), plain(told));
    !known.is_empty() && (known.starts_with(&told) || told.starts_with(&known))
}
