//! Shows alerts, each of them once.

use std::collections::BTreeSet;

use chrono::{DateTime, TimeDelta, Utc};
use planner_core::alerts::{self, Alert, Prefs};
use planner_core::budget::Books;
use planner_core::updates::Happened;
use rusqlite::Connection;
use serde::Serialize;
#[cfg(desktop)]
use tauri::AppHandle;
#[cfg(desktop)]
use tauri_plugin_notification::NotificationExt;

use crate::own::{Kind, When};
use crate::{background, store, Failure, Saved};

pub const PREFS: &str = "alerts";
const SENT: &str = "alerts_sent";
/// When the last update was found that this phone knows of.
#[cfg_attr(desktop, allow(dead_code))] // Only a phone looks ahead.
pub const TOLD: &str = "updates_told";

/// What to show now, as title and text. Remembers it as shown first, so that a
/// fault never shows it over and over. `tried` is whether the sites were really
/// tried.
#[cfg(desktop)]
fn due(db: &Connection, tried: bool, now: DateTime<Utc>) -> Result<Vec<(String, String)>, Failure> {
    let mut prefs: Prefs = crate::json_setting(db, PREFS)?;
    prefs.signed_out &= alerts::quiet_until(&prefs, now).is_none();
    let saved = crate::read_saved(db)?;
    let old = background::not_read(&saved, false, now).filter(|_| tried);
    due_of(db, &prefs, &saved, old, &plan(db, &prefs, &saved, now)?, now)
}

fn plan(db: &Connection, prefs: &Prefs, saved: &Saved, now: DateTime<Utc>) -> Result<Vec<Alert>, Failure> {
    let mut plan = alerts::plan(&saved.entries, &saved.dates, prefs, now);
    let today = now.with_timezone(&chrono_tz::America::Toronto).date_naive();
    plan.extend(alerts::money(&Books::read(db)?.to_say(today), prefs, now));
    Ok(plan)
}

fn due_of(
    db: &Connection,
    prefs: &Prefs,
    saved: &Saved,
    old: Option<(String, String)>,
    plan: &[Alert],
    now: DateTime<Utc>,
) -> Result<Vec<(String, String)>, Failure> {
    let mut sent: Vec<String> = crate::json_setting(db, SENT)?;
    let known: BTreeSet<String> = sent.iter().cloned().collect();
    let mut ready = alerts::ready(plan, &known, now);
    if prefs.signed_out {
        let out = alerts::signed_out(&background::signed_out(&saved.sources), &known, now);
        ready.extend(match (out, old) {
            // One alert has room for both.
            (Some(mut out), Some((not_read, _))) => {
                out.body = not_read;
                Some(out)
            }
            (None, Some((title, body))) => alerts::not_up_to_date(title, body, &known, now),
            (out, None) => out,
        });
    }
    if ready.is_empty() {
        return Ok(vec![]);
    }
    sent.extend(ready.iter().map(|a| a.id.clone()));
    // More than a semester has. The oldest are long past.
    let extra = sent.len().saturating_sub(2000);
    sent.drain(..extra);
    crate::set_json(db, SENT, &sent)?;
    Ok(alerts::together(ready))
}

/// What a check found, in one alert.
fn changes(found: &[Happened]) -> Option<(String, String)> {
    let day = |w: &Option<When>| w.as_ref().map(|w| w.day.format("%a %b %-d").to_string());
    match found {
        [] => None,
        [one] => {
            let name = &one.title;
            let title = match (one.kind, day(&one.now)) {
                (Kind::Moved, Some(day)) => format!("{name} moved to {day}"),
                (Kind::New, Some(day)) => format!("{name} added, {day}"),
                (Kind::New, None) => format!("{name} added"),
                (Kind::Graded, _) => format!("{name} graded"),
                (Kind::Two | Kind::Clash, _) => format!("{name} has two dates"),
                (Kind::Place | Kind::Differs, _) => match &one.detail {
                    Some(place) => format!("{name}: {place}"),
                    None => format!("{name} has a new room"),
                },
                _ => "Date needed".into(),
            };
            Some((title, one.course.clone()))
        }
        many => {
            let mut names: Vec<&str> = many
                .iter()
                .map(|h| h.title.as_str())
                .filter(|t| !t.is_empty())
                .collect();
            names.dedup();
            Some((format!("{} updates", many.len()), names.join(", ")))
        }
    }
}

#[cfg_attr(desktop, allow(dead_code))] // Only a phone looks ahead.
/// What a phone does with its alerts. Nothing of this app runs while it is
/// closed, so the phone wakes it.
#[derive(Debug, Serialize)]
pub struct Look {
    /// Title and text.
    pub show: Vec<(String, String)>,
    pub next: DateTime<Utc>,
}

#[cfg_attr(desktop, allow(dead_code))] // Only a phone looks ahead.
pub fn look(db: &Connection, now: DateTime<Utc>) -> Result<Look, Failure> {
    let mut prefs: Prefs = crate::json_setting(db, PREFS)?;
    let saved = crate::read_saved(db)?;
    let plan = plan(db, &prefs, &saved, now)?;
    // Mornings are planned a day ahead, so it looks at least that often.
    let day = std::iter::once(now + TimeDelta::days(1));
    let mut next = plan
        .iter()
        .map(|a| a.at)
        .filter(|at| *at > now)
        .chain(day)
        .min()
        .unwrap_or(now);
    let quiet = alerts::quiet_until(&prefs, now);
    let old = background::not_read(&saved, true, now);
    let out = prefs.signed_out && (old.is_some() || !background::signed_out(&saved.sources).is_empty());
    prefs.signed_out &= quiet.is_none();
    let mut show = due_of(db, &prefs, &saved, old, &plan, now)?;

    // These come at any hour, so they wait here.
    let told: Option<DateTime<Utc>> = store::setting(db, TOLD)?.and_then(|t| t.parse().ok());
    let latest = saved.updates.iter().map(|u| u.at).max();
    let new = |u: &&crate::Update| told.is_some_and(|t| u.at > t);
    let news: Vec<Happened> = saved.updates.iter().filter(new).map(|u| u.what.clone()).collect();
    if let Some(end) = quiet.filter(|_| out || !news.is_empty()) {
        next = next.min(end);
    }
    if told.is_none() || (quiet.is_none() && !news.is_empty()) {
        // From the beginning if there is nothing yet, so that the first one counts.
        let at = latest.unwrap_or(now);
        store::set_setting(db, TOLD, &at.to_rfc3339())?;
        show.extend(changes(&news).filter(|_| prefs.changes));
    }
    Ok(Look { show, next })
}

#[cfg(desktop)]
pub fn show_due(app: &AppHandle, tried: bool) -> Result<(), Failure> {
    for (title, body) in due(&crate::database(app)?, tried, Utc::now())? {
        show(app, title, body);
    }
    Ok(())
}

#[cfg(desktop)]
pub fn show_changes(app: &AppHandle, found: &[Happened]) -> Result<(), Failure> {
    let prefs: Prefs = crate::json_setting(&crate::database(app)?, PREFS)?;
    if let Some((title, body)) = changes(found).filter(|_| prefs.changes) {
        show(app, title, body);
    }
    Ok(())
}

#[cfg(desktop)]
pub fn show(app: &AppHandle, title: String, body: String) {
    // Refused in the system's settings, which show it.
    let _ = app.notification().builder().title(title).body(body).show();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::{Check, Part, Trouble};
    use crate::merge::testing::learn;
    use crate::session::Problem;
    use crate::tests::*;

    #[test]
    fn an_alert_is_shown_once() {
        let db = winter();
        check_all(&db, "2027-02-05T22:00:00Z");
        let now = |t: &str| t.parse().unwrap();
        // 4 hours before, and the one of two days before was slept through.
        let shown = due(&db, true, now("2027-02-05T18:00:30Z")).unwrap();
        assert!(
            shown.contains(&("A3 due today, 5:00 pm".into(), "CS 136".into())),
            "{shown:?}"
        );
        assert_eq!(shown.iter().filter(|(t, _)| t.starts_with("A3")).count(), 1);
        assert_eq!(due(&db, true, now("2027-02-05T18:01:00Z")).unwrap(), []);
    }

    #[test]
    fn a_phone_is_told_when_to_look_again() {
        let db = winter();
        check_at(&db, "03", result(vec![learn("1", "A3", "2027-02-05T22:00:00Z")]));
        let at = |t: &str| t.parse::<DateTime<Utc>>().unwrap();
        // Two days before, then a day later, and then the summary of the day itself.
        let first = look(&db, at("2027-02-03T21:59:00Z")).unwrap();
        assert!(first.show.is_empty(), "{first:?}");
        assert_eq!(first.next, at("2027-02-03T22:00:00Z"));
        let second = look(&db, at("2027-02-03T22:00:00Z")).unwrap();
        assert_eq!(second.show, [("A3 due Fri Feb 5, 5:00 pm".into(), "CS 136".into())]);
        assert_eq!(second.next, at("2027-02-04T22:00:00Z"));
        assert_eq!(look(&db, second.next).unwrap().next, at("2027-02-05T13:30:00Z"));
    }

    #[test]
    fn a_phone_tells_what_the_laptop_found_once() {
        let db = winter();
        let at = |t: &str| t.parse::<DateTime<Utc>>().unwrap();
        let found = |title: &str, t| {
            let one = Happened {
                entry: None,
                course: "CS 136".into(),
                title: title.into(),
                kind: Kind::Graded,
                was: None,
                now: None,
                detail: None,
            };
            planner_core::updates::add(&db, "1271", at(t), &[one]).unwrap();
        };
        let told = |t| look(&db, at(t)).unwrap().show;
        // What was there before the phone was is not news.
        found("Quiz 1", "2027-02-01T18:00:00Z");
        assert_eq!(told("2027-02-01T18:01:00Z"), []);
        found("Quiz 2", "2027-02-01T19:00:00Z");
        assert_eq!(
            told("2027-02-01T19:01:00Z"),
            [("Quiz 2 graded".into(), "CS 136".into())]
        );
        assert_eq!(told("2027-02-01T19:02:00Z"), []);
        let quiet = Prefs {
            changes: false,
            ..Prefs::default()
        };
        crate::set_json(&db, PREFS, &quiet).unwrap();
        found("Quiz 3", "2027-02-01T20:00:00Z");
        assert_eq!(told("2027-02-01T20:01:00Z"), []);
        // Nor is it told later on.
        crate::set_json(&db, PREFS, &Prefs::default()).unwrap();
        assert_eq!(told("2027-02-01T20:02:00Z"), []);
    }

    #[test]
    fn changes_found_at_night_wait_for_the_morning() {
        let db = winter();
        let at = |t: &str| t.parse::<DateTime<Utc>>().unwrap();
        assert_eq!(look(&db, at("2027-02-01T18:00:00Z")).unwrap().show, []);
        let one = Happened {
            entry: None,
            course: "CS 136".into(),
            title: "Quiz 2".into(),
            kind: Kind::Graded,
            was: None,
            now: None,
            detail: None,
        };
        planner_core::updates::add(&db, "1271", at("2027-02-02T06:00:00Z"), &[one]).unwrap();
        let night = look(&db, at("2027-02-02T06:01:00Z")).unwrap();
        assert_eq!((night.show.len(), night.next), (0, at("2027-02-02T13:00:00Z")));
        assert_eq!(look(&db, at("2027-02-02T13:00:00Z")).unwrap().show.len(), 1);
    }

    #[test]
    fn signed_out_is_said_once_a_day_and_can_be_switched_off() {
        let db = winter();
        crate::note_failure(&db, crate::session::Problem::SignedOut).unwrap();
        let now = |t: &str| t.parse().unwrap();
        let said = |t| {
            due(&db, true, now(t))
                .unwrap()
                .into_iter()
                .map(|(t, _)| t)
                .collect::<Vec<_>>()
        };
        assert_eq!(said("2027-02-01T18:00:00Z"), ["Signed out of LEARN"]);
        assert!(said("2027-02-01T20:00:00Z").is_empty());
        assert_eq!(said("2027-02-02T18:00:00Z"), ["Signed out of LEARN"]);
        let quiet = Prefs {
            signed_out: false,
            ..Prefs::default()
        };
        crate::set_json(&db, PREFS, &quiet).unwrap();
        assert!(said("2027-02-03T18:00:00Z").is_empty());
    }

    /// Only what is said about the sites.
    fn of_sites(shown: Vec<(String, String)>) -> Vec<(String, String)> {
        let about = |t: &str| t.contains("not checked") || t.starts_with("Signed out");
        shown.into_iter().filter(|(title, _)| about(title)).collect()
    }

    fn said(title: &str, body: &str) -> (String, String) {
        (title.into(), body.into())
    }

    #[test]
    fn sites_that_were_not_read_for_a_day_are_said_once_a_day() {
        let db = winter();
        // Read on Monday at 7 am.
        check_all(&db, "2027-02-20T22:00:00Z");
        let at = |t: &str, tried| of_sites(due(&db, tried, t.parse().unwrap()).unwrap());
        assert_eq!(at("2027-02-03T18:00:00Z", true), [], "it was shut, and checks now");
        crate::note_failure(&db, Problem::Down).unwrap();
        let old = said("School not checked since Mon Feb 1", "LEARN: site down");
        assert_eq!(at("2027-02-02T11:00:00Z", true), [], "not a day yet");
        assert_eq!(at("2027-02-02T18:00:00Z", false), [], "it just woke up");
        assert_eq!(at("2027-02-02T18:00:00Z", true), std::slice::from_ref(&old));
        assert_eq!(at("2027-02-02T22:00:00Z", true), []);
        assert_eq!(at("2027-02-03T06:00:00Z", true), [], "quiet hours");
        assert_eq!(at("2027-02-03T13:00:00Z", true), [old]);
        crate::note_failure(&db, Problem::Offline).unwrap();
        assert_eq!(
            at("2027-02-04T18:00:00Z", true),
            [said("School not checked since Mon Feb 1", "No connection")]
        );
        assert_eq!(at("2027-05-02T18:00:00Z", true), [], "the term is over");
        let off = Prefs {
            signed_out: false,
            ..Prefs::default()
        };
        crate::set_json(&db, PREFS, &off).unwrap();
        assert_eq!(at("2027-02-05T18:00:00Z", true), []);
    }

    #[test]
    fn one_site_that_was_not_read_is_named() {
        let db = winter();
        let failing = |all: &[(Part, Problem)]| {
            let problems = all.iter().map(|&(part, problem)| Trouble { part, problem }).collect();
            Check {
                problems,
                ..result(vec![])
            }
        };
        check_at(&db, "01", result(vec![]));
        for day in ["02", "03"] {
            check_at(&db, day, failing(&[(Part::Odyssey, Problem::Down)]));
        }
        let at = |t: &str| of_sites(due(&db, true, t.parse().unwrap()).unwrap());
        assert_eq!(
            at("2027-02-03T18:00:00Z"),
            [said("Odyssey not checked since Mon Feb 1", "Site down")]
        );
        // One alert has room for both.
        let both = [(Part::Odyssey, Problem::Down), (Part::Calendar, Problem::SignedOut)];
        check_at(&db, "04", failing(&both));
        assert_eq!(
            at("2027-02-04T18:00:00Z"),
            [said("Signed out of LEARN", "Odyssey not checked since Mon Feb 1")]
        );
        // The rest is only old because LEARN has to be read first.
        check_at(&db, "05", failing(&[(Part::Calendar, Problem::SignedOut)]));
        assert_eq!(
            at("2027-02-08T18:00:00Z"),
            [said("Signed out of LEARN", "Deadlines not up to date")]
        );
    }

    #[test]
    fn a_phone_says_when_its_dates_are_two_days_old() {
        let db = winter();
        check_all(&db, "2027-02-20T22:00:00Z");
        let at = |t: &str| look(&db, t.parse().unwrap()).unwrap();
        assert_eq!(of_sites(at("2027-02-02T18:00:00Z").show), []);
        // The laptop is shut, so nothing failed. It waits for the morning.
        let early = at("2027-02-03T12:30:00Z");
        assert_eq!(of_sites(early.show), []);
        assert_eq!(early.next, "2027-02-03T13:00:00Z".parse::<DateTime<Utc>>().unwrap());
        let old = [said("School not checked since Mon Feb 1", "Deadlines not up to date")];
        assert_eq!(of_sites(at("2027-02-03T13:00:00Z").show), old);
        assert_eq!(of_sites(at("2027-02-03T18:00:00Z").show), []);
        assert_eq!(of_sites(at("2027-02-04T18:00:00Z").show), old);
    }

    #[test]
    fn changes_are_told_in_one_alert() {
        let day = |d: &str| {
            Some(When {
                day: d.parse().unwrap(),
                time: None,
                until: None,
            })
        };
        let of = |kind, title: &str, was, now, detail: Option<&str>| Happened {
            entry: None,
            course: "CS 136".into(),
            title: title.into(),
            kind,
            was,
            now,
            detail: detail.map(Into::into),
        };
        let moved = of(Kind::Moved, "A3", day("2027-02-03"), day("2027-02-05"), None);
        let told = |all: &[Happened]| changes(all);
        assert_eq!(told(&[]), None);
        assert_eq!(
            told(std::slice::from_ref(&moved)),
            Some(("A3 moved to Fri Feb 5".into(), "CS 136".into()))
        );
        let graded = of(Kind::Graded, "Quiz 2", None, None, Some("8 / 10"));
        // A mark is not for a lock screen.
        assert_eq!(
            told(std::slice::from_ref(&graded)),
            Some(("Quiz 2 graded".into(), "CS 136".into()))
        );
        let new = of(Kind::New, "A4", None, day("2027-02-12"), None);
        assert_eq!(
            told(std::slice::from_ref(&new)),
            Some(("A4 added, Fri Feb 12".into(), "CS 136".into()))
        );
        assert_eq!(
            told(&[moved, graded, new]),
            Some(("3 updates".into(), "A3, Quiz 2, A4".into()))
        );
    }
}
