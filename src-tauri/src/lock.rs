//! The PIN of the Money screen. Only a slow hash of it is kept, and the
//! database it is in has a key of its own.

use std::sync::Mutex;

use argon2::password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use chrono::{DateTime, TimeDelta, Utc};
use planner_core::store;
use rusqlite::Connection;
use serde::Serialize;

use crate::Failure;

pub use planner_core::sync::PIN;
pub const WRONG: &str = "pin_wrong";
/// Holds the PIN's hash that was used on this device, so that a PIN changed
/// elsewhere has to be typed here first.
pub const FINGER: &str = "finger";
const AWAY: TimeDelta = TimeDelta::minutes(1);

/// When it was last looked at, if it is open.
#[derive(Default)]
pub struct Lock(Mutex<Option<DateTime<Utc>>>);

#[derive(Debug, PartialEq, Serialize)]
pub struct LockState {
    /// Whether there is a PIN.
    pin: bool,
    open: bool,
    /// Seconds until it can be tried again.
    wait: i64,
}

impl Lock {
    fn last(&self) -> std::sync::MutexGuard<'_, Option<DateTime<Utc>>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Goes by the clock on the wall, since others stop while a Mac sleeps. One
    /// that was set back locks too.
    pub fn is_open(&self, now: DateTime<Utc>) -> bool {
        let mut last = self.last();
        let open = last.is_some_and(|at| at <= now && now - at <= AWAY);
        if !open {
            *last = None;
        }
        open
    }

    /// Refuses if it is locked, and otherwise starts the minute again.
    pub fn pass(&self, now: DateTime<Utc>) -> Result<(), Failure> {
        if !self.is_open(now) {
            return Err(Failure::Locked);
        }
        *self.last() = Some(now);
        Ok(())
    }

    pub fn shut(&self) {
        *self.last() = None;
    }

    pub fn state(&self, db: &Connection, now: DateTime<Utc>) -> Result<LockState, Failure> {
        Ok(LockState {
            pin: store::setting(db, PIN)?.is_some(),
            open: self.is_open(now),
            wait: wait(db, now)?,
        })
    }

    /// A new PIN needs the old one, if there is one.
    pub fn set(&self, db: &Connection, old: Option<&str>, new: &str, now: DateTime<Utc>) -> Result<(), Failure> {
        if store::setting(db, PIN)?.is_some() {
            check(db, old.unwrap_or_default(), now)?;
        }
        if !(4..=12).contains(&new.len()) || !new.bytes().all(|b| b.is_ascii_digit()) {
            return Err(Failure::BadPin);
        }
        let salt = SaltString::generate(&mut OsRng);
        let hash = Argon2::default()
            .hash_password(new.as_bytes(), &salt)
            .map_err(|_| Failure::Internal("the PIN couldn't be saved".into()))?;
        store::set_setting(db, PIN, &hash.to_string())?;
        store::set_setting(db, FINGER, &hash.to_string())?;
        *self.last() = Some(now);
        Ok(())
    }

    pub fn open(&self, db: &Connection, pin: &str, now: DateTime<Utc>) -> Result<(), Failure> {
        check(db, pin, now)?;
        if let Some(hash) = store::setting(db, PIN)? {
            store::set_setting(db, FINGER, &hash)?;
        }
        *self.last() = Some(now);
        Ok(())
    }

    /// After the system has seen the finger.
    pub fn open_with_finger(&self, db: &Connection, now: DateTime<Utc>) -> Result<(), Failure> {
        if !finger(db)? {
            return Err(Failure::Locked);
        }
        *self.last() = Some(now);
        Ok(())
    }
}

/// Whether a finger may stand for the PIN on this device.
pub fn finger(db: &Connection) -> Result<bool, Failure> {
    let pin = store::setting(db, PIN)?;
    Ok(pin.is_some() && pin == store::setting(db, FINGER)?)
}

/// How many were wrong in a row, and when the last was.
fn wrong(db: &Connection) -> Result<(u32, Option<DateTime<Utc>>), Failure> {
    let text = store::setting(db, WRONG)?.unwrap_or_default();
    let (count, at) = text.split_once(' ').unwrap_or_default();
    Ok((count.parse().unwrap_or(0), at.parse().ok()))
}

/// Four are free. Then a minute, which doubles, up to an hour.
fn wait(db: &Connection, now: DateTime<Utc>) -> Result<i64, Failure> {
    let (count, Some(at)) = wrong(db)? else { return Ok(0) };
    if count < 5 {
        return Ok(0);
    }
    let long = 60 * (1 << (count - 5).min(6)).min(60);
    // A clock that was set back doesn't make it longer, nor does it help.
    let since = (now - at).num_seconds().max(0);
    Ok((long - since).max(0))
}

fn check(db: &Connection, pin: &str, now: DateTime<Utc>) -> Result<(), Failure> {
    let left = wait(db, now)?;
    if left > 0 {
        return Err(Failure::Wait(left));
    }
    let hash = store::setting(db, PIN)?.ok_or(Failure::WrongPin)?;
    let hash = PasswordHash::new(&hash).map_err(|_| Failure::Internal("the PIN is damaged".into()))?;
    // Counted before it is tried, so that quitting in between doesn't help.
    let (count, _) = wrong(db)?;
    store::set_setting(db, WRONG, &format!("{} {}", count + 1, now.to_rfc3339()))?;
    if Argon2::default().verify_password(pin.as_bytes(), &hash).is_err() {
        return Err(Failure::WrongPin);
    }
    store::set_setting(db, WRONG, "")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Connection {
        store::open(std::path::Path::new(":memory:"), &store::Key([0; 32])).unwrap()
    }
    fn at(seconds: i64) -> DateTime<Utc> {
        "2027-02-04T19:10:00Z".parse::<DateTime<Utc>>().unwrap() + TimeDelta::seconds(seconds)
    }

    #[test]
    fn a_finger_only_stands_for_a_pin_that_was_typed_here() {
        let (lock, db) = (Lock::default(), db());
        assert!(!finger(&db).unwrap(), "there is no PIN");
        assert!(matches!(lock.open_with_finger(&db, at(0)), Err(Failure::Locked)));
        lock.set(&db, None, "1234", at(0)).unwrap();
        lock.shut();
        lock.open_with_finger(&db, at(5)).unwrap();
        assert!(lock.is_open(at(10)));
        // Another device changed it.
        let salt = SaltString::generate(&mut OsRng);
        let hash = Argon2::default().hash_password(b"5678", &salt).unwrap();
        store::set_setting(&db, PIN, &hash.to_string()).unwrap();
        lock.shut();
        assert!(!finger(&db).unwrap());
        assert!(matches!(lock.open_with_finger(&db, at(20)), Err(Failure::Locked)));
        lock.open(&db, "5678", at(20)).unwrap();
        assert!(finger(&db).unwrap());
    }

    #[test]
    fn it_locks_after_a_minute_away() {
        let (lock, db) = (Lock::default(), db());
        assert!(matches!(lock.pass(at(0)), Err(Failure::Locked)));
        lock.set(&db, None, "1234", at(0)).unwrap();
        assert!(lock.pass(at(50)).is_ok() && lock.pass(at(110)).is_ok());
        // Straight after a sleep, and it stays locked.
        assert!(matches!(lock.pass(at(171)), Err(Failure::Locked)));
        assert!(!lock.is_open(at(120)));
        lock.open(&db, "1234", at(200)).unwrap();
        assert!(!lock.is_open(at(190)), "the clock was set back");
        lock.open(&db, "1234", at(200)).unwrap();
        lock.shut();
        assert!(!lock.is_open(at(200)));
    }

    #[test]
    fn wrong_ones_take_longer_and_longer() {
        let (lock, db) = (Lock::default(), db());
        lock.set(&db, None, "1234", at(0)).unwrap();
        lock.shut();
        for n in 0..5 {
            assert!(matches!(lock.open(&db, "4321", at(n)), Err(Failure::WrongPin)));
        }
        // Not even the right one, and also not after the app was quit.
        assert!(matches!(
            Lock::default().open(&db, "1234", at(10)),
            Err(Failure::Wait(54))
        ));
        assert!(matches!(lock.open(&db, "4321", at(70)), Err(Failure::WrongPin)));
        assert_eq!(
            lock.state(&db, at(70)).unwrap(),
            LockState {
                pin: true,
                open: false,
                wait: 120
            }
        );
        lock.open(&db, "1234", at(200)).unwrap();
        assert_eq!(
            lock.state(&db, at(200)).unwrap(),
            LockState {
                pin: true,
                open: true,
                wait: 0
            }
        );
    }

    #[test]
    fn a_new_pin_needs_the_old_one_and_none_is_kept() {
        let (lock, db) = (Lock::default(), db());
        for bad in ["123", "12a4", "", "1234567890123"] {
            assert!(matches!(lock.set(&db, None, bad, at(0)), Err(Failure::BadPin)));
        }
        lock.set(&db, None, "1234", at(0)).unwrap();
        assert!(matches!(lock.set(&db, None, "5678", at(1)), Err(Failure::WrongPin)));
        assert!(matches!(
            lock.set(&db, Some("9999"), "5678", at(1)),
            Err(Failure::WrongPin)
        ));
        lock.set(&db, Some("1234"), "5678", at(2)).unwrap();
        lock.open(&db, "5678", at(3)).unwrap();
        let kept = store::setting(&db, PIN).unwrap().unwrap();
        assert!(kept.starts_with("$argon2id$") && !kept.contains("5678"));
    }
}
