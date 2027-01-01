//! When to say that something is due. Only works out times: showing them is
//! the app's part.

use std::collections::BTreeSet;

use chrono::{DateTime, Days, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, Utc};
use chrono_tz::America::Toronto;
use serde::{Deserialize, Serialize};

use crate::budget::Say;
use crate::lines::Line;
use crate::own::{Entry, Fact, Maybe, When};
use crate::types::OTHER;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Before {
    Minutes(u32),
    /// 7 pm the day before.
    Evening,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// Minutes before.
    pub assignment: Vec<u32>,
    /// More of them for anything worth 15% or more.
    pub heavy: Vec<u32>,
    pub exam: Vec<Before>,
    /// Birthdays and other dates with a bell.
    pub dates: Vec<Before>,
    pub bills: Vec<Before>,
    /// The least that has to be paid on a card. Without any, a late one isn't
    /// said either.
    pub cards: Vec<Before>,
    pub tuition: Vec<Before>,
    /// When to look back at the week, on Sundays.
    pub check_in: Option<NaiveTime>,
    pub tax: bool,
    /// When to list the day.
    pub summary: Option<NaiveTime>,
    pub quiet: Option<(NaiveTime, NaiveTime)>,
    /// Whether to say what a check found.
    pub changes: bool,
    pub signed_out: bool,
}

const DAY: u32 = 24 * 60;
/// In the morning.
const ON_THE_DAY: Before = Before::Minutes(0);
/// A payment that is late is said for so many days.
const LATE: u64 = 30;

impl Default for Prefs {
    fn default() -> Self {
        let at = |h, m| NaiveTime::from_hms_opt(h, m, 0).expect("a time");
        Prefs {
            assignment: vec![2 * DAY, 4 * 60],
            heavy: vec![7 * DAY],
            exam: vec![Before::Minutes(7 * DAY), Before::Evening, Before::Minutes(120)],
            dates: vec![Before::Minutes(7 * DAY), Before::Evening],
            bills: vec![Before::Minutes(5 * DAY), Before::Minutes(DAY)],
            cards: vec![Before::Minutes(5 * DAY), Before::Minutes(DAY), ON_THE_DAY],
            tuition: vec![Before::Minutes(14 * DAY), Before::Minutes(3 * DAY), ON_THE_DAY],
            check_in: Some(at(18, 0)),
            tax: true,
            summary: Some(at(8, 30)),
            quiet: Some((at(23, 0), at(8, 0))),
            changes: true,
            signed_out: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Alert {
    /// Holds the due time too, so that a moved date alerts again.
    pub id: String,
    /// The entry.
    pub about: String,
    pub name: String,
    pub course: Option<String>,
    pub exam: bool,
    pub at: DateTime<Utc>,
    /// Pointless from then on.
    pub until: DateTime<Utc>,
    pub title: String,
    pub body: String,
    /// When it is due, to say how far off that is when it shows.
    due: Option<When>,
    /// What isn't sure about that.
    doubt: Option<&'static str>,
}

/// Every alert there will be, in order.
pub fn plan(entries: &[Entry], dates: &[Line], prefs: &Prefs, now: DateTime<Utc>) -> Vec<Alert> {
    let mut all: Vec<Alert> = vec![];
    let open = |e: &&Entry| !e.gone && !e.done;
    for e in entries.iter().filter(open) {
        let heavy = e.weight.is_some_and(|w| w >= HEAVY);
        let before: Vec<Before> = if e.test {
            prefs.exam.clone()
        } else {
            let more = prefs.heavy.iter().filter(|_| heavy);
            prefs
                .assignment
                .iter()
                .chain(more)
                .map(|m| Before::Minutes(*m))
                .collect()
        };
        let name = name_of(e);
        for on in once_a_week(&e.days()) {
            let Some((when, due, until)) = ahead(now)(on.when.clone()) else {
                continue;
            };
            let body = about(e, on);
            for b in &before {
                let (at, before) = time(*b, due, prefs.quiet);
                // Of two days at the same time the nearer one is said.
                if all.iter().any(|a| a.about == e.id && a.at == at) {
                    continue;
                }
                all.push(Alert {
                    id: format!("{}@{}/{before}", e.id, utc(due).timestamp()),
                    about: e.id.clone(),
                    name: name.into(),
                    course: course(&e.course).map(String::from),
                    exam: e.is_exam(),
                    at,
                    until,
                    title: if e.closing {
                        format!("{name} closes")
                    } else if e.test || name.to_lowercase().ends_with(" due") {
                        name.into()
                    } else {
                        format!("{name} due")
                    },
                    body: body.clone(),
                    due: Some(when.clone()),
                    doubt: e.doubt(),
                });
            }
        }
    }
    for line in dates.iter().filter(|l| l.reminds()) {
        let read = line.read();
        // The next one that isn't over yet.
        let next = line.next(local(now).date()).map(|day| When {
            day,
            time: read.time.map(|t| t.format("%H:%M").to_string()),
            until: None,
        });
        let Some((when, due, until)) = next.and_then(ahead(now)) else {
            continue;
        };
        for b in &prefs.dates {
            let (at, name) = time(*b, due, prefs.quiet);
            all.push(Alert {
                id: format!("line {}@{}/{name}", line.id, utc(due).timestamp()),
                about: format!("line {}", line.id),
                name: read.title.clone(),
                course: None,
                exam: false,
                at,
                until,
                title: read.title.clone(),
                body: String::new(),
                due: Some(when.clone()),
                doubt: None,
            });
        }
    }
    all.extend(prefs.summary.into_iter().flat_map(|at| {
        let today = local(now).date();
        [today, today + Days::new(1)]
            .into_iter()
            .filter_map(move |day| summary(entries, day, at, now))
    }));
    all.sort_by(|a, b| (a.at, &a.id).cmp(&(b.at, &b.id)));
    all
}

/// A sentence that may be about a deadline has no name of its own.
fn name_of(e: &Entry) -> &str {
    Some(e.title.as_str()).filter(|t| !t.is_empty()).unwrap_or("Something")
}

/// Its course, what isn't sure, and where it is on that day.
fn about(e: &Entry, on: &Maybe) -> String {
    let mut all: Vec<String> = course(&e.course).into_iter().chain(e.doubt()).map(Into::into).collect();
    let place = |room: &Option<String>, seat: &Option<String>| {
        let seat = seat.as_ref().map(|s| format!("seat {s}"));
        room.clone().into_iter().chain(seat).collect::<Vec<_>>()
    };
    if e.test {
        all.extend(place(&on.room, &on.seat));
    }
    // A room of yours stands with the one that its site gives since.
    for d in e.differs.iter().filter(|_| e.test && e.by() == Some(&on.when)) {
        let value = Some(d.value.clone());
        let theirs = match d.what {
            Fact::Seat => place(&None, &value),
            _ => place(&value, &None),
        };
        all.push(format!("{}: {}", d.from, theirs.concat()));
    }
    let words = e.need.as_ref().and_then(|n| n.says.clone());
    all.extend(words.filter(|_| e.title.is_empty()));
    all.join(", ")
}

/// Of the days of "the week of March 1" only the first.
fn once_a_week(days: &[Maybe]) -> impl Iterator<Item = &Maybe> {
    let next = |a: &Maybe, b: &Maybe| {
        let no_time = a.when.time.is_none() && b.when.time.is_none();
        no_time && b.when.day == a.when.day + Days::new(1)
    };
    let runs = days.chunk_by(next);
    runs.flat_map(|run| if run.len() > 2 { &run[..1] } else { run })
}

/// Alerts about money. They show on a locked screen, so they have neither
/// names nor amounts.
pub fn money(days: &[(NaiveDate, Say)], prefs: &Prefs, now: DateTime<Utc>) -> Vec<Alert> {
    let mut all = vec![];
    for &(day, say) in days {
        let about = format!("{say:?} {day}");
        let (title, before) = match say {
            Say::Bill => ("Bill due", prefs.bills.clone()),
            Say::Card => ("Card payment due", prefs.cards.clone()),
            Say::Tuition => ("Tuition due", prefs.tuition.clone()),
            Say::Trial => ("Trial ends", vec![Before::Minutes(DAY)]),
            Say::Purchase => ("Purchase to decide", vec![ON_THE_DAY]),
            Say::Tax if !prefs.tax => continue,
            // From March on, a week before, and on the day.
            Say::Tax => ("Tax return due", [60, 7, 0].map(|d| Before::Minutes(d * DAY)).into()),
            Say::CheckIn => {
                let Some(at) = prefs.check_in.map(|at| utc(day.and_time(at))) else {
                    continue;
                };
                all.push(said_on(day, at, about, "Money check-in"));
                continue;
            }
        };
        let when = When {
            day,
            time: None,
            until: None,
        };
        if let Some((when, due, until)) = ahead(now)(when) {
            for b in &before {
                let (at, name) = time(*b, due, prefs.quiet);
                all.push(Alert {
                    id: format!("{say:?}@{day}/{name}"),
                    about: about.clone(),
                    name: title.into(),
                    course: None,
                    exam: false,
                    at,
                    until,
                    title: title.into(),
                    body: String::new(),
                    due: Some(when.clone()),
                    doubt: None,
                });
            }
        }
        let late = match say {
            Say::Card => "Card payment late",
            Say::Tuition => "Tuition late",
            _ => continue,
        };
        if !before.is_empty() {
            let days = day.iter_days().skip(1).take(LATE as usize);
            all.extend(days.map(|on| {
                let (at, _) = time(ON_THE_DAY, on.and_time(ALL_DAY), prefs.quiet);
                said_on(on, at, about.clone(), late)
            }));
        }
    }
    all.retain(|a| a.until > now);
    all
}

/// Something to say on a day and not after it.
fn said_on(day: NaiveDate, at: DateTime<Utc>, about: String, title: &str) -> Alert {
    Alert {
        id: format!("{about}/{title} {day}"),
        about,
        name: title.into(),
        course: None,
        exam: false,
        at,
        until: utc((day + Days::new(1)).and_time(NaiveTime::MIN)),
        title: title.into(),
        body: String::new(),
        due: None,
        doubt: None,
    }
}

/// When it is and when it is over, unless it is already.
fn ahead(now: DateTime<Utc>) -> impl Fn(When) -> Option<(When, NaiveDateTime, DateTime<Utc>)> {
    move |when| {
        let due = moment(&when)?;
        // Something for a whole day is still ahead until the day is over.
        let until = match when.time {
            Some(_) => utc(due),
            None => utc((when.day + Days::new(1)).and_time(NaiveTime::MIN)),
        };
        (until > now).then_some((when, due, until))
    }
}

/// When to say it, and what that alert is called.
fn time(b: Before, due: NaiveDateTime, quiet: Option<(NaiveTime, NaiveTime)>) -> (DateTime<Utc>, String) {
    let (at, name) = match b {
        Before::Minutes(m) => (earlier(due, m), m.to_string()),
        Before::Evening => ((due.date() - Days::new(1)).and_time(EVENING), "evening".into()),
    };
    (utc(outside(at, due, quiet)), name)
}

/// Worth this much of the course or more, in percent.
const HEAVY: f64 = 15.0;
/// Any later is too late to be told.
const LEAST: TimeDelta = TimeDelta::hours(1);
const EVENING: NaiveTime = NaiveTime::from_hms_opt(19, 0, 0).unwrap();
const ALL_DAY: NaiveTime = NaiveTime::from_hms_opt(9, 0, 0).unwrap();

fn local(at: DateTime<Utc>) -> NaiveDateTime {
    at.with_timezone(&Toronto).naive_local()
}

/// A time that the clocks skip in March is an hour later.
fn utc(at: NaiveDateTime) -> DateTime<Utc> {
    let read = |t: NaiveDateTime| t.and_local_timezone(Toronto).earliest();
    let found = read(at).or_else(|| read(at + TimeDelta::hours(1)));
    found.expect("clocks skip only one hour").with_timezone(&Utc)
}

fn moment(when: &When) -> Option<NaiveDateTime> {
    let time = match &when.time {
        Some(t) => NaiveTime::parse_from_str(t, "%H:%M").ok()?,
        None => ALL_DAY,
    };
    Some(when.day.and_time(time))
}

/// Whole days by the calendar, so that the clock change in March doesn't move
/// them, and the rest by the clock.
fn earlier(due: NaiveDateTime, minutes: u32) -> NaiveDateTime {
    let day = due - Days::new(u64::from(minutes / DAY));
    if minutes.is_multiple_of(DAY) {
        day
    } else {
        local(utc(day) - TimeDelta::minutes(i64::from(minutes % DAY)))
    }
}

/// When the quiet hours that it is in now end.
pub fn quiet_until(prefs: &Prefs, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    let (from, to) = prefs.quiet.filter(|(from, to)| from != to)?;
    let here = local(now);
    let time = here.time();
    let day = match from > to {
        true if time >= from => here.date() + Days::new(1),
        true if time < to => here.date(),
        false if time >= from && time < to => here.date(),
        _ => return None,
    };
    Some(utc(day.and_time(to)))
}

/// What is found in the quiet hours waits for their end, unless that is too
/// close to the due time.
pub fn wait(all: &mut [Alert], prefs: &Prefs, now: DateTime<Utc>) {
    let Some(end) = quiet_until(prefs, now) else { return };
    let can = |a: &&mut Alert| a.due.is_some() && a.at <= now && a.until - end >= LEAST;
    all.iter_mut().filter(can).for_each(|a| a.at = end);
}

/// Moves an alert out of the quiet hours: to their end, or to just before they
/// began if that is too close to the due time.
fn outside(at: NaiveDateTime, due: NaiveDateTime, quiet: Option<(NaiveTime, NaiveTime)>) -> NaiveDateTime {
    let Some((from, to)) = quiet.filter(|(from, to)| from != to) else {
        return at;
    };
    let (time, overnight) = (at.time(), from > to);
    let is_quiet = if overnight {
        time >= from || time < to
    } else {
        (from..to).contains(&time)
    };
    if !is_quiet {
        return at;
    }
    let after_midnight = overnight && time < to;
    let end_day = if overnight && !after_midnight {
        at.date() + Days::new(1)
    } else {
        at.date()
    };
    let start_day = if after_midnight {
        at.date() - Days::new(1)
    } else {
        at.date()
    };
    let end = end_day.and_time(to);
    if due - end >= LEAST {
        end
    } else {
        start_day.and_time(from) - TimeDelta::minutes(5)
    }
}

fn clock(time: NaiveTime) -> String {
    time.format("%-I:%M %P").to_string()
}

pub fn course(name: &str) -> Option<&str> {
    (name != OTHER).then_some(name)
}

/// One of several: its course and its name, and whether to say the course in
/// any case.
pub type Named<'a> = (Option<&'a str>, &'a str, bool);

/// What to call each of them, so that two of the same name can be told apart.
pub fn names(all: &[Named]) -> Vec<String> {
    let one = |&(of, name, always): &Named| {
        let same = |a: &Named| a.0 != of && a.1.eq_ignore_ascii_case(name);
        match of {
            Some(course) if always || all.iter().any(same) => format!("{course} {name}"),
            _ => name.into(),
        }
    };
    all.iter().map(one).collect()
}

/// Behind one of several, where the doubt isn't on a line of its own.
fn unsure(doubt: Option<&str>) -> Option<String> {
    doubt.map(|d| format!("({})", d.to_lowercase()))
}

/// The day, and the time if it has one.
fn said(when: &When, today: NaiveDate) -> (String, Option<String>) {
    let day = match (when.day - today).num_days() {
        0 => "today".into(),
        1 => "tomorrow".into(),
        _ => when.day.format("%a %b %-d").to_string(),
    };
    let time = moment(when).filter(|_| when.time.is_some());
    (day, time.map(|at| clock(at.time())))
}

fn summary(entries: &[Entry], day: NaiveDate, at: NaiveTime, now: DateTime<Utc>) -> Option<Alert> {
    let at = day.and_time(at);
    // It may be said late. What is over or has begun by then is left out.
    let from = at.max(local(now));
    let ahead = |w: &When| w.day == day && (w.time.is_none() || moment(w).is_some_and(|t| t > from));
    // Each once, although it may be at two times of the day.
    let on_day = |e: &Entry| e.days().into_iter().map(|m| m.when).find(ahead);
    let open = entries.iter().filter(|e| !e.gone && !e.done);
    let mut due: Vec<(When, &Entry)> = open.filter_map(|e| Some((on_day(e)?, e))).collect();
    due.sort_by(|a, b| (&a.0.time, &a.1.title).cmp(&(&b.0.time, &b.1.title)));
    if due.is_empty() {
        return None;
    }
    let all: Vec<Named> = due
        .iter()
        .map(|(_, e)| (course(&e.course), name_of(e), due.len() == 1 || e.is_exam()))
        .collect();
    let names = names(&all).into_iter().zip(&due).map(|(name, (when, e))| {
        let time = said(when, day).1;
        [Some(name), time, unsure(e.doubt())]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ")
    });
    let exams = due.iter().filter(|(_, e)| e.is_exam()).count();
    let title = match (exams, due.len() - exams) {
        (0, n) => format!("{n} due today"),
        (1, 0) => "Exam today".into(),
        (n, 0) => format!("{n} exams today"),
        (1, n) => format!("Exam today, {n} due"),
        (exams, n) => format!("{exams} exams today, {n} due"),
    };
    let at = utc(at);
    Some(Alert {
        id: format!("summary/{day}"),
        about: "summary".into(),
        name: String::new(),
        course: None,
        exam: false,
        at,
        // Later in the day the alerts of each thing say it better.
        until: at + TimeDelta::hours(6),
        title,
        body: names.collect::<Vec<_>>().join(", "),
        due: None,
        doubt: None,
    })
}

/// What to show now: planned for before now, not shown yet, and still ahead.
pub fn ready(all: &[Alert], sent: &BTreeSet<String>, now: DateTime<Utc>) -> Vec<Alert> {
    let today = local(now).date();
    let due = all
        .iter()
        .filter(|a| a.at <= now && now < a.until && !sent.contains(&a.id));
    due.cloned()
        .map(|mut a| {
            if let Some(when) = &a.due {
                let (day, time) = said(when, today);
                a.title = [Some(format!("{} {day}", a.title)), time]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(", ");
            }
            a
        })
        .collect()
}

/// One for each thing, or a single one if there are three or more, as after a
/// night asleep.
pub fn together(ready: Vec<Alert>, now: DateTime<Utc>) -> Vec<(String, String)> {
    let mut seen = BTreeSet::new();
    // Something that may be on two days is said for each.
    let which = |a: &Alert| (a.about.clone(), a.doubt.and(a.due.as_ref()).map(|w| w.day));
    let ready: Vec<Alert> = ready.into_iter().filter(|a| seen.insert(which(a))).collect();
    let (mut due, others): (Vec<_>, Vec<_>) = ready.into_iter().partition(|a| a.due.is_some());
    let mut shown: Vec<_> = others.into_iter().map(|a| (a.title, a.body)).collect();
    if due.len() < 3 {
        shown.extend(due.into_iter().map(|a| (a.title, a.body)));
        return shown;
    }
    due.sort_by_key(|a| a.due.as_ref().map(|w| (w.day, w.time.clone())));
    let all: Vec<Named> = due
        .iter()
        .map(|a| (a.course.as_deref(), a.name.as_str(), a.exam))
        .collect();
    let today = local(now).date();
    let whens: Vec<_> = due
        .iter()
        .filter_map(|a| a.due.as_ref())
        .map(|w| said(w, today))
        .collect();
    // The day is said once if it is the same for all.
    let day = Some(&whens[0].0).filter(|day| whens.iter().all(|w| w.0 == **day));
    let parts = names(&all).into_iter().zip(whens.iter().zip(&due));
    let parts = parts.map(|(name, ((own, time), a))| {
        let own = day.is_none().then(|| own.clone());
        [Some(name), own, time.clone(), unsure(a.doubt)]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ")
    });
    let title = format!("{} due {}", due.len(), day.map_or("soon", |d| d));
    shown.push((title, parts.collect::<Vec<_>>().join(", ")));
    shown
}

/// Says it once a day.
pub fn signed_out(sites: &[&str], sent: &BTreeSet<String>, now: DateTime<Utc>) -> Option<Alert> {
    let title = (!sites.is_empty()).then(|| format!("Signed out of {}", sites.join(", ")));
    not_up_to_date(title?, OLD.into(), sent, now)
}

pub const OLD: &str = "Deadlines not up to date";

/// Whatever keeps the dates from being up to date is said once a day for all
/// of it.
pub fn not_up_to_date(title: String, body: String, sent: &BTreeSet<String>, now: DateTime<Utc>) -> Option<Alert> {
    let id = format!("signed out/{}", local(now).date());
    (!sent.contains(&id)).then(|| Alert {
        id,
        about: "signed out".into(),
        name: String::new(),
        course: None,
        exam: false,
        at: now,
        until: now + TimeDelta::hours(1),
        title,
        body,
        due: None,
        doubt: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::own::{Differs, Fact, Maybe, Need};

    fn t(text: &str) -> DateTime<Utc> {
        let local = NaiveDateTime::parse_from_str(&format!("2027-{text}"), "%Y-%m-%d %H:%M").unwrap();
        local.and_local_timezone(Toronto).unwrap().with_timezone(&Utc)
    }

    fn entry(title: &str, when: &str) -> Entry {
        let (day, time) = when.split_once(' ').map_or((when, None), |(d, t)| (d, Some(t)));
        let mut e = Entry::default();
        e.id = title.into();
        e.course = "CS 241".into();
        e.title = title.into();
        e.when = Some(When {
            day: format!("2027-{day}").parse().unwrap(),
            time: time.map(Into::into),
            until: None,
        });
        e
    }

    fn only_due() -> Prefs {
        Prefs {
            summary: None,
            ..Prefs::default()
        }
    }

    fn times(e: Entry) -> Vec<String> {
        plan(&[e], &[], &only_due(), t("01-20 12:00"))
            .iter()
            .map(|a| a.at.with_timezone(&Toronto).format("%a %b %-d %H:%M").to_string())
            .collect()
    }

    #[test]
    fn two_days_and_four_hours_before() {
        assert_eq!(
            times(entry("A3", "02-05 17:00")),
            ["Wed Feb 3 17:00", "Fri Feb 5 13:00"]
        );
    }

    #[test]
    fn quiet_hours_move_an_alert() {
        assert_eq!(
            times(entry("Quiz", "02-05 23:59")),
            ["Thu Feb 4 08:00", "Fri Feb 5 19:59"]
        );
        // Eight is less than an hour before.
        assert_eq!(
            times(entry("Essay", "02-05 08:30")),
            ["Wed Feb 3 08:30", "Thu Feb 4 22:55"]
        );
    }

    #[test]
    fn heavy_work_and_exams_have_more() {
        let mut e = entry("Project", "02-12 17:00");
        e.weight = Some(20.0);
        assert_eq!(times(e.clone())[0], "Fri Feb 5 17:00");
        // Several share 20%, so nobody knows about one of them.
        (e.weight, e.worth) = (None, Some("20%, shared by Projects 1-4".into()));
        assert_eq!(times(e.clone()).len(), 2);
        e.weight = Some(14.0);
        assert_eq!(times(e).len(), 2);
        let mut e = entry("Midterm", "02-10 19:00");
        e.test = true;
        assert_eq!(times(e), ["Wed Feb 3 19:00", "Tue Feb 9 19:00", "Wed Feb 10 17:00"]);
    }

    #[test]
    fn what_only_closes_is_told_before_it_does() {
        let mut e = entry("Reflection 2", "02-05 23:59");
        e.closes = e.when.take();
        e.closing = true;
        assert_eq!(times(e.clone()), ["Thu Feb 4 08:00", "Fri Feb 5 19:59"]);
        let now = t("02-04 12:00");
        let all = ready(&plan(&[e.clone()], &[], &only_due(), now), &BTreeSet::new(), now);
        assert_eq!(
            together(all, now),
            [("Reflection 2 closes tomorrow, 11:59 pm".into(), "CS 241".into())]
        );
        let morning = plan(&[e], &[], &Prefs::default(), now);
        let body = morning
            .iter()
            .find(|a| a.id == "summary/2027-02-05")
            .unwrap()
            .body
            .clone();
        assert_eq!(body, "CS 241 Reflection 2 11:59 pm");
    }

    #[test]
    fn the_clock_change_moves_nothing() {
        assert_eq!(
            times(entry("A5", "03-15 17:00")),
            ["Sat Mar 13 17:00", "Mon Mar 15 13:00"]
        );
    }

    #[test]
    fn done_deleted_or_undated_has_no_alerts() {
        let mut done = entry("A", "02-05 17:00");
        done.done = true;
        let mut gone = entry("B", "02-05 17:00");
        gone.gone = true;
        let mut undated = entry("C", "02-05 17:00");
        undated.when = None;
        assert_eq!(plan(&[done, gone, undated], &[], &only_due(), t("01-20 12:00")), []);
        assert_eq!(
            plan(&[entry("Over", "02-05 17:00")], &[], &only_due(), t("02-06 12:00")),
            []
        );
    }

    #[test]
    fn all_day_counts_as_9_am() {
        assert_eq!(times(entry("Essay", "02-12")), ["Wed Feb 10 09:00", "Fri Feb 12 08:00"]);
    }

    fn ids(all: &[Alert]) -> BTreeSet<String> {
        all.iter().map(|a| a.id.clone()).collect()
    }

    #[test]
    fn a_moved_date_alerts_again() {
        let now = t("02-03 18:00");
        let first = ready(
            &plan(&[entry("A3", "02-05 17:00")], &[], &only_due(), now),
            &BTreeSet::new(),
            now,
        );
        assert_eq!(first.len(), 1);
        let again = |when| ready(&plan(&[entry("A3", when)], &[], &only_due(), now), &ids(&first), now).len();
        assert_eq!((again("02-05 17:00"), again("02-05 12:00")), (0, 1));
    }

    #[test]
    fn missed_while_asleep_shows_if_still_ahead() {
        let all = plan(&[entry("A3", "02-05 17:00")], &[], &only_due(), t("01-20 12:00"));
        let at = |now| ready(&all, &BTreeSet::new(), t(now));
        assert_eq!(at("02-03 16:59").len(), 0);
        let late = at("02-04 09:00");
        assert_eq!(
            (late[0].title.as_str(), late[0].body.as_str()),
            ("A3 due tomorrow, 5:00 pm", "CS 241")
        );
        assert_eq!(at("02-05 14:00").len(), 2);
        assert_eq!(
            together(at("02-05 14:00"), t("02-05 14:00")),
            [("A3 due today, 5:00 pm".into(), "CS 241".into())]
        );
        assert_eq!(at("02-05 17:00").len(), 0);
    }

    #[test]
    fn three_alerts_at_once_become_one() {
        let due = ["A3", "Quiz 2", "Lab 5"].map(|n| entry(n, "02-05 17:00"));
        let now = t("02-04 09:00");
        let all = ready(&plan(&due, &[], &only_due(), now), &BTreeSet::new(), now);
        assert_eq!(
            together(all, now),
            [(
                "3 due tomorrow".into(),
                "A3 5:00 pm, Lab 5 5:00 pm, Quiz 2 5:00 pm".into()
            )]
        );
        // The first one first, and with its day where they have several.
        let mut midterm = entry("Midterm", "02-05 19:00");
        midterm.test = true;
        let due = [
            entry("A3", "02-06 17:00"),
            midterm,
            entry("Essay", "02-06"),
            entry("Quiz 2", "02-05 17:00"),
        ];
        let now = t("02-05 17:00") - TimeDelta::minutes(1);
        let all = ready(&plan(&due, &[], &only_due(), now), &BTreeSet::new(), now);
        assert_eq!(
            together(all, now),
            [(
                "4 due soon".into(),
                "Quiz 2 today 5:00 pm, CS 241 Midterm today 7:00 pm, Essay tomorrow, A3 tomorrow 5:00 pm".into()
            )]
        );
    }

    #[test]
    fn two_of_the_same_name_have_their_course() {
        let of = |course: &str, title: &str| {
            let mut e = entry(title, "02-05 23:59");
            (e.id, e.course) = (format!("{course} {title}"), course.into());
            e
        };
        let due = [
            of("CS 241", "Assignment 4"),
            of("MATH 239", "Assignment 4"),
            of("STAT 231", "Quiz 2"),
        ];
        let names = "CS 241 Assignment 4 11:59 pm, MATH 239 Assignment 4 11:59 pm, Quiz 2 11:59 pm";
        assert_eq!(morning(&due), ("3 due today".into(), names.into()));
        let now = t("02-04 12:00");
        let all = ready(&plan(&due, &[], &only_due(), now), &BTreeSet::new(), now);
        assert_eq!(together(all, now), [("3 due tomorrow".into(), names.into())]);
    }

    #[test]
    fn the_summary_leaves_out_what_is_over() {
        let mut exam = entry("Midterm", "02-05 08:30");
        exam.test = true;
        let due = [
            entry("Lab", "02-05 07:30"),
            exam,
            entry("Essay", "02-05"),
            entry("A3", "02-05 12:00"),
        ];
        assert_eq!(morning(&due), ("2 due today".into(), "Essay, A3 12:00 pm".into()));
        // It is said late, after a night asleep.
        let late = plan(&due, &[], &Prefs::default(), t("02-05 13:00"));
        let late = late.iter().find(|a| a.id == "summary/2027-02-05").unwrap();
        assert_eq!(
            (late.title.as_str(), late.body.as_str()),
            ("1 due today", "CS 241 Essay")
        );
        let over = plan(&due[..2], &[], &Prefs::default(), t("02-04 12:00"));
        assert!(!over.iter().any(|a| a.id == "summary/2027-02-05"));
    }

    #[test]
    fn what_is_found_at_night_waits_for_the_morning() {
        let night = t("02-04 00:30");
        let at = |when: &str| {
            let mut all = plan(&[entry("A3", when)], &[], &only_due(), night);
            wait(&mut all, &only_due(), night);
            all.iter().map(|a| a.at).min().unwrap()
        };
        assert_eq!(at("02-05 17:00"), t("02-04 08:00"));
        assert_eq!(at("02-04 09:00"), t("02-04 08:00"));
        // The morning is too late for these.
        assert!(at("02-04 08:30") <= night && at("02-04 04:00") <= night);
        // A summary comes when you asked for it.
        let early = Prefs {
            summary: NaiveTime::from_hms_opt(7, 0, 0),
            ..Prefs::default()
        };
        let now = t("02-05 07:00");
        let mut all = plan(&[entry("A3", "02-05 17:00")], &[], &early, now);
        wait(&mut all, &early, now);
        let said = ready(&all, &BTreeSet::new(), now);
        assert_eq!(
            said.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(),
            ["summary/2027-02-05"]
        );
    }

    #[test]
    fn exams_say_where() {
        let mut e = entry("Midterm", "02-10 19:00");
        e.test = true;
        e.room = Some("MC 4021".into());
        e.seat = Some("112".into());
        let now = t("02-10 17:00");
        let all = ready(&plan(&[e], &[], &only_due(), now), &BTreeSet::new(), now);
        assert_eq!(
            together(all, now),
            [("Midterm today, 7:00 pm".into(), "CS 241, MC 4021, seat 112".into())]
        );
    }

    fn maybe(when: &str, room: Option<&str>) -> Maybe {
        Maybe {
            when: entry("", when).when.unwrap(),
            room: room.map(Into::into),
            seat: None,
        }
    }

    fn need(e: &mut Entry) {
        e.need = Some(Need {
            says: Some("Hand in the slides around then".into()),
            days: vec![],
            later: true,
            old: false,
            line: false,
            noted: vec![],
            each: false,
            made: 0,
        });
        e.when = None;
    }

    /// What is shown at a time, as title and text.
    fn shown(entries: &[Entry], at: &str) -> Vec<(String, String)> {
        let now = t(at);
        let all = ready(&plan(entries, &[], &only_due(), now), &BTreeSet::new(), now);
        together(all.into_iter().filter(|a| a.at == now).collect(), now)
    }

    #[test]
    fn a_test_that_may_be_on_two_days_is_said_before_both() {
        let mut e = entry("Midterm", "02-25 19:00");
        (e.test, e.open) = (true, true);
        e.maybe = vec![maybe("03-01 19:00", Some("M3 1006"))];
        let one = |title: &str, body: &str| vec![(title.to_owned(), body.to_owned())];
        assert_eq!(
            shown(&[e.clone()], "02-24 19:00"),
            one("Midterm tomorrow, 7:00 pm", "CS 241, Two dates")
        );
        assert_eq!(
            shown(&[e.clone()], "03-01 17:00"),
            one("Midterm today, 7:00 pm", "CS 241, Two dates, M3 1006")
        );
        assert_eq!(times(e.clone()).len(), 6);
        // At one time the nearer day is said, and both if both are news.
        e.maybe = vec![maybe("03-04 19:00", None)];
        let now = t("02-25 19:00") - TimeDelta::minutes(1);
        let all = ready(&plan(&[e.clone()], &[], &only_due(), now), &BTreeSet::new(), now);
        assert_eq!(together(all, now).len(), 1);
        let now = t("02-25 19:00");
        let all = ready(&plan(&[e], &[], &only_due(), now), &BTreeSet::new(), now);
        assert_eq!(
            together(all, now),
            one("Midterm Thu Mar 4, 7:00 pm", "CS 241, Two dates")
        );
    }

    #[test]
    fn what_is_not_confirmed_is_said_too() {
        let mut e = entry("Essay", "02-05");
        need(&mut e);
        e.maybe = vec![maybe("02-05 17:00", None), maybe("02-12 17:00", None)];
        assert_eq!(
            times(e.clone()),
            [
                "Wed Feb 3 17:00",
                "Fri Feb 5 13:00",
                "Wed Feb 10 17:00",
                "Fri Feb 12 13:00"
            ]
        );
        assert_eq!(
            shown(&[e.clone()], "02-03 17:00"),
            [("Essay due Fri Feb 5, 5:00 pm".into(), "CS 241, Not confirmed".into())]
        );
        assert_eq!(
            morning(&[e.clone()]),
            ("1 due today".into(), "CS 241 Essay 5:00 pm (not confirmed)".into())
        );
        let others = [e.clone(), entry("A3", "02-05 17:00"), entry("Lab 5", "02-05 17:00")];
        assert_eq!(
            shown(&others, "02-05 13:00"),
            [(
                "3 due today".into(),
                "A3 5:00 pm, Essay 5:00 pm (not confirmed), Lab 5 5:00 pm".into()
            )]
        );
        // A sentence may have no name.
        e.title.clear();
        assert_eq!(
            shown(&[e.clone()], "02-03 17:00"),
            [(
                "Something due Fri Feb 5, 5:00 pm".into(),
                "CS 241, Not confirmed, Hand in the slides around then".into()
            )]
        );
        e.test = true;
        e.title = "Midterm".into();
        assert_eq!(morning(&[e]).0, "Exam today");
    }

    #[test]
    fn the_days_of_a_week_are_said_once() {
        let mut e = entry("Essay", "02-01");
        need(&mut e);
        let week = |days: &[&str]| days.iter().map(|d| maybe(d, None)).collect::<Vec<_>>();
        e.maybe = week(&["02-01", "02-02", "02-03", "02-04", "02-05"]);
        assert_eq!(times(e.clone()), ["Sat Jan 30 09:00", "Mon Feb 1 08:00"]);
        // It is one of two days.
        e.maybe = week(&["02-01", "02-02"]);
        assert_eq!(times(e.clone()).len(), 4);
        e.maybe = week(&["02-01", "02-02", "02-04", "02-05"]);
        assert_eq!(times(e).len(), 8);
    }

    #[test]
    fn the_name_may_say_already_that_it_is_due() {
        assert_eq!(
            shown(&[entry("WileyPLUS HW 6 due", "02-05 17:00")], "02-03 17:00")[0].0,
            "WileyPLUS HW 6 due Fri Feb 5, 5:00 pm"
        );
    }

    #[test]
    fn another_room_of_its_site_is_said_with_yours() {
        let mut e = entry("Midterm", "02-10 19:00");
        e.test = true;
        e.room = Some("MC 4021".into());
        e.differs = vec![Differs {
            what: Fact::Room,
            from: "Odyssey".into(),
            value: "RCH 101".into(),
        }];
        assert_eq!(shown(&[e], "02-10 17:00")[0].1, "CS 241, MC 4021, Odyssey: RCH 101");
    }

    /// The morning's alert on Feb 5.
    fn morning(entries: &[Entry]) -> (String, String) {
        let all = plan(entries, &[], &Prefs::default(), t("02-04 12:00"));
        let one = all.into_iter().find(|a| a.id == "summary/2027-02-05").unwrap();
        (one.title, one.body)
    }

    #[test]
    fn the_summary_says_which_course_and_that_there_is_an_exam() {
        let said = |title: &str, body: &str| (title.to_string(), body.to_string());
        let due = |course: &str, title: &str| {
            let mut e = entry(title, "02-05 17:00");
            e.course = course.into();
            e
        };
        let exam = |course: &str, title: &str| {
            let mut e = due(course, title);
            e.test = true;
            e
        };
        assert_eq!(
            morning(&[due("CS 241", "A3")]),
            said("1 due today", "CS 241 A3 5:00 pm")
        );
        assert_eq!(
            morning(&[due("Other", "Passport")]),
            said("1 due today", "Passport 5:00 pm")
        );
        let (midterm, test) = (exam("STAT 231", "Midterm"), exam("MATH 239", "Test 1"));
        assert_eq!(
            morning(std::slice::from_ref(&midterm)),
            said("Exam today", "STAT 231 Midterm 5:00 pm")
        );
        assert_eq!(
            morning(&[midterm.clone(), due("CS 241", "A3"), due("CS 241", "Lab 5")]),
            said(
                "Exam today, 2 due",
                "A3 5:00 pm, Lab 5 5:00 pm, STAT 231 Midterm 5:00 pm"
            )
        );
        assert_eq!(
            morning(&[midterm, test]),
            said("2 exams today", "STAT 231 Midterm 5:00 pm, MATH 239 Test 1 5:00 pm")
        );
    }

    #[test]
    fn summary_lists_today_and_is_skipped_when_empty() {
        let mut done = entry("Done", "02-05 12:00");
        done.done = true;
        let due = [
            entry("A3", "02-05 17:00"),
            entry("Essay", "02-05"),
            entry("Lab", "02-06 17:00"),
            done,
        ];
        let now = t("02-05 08:30");
        let all = plan(&due, &[], &Prefs::default(), t("02-04 12:00"));
        let shown: Vec<_> = ready(&all, &BTreeSet::new(), now)
            .into_iter()
            .filter(|a| a.id.starts_with("summary"))
            .collect();
        assert_eq!(
            (shown.len(), shown[0].title.as_str(), shown[0].body.as_str()),
            (1, "2 due today", "Essay, A3 5:00 pm")
        );
        let empty = plan(&due, &[], &Prefs::default(), t("02-08 07:00"));
        assert!(!empty.iter().any(|a| a.id.starts_with("summary")));
    }

    #[test]
    fn signed_out_once_a_day() {
        let none = BTreeSet::new();
        let first = signed_out(&["LEARN"], &none, t("02-04 09:00")).unwrap();
        assert_eq!(first.title, "Signed out of LEARN");
        let sent = BTreeSet::from([first.id]);
        assert_eq!(signed_out(&["LEARN"], &sent, t("02-04 21:00")), None);
        assert!(signed_out(&["LEARN"], &sent, t("02-05 09:00")).is_some());
        assert_eq!(signed_out(&[], &none, t("02-04 09:00")), None);
    }

    fn line(text: &str, remind: Option<bool>) -> Line {
        Line {
            id: 7,
            kind: crate::lines::Kind::Date,
            text: text.into(),
            made: t("01-20 12:00"),
            typed: "2027-01-20".parse().unwrap(),
            remind,
            gone: false,
        }
    }

    #[test]
    fn dates_with_a_bell_say_so_a_week_and_an_evening_before() {
        let dates = [line("Birthday Feb 14", None), line("Concert Feb 6 8 pm", None)];
        let all = plan(&[], &dates, &only_due(), t("01-20 12:00"));
        let at: Vec<_> = all.iter().map(|a| a.at).collect();
        assert_eq!(at, [t("02-07 09:00"), t("02-13 19:00")]);
        let said = ready(&all[1..], &BTreeSet::new(), t("02-13 19:00"));
        assert_eq!(
            (said[0].title.as_str(), said[0].body.as_str()),
            ("Birthday tomorrow", "")
        );

        let bell = plan(
            &[],
            &[line("Concert Feb 6 8 pm", Some(true))],
            &only_due(),
            t("02-05 18:00"),
        );
        let said = ready(&bell, &BTreeSet::new(), t("02-05 19:00"));
        assert_eq!(said.last().unwrap().title, "Concert tomorrow, 8:00 pm");
        assert_eq!(plan(&[], &dates[1..], &only_due(), t("01-20 12:00")), []);
        assert!(plan(&[], &[line("Concert Feb 6", Some(true))], &only_due(), t("02-07 12:00")).is_empty());
    }

    /// What is said at a time, if nothing was said before.
    fn said(days: &[(NaiveDate, Say)], prefs: &Prefs, now: &str) -> Vec<String> {
        let ready = ready(&money(days, prefs, t(now)), &BTreeSet::new(), t(now));
        together(ready, t(now)).into_iter().map(|(title, _)| title).collect()
    }
    fn day(text: &str) -> NaiveDate {
        format!("2027-{text}").parse().unwrap()
    }

    #[test]
    fn money_says_neither_names_nor_amounts() {
        let days = [
            (day("02-12"), Say::Bill),
            (day("02-06"), Say::Purchase),
            (day("02-08"), Say::Trial),
        ];
        let said = |now: &str| said(&days, &Prefs::default(), now);
        assert_eq!(said("02-06 09:01"), ["Purchase to decide today"]);
        assert_eq!(said("02-07 09:01"), ["Bill due Fri Feb 12", "Trial ends tomorrow"]);
        assert_eq!(said("02-11 09:01"), ["Bill due tomorrow"]);
        // Most bills are paid by themselves.
        assert_eq!(said("02-13 09:01"), [""; 0]);
    }

    #[test]
    fn a_card_payment_is_said_on_the_day_and_every_day_after_it() {
        let days = [(day("02-12"), Say::Card)];
        let said = |now: &str| said(&days, &Prefs::default(), now);
        assert_eq!(said("02-08 09:01"), ["Card payment due Fri Feb 12"]);
        assert_eq!(said("02-12 09:01"), ["Card payment due today"]);
        assert_eq!(said("02-13 08:59"), [""; 0]);
        for late in ["02-13 09:01", "02-14 20:00", "02-26 12:00"] {
            assert_eq!(said(late), ["Card payment late"], "{late}");
        }
        // Each day once, and not for ever.
        let plan = |now: &str| money(&days, &Prefs::default(), t(now));
        let ids: BTreeSet<String> = plan("02-04 12:00").into_iter().map(|a| a.id).collect();
        assert_eq!(ids.len(), plan("02-04 12:00").len());
        assert!(plan("03-20 12:00").is_empty());
        // Off is off.
        let off = Prefs {
            cards: vec![],
            ..Prefs::default()
        };
        assert!(money(&days, &off, t("02-04 12:00")).is_empty());
    }

    #[test]
    fn tuition_is_said_long_before() {
        let days = [(day("05-03"), Say::Tuition)];
        let said = |now: &str| said(&days, &Prefs::default(), now);
        assert_eq!(said("04-19 09:01"), ["Tuition due Mon May 3"]);
        assert_eq!(said("05-03 09:01"), ["Tuition due today"]);
        assert_eq!(said("05-04 09:01"), ["Tuition late"]);
    }

    #[test]
    fn the_check_in_and_the_tax_return_can_be_switched_off() {
        let days = [(day("02-07"), Say::CheckIn), (day("04-30"), Say::Tax)];
        let prefs = Prefs::default();
        assert_eq!(said(&days, &prefs, "02-07 17:59"), [""; 0]);
        assert_eq!(said(&days, &prefs, "02-07 18:01"), ["Money check-in"]);
        assert_eq!(said(&days, &prefs, "02-08 08:30"), [""; 0]);
        assert_eq!(said(&days, &prefs, "03-01 10:01"), ["Tax return due Fri Apr 30"]);
        assert_eq!(said(&days, &prefs, "04-30 09:01"), ["Tax return due today"]);
        let off = Prefs {
            check_in: None,
            tax: false,
            ..prefs
        };
        assert!(money(&days, &off, t("02-04 12:00")).is_empty());
    }

    #[test]
    fn settings_saved_before_there_were_dates_still_read() {
        let mut old = serde_json::to_value(only_due()).unwrap();
        old.as_object_mut().unwrap().remove("dates");
        let read: Prefs = serde_json::from_value(old).unwrap();
        assert_eq!(read, only_due());
    }
}
