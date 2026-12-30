//! Accounts, what went in and out of them, bills, saving goals and terms. What
//! they add up to is worked out in `budget`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use chrono::{DateTime, Datelike, Days, Months, NaiveDate, Utc};
use regex::Regex;
use rusqlite::{params, types::Type, Connection, Error, OptionalExtension, Result};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;

use crate::statement::{self, Bank, Row};
use crate::term::Term;
use crate::{changes, lines, store};

/// Money is always whole cents. What was spent or is owed is negative.
pub type Cents = i64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Chequing,
    Savings,
    Card,
    Loan,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Account {
    pub id: i64,
    pub name: String,
    pub kind: Kind,
    /// As it was typed. Everything of that day is in it already.
    pub balance: Cents,
    pub on: NaiveDate,
    pub set: DateTime<Utc>,
    /// Interest in hundredths of a percent a year.
    #[serde(default)]
    pub rate: i64,
    /// The least to pay each month, and on which day.
    #[serde(default)]
    pub minimum: Cents,
    #[serde(default)]
    pub due: u32,
    /// The most that was ever owed.
    #[serde(default)]
    pub most: Cents,
    /// What its bank files look like, to know it again.
    #[serde(default)]
    pub file: Option<(Bank, Option<String>)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub id: i64,
    /// `None` is the chequing account.
    pub account: Option<i64>,
    pub day: NaiveDate,
    pub name: String,
    pub cents: Cents,
    pub category: Option<String>,
    /// Whether it is in a bank file.
    pub bank: bool,
    /// When it was written by hand, also if the bank file has it since.
    #[serde(default)]
    pub logged: Option<DateTime<Utc>>,
    /// The bill or card payment it is, and the day that was due. Both halves of
    /// money that moved have the same.
    #[serde(default)]
    pub pays: Option<(String, NaiveDate)>,
}

/// Typed, such as "Phone plan $45 on the 14th".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bill {
    pub id: i64,
    pub text: String,
    pub typed: NaiveDate,
    /// What was decided about a free trial.
    #[serde(default)]
    pub trial: Option<Trial>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Trial {
    Keep,
    Cancel,
}

/// Typed, such as "Laptop $900 by Aug 20".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Goal {
    pub id: i64,
    pub text: String,
    pub typed: NaiveDate,
    #[serde(default)]
    pub saved: Cents,
    /// How much of it came from which payday, the last time.
    #[serde(default)]
    pub put: Option<(NaiveDate, Cents)>,
}

/// One line of the monthly budget. Its name is also a category.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub id: i64,
    pub name: String,
    pub monthly: Cents,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Doing {
    Study,
    Work,
    Off,
}

/// Money of one term. Nothing counts until it is sure.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TermPlan {
    /// Its code, such as 1271.
    pub id: i64,
    pub doing: Doing,
    pub tuition: Cents,
    pub tuition_paid: bool,
    pub osap: Cents,
    pub osap_sure: bool,
    /// After tax, each payday.
    pub pay: Cents,
    pub pay_sure: bool,
    /// A month, and whether it is paid by the student.
    pub rent: Cents,
    pub rent_mine: bool,
    /// When tuition has to be paid.
    #[serde(default)]
    pub tuition_due: Option<NaiveDate>,
    /// The first payday of a new job.
    #[serde(default)]
    pub payday: Option<NaiveDate>,
}

/// What a bank calls something, and what it is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub id: i64,
    pub key: String,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub not_a_bill: bool,
}

/// A purchase that is slept on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Wait {
    pub id: i64,
    pub cents: Cents,
    pub until: NaiveDate,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Basics {
    pub id: i64,
    /// Any payday. The others are every two weeks from it.
    pub payday: Option<NaiveDate>,
    /// Kept in the savings account, but not for a term.
    pub emergency: Cents,
    pub emergency_goal: Cents,
    /// To pay on the cards each month of a work or study term, if chosen.
    #[serde(default)]
    pub work: Option<Cents>,
    #[serde(default)]
    pub study: Option<Cents>,
    /// The code of the last term, by which the cards should be paid off.
    #[serde(default)]
    pub graduation: Option<i64>,
    /// How much of the emergency fund came from which payday, the last time.
    #[serde(default)]
    pub put: Option<(NaiveDate, Cents)>,
}

pub trait Doc: Serialize + DeserializeOwned + Clone {
    const KIND: &'static str;
    fn id(&self) -> i64;
}
macro_rules! docs {
    ($($t:ty: $k:literal),*) => { $(impl Doc for $t { const KIND: &'static str = $k; fn id(&self) -> i64 { self.id } })* };
}
docs!(Account: "account", Entry: "entry", Bill: "bill", Goal: "goal", Line: "line", TermPlan: "term", Rule: "rule", Wait: "wait", Basics: "basics");

pub(crate) const TABLE: &str = "
    CREATE TABLE IF NOT EXISTS money (
        pos  INTEGER PRIMARY KEY AUTOINCREMENT, -- the order things were added in, never used twice
        kind TEXT NOT NULL,
        id   INTEGER NOT NULL,
        data TEXT NOT NULL,       -- JSON
        UNIQUE (kind, id)
    );
    -- How everything was that the last edit touched. NULL = it wasn't there.
    CREATE TABLE IF NOT EXISTS money_undo (
        step INTEGER NOT NULL, kind TEXT NOT NULL, id INTEGER NOT NULL, pos INTEGER, data TEXT,
        UNIQUE (kind, id)
    );";

pub fn all<T: Doc>(db: &Connection) -> Result<Vec<T>> {
    db.prepare_cached("SELECT data FROM money WHERE kind = ?1 ORDER BY pos")?
        .query_map([T::KIND], |r| {
            serde_json::from_str(&r.get::<_, String>(0)?)
                .map_err(|e| Error::FromSqlConversionFailure(0, Type::Text, e.into()))
        })?
        .collect()
}

fn one<T: Doc>(db: &Connection, id: i64) -> Result<Option<T>> {
    Ok(all::<T>(db)?.into_iter().find(|d| d.id() == id))
}

/// One edit, which can be undone as one until the next.
struct Edit<'a> {
    db: &'a Connection,
    step: i64,
    now: DateTime<Utc>,
}

impl Edit<'_> {
    fn write(&self, kind: &str, id: i64, pos: Option<i64>, data: Option<&str>) -> Result<()> {
        let sql = "SELECT pos, data FROM money WHERE kind = ?1 AND id = ?2";
        let read = |r: &rusqlite::Row| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?));
        let before = self.db.query_row(sql, params![kind, id], read).optional()?;
        let (old_pos, old) = before.clone().unzip();
        self.db.execute(
            "INSERT OR IGNORE INTO money_undo (step, kind, id, pos, data) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![self.step, kind, id, old_pos, old],
        )?;
        self.db
            .execute("DELETE FROM money WHERE kind = ?1 AND id = ?2", params![kind, id])?;
        if let Some(data) = data {
            self.db.execute(
                "INSERT INTO money (pos, kind, id, data) VALUES (?1, ?2, ?3, ?4)",
                params![pos.or(old_pos), kind, id, data],
            )?;
        }
        let value = |t: Option<&str>| t.and_then(|t| serde_json::from_str::<Value>(t).ok());
        let (was, is) = (value(old.as_deref()), value(data));
        let kind = format!("money {kind}");
        changes::record(self.db, &kind, &id.to_string(), was.as_ref(), is.as_ref(), self.now)
    }

    fn put<T: Doc>(&self, doc: &T) -> Result<()> {
        let data = serde_json::to_string(doc).expect("plain data");
        self.write(T::KIND, doc.id(), None, Some(&data))
    }

    fn remove<T: Doc>(&self, id: i64) -> Result<()> {
        self.write(T::KIND, id, None, None)
    }
}

/// Gives the number to undo it by.
fn edit(db: &Connection, now: DateTime<Utc>, work: impl FnOnce(&Edit) -> Result<()>) -> Result<i64> {
    store::atomically(db, || {
        let step = store::next_id(db)?;
        db.execute("DELETE FROM money_undo", [])?;
        work(&Edit { db, step, now })?;
        Ok(step)
    })
}

/// `false` if something else was edited since.
pub fn undo(db: &Connection, step: i64, now: DateTime<Utc>) -> Result<bool> {
    type Old = (String, i64, Option<i64>, Option<String>);
    let old: Vec<Old> = db
        .prepare("SELECT kind, id, pos, data FROM money_undo WHERE step = ?1")?
        .query_map([step], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<Result<_>>()?;
    if old.is_empty() {
        return Ok(false);
    }
    edit(db, now, |e| {
        old.iter()
            .try_for_each(|(kind, id, pos, data)| e.write(kind, *id, *pos, data.as_deref()))
    })?;
    db.execute("DELETE FROM money_undo", [])?;
    Ok(true)
}

/// Deletes all of it, also from the record of changes.
pub fn clear(db: &Connection) -> Result<()> {
    store::atomically(db, || {
        db.execute("DELETE FROM money", [])?;
        db.execute("DELETE FROM money_undo", [])?;
        store::forget_setting(db, NONE)?;
        changes::forget(db, "money ")
    })
}

// ---- Spending added on Today, where nothing is locked ----

/// The setting that keeps the days without spending.
const NONE: &str = "no spending";
/// For how many minutes it can be taken back there.
const TAKE_BACK: i64 = 10;

/// Tells no amounts.
#[derive(Debug, PartialEq, Serialize)]
pub struct Quick {
    pub buttons: Vec<Button>,
    pub lines: Vec<String>,
    /// The last seven days, and whether anything is known of them.
    pub week: Vec<(NaiveDate, bool)>,
}

/// One tap on the phone. Without an amount it asks for one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Button {
    pub name: String,
    pub cents: Cents,
    pub category: String,
}

const BUTTONS: &str = "quick buttons";
const MOST_BUTTONS: usize = 4;

fn buttons(db: &Connection) -> Result<Vec<Button>> {
    let kept = store::setting(db, BUTTONS)?.and_then(|b| serde_json::from_str(&b).ok());
    Ok(kept.unwrap_or_else(|| {
        [
            ("Coffee", "Food"),
            ("Lunch", "Food"),
            ("Bus", "Transport"),
            ("Snack", "Food"),
        ]
        .map(|(name, category)| Button {
            name: name.into(),
            cents: 0,
            category: category.into(),
        })
        .into()
    }))
}

pub fn set_buttons(db: &Connection, buttons: &[Button]) -> Result<()> {
    let kept: Vec<_> = buttons
        .iter()
        .filter(|b| !b.name.trim().is_empty())
        .take(MOST_BUTTONS)
        .map(|b| Button {
            name: b.name.trim().chars().take(12).collect(),
            cents: b.cents.max(0),
            category: b.category.clone(),
        })
        .collect();
    store::set_setting(db, BUTTONS, &serde_json::to_string(&kept).expect("buttons"))
}

fn none_days(db: &Connection) -> Result<BTreeSet<NaiveDate>> {
    let days = store::setting(db, NONE)?;
    Ok(days.and_then(|d| serde_json::from_str(&d).ok()).unwrap_or_default())
}

pub fn quick(db: &Connection, today: NaiveDate) -> Result<Quick> {
    let (entries, none) = (all::<Entry>(db)?, none_days(db)?);
    let known = |day| none.contains(&day) || entries.iter().any(|e| e.day == day && spent(e));
    Ok(Quick {
        buttons: buttons(db)?,
        lines: all::<Line>(db)?.into_iter().map(|l| l.name).collect(),
        week: (0..7)
            .rev()
            .map(|n| today - Days::new(n))
            .map(|d| (d, known(d)))
            .collect(),
    })
}

/// Gives the entry, to take it back.
pub fn quick_spend(
    db: &Connection,
    name: &str,
    cents: Cents,
    category: &str,
    today: NaiveDate,
    now: DateTime<Utc>,
) -> Result<i64> {
    // Taken for chequing until a bank says that another account paid.
    let spend = Act::Spend {
        name: name.into(),
        cents,
        category: category.into(),
        day: today,
        account: None,
    };
    act(db, spend, today, now)?;
    Ok(all::<Entry>(db)?.last().map_or(0, |e| e.id))
}

/// Only what was just added by hand: the rest is behind the PIN.
pub fn unspend(db: &Connection, id: i64, now: DateTime<Utc>) -> Result<()> {
    let fresh = |e: &Entry| {
        let since = e.logged.map(|at| (now - at).num_minutes());
        !e.bank && e.pays.is_none() && since.is_some_and(|m| (0..TAKE_BACK).contains(&m))
    };
    match one::<Entry>(db, id)?.filter(fresh) {
        Some(_) => act(db, Act::RemoveEntry(id), now.date_naive(), now).map(|_| ()),
        None => Ok(()),
    }
}

pub fn none_on(db: &Connection, day: NaiveDate, on: bool) -> Result<()> {
    let mut days = none_days(db)?;
    days.retain(|d| (day - *d).num_days() < 7 && *d != day);
    if on {
        days.insert(day);
    }
    store::set_setting(db, NONE, &serde_json::to_string(&days).expect("days"))
}

/// A budget to begin with.
pub fn begin(db: &Connection) -> Result<()> {
    if !all::<Basics>(db)?.is_empty() {
        return Ok(());
    }
    // The same on every device, so that it isn't there twice once they sync.
    edit(db, changes::BEGINNING, |e| {
        for (id, name) in (1..).zip(["Food", "Dates", "Transport", OTHER]) {
            let name = name.into();
            e.put(&Line { id, name, monthly: 0 })?;
        }
        e.put(&Basics {
            id: 1,
            payday: None,
            emergency: 0,
            emergency_goal: 100_000,
            work: None,
            study: None,
            graduation: None,
            put: None,
        })
    })?;
    // Not something that was asked for, so nothing to undo.
    db.execute("DELETE FROM money_undo", [])?;
    Ok(())
}

pub const OTHER: &str = "Other";
pub const PAYMENT: &str = "Card payment";
pub const TRANSFER: &str = "Transfer";
pub const INCOME: &str = "Income";
pub const INTEREST: &str = "Interest";
pub const BILLS: &str = "Bills";
pub const TUITION: &str = "Tuition";
/// What there is to do on a payday: the pay comes in, a part of it goes to
/// savings and another onto a card. Without pay, savings come in instead.
pub const PAY: &str = "pay";
pub const SAVE: &str = "save";
pub const EXTRA: &str = "extra";
pub const USE: &str = "use";
pub const RENT: &str = "rent";
/// Tuition of a term.
pub const FEES: &str = "fees";
/// Categories that there always are.
pub const FIXED: [&str; 6] = [BILLS, INTEREST, TUITION, PAYMENT, TRANSFER, INCOME];

/// Whether it counts as spending. Money that only moves doesn't.
pub fn spent(e: &Entry) -> bool {
    e.cents < 0
        && !e
            .category
            .as_deref()
            .is_some_and(|c| [PAYMENT, TRANSFER, INCOME].contains(&c))
}

// ---- What is typed ----

fn amount(text: &str) -> Option<(Cents, std::ops::Range<usize>)> {
    static AMOUNT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\$\s*(\d[\d,]*(?:\.\d{1,2})?)").unwrap());
    let c = AMOUNT.captures(text)?;
    Some((statement::cents(&c[1])?, c.get(0)?.range()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Every {
    Once,
    Month,
    Year,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BillRead {
    pub title: String,
    pub cents: Option<Cents>,
    pub first: Option<NaiveDate>,
    pub every: Every,
    /// It costs nothing before the first day.
    pub trial: bool,
}

fn tidy(text: &str) -> String {
    let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
    words.trim_matches([' ', ',', '-', '–', ';', ':', '/']).to_owned()
}

impl Bill {
    pub fn read(&self) -> BillRead {
        static EVERY: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(?i)/\s*(?:mo(?:nth)?|yr|year)\b|\b(?:(?:a|per|every|each)\s+(?:month|year)|monthly|yearly|annually|once)\b").unwrap()
        });
        static DAY: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"(?i)\b(?:on\s+)?(?:the\s+)?(\d{1,2})(?:st|nd|rd|th)\b").unwrap());
        static TRIAL: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(?i)\b(?:free\s+)?(?:trial\s+)?(?:until|from|starting)\b|\b(?:free\s+)?trial\b(?:\s+(?:to|for))?|\bthen\b").unwrap()
        });
        let mut rest = self.text.clone();
        let cents = amount(&rest).map(|(cents, at)| {
            rest.replace_range(at, " ");
            cents
        });
        let every = EVERY.find(&rest).map(|m| m.as_str().to_lowercase());
        let every = match every.as_deref() {
            Some(e) if e.contains('y') && !e.contains("month") => Every::Year,
            Some("once") => Every::Once,
            _ => Every::Month,
        };
        rest = EVERY.replace_all(&rest, " ").into_owned();
        let trial = TRIAL.is_match(&rest);
        rest = TRIAL.replace_all(&rest, " ").into_owned();
        // "Feb 14" before "the 14th", which is in "Feb 14th" too.
        let dated = lines::read(&rest, self.typed);
        let (title, first) = match dated.first {
            Some(first) => (dated.title, Some(first)),
            None => match DAY.captures(&rest) {
                Some(c) => {
                    let day: u32 = c[1].parse().unwrap_or(0);
                    let title = rest.replacen(&c[0], " ", 1);
                    let first = (1..=31).contains(&day).then(|| coming(day, self.typed));
                    (title, first)
                }
                None => (rest, None),
            },
        };
        let title = tidy(&title);
        BillRead {
            title: if title.is_empty() { self.text.clone() } else { title },
            cents,
            first,
            every,
            trial: trial && first.is_some_and(|f| f > self.typed),
        }
    }

    /// Every day it is due from one day to another, both included.
    pub fn days(&self, from: NaiveDate, to: NaiveDate) -> Vec<NaiveDate> {
        let r = self.read();
        let Some(first) = r.first.filter(|_| r.cents.is_some()) else {
            return vec![];
        };
        // The 31st is kept in mind through shorter months.
        let day = first.day().max(self.stated_day());
        let step = match r.every {
            Every::Once => return Some(first).into_iter().filter(|d| (from..=to).contains(d)).collect(),
            Every::Month => 1,
            Every::Year => 12,
        };
        (0..)
            .map(|n| in_month(first + Months::new(n * step), day))
            .take_while(|d| *d <= to)
            .filter(|d| *d >= from)
            .collect()
    }

    /// "the 31st", typed in a month without one.
    fn stated_day(&self) -> u32 {
        static DAY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(29|30|31)(?:st|th)\b").unwrap());
        DAY.captures(&self.text).and_then(|c| c[1].parse().ok()).unwrap_or(0)
    }
}

/// That day of a month, or its last one if there is no such day.
pub(crate) fn in_month(month: NaiveDate, day: u32) -> NaiveDate {
    let first = month.with_day(1).expect("every month has a first day");
    let last = first + Months::new(1) - Days::new(1);
    first.with_day(day.max(1)).unwrap_or(last)
}

/// The next such day of a month, from a day on.
fn coming(day: u32, from: NaiveDate) -> NaiveDate {
    let this = in_month(from, day);
    if this >= from {
        this
    } else {
        in_month(this + Months::new(1), day)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GoalRead {
    pub title: String,
    pub cents: Option<Cents>,
    pub by: Option<NaiveDate>,
}

impl Goal {
    pub fn read(&self) -> GoalRead {
        static BY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\bby\b").unwrap());
        let mut rest = self.text.clone();
        let cents = amount(&rest).map(|(cents, at)| {
            rest.replace_range(at, " ");
            cents
        });
        rest = BY.replace_all(&rest, " ").into_owned();
        let read = lines::read(&rest, self.typed);
        let title = tidy(&read.title);
        GoalRead {
            title: if title.is_empty() { self.text.clone() } else { title },
            cents,
            by: read.first,
        }
    }
}

// ---- Edits ----

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Act {
    Account {
        id: Option<i64>,
        name: String,
        kind: Kind,
        /// What is in it, or owed on it.
        balance: Cents,
        rate: i64,
        minimum: Cents,
        due: u32,
    },
    RemoveAccount(i64),
    Bill {
        id: Option<i64>,
        text: String,
    },
    Trial(i64, Trial),
    /// Never suggest this one again.
    NotABill(String),
    Goal {
        id: Option<i64>,
        text: String,
    },
    Saved(i64, Cents),
    Line {
        id: Option<i64>,
        name: String,
        monthly: Cents,
    },
    Term(TermPlan),
    Basics {
        payday: Option<NaiveDate>,
        emergency: Cents,
        emergency_goal: Cents,
    },
    /// To pay on the cards each month of a work or a study term. `None` leaves
    /// it to the plan.
    Payments {
        work: Option<Cents>,
        study: Option<Cents>,
    },
    Spend {
        name: String,
        cents: Cents,
        category: String,
        day: NaiveDate,
        account: Option<i64>,
    },
    Receive {
        name: String,
        cents: Cents,
        day: NaiveDate,
        account: Option<i64>,
    },
    /// From one account to another.
    Move {
        from: i64,
        to: i64,
        cents: Cents,
        day: NaiveDate,
    },
    Category(i64, String),
    RemoveEntry(i64),
    /// A bill or card payment was made.
    Pay {
        what: String,
        due: NaiveDate,
        cents: Cents,
    },
    Wait(Cents),
    Decided(i64),
}

pub fn act(db: &Connection, act: Act, today: NaiveDate, now: DateTime<Utc>) -> Result<i64> {
    edit(db, now, |e| {
        let id = |id: Option<i64>| id.map_or_else(|| store::next_id(db), Ok);
        match act {
            Act::Account {
                id: old,
                name,
                kind,
                balance,
                rate,
                minimum,
                due,
            } => {
                let before = old.map(|o| one::<Account>(db, o)).transpose()?.flatten();
                let owed = matches!(kind, Kind::Card | Kind::Loan);
                let balance = if owed { -balance } else { balance };
                let now_in_it = match &before {
                    Some(b) => Some(balance_of(b, &all(db)?, &all(db)?)),
                    None => None,
                };
                let mut account = Account {
                    id: id(old)?,
                    name: named(&name),
                    kind,
                    balance,
                    on: today,
                    set: now,
                    rate: rate.max(0),
                    minimum: minimum.max(0),
                    due: due.clamp(1, 31),
                    most: 0,
                    file: before.as_ref().and_then(|b| b.file.clone()),
                };
                if let Some(b) = before {
                    // A new name or rate doesn't say anything about the balance.
                    if now_in_it == Some(balance) {
                        (account.balance, account.on, account.set) = (b.balance, b.on, b.set);
                    }
                    account.most = b.most;
                }
                account.most = account.most.max(-balance).max(0);
                e.put(&account)
            }
            Act::RemoveAccount(id) => {
                for entry in all::<Entry>(db)?.iter().filter(|e| e.account == Some(id)) {
                    e.remove::<Entry>(entry.id)?;
                }
                e.remove::<Account>(id)
            }
            Act::Bill { id: old, text } => {
                let text = text.trim();
                let before = old.map(|o| one::<Bill>(db, o)).transpose()?.flatten();
                match (before, text.is_empty()) {
                    (None, true) => Ok(()),
                    (Some(b), true) => e.remove::<Bill>(b.id),
                    (Some(b), false) => e.put(&Bill { text: text.into(), ..b }),
                    (None, false) => e.put(&Bill {
                        id: id(old)?,
                        text: text.into(),
                        typed: today,
                        trial: None,
                    }),
                }
            }
            Act::Trial(id, trial) => match one::<Bill>(db, id)? {
                Some(b) => e.put(&Bill {
                    trial: Some(trial),
                    ..b
                }),
                None => Ok(()),
            },
            Act::NotABill(key) => {
                let mut rule = rule(db, &key)?;
                rule.not_a_bill = true;
                e.put(&rule)
            }
            Act::Goal { id: old, text } => {
                let text = text.trim();
                let before = old.map(|o| one::<Goal>(db, o)).transpose()?.flatten();
                match (before, text.is_empty()) {
                    (None, true) => Ok(()),
                    (Some(g), true) => e.remove::<Goal>(g.id),
                    (Some(g), false) => e.put(&Goal { text: text.into(), ..g }),
                    (None, false) => e.put(&Goal {
                        id: id(old)?,
                        text: text.into(),
                        typed: today,
                        saved: 0,
                        put: None,
                    }),
                }
            }
            Act::Saved(id, saved) => match one::<Goal>(db, id)? {
                Some(g) => e.put(&Goal {
                    saved: saved.max(0),
                    ..g
                }),
                None => Ok(()),
            },
            Act::Line { id: old, name, monthly } => {
                let before = old.map(|o| one::<Line>(db, o)).transpose()?.flatten();
                let name = tidy(&name);
                match (before, name.is_empty()) {
                    (None, true) => Ok(()),
                    (Some(l), true) => e.remove::<Line>(l.id),
                    (before, false) => {
                        if let Some(l) = before.filter(|l| l.name != name) {
                            rename(db, e, &l.name, &name)?;
                        }
                        let monthly = monthly.max(0);
                        e.put(&Line {
                            id: id(old)?,
                            name,
                            monthly,
                        })
                    }
                }
            }
            Act::Term(plan) => e.put(&plan),
            Act::Basics {
                payday,
                emergency,
                emergency_goal,
            } => {
                let before = all::<Basics>(db)?.into_iter().next();
                let before = before.as_ref();
                e.put(&Basics {
                    id: 1,
                    payday,
                    emergency: emergency.max(0),
                    emergency_goal: emergency_goal.max(0),
                    work: before.and_then(|b| b.work),
                    study: before.and_then(|b| b.study),
                    graduation: before.and_then(|b| b.graduation),
                    put: before.and_then(|b| b.put),
                })
            }
            Act::Payments { work, study } => match all::<Basics>(db)?.into_iter().next() {
                Some(b) => e.put(&Basics {
                    work: work.map(|w| w.max(0)),
                    study: study.map(|s| s.max(0)),
                    ..b
                }),
                None => Ok(()),
            },
            Act::Spend {
                name,
                cents,
                category,
                day,
                account,
            } => {
                let name = tidy(&name);
                e.put(&Entry {
                    id: id(None)?,
                    account,
                    day,
                    name: if name.is_empty() { category.clone() } else { name },
                    cents: -cents.abs(),
                    category: Some(category),
                    bank: false,
                    logged: Some(now),
                    pays: None,
                })
            }
            Act::Receive {
                name,
                cents,
                day,
                account,
            } => {
                let name = tidy(&name);
                e.put(&Entry {
                    id: id(None)?,
                    account,
                    day,
                    name: if name.is_empty() { INCOME.into() } else { name },
                    cents: cents.abs(),
                    category: Some(INCOME.into()),
                    bank: false,
                    logged: Some(now),
                    pays: None,
                })
            }
            Act::Move { from, to, cents, day } => match (one(db, from)?, one(db, to)?) {
                (Some(from), Some(to)) if from != to => {
                    let mark = format!("move {}", store::next_id(db)?);
                    send(db, e, &from, &to, cents, day, (mark, day))
                }
                _ => Ok(()),
            },
            Act::Category(id, category) => match one::<Entry>(db, id)? {
                Some(entry) => {
                    learn(db, e, &entry.name, &category)?;
                    e.put(&Entry {
                        category: Some(category),
                        ..entry
                    })
                }
                None => Ok(()),
            },
            Act::RemoveEntry(id) => {
                let Some(old) = one::<Entry>(db, id)? else {
                    return Ok(());
                };
                e.remove::<Entry>(id)?;
                // Its other half too, unless a bank has that.
                let half = |e: &Entry| !e.bank && old.pays.is_some() && e.pays == old.pays && e.cents == -old.cents;
                match all::<Entry>(db)?.into_iter().find(half) {
                    Some(other) => e.remove::<Entry>(other.id),
                    None => Ok(()),
                }
            }
            Act::Pay { what, due, cents } => pay(db, e, &what, due, cents, today),
            Act::Wait(cents) => e.put(&Wait {
                id: id(None)?,
                cents,
                until: today + Days::new(2),
            }),
            Act::Decided(id) => e.remove::<Wait>(id),
        }
    })
}

fn named(name: &str) -> String {
    let name = tidy(name);
    if name.is_empty() {
        "Account".into()
    } else {
        name
    }
}

fn rename(db: &Connection, e: &Edit, from: &str, to: &str) -> Result<()> {
    for entry in all::<Entry>(db)? {
        if entry.category.as_deref() == Some(from) {
            e.put(&Entry {
                category: Some(to.into()),
                ..entry
            })?;
        }
    }
    for rule in all::<Rule>(db)? {
        if rule.category.as_deref() == Some(from) {
            e.put(&Rule {
                category: Some(to.into()),
                ..rule
            })?;
        }
    }
    Ok(())
}

/// Writes down both halves of money that moved.
fn send(
    db: &Connection,
    e: &Edit,
    from: &Account,
    to: &Account,
    cents: Cents,
    day: NaiveDate,
    pays: (String, NaiveDate),
) -> Result<()> {
    let owed = matches!(to.kind, Kind::Card | Kind::Loan);
    let category = if owed { PAYMENT } else { TRANSFER };
    for (account, other, cents) in [(from, to, -cents.abs()), (to, from, cents.abs())] {
        e.put(&Entry {
            id: store::next_id(db)?,
            account: Some(account.id),
            day,
            name: other.name.clone(),
            cents,
            category: Some(category.into()),
            bank: false,
            logged: Some(e.now),
            pays: Some(pays.clone()),
        })?;
    }
    Ok(())
}

/// Something on the list was done, or paid.
fn pay(db: &Connection, e: &Edit, what: &str, due: NaiveDate, cents: Cents, today: NaiveDate) -> Result<()> {
    let accounts = all::<Account>(db)?;
    let of = |kind| accounts.iter().find(|a| a.kind == kind);
    let mark = (what.to_owned(), due);
    // Without a chequing account it is as if there were one.
    let single = |name: String, cents, category: &str| {
        e.put(&Entry {
            id: store::next_id(db)?,
            account: None,
            day: today,
            name,
            cents,
            category: Some(category.into()),
            bank: false,
            logged: Some(e.now),
            pays: Some(mark.clone()),
        })
    };
    let (what, id) = what.split_once(' ').unwrap_or((what, ""));
    let id: i64 = id.parse().unwrap_or_default();
    match (what, of(Kind::Chequing), of(Kind::Savings)) {
        (PAY, ..) => single("Pay".into(), cents.abs(), INCOME),
        (SAVE | USE, Some(chequing), Some(savings)) => {
            // Goals and the emergency fund get their part of it.
            let into = if what == SAVE { cents.abs() } else { -cents.abs() };
            crate::budget::Books::read(db)?.shared_out(today, into, |g| e.put(g), |b| e.put(b))?;
            match what {
                SAVE => send(db, e, chequing, savings, cents, today, mark),
                _ => send(db, e, savings, chequing, cents, today, mark),
            }
        }
        ("card" | EXTRA, chequing, _) => {
            let Some(card) = accounts.iter().find(|a| a.id == id) else {
                return Ok(());
            };
            match chequing {
                Some(chequing) => send(db, e, chequing, card, cents, today, mark),
                None => e.put(&Entry {
                    id: store::next_id(db)?,
                    account: Some(card.id),
                    day: today,
                    name: card.name.clone(),
                    cents: cents.abs(),
                    category: Some(PAYMENT.into()),
                    bank: false,
                    logged: Some(e.now),
                    pays: Some(mark.clone()),
                }),
            }
        }
        (RENT, ..) => single("Rent".into(), -cents.abs(), BILLS),
        (FEES, chequing, savings) => {
            let Some(plan) = one::<TermPlan>(db, id)? else {
                return Ok(());
            };
            // It goes through chequing, as far as there are savings.
            if let (Some(chequing), Some(savings)) = (chequing, savings) {
                let there = balance_of(savings, &accounts, &all(db)?).clamp(0, cents.abs());
                if there > 0 {
                    send(db, e, savings, chequing, there, today, mark.clone())?;
                }
            }
            single(TUITION.into(), -cents.abs(), TUITION)?;
            e.put(&TermPlan {
                tuition_paid: true,
                ..plan
            })
        }
        ("bill", ..) => match one::<Bill>(db, id)? {
            Some(bill) => single(bill.read().title, -cents.abs(), BILLS),
            None => Ok(()),
        },
        _ => Ok(()),
    }
}

// ---- Balances ----

pub fn chequing(accounts: &[Account]) -> Option<&Account> {
    accounts.iter().find(|a| a.kind == Kind::Chequing)
}

pub(crate) fn belongs(e: &Entry, a: &Account, accounts: &[Account]) -> bool {
    e.account == Some(a.id) || (e.account.is_none() && chequing(accounts).is_some_and(|c| c.id == a.id))
}

/// Whether it came after the balance that was typed.
pub(crate) fn counts(e: &Entry, a: &Account, accounts: &[Account]) -> bool {
    belongs(e, a, accounts) && e.logged.map_or(e.day > a.on, |at| at >= a.set)
}

/// What was typed, and everything since.
pub fn balance_of(a: &Account, accounts: &[Account], entries: &[Entry]) -> Cents {
    let since = entries.iter().filter(|e| counts(e, a, accounts));
    a.balance + since.map(|e| e.cents).sum::<Cents>()
}

/// The last day that its balance is certain for.
pub fn known_to(a: &Account, entries: &[Entry]) -> NaiveDate {
    let last = entries
        .iter()
        .filter(|e| e.bank && e.account == Some(a.id))
        .map(|e| e.day);
    last.max().map_or(a.on, |d| d.max(a.on))
}

// ---- Bank files ----

/// What stays the same in a bank's name for a place: "SOBEYS #12 WATERLOO" is
/// "SOBEYS WATERLOO".
pub fn key(name: &str) -> String {
    let words = name.to_uppercase();
    let words = words.split(|c: char| !(c.is_alphabetic() || c == '\'' || c == '&'));
    words.filter(|w| w.len() > 1).take(3).collect::<Vec<_>>().join(" ")
}

fn rule(db: &Connection, key: &str) -> Result<Rule> {
    Ok(match all::<Rule>(db)?.into_iter().find(|r| r.key == key) {
        Some(r) => r,
        None => Rule {
            id: store::next_id(db)?,
            key: key.into(),
            category: None,
            not_a_bill: false,
        },
    })
}

fn learn(db: &Connection, e: &Edit, name: &str, category: &str) -> Result<()> {
    let key = key(name);
    if key.is_empty() {
        return Ok(());
    }
    let mut rule = rule(db, &key)?;
    rule.category = Some(category.into());
    e.put(&rule)
}

fn guess(row: &Row, account: Kind, rules: &[Rule], bills: &[Bill], lines: &[Line]) -> Option<String> {
    static WORDS: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| {
        let of = |words: &str| Regex::new(&format!(r"(?i)\b(?:{words})")).unwrap();
        vec![
            ("Food", of("sobeys|zehrs|freshco|food|loblaws|no ?frills|metro\\b|farm boy|t&t|walmart|costco|grocer|restaurant|cafe|coffee|tim hortons|starbucks|mcdonald|subway|pizza|sushi|uber ?eats|skip ?the ?dishes|doordash|bakery|shawarma|chipotle|popeyes")),
            ("Transport", of("grt\\b|ttc\\b|presto|go transit|metrolinx|uber\\b|lyft|via rail|flixbus|esso|petro|shell\\b")),
            ("Tuition", of("university of waterloo|uwaterloo|tuition")),
        ]
    });
    static PAY_CARD: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\b(?:visa|mastercard|credit card|card payment)\b").unwrap());
    static PAY_IN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(?:payroll|pay\b|salary)").unwrap());
    static CHARGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\binterest\b").unwrap());
    static PAID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\bpayment\b|\bpaiement\b").unwrap());

    let name = key(&row.name);
    if let Some(c) = rules.iter().find(|r| r.key == name).and_then(|r| r.category.clone()) {
        return Some(c);
    }
    let fixed = match account {
        Kind::Card if row.cents > 0 && PAID.is_match(&row.name) => Some(PAYMENT),
        _ if row.cents < 0 && CHARGE.is_match(&row.name) => Some(INTEREST),
        Kind::Chequing if row.cents < 0 && PAY_CARD.is_match(&row.name) => Some(PAYMENT),
        Kind::Chequing if row.cents > 0 && PAY_IN.is_match(&row.name) => Some(INCOME),
        _ => None,
    };
    if fixed.is_some() {
        return fixed.map(Into::into);
    }
    if row.cents < 0 && bills.iter().any(|b| called(&name, &b.read().title)) {
        return Some(BILLS.into());
    }
    let (category, _) = WORDS.iter().find(|(_, words)| words.is_match(&row.name))?;
    let there = FIXED.contains(category) || lines.iter().any(|l| l.name == *category);
    there.then(|| (*category).to_owned())
}

/// Whether a bank's name is that of a bill.
pub(crate) fn called(key: &str, title: &str) -> bool {
    let title = self::key(title);
    let (title, key) = (title.replace(' ', ""), key.replace(' ', ""));
    title.len() >= 3 && key.contains(&title)
}

/// A line of a bank file that isn't saved yet.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Seen {
    /// Its place in the file.
    pub n: usize,
    pub day: NaiveDate,
    pub name: String,
    pub cents: Cents,
    pub category: Option<String>,
    /// What was written by hand and is probably the same.
    pub logged: Option<i64>,
    /// Several could be.
    pub unsure: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Preview {
    pub rows: Vec<Seen>,
    /// How many are saved already.
    pub again: usize,
}

pub fn preview(db: &Connection, account: Kind, id: Option<i64>, rows: &[Row]) -> Result<Preview> {
    let (entries, rules, bills, lines) = (all::<Entry>(db)?, all(db)?, all(db)?, all(db)?);
    // Two equal purchases on one day are two, so they are counted.
    let mut there: BTreeMap<(NaiveDate, &str, Cents), usize> = BTreeMap::new();
    for e in entries.iter().filter(|e| e.bank && id.is_some() && e.account == id) {
        *there.entry((e.day, &e.name, e.cents)).or_default() += 1;
    }
    let mut used = BTreeSet::new();
    let mut seen = Preview { rows: vec![], again: 0 };
    for (n, row) in rows.iter().enumerate() {
        if let Some(left) = there
            .get_mut(&(row.day, row.name.as_str(), row.cents))
            .filter(|l| **l > 0)
        {
            *left -= 1;
            seen.again += 1;
            continue;
        }
        let far = |e: &Entry| (e.day - row.day).num_days().abs();
        let mine = |e: &&Entry| {
            let here = e.account == id || (e.account.is_none() && account != Kind::Savings);
            !e.bank && here && e.cents == row.cents && far(e) <= 3 && !used.contains(&e.id)
        };
        let mut same: Vec<&Entry> = entries.iter().filter(mine).collect();
        same.sort_by_key(|e| far(e));
        let logged = same.first().map(|e| e.id);
        used.extend(logged);
        let guessed = || guess(row, account, &rules, &bills, &lines);
        seen.rows.push(Seen {
            n,
            day: row.day,
            name: row.name.clone(),
            cents: row.cents,
            category: same.first().and_then(|e| e.category.clone()).or_else(guessed),
            logged,
            unsure: same.len() > 1 && same.iter().any(|e| e.category != same[0].category),
        });
    }
    Ok(seen)
}

/// What was decided about a line of the file, by its place in it.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Given {
    pub category: Option<String>,
    /// It is not the one that was written by hand.
    pub separate: bool,
}

/// Saves what is new.
pub fn import(
    db: &Connection,
    account: i64,
    file: (Bank, Option<String>),
    rows: &[Row],
    given: &BTreeMap<usize, Given>,
    now: DateTime<Utc>,
) -> Result<i64> {
    edit(db, now, |e| {
        let Some(of) = one::<Account>(db, account)? else {
            return Ok(());
        };
        let entries = all::<Entry>(db)?;
        for row in preview(db, of.kind, Some(account), rows)?.rows {
            let given = given.get(&row.n);
            let logged = row.logged.filter(|_| !given.is_some_and(|g| g.separate));
            let old = entries.iter().find(|e| Some(e.id) == logged);
            let picked = given.and_then(|g| g.category.clone());
            if let Some(c) = picked.as_ref().filter(|c| Some(*c) != row.category.as_ref()) {
                learn(db, e, &row.name, c)?;
            }
            if let Some(old) = old {
                e.remove::<Entry>(old.id)?;
            }
            e.put(&Entry {
                id: store::next_id(db)?,
                account: Some(account),
                day: row.day,
                name: row.name,
                cents: row.cents,
                category: picked.or(row.category),
                bank: true,
                // It is in the balance or not, as it was before.
                logged: old
                    .filter(|o| belongs(o, &of, std::slice::from_ref(&of)))
                    .and_then(|o| o.logged),
                pays: old.and_then(|o| o.pays.clone()),
            })?;
        }
        e.put(&Account { file: Some(file), ..of })
    })
}

/// Something that the bank files show every month and isn't a bill yet.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Repeats {
    pub key: String,
    pub cents: Cents,
    /// What to type for it.
    pub text: String,
}

pub fn repeating(entries: &[Entry], bills: &[Bill], rules: &[Rule], today: NaiveDate) -> Vec<Repeats> {
    let mut by_name: BTreeMap<(String, Cents), Vec<NaiveDate>> = BTreeMap::new();
    let lately =
        |e: &&Entry| e.bank && spent(e) && e.category.as_deref() != Some(INTEREST) && (today - e.day).num_days() <= 100;
    for e in entries.iter().filter(lately) {
        by_name.entry((key(&e.name), e.cents)).or_default().push(e.day);
    }
    let known = |k: &str| {
        k.is_empty()
            || bills.iter().any(|b| called(k, &b.read().title))
            || rules.iter().any(|r| r.key == k && r.not_a_bill)
    };
    by_name
        .into_iter()
        .filter(|((k, _), _)| !known(k))
        .filter_map(|((key, cents), mut days)| {
            days.sort();
            let last = *days.last()?;
            let monthly = days.windows(2).all(|w| (26..=35).contains(&(w[1] - w[0]).num_days()));
            if days.len() < 2 || !monthly || (today - last).num_days() > 40 {
                return None;
            }
            let mut name = key.to_lowercase();
            name[..1].make_ascii_uppercase();
            let th = match last.day() {
                1 | 21 | 31 => "st",
                2 | 22 => "nd",
                3 | 23 => "rd",
                _ => "th",
            };
            let text = format!("{name} ${}.{:02} on the {}{th}", -cents / 100, -cents % 100, last.day());
            Some(Repeats {
                key,
                cents: -cents,
                text,
            })
        })
        .collect()
}

/// A term that nothing was said about yet.
pub fn unplanned(term: Term, doing: Doing) -> TermPlan {
    TermPlan {
        id: term.code().parse().expect("a number"),
        doing,
        tuition: 0,
        tuition_paid: false,
        osap: 0,
        osap_sure: false,
        pay: 0,
        pay_sure: false,
        rent: 0,
        rent_mine: false,
        tuition_due: None,
        payday: None,
    }
}

#[cfg(test)]
#[path = "money/tests.rs"]
mod tests;
