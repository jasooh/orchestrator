//! Checks and alerts without being asked.

use crate::found;
use crate::session::Problem;

#[cfg(desktop)]
pub use laptop::*;

/// The sites that need you to sign in again.
pub fn signed_out(sources: &[found::SourceState]) -> Vec<&str> {
    let out = sources.iter().filter(|s| s.problem == Some(Problem::SignedOut));
    out.map(|s| s.site.as_str()).collect()
}

/// A phone doesn't check, and is woken for its alerts.
#[cfg(desktop)]
mod laptop {
    use std::time::Duration;

    use chrono::{DateTime, TimeDelta, Utc};
    use tauri::{AppHandle, Emitter, Manager};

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
            if pace.should_check(Utc::now()) && ready(&app) {
                // Something is running already: tried again in a moment.
                match check(&app).await {
                    Err(Failure::Busy) => {}
                    Err(Failure::Problem(p)) => pace.tried(Utc::now(), Some(p)),
                    _ => pace.tried(Utc::now(), None),
                }
            }
            // A fault here has nowhere to be shown, and is tried again.
            let _ = notify::show_due(&app);
            tokio::time::sleep(Duration::from_secs(30)).await;
        }
    }

    /// Whether there is an account and a semester to check.
    fn ready(app: &AppHandle) -> bool {
        crate::database(app).is_ok_and(|db| {
            store::setting(&db, crate::USER).is_ok_and(|u| u.is_some())
                && crate::semester(&db).is_ok_and(|t| t.is_some())
        })
    }

    /// One check that nobody waits for. Opens no window.
    pub async fn check(app: &AppHandle) -> Result<(), Failure> {
        let running = app.state::<Running>();
        let _running = running.start()?;
        let result = crate::check_now(app, false, None).await;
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
        }
        for other in [None, Some(Problem::SignedOut)] {
            pace.tried(now, other);
            assert!(!pace.should_check(now + TimeDelta::minutes(15)));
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
}
