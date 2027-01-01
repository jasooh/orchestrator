//! Checks and alerts without being asked.

use chrono::{DateTime, NaiveDate, TimeDelta, Utc};
use planner_core::alerts::OLD;
use planner_core::own::Need;
use rusqlite::Connection;

use crate::found::{SourceState, LEARN};
use crate::session::Problem;
use crate::{store, Saved};

#[cfg(desktop)]
pub use laptop::*;

fn is_out(s: &SourceState) -> bool {
    s.problem == Some(Problem::SignedOut)
}

/// The sites that need you to sign in again. Not those that you never used.
pub fn signed_out(sources: &[SourceState]) -> Vec<&str> {
    let out = sources.iter().filter(|s| is_out(s) && !s.left_out);
    out.map(|s| s.site.as_str()).collect()
}

/// Whether there is an account and a semester to check.
#[cfg_attr(mobile, allow(dead_code))] // A phone doesn't check.
pub fn ready(db: &Connection) -> bool {
    store::setting(db, crate::USER).is_ok_and(|u| u.is_some())
        && crate::read_saved(db).is_ok_and(|s| s.semester.is_some() && !s.no_courses)
}

/// Whether the classes and the exams are over, and nothing else is ahead. With
/// no exam after the last class there may be one that wasn't found.
fn is_over(saved: &Saved, today: NaiveDate) -> bool {
    let classes = saved.lessons.iter().flat_map(|l| &l.meeting.dates);
    let Some(last) = classes.map(|(_, last)| *last).max().filter(|last| *last < today) else {
        return false;
    };
    let mut finals = false;
    for e in saved.entries.iter().filter(|e| !e.gone && !e.done) {
        let days = e.days();
        let asked = |n: &Need| !n.later && !n.old && n.noted.is_empty();
        if days.iter().any(|m| m.when.day >= today) || (e.test && days.is_empty() && e.need.as_ref().is_some_and(asked))
        {
            return false;
        }
        finals |= e.is_exam() && days.iter().any(|m| m.when.day > last);
    }
    finals
}

/// Whether sites weren't read for too long while the term is on: which and
/// since when, and why. This computer has tried and failed, while a phone can
/// only see how old it all is.
pub fn not_read(saved: &Saved, phone: bool, now: DateTime<Utc>) -> Option<(String, String)> {
    let here = crate::day_of;
    let on = saved.span.as_ref()?;
    if !(on.first..=on.last).contains(&here(now)) || is_over(saved, here(now)) {
        return None;
    }
    let most = TimeDelta::days(if phone { 2 } else { 1 });
    let others: Vec<&SourceState> = saved.sources.iter().filter(|s| !is_out(s)).collect();
    let mut old = others.clone();
    // One that was never read has no date, but then it has a problem.
    old.retain(|s| s.checked.is_none_or(|at| now - at > most));
    // Without LEARN none of the others is read, and that is said already.
    let all = old.len() == others.len() && !saved.sources.iter().any(|s| is_out(s) && s.site == LEARN);
    if !all {
        old.retain(|s| s.problem.is_some());
    }
    let failed = old.iter().find_map(|s| s.problem.map(|p| (s, p)));
    if old.is_empty() || (failed.is_none() && !phone) {
        return None;
    }
    let one = all && old.len() > 1;
    let names: Vec<&str> = old.iter().map(|s| s.site.as_str()).collect();
    let since = old.iter().filter_map(|s| s.checked).min();
    let since = since.map(|t| here(t).format(" since %a %b %-d").to_string());
    let title = format!(
        "{} not checked{}",
        if one { "School".into() } else { names.join(", ") },
        since.unwrap_or_default()
    );
    let why = match failed {
        Some((_, Problem::Offline)) => Problem::Offline.words().into(),
        Some((s, p)) if one => format!("{}: {}", s.site, p.words().to_lowercase()),
        Some((_, p)) if old.len() == 1 => p.words().into(),
        _ => OLD.into(),
    };
    Some((title, why))
}

/// A phone doesn't check, and is woken for its alerts.
#[cfg(desktop)]
mod laptop {
    use std::time::Duration;

    use chrono::{DateTime, TimeDelta, Utc};
    use tauri::{AppHandle, Emitter, Manager};

    use super::ready;
    use crate::session::Problem;
    use crate::{notify, store, Failure, Running};

    const EVERY: TimeDelta = TimeDelta::hours(4);

    /// How the last tries went.
    #[derive(Debug, Default, Clone, Copy)]
    pub struct Pace {
        last: Option<DateTime<Utc>>,
        /// In a row, for lack of a network.
        failed: u32,
    }

    impl Pace {
        pub fn since(last: Option<DateTime<Utc>>) -> Pace {
            Pace { last, failed: 0 }
        }

        pub fn tried(&mut self, now: DateTime<Utc>, problem: Option<Problem>) {
            let no_network = matches!(problem, Some(Problem::Offline | Problem::Down));
            self.failed = if no_network { self.failed + 1 } else { 0 };
            self.last = Some(now);
        }

        /// A Mac that just woke has no network for a moment, which says nothing
        /// about the sites.
        pub fn really_tried(&self) -> bool {
            self.failed == 0 || self.failed > 2
        }

        pub fn should_check(&self, now: DateTime<Utc>) -> bool {
            let wait = match self.failed {
                0 => EVERY,
                1 => TimeDelta::minutes(1),
                2 => TimeDelta::minutes(5),
                _ => TimeDelta::minutes(15),
            };
            // A last try that is still to come means that the clock was set back.
            self.last.is_none_or(|last| last > now || now - last >= wait)
        }
    }

    /// Runs for as long as the app does. Looks at the clock often instead of
    /// sleeping for hours, since timers stop while a Mac sleeps.
    pub async fn run(app: AppHandle) {
        let last = crate::database(&app).ok().and_then(|db| {
            let term = crate::semester(&db).ok()??;
            let text = store::setting(&db, &crate::of(term, crate::LAST_CHECKED)).ok()??;
            text.parse().ok()
        });
        let mut pace = Pace::since(last);
        loop {
            if pace.should_check(Utc::now()) && crate::database(&app).is_ok_and(|db| ready(&db)) {
                // Something is running already: tried again in a moment.
                match check(&app).await {
                    Err(Failure::Busy | Failure::Stopped) => {}
                    Err(Failure::Problem(p)) => pace.tried(Utc::now(), Some(p)),
                    _ => pace.tried(Utc::now(), None),
                }
            }
            // A fault here has nowhere to be shown, and is tried again.
            let _ = notify::show_due(&app, pace.really_tried());
            tokio::time::sleep(Duration::from_secs(30)).await;
        }
    }

    /// One check that nobody waits for. Opens no window.
    pub async fn check(app: &AppHandle) -> Result<(), Failure> {
        if !crate::database(app).is_ok_and(|db| ready(&db)) {
            return Ok(());
        }
        let running = app.state::<Running>();
        let _running = running.start()?;
        let result = running.check(crate::check_now(app, false, None)).await;
        let _ = app.emit_to("main", "changed", ());
        if let Ok(found) = &result {
            let _ = notify::show_changes(app, &found.updates_now);
        }
        result.map(drop)
    }
}

#[cfg(test)]
mod tests {
    use chrono::{DateTime, TimeDelta, Utc};

    use super::*;
    use crate::{Failure, Running};

    #[test]
    fn checks_every_four_hours() {
        let now: DateTime<Utc> = "2027-02-04T19:10:00Z".parse().unwrap();
        let after = |minutes| Pace::since(Some(now - TimeDelta::minutes(minutes))).should_check(now);
        assert!(Pace::default().should_check(now));
        assert!(after(240) && !after(239) && !after(0));
        // The clock was set back.
        assert!(after(-10));
    }

    #[test]
    fn without_a_network_it_tries_again_soon_and_then_less_often() {
        let now: DateTime<Utc> = "2027-02-04T19:10:00Z".parse().unwrap();
        let mut pace = Pace::default();
        for wait in [1, 5, 15, 15] {
            pace.tried(now, Some(Problem::Offline));
            let at = |m| pace.should_check(now + TimeDelta::minutes(m));
            assert!(at(wait) && !at(wait - 1), "{wait}");
            assert_eq!(pace.really_tried(), wait == 15);
        }
        for other in [None, Some(Problem::SignedOut)] {
            pace.tried(now, other);
            assert!(!pace.should_check(now + TimeDelta::minutes(15)) && pace.really_tried());
        }
    }

    #[test]
    fn never_two_checks_at_once() {
        let running = Running::default();
        let first = running.start().unwrap();
        assert!(matches!(running.start(), Err(Failure::Busy)));
        drop(first);
        assert!(running.start().is_ok());
    }

    #[tokio::test]
    async fn a_sign_in_ends_a_check() {
        let running = Running::default();
        let check = async {
            let _running = running.start().unwrap();
            running.check(std::future::pending::<Result<(), Failure>>()).await
        };
        let sign_in = async {
            let _running = running.instead().await;
            assert!(matches!(running.start(), Err(Failure::Busy)));
        };
        let both = async { tokio::join!(check, sign_in).0 };
        let ended = tokio::time::timeout(std::time::Duration::from_secs(2), both).await;
        assert!(matches!(ended, Ok(Err(Failure::Stopped))));
        assert!(running.check(async { Ok(1) }).await.is_ok_and(|n| n == 1));
    }
}
