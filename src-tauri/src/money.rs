//! The commands of the Money screen. All of them refuse while it is locked.

use base64::{prelude::BASE64_STANDARD, Engine};
use chrono::{DateTime, NaiveDate, Utc};
use planner_core::budget::{Books, View};
use planner_core::money::{self, Account, Act, Decided, Preview, Quick};
use planner_core::statement::{self, Bank, Statement};
use planner_core::store;
use rusqlite::Connection;
use serde::Serialize;

use crate::lock::Lock;
use crate::Failure;

/// A change, and the number to undo it by.
#[derive(Debug, Serialize)]
pub struct Changed {
    view: View,
    undo: i64,
}

/// One account of a bank file.
#[derive(Debug, PartialEq, Serialize)]
pub struct Found {
    bank: Bank,
    kind: Option<String>,
    count: usize,
    from: NaiveDate,
    to: NaiveDate,
    /// The account that such a file was saved to before.
    account: Option<i64>,
}

/// What a bank file would change.
#[derive(Debug, Serialize)]
pub struct Shown {
    #[serde(flatten)]
    preview: Preview,
    /// What is in the account after that, or owed on it.
    after: i64,
}

/// The database of an open Money screen.
pub struct Desk<'a> {
    db: &'a Connection,
    now: DateTime<Utc>,
}

pub fn desk<'a>(db: &'a Connection, lock: &Lock, now: DateTime<Utc>) -> Result<Desk<'a>, Failure> {
    lock.pass(now)?;
    money::begin(db)?;
    Ok(Desk { db, now })
}

impl Desk<'_> {
    pub fn view(&self, today: NaiveDate) -> Result<View, Failure> {
        Ok(Books::read(self.db)?.view(today))
    }

    pub fn act(&self, act: Act, today: NaiveDate) -> Result<Changed, Failure> {
        let undo = money::act(self.db, act, today, self.now)?;
        Ok(Changed {
            view: self.view(today)?,
            undo,
        })
    }

    pub fn undo(&self, step: i64, today: NaiveDate) -> Result<View, Failure> {
        if !money::undo(self.db, step, self.now)? {
            return Err(Failure::Changed);
        }
        self.view(today)
    }

    pub fn sooner(&self, cents: i64, today: NaiveDate) -> Result<Option<i64>, Failure> {
        Ok(Books::read(self.db)?.sooner(today, cents))
    }

    fn accounts(&self) -> Result<Vec<Account>, Failure> {
        Ok(money::all(self.db)?)
    }

    /// The accounts in a file that have anything in them.
    pub fn read(&self, file: &str) -> Result<Vec<Found>, Failure> {
        let accounts = self.accounts()?;
        let found = |s: &Statement| {
            let days = s.rows.iter().map(|r| r.day);
            let like = (s.bank, s.kind.clone());
            Some(Found {
                bank: s.bank,
                kind: s.kind.clone(),
                count: s.rows.len(),
                from: days.clone().min()?,
                to: days.max()?,
                account: accounts.iter().find(|a| a.file.as_ref() == Some(&like)).map(|a| a.id),
            })
        };
        Ok(statements(file)?.iter().filter_map(found).collect())
    }

    pub fn preview(
        &self,
        file: &str,
        n: usize,
        account: i64,
        decided: &Decided,
        today: NaiveDate,
    ) -> Result<Shown, Failure> {
        self.known(account)?;
        let s = nth(file, n)?;
        Ok(Shown {
            preview: money::preview(self.db, account, s.bank, &s.rows)?,
            after: money::after(self.db, account, (s.bank, s.kind), &s.rows, decided, today, self.now)?,
        })
    }

    fn known(&self, account: i64) -> Result<(), Failure> {
        let there = self.accounts()?.iter().any(|a| a.id == account);
        there.then_some(()).ok_or(Failure::Changed)
    }

    pub fn save(
        &self,
        file: &str,
        n: usize,
        account: i64,
        decided: &Decided,
        today: NaiveDate,
    ) -> Result<Changed, Failure> {
        self.known(account)?;
        let s = nth(file, n)?;
        let undo = money::import(self.db, account, (s.bank, s.kind), &s.rows, decided, today, self.now)?;
        Ok(Changed {
            view: self.view(today)?,
            undo,
        })
    }
}

/// Files are only ever held in memory, and nothing of them is logged.
fn statements(file: &str) -> Result<Vec<Statement>, Failure> {
    let bytes = BASE64_STANDARD
        .decode(file)
        .map_err(|_| Failure::File(statement::Refused::Unfamiliar))?;
    let mut all = statement::read(&bytes).map_err(Failure::File)?;
    all.retain(|s| !s.rows.is_empty());
    Ok(all)
}

fn nth(file: &str, n: usize) -> Result<Statement, Failure> {
    statements(file)?.into_iter().nth(n).ok_or(Failure::Changed)
}

/// For Today, so without the lock.
pub fn quick(db: &Connection, today: NaiveDate) -> Result<Quick, Failure> {
    money::begin(db)?;
    Ok(money::quick(db, today)?)
}

/// Everything of the Money screen and its PIN, for when that is forgotten. It
/// also stops syncing: another device would send all of it again, and forgetting
/// the PIN would be a way around it. The others keep theirs.
pub fn forget(db: &Connection, lock: &Lock) -> Result<(), Failure> {
    lock.shut();
    crate::sync::forget(db)?;
    money::clear(db)?;
    store::set_setting(db, crate::lock::WRONG, "")?;
    Ok(store::forget_setting(db, crate::lock::PIN)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CSV: &str =
        "Account Type,Account Number,Transaction Date,Cheque Number,Description 1,Description 2,CAD$,USD$\n\
        Visa,1234567890,2/3/2027,,SOBEYS,,-43.18,\nVisa,1234567890,2/2/2027,,GRT,,-3.50,\n";

    fn now() -> DateTime<Utc> {
        "2027-02-04T19:10:00Z".parse().unwrap()
    }
    fn today() -> NaiveDate {
        "2027-02-04".parse().unwrap()
    }
    fn open() -> (Connection, Lock) {
        let db = store::open(std::path::Path::new(":memory:"), &store::Key([0; 32])).unwrap();
        let lock = Lock::default();
        lock.set(&db, None, "1234", now()).unwrap();
        (db, lock)
    }
    fn card() -> Act {
        serde_json::from_value(serde_json::json!({ "account": {
            "id": null, "name": "RBC", "kind": "card", "balance": 1000, "rate": 2299, "minimum": 10, "due": 12
        } }))
        .unwrap()
    }

    #[test]
    fn nothing_is_told_while_it_is_locked() {
        let (db, lock) = open();
        assert!(desk(&db, &lock, now()).is_ok());
        lock.shut();
        assert!(matches!(desk(&db, &lock, now()), Err(Failure::Locked)));
    }

    #[test]
    fn a_file_goes_to_the_account_it_went_to_before() {
        let (db, lock) = open();
        let desk = desk(&db, &lock, now()).unwrap();
        let file = BASE64_STANDARD.encode(CSV);
        let id = desk.act(card(), today()).unwrap().view.accounts[0].id;
        let found = desk.read(&file).unwrap();
        assert_eq!((found.len(), found[0].count, found[0].account), (1, 2, None));
        let as_it_is = Decided::default();
        let show = |decided: &Decided| desk.preview(&file, 0, id, decided, today()).unwrap();
        let shown = show(&as_it_is);
        // Both are from before its balance was typed, so that has them.
        assert_eq!((shown.preview.rows.len(), shown.after), (2, 1000));
        let as_the_bank_says = Decided {
            balance: Some(5000),
            ..Decided::default()
        };
        assert_eq!(show(&as_the_bank_says).after, 5000);
        assert!(desk.view(today()).unwrap().entries.is_empty());
        let saved = desk.save(&file, 0, id, &as_the_bank_says, today()).unwrap();
        assert_eq!((saved.view.entries.len(), saved.view.accounts[0].balance), (2, -5000));
        assert!(!serde_json::to_string(&saved.view).unwrap().contains("1234567890"));
        assert_eq!(desk.read(&file).unwrap()[0].account, Some(id));
        assert_eq!(show(&as_it_is).preview.again, 2);
        let back = desk.undo(saved.undo, today()).unwrap();
        assert_eq!((back.entries.len(), back.accounts[0].balance), (0, -1000));
        assert!(matches!(desk.read("bm90IGE="), Err(Failure::File(_))));
        for (n, account) in [(1, id), (0, id + 1)] {
            let none = desk.save(&file, n, account, &as_it_is, today());
            assert!(matches!(none, Err(Failure::Changed)));
            let none = desk.preview(&file, n, account, &as_it_is, today());
            assert!(matches!(none, Err(Failure::Changed)));
        }
    }

    #[test]
    fn a_forgotten_pin_takes_everything_of_money_and_nothing_else() {
        let (db, lock) = open();
        store::set_setting(&db, "other", "stays").unwrap();
        desk(&db, &lock, now()).unwrap().act(card(), today()).unwrap();
        forget(&db, &lock).unwrap();
        assert!(matches!(desk(&db, &lock, now()), Err(Failure::Locked)));
        lock.set(&db, None, "5678", now()).unwrap();
        assert!(desk(&db, &lock, now())
            .unwrap()
            .view(today())
            .unwrap()
            .accounts
            .is_empty());
        assert_eq!(store::setting(&db, "other").unwrap().as_deref(), Some("stays"));
    }
}
