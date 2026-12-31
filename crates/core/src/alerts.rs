//! When to say that something is due. Only works out times: showing them is
//! the app's part.

use std::collections::BTreeSet;

use chrono::{DateTime, Days, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, Utc};
use chrono_tz::America::Toronto;
use serde::{Deserialize, Serialize};

use crate::budget::Say;
use crate::grades;
use crate::lines::Line;
use crate::own::{Entry, When};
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
    /// When to list the day.
    pub summary: Option<NaiveTime>,
    pub quiet: Option<(NaiveTime, NaiveTime)>,
    /// Whether to say what a check found.
    pub changes: bool,
    pub signed_out: bool,
}

const DAY: u32 = 24 * 60;

impl Default for Prefs {
    fn default() -> Self {
        let at = |h, m| NaiveTime::from_hms_opt(h, m, 0).expect("a time");
        Prefs {
            assignment: vec![2 * DAY, 4 * 60],
            heavy: vec![7 * DAY],
            exam: vec![Before::Minutes(7 * DAY), Before::Evening, Before::Minutes(120)],
            dates: vec![Before::Minutes(7 * DAY), Before::Evening],
            bills: vec![Before::Minutes(5 * DAY), Before::Minutes(DAY)],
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
    pub at: DateTime<Utc>,
    /// Pointless from then on.
    pub until: DateTime<Utc>,
    pub title: String,
    pub body: String,
    /// When it is due, to say how far off that is when it shows.
    due: Option<When>,
}

/// Every alert there will be, in order.
pub fn plan(entries: &[Entry], dates: &[Line], prefs: &Prefs, now: DateTime<Utc>) -> Vec<Alert> {
    let mut all: Vec<Alert> = vec![];
    let open = |e: &&Entry| !e.gone && !e.done;
    for e in entries.iter().filter(open) {
        let Some((when, due, until)) = e.when.clone().and_then(ahead(now)) else {
            continue;
        };
        let heavy = e.worth.as_deref().and_then(grades::weight).is_some_and(|w| w >= HEAVY);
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
        let mut whereabouts = course(e).map(String::from).into_iter().collect::<Vec<_>>();
        if e.test {
            whereabouts.extend(e.room.clone());
            whereabouts.extend(e.seat.as_ref().map(|s| format!("seat {s}")));
        }
        let body = whereabouts.join(", ");
        for b in before {
            let (at, name) = time(b, due, prefs.quiet);
            if all.iter().any(|a| a.about == e.id && a.at == at) {
                continue;
            }
            all.push(Alert {
                id: format!("{}@{}/{name}", e.id, utc(due).timestamp()),
                about: e.id.clone(),
                name: e.title.clone(),
                at,
                until,
                title: if e.test {
                    e.title.clone()
                } else {
                    format!("{} due", e.title)
                },
                body: body.clone(),
                due: Some(when.clone()),
            });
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
                at,
                until,
                title: read.title.clone(),
                body: String::new(),
                due: Some(when.clone()),
            });
        }
    }
    all.extend(prefs.summary.into_iter().flat_map(|at| {
        let today = local(now).date();
        [today, today + Days::new(1)]
            .into_iter()
            .filter_map(move |day| summary(entries, day, at))
    }));
    all.sort_by(|a, b| (a.at, &a.id).cmp(&(b.at, &b.id)));
    all
}

/// Alerts about money. They show on a locked screen, so they have neither
/// names nor amounts.
pub fn money(days: &[(NaiveDate, Say)], prefs: &Prefs, now: DateTime<Utc>) -> Vec<Alert> {
    let mut all = vec![];
    for &(day, say) in days {
        let when = When {
            day,
            time: None,
            until: None,
        };
        let Some((when, due, until)) = ahead(now)(when) else {
            continue;
        };
        let (title, before) = match say {
            Say::Bill => ("Bill due", prefs.bills.clone()),
            Say::Trial => ("Trial ends", vec![Before::Minutes(DAY)]),
            Say::Purchase => ("Purchase to decide", vec![Before::Minutes(0)]),
        };
        for b in before {
            let (at, name) = time(b, due, prefs.quiet);
            all.push(Alert {
                id: format!("{say:?}@{day}/{name}"),
                about: format!("{say:?} {day}"),
                name: title.into(),
                at,
                until,
                title: title.into(),
                body: String::new(),
                due: Some(when.clone()),
            });
        }
    }
    all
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
    if due - end >= TimeDelta::hours(1) {
        end
    } else {
        start_day.and_time(from) - TimeDelta::minutes(5)
    }
}

fn clock(time: NaiveTime) -> String {
    time.format("%-I:%M %P").to_string()
}

fn course(e: &Entry) -> Option<&str> {
    (e.course != OTHER).then_some(&e.course)
}

fn summary(entries: &[Entry], day: NaiveDate, at: NaiveTime) -> Option<Alert> {
    let on_day = |e: &&Entry| !e.gone && !e.done && e.when.as_ref().is_some_and(|w| w.day == day);
    let mut due: Vec<(&Option<String>, &Entry)> = entries
        .iter()
        .filter(on_day)
        .map(|e| (&e.when.as_ref().expect("it has a day").time, e))
        .collect();
    due.sort_by(|a, b| (a.0, &a.1.title).cmp(&(b.0, &b.1.title)));
    if due.is_empty() {
        return None;
    }
    let names = due.iter().map(|(time, e)| {
        let time = time.as_ref().and_then(|t| NaiveTime::parse_from_str(t, "%H:%M").ok());
        let course = course(e).filter(|_| due.len() == 1 || e.test);
        let parts = [course.map(String::from), Some(e.title.clone()), time.map(clock)];
        parts.into_iter().flatten().collect::<Vec<_>>().join(" ")
    });
    let exams = due.iter().filter(|(_, e)| e.test).count();
    let title = match (exams, due.len() - exams) {
        (0, n) => format!("{n} due today"),
        (1, 0) => "Exam today".into(),
        (n, 0) => format!("{n} exams today"),
        (1, n) => format!("Exam today, {n} due"),
        (exams, n) => format!("{exams} exams today, {n} due"),
    };
    let at = utc(day.and_time(at));
    Some(Alert {
        id: format!("summary/{day}"),
        about: "summary".into(),
        name: String::new(),
        at,
        // Later in the day the alerts of each thing say it better.
        until: at + TimeDelta::hours(6),
        title,
        body: names.collect::<Vec<_>>().join(", "),
        due: None,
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
                let day = match (when.day - today).num_days() {
                    0 => "today".into(),
                    1 => "tomorrow".into(),
                    _ => when.day.format("%a %b %-d").to_string(),
                };
                let time = moment(when)
                    .filter(|_| when.time.is_some())
                    .map(|at| format!(", {}", clock(at.time())));
                a.title = format!("{} {day}{}", a.title, time.unwrap_or_default());
            }
            a
        })
        .collect()
}

/// One for each thing, or a single one if there are three or more, as after a
/// night asleep.
pub fn together(ready: Vec<Alert>) -> Vec<(String, String)> {
    let mut seen = BTreeSet::new();
    let ready: Vec<Alert> = ready.into_iter().filter(|a| seen.insert(a.about.clone())).collect();
    let (due, others): (Vec<_>, Vec<_>) = ready.into_iter().partition(|a| a.due.is_some());
    let mut shown: Vec<_> = others.into_iter().map(|a| (a.title, a.body)).collect();
    if due.len() >= 3 {
        // The names without "due tomorrow, 5:00 pm".
        let names = due.iter().map(|a| a.name.as_str());
        shown.push((format!("{} due soon", due.len()), names.collect::<Vec<_>>().join(", ")));
    } else {
        shown.extend(due.into_iter().map(|a| (a.title, a.body)));
    }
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
        at: now,
        until: now + TimeDelta::hours(1),
        title,
        body,
        due: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
        e.worth = Some("20%".into());
        assert_eq!(times(e.clone())[0], "Fri Feb 5 17:00");
        e.worth = Some("14%".into());
        assert_eq!(times(e).len(), 2);
        let mut e = entry("Midterm", "02-10 19:00");
        e.test = true;
        assert_eq!(times(e), ["Wed Feb 3 19:00", "Tue Feb 9 19:00", "Wed Feb 10 17:00"]);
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
            together(at("02-05 14:00")),
            [("A3 due today, 5:00 pm".into(), "CS 241".into())]
        );
        assert_eq!(at("02-05 17:00").len(), 0);
    }

    #[test]
    fn three_alerts_at_once_become_one() {
        let due = ["A3", "Quiz 2", "Lab 5"].map(|n| entry(n, "02-05 17:00"));
        let now = t("02-04 09:00");
        let all = ready(&plan(&due, &[], &only_due(), now), &BTreeSet::new(), now);
        assert_eq!(together(all), [("3 due soon".into(), "A3, Lab 5, Quiz 2".into())]);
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
            together(all),
            [("Midterm today, 7:00 pm".into(), "CS 241, MC 4021, seat 112".into())]
        );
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

    #[test]
    fn money_says_neither_names_nor_amounts() {
        let day = |d: &str| d.parse::<NaiveDate>().unwrap();
        let days = [
            (day("2027-02-12"), Say::Bill),
            (day("2027-02-06"), Say::Purchase),
            (day("2027-02-08"), Say::Trial),
        ];
        let plan = |now: &str| money(&days, &Prefs::default(), t(now));
        let all = plan("02-04 12:00");
        assert_eq!(all.len(), 4);
        let said = |now: &str| -> Vec<String> {
            let ready = ready(&plan(now), &BTreeSet::new(), t(now));
            together(ready).into_iter().map(|(title, _)| title).collect()
        };
        assert_eq!(said("02-06 09:01"), ["Purchase to decide today"]);
        assert_eq!(said("02-07 09:01"), ["Bill due Fri Feb 12", "Trial ends tomorrow"]);
        assert_eq!(said("02-11 09:01"), ["Bill due tomorrow"]);
    }

    #[test]
    fn settings_saved_before_there_were_dates_still_read() {
        let mut old = serde_json::to_value(only_due()).unwrap();
        old.as_object_mut().unwrap().remove("dates");
        let read: Prefs = serde_json::from_value(old).unwrap();
        assert_eq!(read, only_due());
    }
}
