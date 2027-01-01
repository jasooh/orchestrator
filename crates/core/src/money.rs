//! Accounts, what went in and out of them, bills, saving goals and terms. What
//! they add up to is worked out in `budget`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use chrono::{DateTime, Datelike, Days, Months, NaiveDate, Utc};
use regex::Regex;
use rusqlite::{params, types::Type, Connection, Error, OptionalExtension, Result};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::budget::{Books, Since};
use crate::statement::{self, Bank, Row};
use crate::term::Term;
use crate::{changes, lines, store};

#[path = "money/files.rs"]
mod files;

pub(crate) use files::called;
pub use files::{after, import, key, preview, repeating, settle, Decided, Given, Preview, Repeats, Seen};
use files::{learn, pair, rule, unpair};

/// Money is always whole cents. What was spent or is owed is negative.
pub type Cents = i64;

/// How many days before it is due something can be paid.
pub(crate) const EARLY: i64 = 21;
/// A purchase that is so many days old can be the one that is meant.
const LATELY: i64 = 30;
/// For so many days it is kept what was typed.
const KEPT: u64 = 60;
/// How many days a bank can be off.
pub(crate) const NEAR: i64 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Chequing,
    Savings,
    Card,
    Loan,
}

/// A balance that was typed.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Typed {
    /// Everything of that day is in it already.
    pub on: NaiveDate,
    pub set: DateTime<Utc>,
    pub balance: Cents,
}

impl Typed {
    /// Whether something came after it.
    pub(crate) fn is_before(&self, e: &Entry) -> bool {
        e.logged.map_or(e.day > self.on, |at| at >= self.set)
    }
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
    /// What was typed on other days before that: the first, and those of the
    /// last weeks. What is different from what was written down since then says
    /// what nobody wrote down.
    #[serde(default)]
    pub before: Vec<Typed>,
    /// Interest in hundredths of a percent a year.
    #[serde(default)]
    pub rate: i64,
    /// The least to pay each month, and on which day.
    #[serde(default)]
    pub minimum: Cents,
    #[serde(default)]
    pub due: u32,
    /// The most that was ever owed, and that was before the day of the balance.
    #[serde(default)]
    pub most: Cents,
    #[serde(default)]
    pub most_before: Cents,
    /// What its bank files look like, to know it again.
    #[serde(default)]
    pub file: Option<(Bank, Option<String>)>,
}

impl Account {
    pub(crate) fn typed(&self) -> Typed {
        Typed {
            on: self.on,
            set: self.set,
            balance: self.balance,
        }
    }

    /// Nothing is known of the time before that.
    pub(crate) fn first(&self) -> Typed {
        self.before.first().copied().unwrap_or(self.typed())
    }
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
    /// When it was read from a file, if nothing written by hand was the same.
    /// Another device can know of something.
    #[serde(default)]
    pub alone: Option<DateTime<Utc>>,
    /// How much of it was saved for. That isn't spent any more.
    #[serde(default)]
    pub saved: Cents,
}

impl Entry {
    pub fn from_goal(&self) -> Cents {
        self.saved.min(-self.cents).max(0)
    }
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
    /// From OSAP: what has to be paid back, and what hasn't.
    pub osap: Cents,
    #[serde(default)]
    pub grant: Cents,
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
    /// When the week was last looked back at.
    #[serde(default)]
    pub checked: Option<NaiveDate>,
    /// The last year that a tax return was filed for.
    #[serde(default)]
    pub filed: Option<i32>,
}

impl Basics {
    pub const NONE: Basics = Basics {
        id: 1,
        payday: None,
        emergency: 0,
        emergency_goal: 0,
        work: None,
        study: None,
        graduation: None,
        put: None,
        checked: None,
        filed: None,
    };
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
            emergency_goal: 100_000,
            ..Basics::NONE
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
    e.cents < 0 && !e.category.as_deref().is_some_and(moves)
}

/// What it adds to spending. Something that was given back takes it off again.
pub fn spending(e: &Entry) -> Cents {
    match e.category.as_deref() {
        Some(c) if moves(c) => 0,
        None if e.cents > 0 => 0,
        _ => -e.cents - e.from_goal(),
    }
}

fn moves(category: &str) -> bool {
    [PAYMENT, TRANSFER, INCOME].contains(&category)
}

pub(crate) fn is_transfer(e: &Entry) -> bool {
    e.category.as_deref() == Some(TRANSFER)
}

// ---- What is typed ----

fn amount(text: &str) -> Option<(Cents, std::ops::Range<usize>)> {
    static AMOUNT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\$\s*(\d[\d,]*(?:\.\d{1,2})?)").unwrap());
    let c = AMOUNT.captures(text)?;
    Some((statement::cents(&c[1])?, c.get(0)?.range()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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

static EVERY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)/\s*(?:mo(?:nth)?|yr|year)\b|\b(?:(?:a|per|every|each)\s+(?:month|year)|monthly|yearly|annually|once)\b",
    )
    .unwrap()
});

impl Bill {
    /// What would have been typed for that. Without a word for it, it is monthly.
    fn comes(&self, every: Every) -> String {
        let text = tidy(&EVERY.replace_all(&self.text, " "));
        match every {
            Every::Once => text + " once",
            Every::Month => text,
            Every::Year => text + " yearly",
        }
    }

    pub fn read(&self) -> BillRead {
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
        /// What is in it or owed on it now, if that was typed.
        balance: Option<Cents>,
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
    /// How often a bill comes.
    Every(i64, Every),
    /// Never suggest this one again.
    NotABill(String),
    Goal {
        id: Option<i64>,
        text: String,
    },
    Saved(i64, Cents),
    /// What a goal was for is bought, on a day when it is there already.
    Bought {
        goal: i64,
        cents: Cents,
        account: Option<i64>,
    },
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
    /// The code of the term by which the cards should be paid off.
    Graduation(Option<i64>),
    /// The week was looked back at.
    CheckedIn,
    /// The tax return of a year was filed.
    Filed(i32),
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

fn basics(db: &Connection) -> Result<Option<Basics>> {
    Ok(all(db)?.into_iter().next())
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
                let is_new = before.is_none();
                let owed = |k| matches!(k, Kind::Card | Kind::Loan);
                let mut account = before.unwrap_or(Account {
                    id: id(old)?,
                    name: String::new(),
                    kind,
                    balance: 0,
                    on: today,
                    set: now,
                    before: vec![],
                    rate: 0,
                    minimum: 0,
                    due: 1,
                    most: 0,
                    most_before: 0,
                    file: None,
                });
                // What was there is owed now, or the other way round.
                if owed(kind) != owed(account.kind) {
                    account.balance = -account.balance;
                    account.before.iter_mut().for_each(|t| t.balance = -t.balance);
                }
                account.name = named(&name);
                (account.kind, account.rate) = (kind, rate.max(0));
                (account.minimum, account.due) = (minimum.max(0), due.clamp(1, 31));
                if let Some(balance) = balance.or(is_new.then_some(0)) {
                    typed(
                        db,
                        &mut account,
                        if owed(kind) { -balance } else { balance },
                        today,
                        now,
                    )?;
                }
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
            Act::Every(id, every) => match one::<Bill>(db, id)? {
                Some(b) => e.put(&Bill {
                    text: b.comes(every),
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
            Act::Bought { goal, cents, account } => {
                let Some(goal) = one::<Goal>(db, goal)? else {
                    return Ok(());
                };
                let accounts = all::<Account>(db)?;
                let of = |id: Option<i64>| {
                    accounts
                        .iter()
                        .find(|a| id.map_or(a.kind == Kind::Chequing, |id| a.id == id))
                };
                let same = |x: &Entry| {
                    let new = x.saved == 0 && x.pays.is_none() && spending(x) == cents.abs();
                    let here = of(x.account).map(|a| a.id) == of(account).map(|a| a.id);
                    new && here && (0..=LATELY).contains(&(today - x.day).num_days())
                };
                let there = all::<Entry>(db)?.into_iter().filter(same).max_by_key(|x| x.day);
                let saved = goal.saved.min(cents.abs());
                e.remove::<Goal>(goal.id)?;
                e.put(&match there {
                    Some(x) => Entry { saved, ..x },
                    None => Entry {
                        id: id(None)?,
                        account,
                        day: today,
                        name: goal.read().title,
                        cents: -cents.abs(),
                        category: Some(OTHER.into()),
                        bank: false,
                        logged: Some(now),
                        pays: None,
                        alone: None,
                        saved,
                    },
                })
            }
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
                let before = basics(db)?.unwrap_or(Basics::NONE);
                if let Some(day) = payday.filter(|_| payday != before.payday) {
                    // None come before the first one of a term, so this is it.
                    let holds = |p: &TermPlan| Term::from_code(&p.id.to_string()).is_some_and(|t| t.contains(day));
                    let later = |p: &TermPlan| holds(p) && p.payday.is_some_and(|first| first > day);
                    for plan in all::<TermPlan>(db)?.into_iter().filter(later) {
                        e.put(&TermPlan { payday, ..plan })?;
                    }
                }
                e.put(&Basics {
                    payday,
                    emergency: emergency.max(0),
                    emergency_goal: emergency_goal.max(0),
                    ..before
                })
            }
            Act::Graduation(graduation) => match basics(db)? {
                Some(b) => e.put(&Basics { graduation, ..b }),
                None => Ok(()),
            },
            Act::Payments { work, study } => match basics(db)? {
                Some(b) => e.put(&Basics {
                    work: work.map(|w| w.max(0)),
                    study: study.map(|s| s.max(0)),
                    ..b
                }),
                None => Ok(()),
            },
            Act::CheckedIn => match basics(db)? {
                Some(b) => e.put(&Basics {
                    checked: Some(today),
                    ..b
                }),
                None => Ok(()),
            },
            Act::Filed(year) => match basics(db)? {
                Some(b) => e.put(&Basics { filed: Some(year), ..b }),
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
                // A balance that was typed since can have it already.
                let of = |a: &&Account| account.map_or(a.kind == Kind::Chequing, |id| a.id == id);
                let of = all::<Account>(db)?.iter().find(of).map(|a| a.id);
                let between = |t: &Since| (t.after..=t.on).contains(&day) && day < today;
                let had = of.and_then(|a| Books::read(db).ok()?.had(a, -cents.abs(), today, between));
                e.put(&Entry {
                    id: id(None)?,
                    account,
                    day,
                    name: if name.is_empty() { category.clone() } else { name },
                    cents: -cents.abs(),
                    category: Some(category),
                    bank: false,
                    logged: had.is_none().then_some(now),
                    pays: None,
                    alone: None,
                    saved: 0,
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
                    alone: None,
                    saved: 0,
                })
            }
            Act::Move { from, to, cents, day } => match (one(db, from)?, one(db, to)?) {
                (Some(from), Some(to)) if from != to => {
                    let (mark, known) = (format!("move {}", store::next_id(db)?), transfers(db)?);
                    send(db, e, (&from, &to), cents, (day, Some(now)), (mark, day))?;
                    share(db, e, &known, today)
                }
                _ => Ok(()),
            },
            Act::Category(id, category) => match one::<Entry>(db, id)? {
                Some(entry) => {
                    learn(db, e, &entry.name, &category)?;
                    let (known, moved) = (transfers(db)?, is_transfer(&entry));
                    let entry = unpair(db, e, &entry)?;
                    let bank = entry.bank;
                    e.put(&Entry {
                        category: Some(category),
                        ..entry
                    })?;
                    if bank {
                        pair(db, e, id)?;
                    }
                    if moved {
                        not_moved(db, e, today)?;
                    }
                    share(db, e, &known, today)
                }
                None => Ok(()),
            },
            Act::RemoveEntry(id) => remove(db, e, id, today),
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

/// How much there is in an account now, or less than nothing if that is owed.
fn typed(db: &Connection, a: &mut Account, balance: Cents, today: NaiveDate, now: DateTime<Utc>) -> Result<()> {
    // What was typed before on the same day was a slip.
    if a.on != today {
        a.most_before = a.most.max(-balance_of(a, &all(db)?, &all(db)?));
        a.before.push(a.typed());
        // The last one before those weeks stays, to compare the next with.
        while a.before.get(2).is_some_and(|t| t.on < today - Days::new(KEPT)) {
            a.before.remove(1);
        }
    }
    a.most = a.most_before.max(-balance).max(0);
    (a.balance, a.on, a.set) = (balance, today, now);
    Ok(())
}

fn remove(db: &Connection, e: &Edit, id: i64, today: NaiveDate) -> Result<()> {
    let Some(old) = one::<Entry>(db, id)? else {
        return Ok(());
    };
    e.remove::<Entry>(id)?;
    // Its other half too, unless a bank has that.
    let half = |e: &Entry| !e.bank && old.pays.is_some() && e.pays == old.pays && e.cents == -old.cents;
    if let Some(other) = all::<Entry>(db)?.into_iter().find(half) {
        e.remove::<Entry>(other.id)?;
    }
    match is_transfer(&old) {
        true => not_moved(db, e, today),
        false => Ok(()),
    }
}

/// A number that every device gives the same thing. If that is taken, there are
/// two of it.
fn number(db: &Connection, of: &str) -> Result<i64> {
    let taken: BTreeSet<i64> = all::<Entry>(db)?.iter().map(|e| e.id).collect();
    let nth = |n: usize| {
        let hash = Sha256::digest(format!("{of} {n}"));
        let first = hash[..8].try_into().expect("eight of them");
        // No more than a screen can count to.
        (u64::from_be_bytes(first) >> 11) as i64
    };
    let free = (0..).map(nth).find(|id| *id > 0 && !taken.contains(id));
    Ok(free.expect("one that is free"))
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

/// Writes down both halves of money that moved. `logged` is when that was written
/// down, unless a balance that was typed has it.
fn send(
    db: &Connection,
    e: &Edit,
    (from, to): (&Account, &Account),
    cents: Cents,
    (day, logged): (NaiveDate, Option<DateTime<Utc>>),
    pays: (String, NaiveDate),
) -> Result<()> {
    let owed = matches!(to.kind, Kind::Card | Kind::Loan);
    let category = if owed { PAYMENT } else { TRANSFER };
    for (account, other, cents) in [(from, to, -cents.abs()), (to, from, cents.abs())] {
        e.put(&Entry {
            id: number(db, &format!("{} {} {}", pays.0, pays.1, account.id))?,
            account: Some(account.id),
            day,
            name: other.name.clone(),
            cents,
            category: Some(category.into()),
            bank: false,
            logged,
            pays: Some(pays.clone()),
            alone: None,
            saved: 0,
        })?;
    }
    Ok(())
}

/// All that was moved between chequing and savings so far.
fn transfers(db: &Connection) -> Result<BTreeSet<i64>> {
    let all = all::<Entry>(db)?.into_iter();
    Ok(all.filter(is_transfer).map(|e| e.id).collect())
}

/// Goals and the emergency fund get their part of what was moved since then,
/// whoever wrote it down.
fn share(db: &Connection, e: &Edit, known: &BTreeSet<i64>, today: NaiveDate) -> Result<()> {
    Books::read(db)?.share_new(known, today, |g| e.put(g), |b| e.put(b))
}
/// And they give it back if something wasn't moved after all.
fn not_moved(db: &Connection, e: &Edit, today: NaiveDate) -> Result<()> {
    Books::read(db)?.share_out(today, 0, |g| e.put(g), |b| e.put(b))
}

/// Something on the list was done, or paid.
fn pay(db: &Connection, e: &Edit, what: &str, due: NaiveDate, cents: Cents, today: NaiveDate) -> Result<()> {
    let accounts = all::<Account>(db)?;
    let of = |kind| accounts.iter().find(|a| a.kind == kind);
    let mark = (what.to_owned(), due);
    let numbered = |account: i64| number(db, &format!("{} {} {account}", mark.0, mark.1));
    // It can have been done before a balance was typed, which has it then. What a
    // payday is for isn't done before that.
    let (out, into) = match what.split_once(' ').unwrap_or((what, "")) {
        (USE, _) => (of(Kind::Savings), of(Kind::Chequing)),
        (SAVE, _) => (of(Kind::Chequing), of(Kind::Savings)),
        ("card" | EXTRA, id) => (of(Kind::Chequing), accounts.iter().find(|a| a.id.to_string() == id)),
        _ => (of(Kind::Chequing), None),
    };
    let books = Books::read(db)?;
    let had = |a: Option<&Account>, cents: Cents| {
        let fits = |t: &Since| match (due - t.on).num_days() {
            ..=0 => true,
            // Before its day, it has to be just that.
            1..=EARLY => what != SAVE && what != USE && t.more.abs() * 2 <= cents.abs() * 3,
            _ => false,
        };
        books.had(a?.id, cents, today, fits)
    };
    let when = match had(out, -cents.abs()).or_else(|| had(into, cents.abs())) {
        Some(day) if what != PAY => (day, None),
        _ => (today, Some(e.now)),
    };
    // Without a chequing account it is as if there were one.
    let single = |name: String, cents, category: &str, when: (NaiveDate, Option<DateTime<Utc>>)| {
        e.put(&Entry {
            id: numbered(0)?,
            account: None,
            day: when.0,
            name,
            cents,
            category: Some(category.into()),
            bank: false,
            logged: when.1,
            pays: Some(mark.clone()),
            alone: None,
            saved: 0,
        })
    };
    let (what, id) = what.split_once(' ').unwrap_or((what, ""));
    let id: i64 = id.parse().unwrap_or_default();
    match (what, of(Kind::Chequing), of(Kind::Savings)) {
        (PAY, ..) => single("Pay".into(), cents.abs(), INCOME, when),
        (SAVE | USE, Some(chequing), Some(savings)) => {
            let known = transfers(db)?;
            match what {
                SAVE => send(db, e, (chequing, savings), cents, when, mark)?,
                _ => send(db, e, (savings, chequing), cents, when, mark)?,
            }
            share(db, e, &known, today)
        }
        ("card" | EXTRA, chequing, _) => {
            let Some(card) = accounts.iter().find(|a| a.id == id) else {
                return Ok(());
            };
            // The bank can have said that it left chequing, but not for which card.
            let left = |x: &&Entry| {
                let moved = matches!(x.category.as_deref(), None | Some(PAYMENT | TRANSFER));
                let here = chequing.is_some_and(|c| x.account == Some(c.id));
                let same = x.cents == -cents.abs() && (due - x.day).num_days() <= EARLY;
                x.bank && here && moved && x.pays.is_none() && same
            };
            let entries = all::<Entry>(db)?;
            match (chequing, entries.iter().find(left)) {
                (Some(chequing), None) => send(db, e, (chequing, card), cents, when, mark),
                (_, left) => {
                    if let Some(x) = left {
                        e.put(&Entry {
                            category: Some(PAYMENT.into()),
                            pays: Some(mark.clone()),
                            ..x.clone()
                        })?;
                    }
                    e.put(&Entry {
                        id: numbered(card.id)?,
                        account: Some(card.id),
                        day: left.map_or(when.0, |x| x.day),
                        name: card.name.clone(),
                        cents: cents.abs(),
                        category: Some(PAYMENT.into()),
                        bank: false,
                        logged: when.1,
                        pays: Some(mark.clone()),
                        alone: None,
                        saved: 0,
                    })
                }
            }
        }
        (RENT, ..) => single("Rent".into(), -cents.abs(), BILLS, when),
        (FEES, chequing, savings) => {
            let Some(plan) = one::<TermPlan>(db, id)? else {
                return Ok(());
            };
            // It goes through chequing, as far as there are savings for it. Those
            // for something else are only taken if chequing has too little.
            let mut when = when;
            if let (Some(chequing), Some(savings)) = (chequing, savings) {
                let entries = all::<Entry>(db)?;
                let there = |a| balance_of(a, &accounts, &entries).max(0);
                let goals: Cents = all::<Goal>(db)?.iter().map(|g| g.saved).sum();
                let emergency = all::<Basics>(db)?.first().map_or(0, |b| b.emergency);
                let mine = there(savings) - goals - emergency;
                let needed = mine.max(cents.abs() - there(chequing));
                let there = match had(Some(savings), -cents.abs()) {
                    Some(day) => {
                        when = (day, None);
                        cents.abs()
                    }
                    // Chequing had too little left after it, if anything.
                    None if when.1.is_none() => 0,
                    None => needed.min(there(savings)).clamp(0, cents.abs()),
                };
                if there > 0 {
                    send(db, e, (savings, chequing), there, when, mark.clone())?;
                }
            }
            single(TUITION.into(), -cents.abs(), TUITION, when)?;
            e.put(&TermPlan {
                tuition_paid: true,
                ..plan
            })
        }
        ("bill", ..) => {
            let Some(bill) = one::<Bill>(db, id)? else {
                return Ok(());
            };
            // The bank can have it under a name that says nothing.
            let paid = |x: &&Entry| {
                let near = (due - x.day).num_days().abs() <= NEAR;
                x.bank && near && x.category.is_none() && x.pays.is_none() && x.cents == -cents.abs()
            };
            match all::<Entry>(db)?.iter().find(paid) {
                Some(x) => {
                    learn(db, e, &x.name, BILLS)?;
                    e.put(&Entry {
                        category: Some(BILLS.into()),
                        pays: Some(mark.clone()),
                        ..x.clone()
                    })
                }
                None => single(bill.read().title, -cents.abs(), BILLS, when),
            }
        }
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
    belongs(e, a, accounts) && a.typed().is_before(e)
}
/// Whether it came after the first one.
pub(crate) fn known(e: &Entry, a: &Account, accounts: &[Account]) -> bool {
    belongs(e, a, accounts) && a.first().is_before(e)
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

/// A term that nothing was said about yet.
pub fn unplanned(term: Term, doing: Doing) -> TermPlan {
    TermPlan {
        id: term.code().parse().expect("a number"),
        doing,
        tuition: 0,
        tuition_paid: false,
        osap: 0,
        grant: 0,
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
