//! Shows alerts, each of them once.

use std::collections::BTreeSet;

use chrono::{DateTime, Utc};
use planner_core::alerts::{self, Prefs};
use planner_core::budget::Books;
use planner_core::updates::Happened;
use rusqlite::Connection;
use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;

use crate::own::{Kind, When};
use crate::{background, Failure};

pub const PREFS: &str = "alerts";
const SENT: &str = "alerts_sent";

/// What to show now, as title and text. Remembers it as shown first, so that a
/// fault never shows it over and over.
fn due(db: &Connection, now: DateTime<Utc>) -> Result<Vec<(String, String)>, Failure> {
    let prefs: Prefs = crate::json_setting(db, PREFS)?;
    let saved = crate::read_saved(db)?;
    let mut sent: Vec<String> = crate::json_setting(db, SENT)?;
    let known: BTreeSet<String> = sent.iter().cloned().collect();
    let mut plan = alerts::plan(&saved.entries, &saved.dates, &prefs, now);
    let today = now.with_timezone(&chrono_tz::America::Toronto).date_naive();
    plan.extend(alerts::money(&Books::read(db)?.to_say(today), &prefs, now));
    let mut ready = alerts::ready(&plan, &known, now);
    if prefs.signed_out {
        ready.extend(alerts::signed_out(&background::signed_out(&saved.sources), &known, now));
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

pub fn show_due(app: &AppHandle) -> Result<(), Failure> {
    for (title, body) in due(&crate::database(app)?, Utc::now())? {
        show(app, title, body);
    }
    Ok(())
}

pub fn show_changes(app: &AppHandle, found: &[Happened]) -> Result<(), Failure> {
    let prefs: Prefs = crate::json_setting(&crate::database(app)?, PREFS)?;
    if let Some((title, body)) = changes(found).filter(|_| prefs.changes) {
        show(app, title, body);
    }
    Ok(())
}

fn show(app: &AppHandle, title: String, body: String) {
    // Refused in the system's settings, which show it.
    let _ = app.notification().builder().title(title).body(body).show();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;

    #[test]
    fn an_alert_is_shown_once() {
        let db = winter();
        check_all(&db, "2027-02-05T22:00:00Z");
        let now = |t: &str| t.parse().unwrap();
        // 4 hours before, and the one of two days before was slept through.
        let shown = due(&db, now("2027-02-05T18:00:30Z")).unwrap();
        assert!(
            shown.contains(&("A3 due today, 5:00 pm".into(), "CS 136".into())),
            "{shown:?}"
        );
        assert_eq!(shown.iter().filter(|(t, _)| t.starts_with("A3")).count(), 1);
        assert_eq!(due(&db, now("2027-02-05T18:01:00Z")).unwrap(), []);
    }

    #[test]
    fn signed_out_is_said_once_a_day_and_can_be_switched_off() {
        let db = winter();
        crate::note_failure(&db, crate::session::Problem::SignedOut).unwrap();
        let now = |t: &str| t.parse().unwrap();
        let said = |t| {
            due(&db, now(t))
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
