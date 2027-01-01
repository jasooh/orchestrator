//! Every figure of the Money screen, worked out from what is saved. Nothing
//! here reads a clock.

use std::collections::BTreeMap;

use chrono::{DateTime, Datelike, Days, Months, NaiveDate, Utc, Weekday};
use rusqlite::{Connection, Result};
use serde::Serialize;

use crate::money::*;
use crate::term::Term;

mod ahead;
mod paydays;
mod typed;
use ahead::{least, part_of, paydays_before, Ahead, Cards, Pace, Tuition, Walk, Way};
use paydays::{before, following, Now, Pays, Slots};
pub use typed::Since;

/// How many terms are shown, with this one.
const TERMS: usize = 5;
/// So many are looked ahead to see the end of a debt, and so many if that isn't
/// enough.
const FAR: usize = 36;
const FARTHER: usize = 150;
/// Bills and paydays this late are asked about. Older ones are taken as done.
const LATE: u64 = 30;
/// A term is asked about this many days before it starts, while its tuition
/// isn't due yet.
const SOON: i64 = 35;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct View {
    pub accounts: Vec<Held>,
    pub payday: NaiveDate,
    /// Whether a payday was typed. Otherwise it is guessed.
    pub payday_known: bool,
    /// What is left has to last until then. Today, if its pay isn't there yet.
    pub until: NaiveDate,
    pub chequing: Cents,
    /// The last day that this is certain for. `None` without an account.
    pub known: Option<NaiveDate>,
    /// Bills and card minimums before that day.
    pub due: Cents,
    /// What else in the chequing account isn't for spending: a payday's shares
    /// that weren't moved yet, what was bought with a card, and what has to last
    /// until there is pay again.
    pub aside: Cents,
    /// What that is.
    pub set: Vec<(String, Cents)>,
    pub left: Cents,
    pub forecast: Vec<(NaiveDate, Cents)>,
    pub coming: Vec<Coming>,
    pub spending: Vec<Spending>,
    pub entries: Vec<Entry>,
    pub uncategorized: usize,
    pub categories: Vec<String>,
    pub bills: Vec<BillView>,
    pub trials: Vec<TrialView>,
    pub repeats: Vec<Repeats>,
    /// Bills in a month, with a twelfth of yearly ones.
    pub monthly_bills: Cents,
    pub minimums: Cents,
    pub lines: Vec<LineView>,
    /// What is saved for terms.
    pub savings: Cents,
    pub terms: Vec<TermView>,
    pub curve: Vec<Point>,
    pub each: Payday,
    pub next_study: Option<Needed>,
    pub goals: Vec<GoalView>,
    /// Whether the goals fit into what is left of each payday.
    pub goals_fit: bool,
    pub basics: Basics,
    pub debt: Debt,
    pub waits: Vec<Wait>,
    /// A term that starts soon, or has started, and wasn't planned.
    pub new_term: Option<String>,
    /// The week that is still to be looked back at.
    pub check_in: Option<CheckIn>,
    pub tax: Option<Tax>,
}

/// A week, from Monday on.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct CheckIn {
    /// Its Sunday.
    pub day: NaiveDate,
    /// On anything but bills, and how much of the budget is for a week.
    pub spent: Cents,
    pub budget: Cents,
    /// How much of all that was bought is on a card now.
    pub on_cards: Cents,
}

/// A tax return that wasn't filed yet.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Tax {
    pub year: i32,
    pub by: NaiveDate,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Held {
    pub id: i64,
    pub name: String,
    pub kind: Kind,
    pub balance: Cents,
    pub rate: i64,
    pub minimum: Cents,
    pub due: u32,
    /// The last day in its bank files.
    pub imported: Option<NaiveDate>,
    /// The last day that its balance is certain for.
    pub known: NaiveDate,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Coming {
    /// Names what it is, for ticking it off. `None` before its day.
    pub what: Option<String>,
    pub name: String,
    pub day: NaiveDate,
    /// Negative if it goes out.
    pub cents: Cents,
    pub late: bool,
}

/// Money that is missing in a term.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Short {
    pub term: String,
    pub cents: Cents,
    /// Only because its pay or OSAP isn't sure.
    pub unsure: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Spending {
    pub category: Option<String>,
    pub cents: Cents,
    /// A month before that. `None` without a month to compare.
    pub average: Option<Cents>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BillView {
    pub id: i64,
    pub text: String,
    pub title: String,
    pub cents: Option<Cents>,
    pub every: Every,
    pub next: Option<NaiveDate>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TrialView {
    pub id: i64,
    pub title: String,
    pub ends: NaiveDate,
    pub cents: Cents,
    pub every: Every,
    pub cancel: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LineView {
    pub id: i64,
    pub name: String,
    pub monthly: Cents,
    /// This calendar month.
    pub spent: Cents,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TermView {
    pub code: String,
    pub name: String,
    pub plan: TermPlan,
    /// Whether it was planned, and not only guessed.
    pub planned: bool,
    pub savings: Cents,
    pub debt: Cents,
    /// Owed for OSAP and the like when it ends, with what is borrowed until then.
    pub loans: Cents,
    /// Money that is missing in this term.
    pub short: Cents,
    /// The first term from here on that money is missing in.
    pub ahead: Option<Short>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Point {
    pub day: NaiveDate,
    pub savings: Cents,
    pub debt: Cents,
}

/// Where the money goes on the next payday.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Payday {
    /// What is there before.
    pub chequing: Cents,
    pub pay: Cents,
    pub from_savings: Cents,
    pub bills: Cents,
    pub next_term: Cents,
    pub cards: Cents,
    pub emergency: Cents,
    pub goals: Cents,
    /// For what comes after the payday after it.
    pub later: Cents,
    pub left: Cents,
}

/// What the next study terms cost.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Needed {
    pub name: String,
    pub by: NaiveDate,
    pub total: Cents,
    pub saved: Cents,
    /// On so many paydays, each.
    pub paydays: usize,
    pub each: Cents,
    /// Name, saved and needed.
    pub parts: Vec<(String, Cents, Cents)>,
    /// A term of them that no tuition was typed for.
    pub unset: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GoalView {
    pub id: i64,
    pub text: String,
    pub title: String,
    pub cents: Option<Cents>,
    pub by: Option<NaiveDate>,
    pub saved: Cents,
    /// `None` without an amount or a date.
    pub each: Option<Cents>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Debt {
    pub now: Cents,
    pub most: Cents,
    /// To pay each month of a work and of a study term.
    pub work: Cents,
    pub study: Cents,
    /// Whether they were chosen. Otherwise it is all that is left in a work term,
    /// and the minimums in others.
    pub chosen: (bool, bool),
    /// The most that can be paid each month of this work term, or of the next.
    pub can: Option<Cents>,
    pub graduation: Option<Graduation>,
    pub planned: Payoff,
    pub minimum: Payoff,
    /// The first day of the month that `cards` is about.
    pub month: NaiveDate,
    pub cards: Vec<CardMonth>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Graduation {
    pub code: String,
    pub name: String,
    /// Still owed then.
    pub owed: Cents,
    /// To pay each month of the work terms, to owe nothing then.
    pub needed: Option<Cents>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Payoff {
    pub curve: Vec<(NaiveDate, Cents)>,
    /// `None` if it is never paid off.
    pub free: Option<NaiveDate>,
    pub months: usize,
    pub interest: Cents,
    /// In days from today, with how much of the last payment was needed.
    #[serde(skip)]
    exact: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CardMonth {
    pub id: i64,
    /// Whether extra payments go here.
    pub first: bool,
    pub spent: Cents,
    pub interest: Cents,
    pub paid: Cents,
    /// Whether anything is known about that month.
    pub known: bool,
}

/// Everything that is saved.
pub struct Books {
    accounts: Vec<Account>,
    entries: Vec<Entry>,
    bills: Vec<Bill>,
    goals: Vec<Goal>,
    lines: Vec<Line>,
    terms: Vec<TermPlan>,
    rules: Vec<Rule>,
    waits: Vec<Wait>,
    basics: Basics,
}

/// A term, and whether it was planned or is only guessed.
#[derive(Debug, Clone)]
struct Planned {
    term: Term,
    plan: TermPlan,
    typed: bool,
}

impl Planned {
    /// When its tuition has to be paid.
    fn tuition_day(&self) -> NaiveDate {
        self.plan.tuition_due.unwrap_or(self.term.first())
    }
}

/// How it is, and how it goes on.
struct Picture {
    plans: Vec<Planned>,
    slots: Slots,
    now: Now,
    /// With only what is sure, to see what is missing.
    sure: Walk,
    /// With everything that was typed, to see when the debt is gone.
    hoped: Walk,
}

/// A month's amount as that of one payday, of which a year has 26.
fn a_payday(monthly: Cents) -> Cents {
    (monthly * 12 + 25).div_euclid(26)
}
fn a_month(each: Cents) -> Cents {
    each * 26 / 12
}

fn share(rest: Cents, among: usize) -> Cents {
    let among = among.max(1) as i64;
    (rest.max(0) + among - 1) / among
}

/// Nobody moves cents.
fn dollars(cents: Cents) -> Cents {
    cents.div_euclid(100) * 100
}
fn dollars_up(cents: Cents) -> Cents {
    dollars(cents + 99)
}

/// One on a weekend is paid on the Friday before.
fn workday(day: NaiveDate) -> NaiveDate {
    match day.weekday() {
        Weekday::Sat => day - Days::new(1),
        Weekday::Sun => day - Days::new(2),
        _ => day,
    }
}

fn months_from(today: NaiveDate) -> impl Iterator<Item = NaiveDate> {
    let first = in_month(today, 1);
    (0..).map(move |n| first + Months::new(n))
}

/// What there are alerts about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Say {
    Bill,
    /// The least that has to be paid on a card. Also of a day that is over.
    Card,
    Tuition,
    /// A free trial ends, and costs from then on.
    Trial,
    Purchase,
    CheckIn,
    Tax,
}

impl Books {
    pub fn read(db: &Connection) -> Result<Books> {
        Ok(Books {
            accounts: all(db)?,
            entries: all(db)?,
            bills: all(db)?,
            goals: all(db)?,
            lines: all(db)?,
            terms: all(db)?,
            rules: all(db)?,
            waits: all(db)?,
            basics: all(db)?.into_iter().next().unwrap_or(Basics::NONE),
        })
    }

    fn balance(&self, a: &Account) -> Cents {
        balance_of(a, &self.accounts, &self.entries)
    }

    fn total(&self, kind: Kind) -> Cents {
        let of = self.accounts.iter().filter(|a| a.kind == kind);
        of.map(|a| self.balance(a)).sum()
    }

    fn cards(&self) -> Cards {
        let cards = self.accounts.iter().filter(|a| a.kind == Kind::Card);
        let card = |a: &Account| ahead::Card {
            id: a.id,
            owed: (-self.balance(a)).max(0),
            rate: a.rate,
            minimum: a.minimum,
            due: a.due,
            accrued: 0,
        };
        Cards(cards.map(card).collect())
    }

    /// Each term from this one on. Those that weren't planned are guessed: work
    /// after study, and what the last such term cost. The last one before
    /// graduation is a study term, and after it there is only work.
    fn plans(&self, today: NaiveDate, count: usize) -> Vec<Planned> {
        let mut term = Term::at(noon(today));
        let mut last = self.typed(before(term)).map(|p| p.doing);
        let mut all: Vec<Planned> = vec![];
        for _ in 0..count {
            let id: i64 = term.code().parse().expect("a number");
            let there = self.typed(term);
            let plan = there.cloned().unwrap_or_else(|| {
                let doing = match (last, self.basics.graduation) {
                    (_, Some(g)) if id > g => Doing::Work,
                    (_, Some(g)) if id == g => Doing::Study,
                    (Some(Doing::Study), _) => Doing::Work,
                    _ => Doing::Study,
                };
                let mut new = unplanned(term, doing);
                let earlier = |p: &&TermPlan| p.doing == doing && p.id < id;
                if let Some(like) = self.terms.iter().filter(earlier).max_by_key(|p| p.id) {
                    (new.tuition, new.rent, new.rent_mine) = (like.tuition, like.rent, like.rent_mine);
                    (new.osap, new.grant, new.pay) = (like.osap, like.grant, like.pay);
                }
                new
            });
            last = Some(plan.doing);
            all.push(Planned {
                term,
                plan,
                typed: there.is_some(),
            });
            term = following(term);
        }
        all
    }

    fn monthly_bills(&self) -> Cents {
        let of = |b: &Bill| {
            let r = b.read();
            match (r.cents, r.first, r.every) {
                (Some(c), Some(_), Every::Month) if b.trial != Some(Trial::Cancel) => c,
                (Some(c), Some(_), Every::Year) if b.trial != Some(Trial::Cancel) => (c + 11) / 12,
                _ => 0,
            }
        };
        self.bills.iter().map(of).sum()
    }

    fn budget(&self) -> Cents {
        self.lines.iter().map(|l| l.monthly).sum()
    }

    /// What is saved for terms, and what of goals and emergencies isn't in
    /// savings.
    fn savings(&self) -> (Cents, Cents) {
        let kept = self.basics.emergency + self.goals.iter().map(|g| g.saved).sum::<Cents>();
        let there = self.total(Kind::Savings);
        ((there - kept).max(0), (kept - there.max(0)).max(0))
    }

    /// Whether money can be moved to savings.
    fn saves(&self) -> bool {
        let there = |kind| self.accounts.iter().any(|a| a.kind == kind);
        there(Kind::Savings) && there(Kind::Chequing)
    }

    fn way(&self, hoped: bool) -> Way {
        let pace = Pace {
            work: self.basics.work,
            study: self.basics.study,
        };
        Way { pace, hoped }
    }

    /// What is left of each tuition after OSAP and what was paid already.
    fn tuition(&self, plans: &[Planned], today: NaiveDate, hoped: bool) -> Tuition {
        let left = |p: &Planned| {
            let (t, day) = (&p.plan, p.tuition_day());
            if t.doing != Doing::Study || t.tuition_paid {
                return (day, 0);
            }
            let left = t.tuition - if t.osap_sure || hoped { t.osap + t.grant } else { 0 };
            if left <= 0 {
                // What is over comes when the term begins. After that it is there.
                let first = p.term.first();
                return (first, if first > today { left } else { 0 });
            }
            let days = day - Days::new(60)..day + Days::new(60);
            let mine = |e: &&Entry| e.category.as_deref() == Some(TUITION) && days.contains(&e.day);
            let paid = -self.entries.iter().filter(mine).map(|e| e.cents).sum::<Cents>();
            (day, (left - paid.max(0)).max(0))
        };
        plans.iter().map(left).collect()
    }

    fn picture(&self, today: NaiveDate) -> Picture {
        let owes = self.cards().owed() > 0;
        let mut most = if owes { FAR } else { TERMS };
        loop {
            let plans = self.plans(today, most);
            let slots = self.slots(today, &plans);
            let (sure, hoped) = (self.way(false), self.way(true));
            let now = self.now(today, &slots, &self.tuition(&plans, today, false), sure);
            let hoped = self.walk(today, &plans, &slots.all, &now.purse, hoped, true);
            if hoped.debt.free.is_none() && now.purse.cards.owed() > 0 && most < FARTHER {
                most = FARTHER;
                continue;
            }
            let sure = self.walk(today, &plans, &slots.all, &now.purse, sure, false);
            return Picture {
                plans,
                slots,
                now,
                sure,
                hoped,
            };
        }
    }

    pub fn view(&self, today: NaiveDate) -> View {
        let p = self.picture(today);
        let slot = &p.slots.all[0];
        let next = p.slots.all[1..].iter().find(|s| s.day > today).expect("terms ahead");
        let payday = next.day;
        let cards = self.cards();
        let account = chequing(&self.accounts);
        let (chequing, now) = (self.total(Kind::Chequing), &p.now);

        let goals: Vec<GoalView> = self.goals.iter().map(|g| self.goal(g, today)).collect();
        let each = self.each(&p, goals.iter().filter_map(|g| g.each).sum());

        let pay = |(day, cents): &(NaiveDate, Cents)| Coming {
            what: Some(PAY.into()),
            name: "Pay".into(),
            day: *day,
            cents: *cents,
            late: *day < today,
        };
        let due = |d: &paydays::Due| Coming {
            what: Some(d.what.clone()),
            name: d.name.clone(),
            day: d.day,
            cents: -d.costs(&now.cards),
            late: d.day < today,
        };
        let fees = |(p, (day, cents)): (&Planned, &(NaiveDate, Cents))| Coming {
            what: Some(format!("{FEES} {}", p.plan.id)),
            name: TUITION.into(),
            day: *day,
            cents: -cents,
            late: *day < today,
        };
        let mut coming: Vec<Coming> = p.slots.waits.iter().map(pay).collect();
        coming.extend(now.rows.iter().cloned());
        // Those of a week are there on the day before the payday too.
        let week = today + Days::new(7);
        let dues = p.slots.all.iter().flat_map(|s| &s.dues);
        let soon = |day: NaiveDate| day < payday || day <= week;
        // A card that is paid off by what is to be paid on it needs no more.
        let open = |d: &&paydays::Due| d.pays == Pays::Bill || d.costs(&now.cards) > 0;
        coming.extend(dues.filter(open).filter(|d| soon(d.day)).map(due));
        // Its day isn't guessed, but once the term has begun it is due.
        let tuition = self.tuition(&p.plans, today, false);
        let known = |t: &(&Planned, &(NaiveDate, Cents))| t.0.plan.tuition_due.is_some() || t.1 .0 <= today;
        let tuition = p.plans.iter().zip(&tuition).filter(|t| t.1 .1 > 0 && soon(t.1 .0));
        coming.extend(tuition.filter(known).map(fees));
        // What comes from savings is known of the very next one only.
        let there = p.slots.waits.is_empty();
        let from_savings = if there { each.from_savings } else { 0 };
        // Pay can come before a weekend or a holiday.
        let soon = there && (payday - today).num_days() <= NEAR;
        let pay = soon.then(|| PAY.to_owned());
        for (what, name, cents) in [(pay, "Pay", next.sure), (None, "From savings", from_savings)] {
            if cents > 0 {
                coming.push(Coming {
                    what,
                    name: name.into(),
                    day: payday,
                    cents,
                    late: false,
                });
            }
        }
        // What is overdue comes first.
        coming.sort_by_key(|c| (!c.late, c.day));
        let mut forecast = vec![(today, chequing)];
        for day in today.iter_days().skip(1).take_while(|d| *d <= payday) {
            // Pay that isn't there yet doesn't count, and tuition is saved up.
            let counts = |c: &&Coming| match &c.what {
                Some(what) if what == PAY => false,
                Some(what) if what.starts_with(FEES) => !self.saves(),
                _ => c.day <= day,
            };
            let by_then = coming.iter().filter(counts);
            forecast.push((day, chequing + by_then.map(|c| c.cents).sum::<Cents>()));
        }

        let mut entries = self.entries.clone();
        entries.sort_by_key(|e| std::cmp::Reverse(e.day));
        let uncategorized = entries.iter().filter(|e| e.category.is_none()).count();
        // Those that need a category are never left out.
        let mut shown = 0;
        entries.retain(|e| {
            shown += 1;
            shown <= 40 || e.category.is_none()
        });
        let names = self.lines.iter().map(|l| l.name.clone());

        View {
            accounts: self.accounts.iter().map(|a| self.held(a)).collect(),
            payday,
            payday_known: self.payday_known(),
            until: slot.until,
            chequing,
            known: account.map(|a| known_to(a, &self.entries)),
            due: now.due,
            aside: chequing - now.due - now.left,
            set: now.aside.clone(),
            left: now.left,
            forecast,
            coming,
            spending: self.spending(today),
            entries,
            uncategorized,
            categories: names.chain(FIXED.map(Into::into)).collect(),
            bills: self.bills.iter().map(|b| bill_view(b, today)).collect(),
            trials: self.trials(today),
            repeats: repeating(&self.entries, &self.bills, &self.rules, today),
            monthly_bills: self.monthly_bills(),
            minimums: cards.minimums(),
            lines: self.lines.iter().map(|l| self.line(l, today)).collect(),
            savings: self.savings().0,
            terms: self.terms_ahead(&p),
            curve: p.hoped.points.clone(),
            goals_fit: 2 * each.goals <= (each.left + each.goals).max(0),
            next_study: self.needed(today, &p),
            each,
            goals,
            basics: self.basics.clone(),
            debt: self.debt(today, &p),
            waits: self.waits.clone(),
            new_term: self.new_term(today, &p.plans),
            check_in: self.check_in(today),
            tax: self.tax(today).filter(|_| today.month() >= 3),
        }
    }

    /// There is one from Sunday until it is done.
    fn check_in(&self, today: NaiveDate) -> Option<CheckIn> {
        let day = today - Days::new(u64::from(today.weekday().num_days_from_sunday()));
        let done = self.basics.checked.is_some_and(|c| c >= day);
        // Nothing was written down before the first one.
        let begun = self.accounts.iter().any(|a| a.on <= day) || self.entries.iter().any(|e| e.day <= day);
        if done || !begun || self.accounts.is_empty() {
            return None;
        }
        let monday = day - Days::new(6);
        let card = |id: Option<i64>| {
            let is = |a: &&Account| a.kind == Kind::Card && Some(a.id) == id;
            self.accounts.iter().any(|a| is(&a))
        };
        let (mut spent, mut on_cards) = (0, 0);
        for e in self.entries.iter().filter(|e| (monday..=day).contains(&e.day)) {
            if e.category.as_deref() == Some(INTEREST) {
                continue;
            }
            if ![Some(BILLS), Some(TUITION)].contains(&e.category.as_deref()) {
                spent += spending(e);
            }
            if card(e.account) {
                on_cards += spending(e);
            }
        }
        Some(CheckIn {
            day,
            spent: spent.max(0),
            budget: part_of(self.budget(), monday, day + Days::new(1)),
            on_cards: on_cards.max(0),
        })
    }

    /// The next return that is due, or the one that should have been filed this
    /// year.
    fn tax(&self, today: NaiveDate) -> Option<Tax> {
        let year = today.year() - 1;
        let by = NaiveDate::from_ymd_opt(year + 1, 4, 30)?;
        let open = !self.accounts.is_empty() && self.basics.filed.is_none_or(|f| f < year);
        open.then_some(Tax { year, by })
    }

    /// What is owed on loans at the end of each term. What was borrowed before
    /// that was typed is in it.
    fn loans(&self, plans: &[Planned]) -> Vec<Cents> {
        let loans = self.accounts.iter().filter(|a| a.kind == Kind::Loan);
        let since = loans.clone().map(|a| a.on).max();
        let mut owed: Cents = loans.map(|a| (-self.balance(a)).max(0)).sum();
        let mut then = |p: &Planned| {
            if p.plan.doing == Doing::Study && since.is_none_or(|on| p.term.first() > on) {
                owed += p.plan.osap;
            }
            owed
        };
        plans.iter().map(&mut then).collect()
    }

    /// The first term that has to be planned now, if there is one.
    fn new_term(&self, today: NaiveDate, plans: &[Planned]) -> Option<String> {
        let soon = |p: &Planned| (p.term.first() - today).num_days() <= SOON;
        let (this, next) = (&plans[0], &plans[1]);
        if !this.typed && !soon(next) {
            return Some(this.term.code());
        }
        if !next.typed && soon(next) {
            return Some(next.term.code());
        }
        // Work terms save for the study term after them, so what that costs has
        // to be known.
        let work = plans
            .iter()
            .take_while(|p| p.typed && p.plan.doing == Doing::Work)
            .count();
        let first = plans.get(work).filter(|p| work > 0 && !p.typed)?;
        Some(first.term.code())
    }

    fn goal(&self, g: &Goal, today: NaiveDate) -> GoalView {
        let r = g.read();
        GoalView {
            id: g.id,
            text: g.text.clone(),
            title: r.title,
            cents: r.cents,
            by: r.by,
            saved: g.saved,
            each: self.goal_share(g, g.saved, today),
        }
    }

    fn held(&self, a: &Account) -> Held {
        let bank = self.entries.iter().filter(|e| e.bank && e.account == Some(a.id));
        Held {
            id: a.id,
            name: a.name.clone(),
            kind: a.kind,
            balance: self.balance(a),
            rate: a.rate,
            minimum: a.minimum,
            due: a.due,
            imported: bank.map(|e| e.day).max(),
            known: known_to(a, &self.entries),
        }
    }

    fn line(&self, l: &Line, today: NaiveDate) -> LineView {
        let here = |e: &&Entry| {
            e.category.as_deref() == Some(&l.name) && in_month(e.day, 1) == in_month(today, 1) && e.day <= today
        };
        LineView {
            id: l.id,
            name: l.name.clone(),
            monthly: l.monthly,
            spent: self.entries.iter().filter(here).map(spending).sum::<Cents>().max(0),
        }
    }

    /// The last 30 days, next to up to 90 before that.
    fn spending(&self, today: NaiveDate) -> Vec<Spending> {
        let mut now: BTreeMap<Option<String>, Cents> = BTreeMap::new();
        let mut before: BTreeMap<Option<String>, Cents> = BTreeMap::new();
        let mut oldest = 0;
        for e in self.entries.iter().filter(|e| spending(e) != 0) {
            let ago = (today - e.day).num_days();
            let into = match ago {
                0..30 => &mut now,
                30..120 => {
                    oldest = oldest.max(ago - 29);
                    &mut before
                }
                _ => continue,
            };
            *into.entry(e.category.clone()).or_default() += spending(e);
        }
        let mut all: Vec<Spending> = now
            .into_iter()
            .map(|(category, cents)| {
                let sum = before.get(&category).copied().unwrap_or_default();
                Spending {
                    category,
                    cents,
                    average: (oldest >= 25).then(|| sum * 30 / oldest.max(30)),
                }
            })
            .collect();
        all.retain(|s| s.cents > 0);
        all.sort_by_key(|s| std::cmp::Reverse(s.cents));
        all
    }

    fn trials(&self, today: NaiveDate) -> Vec<TrialView> {
        let mut all = vec![];
        for b in &self.bills {
            let r = b.read();
            if let (true, Some(ends), Some(cents)) = (r.trial, r.first, r.cents) {
                if ends >= today && b.trial != Some(Trial::Keep) {
                    all.push(TrialView {
                        id: b.id,
                        title: r.title,
                        ends,
                        cents,
                        every: r.every,
                        cancel: b.trial == Some(Trial::Cancel),
                    });
                }
            }
        }
        all
    }

    fn each(&self, p: &Picture, goals: Cents) -> Payday {
        let Some((n, chequing, s)) = p.sure.next else {
            return Payday::default();
        };
        let pay = p.slots.all[n].pay(self.way(false));
        Payday {
            chequing,
            pay,
            from_savings: s.from_savings,
            bills: chequing + pay + s.from_savings - s.next_term - s.extra - s.emergency - s.later - s.spend,
            next_term: s.next_term,
            cards: s.extra,
            emergency: s.emergency,
            goals,
            later: s.later,
            left: s.spend - goals,
        }
    }

    fn terms_ahead(&self, p: &Picture) -> Vec<TermView> {
        let mut all = vec![];
        let loans = self.loans(&p.plans);
        for (n, t) in p.plans.iter().enumerate().take(TERMS) {
            let (sure, hoped) = (p.sure.ends[n], p.hoped.ends[n]);
            // A guess counts no job, so it would always be short.
            let short = if t.typed { sure.short } else { 0 };
            all.push(TermView {
                code: t.term.code(),
                name: t.term.name(),
                plan: t.plan.clone(),
                planned: t.typed,
                savings: hoped.saved,
                debt: hoped.debt,
                loans: loans[n],
                short,
                ahead: (short > 0).then(|| Short {
                    term: t.term.name(),
                    cents: short,
                    unsure: hoped.short == 0,
                }),
            });
        }
        let mut next = None;
        for v in all.iter_mut().rev() {
            next = v.ahead.take().or(next);
            v.ahead = next.clone();
        }
        all
    }

    /// What the next time without pay costs, and how much of it is saved.
    fn needed(&self, today: NaiveDate, p: &Picture) -> Option<Needed> {
        let (slots, purse, mut way) = (&p.slots.all, &p.now.purse, self.way(false));
        let tuition = self.tuition(&p.plans, today, false);
        let to = Ahead {
            slots,
            from: today,
            tuition: &tuition,
            way,
        };
        let run = self.run(to, &purse.cards)?;
        let total = run.total();

        // The paydays that are still to come. If there is no pay now, that comes
        // first, and what it leaves is saved.
        let from = run.paid.max(1);
        let mut walk = &p.sure;
        if slots[from].works && slots[from].sure == 0 {
            (walk, way.hoped) = (&p.hoped, true);
        }
        let paydays = paydays_before(&slots[from..], run.from, way);
        let saved = if slots[0].works { None } else { walk.saved };
        let saved = saved.unwrap_or(purse.saved).clamp(0, total);
        let mut parts = vec![
            (TUITION.to_owned(), run.tuition.max(0)),
            ("Card payments".into(), run.cards),
            (BILLS.into(), run.bills),
            ("Rent".into(), run.rent),
        ];
        let (mut monthly, mut before) = (0, 0);
        for l in &self.lines {
            monthly += l.monthly;
            let cents = part_of(monthly, run.from, run.until);
            parts.push((l.name.clone(), cents - before));
            before = cents;
        }
        // OSAP that is left over pays for some of it.
        let mut over = (-run.tuition).max(0);
        let mut rest = saved;
        let parts = parts.into_iter().filter_map(|(name, cents)| {
            let less = over.min(cents);
            over -= less;
            let have = rest.min(cents - less);
            rest -= have;
            (cents > less).then_some((name, have, cents - less))
        });
        let parts = parts.collect();
        // The next job's first weeks are no term of it.
        let terms = p.plans[run.terms.0..=run.terms.1].iter();
        let terms: Vec<_> = terms.filter(|p| p.plan.doing != Doing::Work).collect();
        let unset = |p: &&&Planned| p.plan.doing == Doing::Study && p.plan.tuition == 0 && !p.plan.tuition_paid;
        Some(Needed {
            name: terms.iter().map(|p| p.term.name()).collect::<Vec<_>>().join(" and "),
            by: run.from,
            total,
            saved,
            paydays,
            each: dollars_up(run.each(&slots[from..], saved, way, 0)),
            parts,
            unset: terms.iter().find(unset).map(|p| p.term.code()),
        })
    }

    /// What can be paid on the cards in a month of this work term, or of the
    /// next.
    fn most(&self, walk: &Walk, plans: &[Planned], minimums: Cents) -> Option<Cents> {
        let ends = walk.ends.iter().zip(plans).filter(|(_, p)| p.plan.doing == Doing::Work);
        let (end, _) = ends.into_iter().find(|(e, _)| e.paydays > 0)?;
        Some(minimums + a_month(end.extra / end.paydays))
    }

    fn debt(&self, today: NaiveDate, p: &Picture) -> Debt {
        let cards = self.cards();
        let minimums = cards.minimums();
        let month = in_month(today, 1) - Months::new(1);
        let of = |c: &ahead::Card| {
            let here = |e: &&Entry| e.account == Some(c.id) && in_month(e.day, 1) == month;
            let here: Vec<&Entry> = self.entries.iter().filter(here).collect();
            let interest = |e: &&&Entry| e.category.as_deref() == Some(INTEREST);
            let sum = |of: &dyn Fn(&&&Entry) -> bool| here.iter().filter(of).map(|e| e.cents).sum::<Cents>();
            CardMonth {
                id: c.id,
                first: cards.first() == Some(c.id),
                spent: -sum(&|e| !interest(e) && e.category.as_deref() != Some(PAYMENT)),
                interest: -sum(&interest),
                paid: sum(&|e| e.category.as_deref() == Some(PAYMENT)),
                known: !here.is_empty(),
            }
        };
        let owes = self.accounts.iter().filter(|a| a.kind == Kind::Card);

        let all_of_it = Way {
            pace: Pace {
                work: None,
                ..self.way(true).pace
            },
            hoped: true,
        };
        let can = match self.basics.work {
            None => self.most(&p.hoped, &p.plans, minimums),
            Some(_) => {
                let walk = self.walk(today, &p.plans, &p.slots.all, &p.now.purse, all_of_it, false);
                self.most(&walk, &p.plans, minimums)
            }
        };
        let graduation = self.basics.graduation.and_then(|code| {
            let n = p.plans.iter().position(|t| t.plan.id == code)?;
            let term = p.plans[n].term;
            let owed = p.hoped.ends.get(n).map_or(0, |e| e.debt);
            Some(Graduation {
                code: term.code(),
                name: term.name(),
                owed,
                needed: self.needed_by(today, &p.slots.all, &p.now.purse.cards, term.last()),
            })
        });
        let met: Vec<_> = self
            .dues(today, today + Days::new(31))
            .into_iter()
            .filter_map(|d| match d.pays {
                Pays::Card(id) if d.paid => Some((id, d.day)),
                _ => None,
            })
            .collect();
        Debt {
            now: cards.owed(),
            most: owes.map(|a| a.most.max(-self.balance(a))).sum(),
            work: self.basics.work.or(can).unwrap_or(minimums).max(minimums),
            study: self.basics.study.unwrap_or(minimums).max(minimums),
            chosen: (self.basics.work.is_some(), self.basics.study.is_some()),
            can,
            graduation,
            planned: p.hoped.debt.clone(),
            minimum: least(cards.clone(), today, &met),
            month,
            cards: cards.0.iter().map(of).collect(),
        }
    }

    /// How many days sooner the cards are paid off with some more now. `None`
    /// if there is no debt, or no end to it.
    pub fn sooner(&self, today: NaiveDate, cents: Cents) -> Option<i64> {
        let p = self.picture(today);
        p.hoped.debt.free?;
        let mut purse = p.now.purse.clone();
        purse.cards.extra(cents);
        let then = self.walk(today, &p.plans, &p.slots.all, &purse, self.way(true), true);
        Some((p.hoped.debt.exact - then.debt.exact).round().max(0.0) as i64)
    }

    /// Tuition whose day is known, and whether it is paid.
    fn fees(&self) -> impl Iterator<Item = (NaiveDate, bool)> + '_ {
        let studies = self.terms.iter().filter(|p| p.doing == Doing::Study && p.tuition > 0);
        studies.filter_map(|plan| {
            let day = plan.tuition_due?;
            let term = Term::from_code(&plan.id.to_string())?;
            let of = Planned {
                term,
                plan: plan.clone(),
                typed: true,
            };
            Some((day, self.tuition(&[of], day, false)[0].1 <= 0))
        })
    }

    /// Payments that should have been made by now. Bills are left out: most are
    /// paid by themselves.
    fn overdue(&self, today: NaiveDate) -> Vec<(NaiveDate, Say)> {
        let since = today - Days::new(LATE);
        let dues = self.dues(since, today).into_iter();
        let cards = dues.filter(|d| matches!(d.pays, Pays::Card(_)) && !d.paid);
        let fees = self.fees().filter(|f| f.0 >= since && !f.1);
        let all = cards
            .map(|d| (d.day, Say::Card))
            .chain(fees.map(|f| (f.0, Say::Tuition)));
        all.filter(|x| x.0 < today).collect()
    }

    /// What the calendar shows, and whether it is done: neither names nor
    /// amounts, since it isn't locked.
    pub fn on_calendar(
        &self,
        from: NaiveDate,
        to: NaiveDate,
        today: NaiveDate,
    ) -> Vec<(NaiveDate, &'static str, bool)> {
        let name = |pays| match pays {
            Pays::Card(_) => "Card payment due",
            Pays::Bill | Pays::Rent => "Bill due",
        };
        let dues = self.dues(from, to).into_iter();
        let mut all: Vec<_> = dues.map(|d| (d.day, name(d.pays), d.paid)).collect();
        if self.basics.payday.is_some() {
            all.extend(self.paydays(from - Days::new(1), to).into_iter().filter_map(|day| {
                let term = Term::at(noon(day)).code();
                let plan = self.terms.iter().find(|p| p.id.to_string() == term)?;
                let name = if plan.doing == Doing::Work {
                    "Payday"
                } else {
                    "Transfer"
                };
                Some((day, name, false))
            }));
        }
        let here = |day: &NaiveDate| (from..=to).contains(day);
        all.extend(
            self.fees()
                .filter(|f| here(&f.0))
                .map(|(day, paid)| (day, "Tuition due", paid)),
        );
        if !self.accounts.is_empty() {
            for year in from.year()..=to.year() {
                let day = NaiveDate::from_ymd_opt(year, 4, 30).filter(here);
                let done = self.basics.filed.is_some_and(|f| f >= year - 1);
                all.extend(day.map(|day| (day, "Tax return due", done)));
            }
        }
        if here(&today) {
            all.extend(self.overdue(today).into_iter().map(|(_, say)| match say {
                Say::Tuition => (today, "Tuition late", false),
                _ => (today, "Card payment late", false),
            }));
        }
        all.sort_by_key(|x| x.0);
        all
    }

    /// What there are alerts about from today on, and payments that are late.
    pub fn to_say(&self, today: NaiveDate) -> Vec<(NaiveDate, Say)> {
        let mut all = self.overdue(today);
        let trials = self.trials(today);
        // It isn't a bill yet on the day that a trial ends.
        let trial = |d: &paydays::Due| {
            let is = |t: &TrialView| t.ends == d.day && d.what == format!("bill {}", t.id);
            trials.iter().any(is)
        };
        let dues = self.dues(today, today + Days::new(31)).into_iter();
        all.extend(dues.filter(|d| !d.paid && !trial(d)).map(|d| match d.pays {
            Pays::Card(_) => (d.day, Say::Card),
            Pays::Bill | Pays::Rent => (d.day, Say::Bill),
        }));
        all.extend(trials.iter().map(|t| (t.ends, Say::Trial)));
        let waits = self.waits.iter().filter(|w| w.until >= today);
        all.extend(waits.map(|w| (w.until, Say::Purchase)));
        let fees = self.fees().filter(|f| f.0 >= today && !f.1);
        all.extend(fees.map(|f| (f.0, Say::Tuition)));
        if !self.accounts.is_empty() {
            let sundays = today.iter_days().filter(|d| d.weekday() == Weekday::Sun);
            let open = |d: &NaiveDate| self.basics.checked.is_none_or(|c| c < *d);
            all.extend(sundays.take(2).find(open).map(|d| (d, Say::CheckIn)));
        }
        let next = in_month(today, 1) + Months::new(12);
        let tax = [today, next].into_iter().filter_map(|day| self.tax(day));
        all.extend(tax.map(|t| (t.by, Say::Tax)).find(|t| t.0 >= today));
        all.sort();
        all.dedup();
        all
    }
}

fn noon(day: NaiveDate) -> DateTime<Utc> {
    day.and_hms_opt(17, 0, 0).expect("a time").and_utc()
}

/// Pay on a payday, once it is sure.
fn income(plan: &TermPlan) -> Cents {
    if plan.doing == Doing::Work && plan.pay_sure {
        plan.pay
    } else {
        0
    }
}

/// A month, if it isn't paid by parents.
fn rent(plan: &TermPlan) -> Cents {
    if plan.rent_mine {
        plan.rent
    } else {
        0
    }
}

fn bill_view(b: &Bill, today: NaiveDate) -> BillView {
    let r = b.read();
    BillView {
        id: b.id,
        text: b.text.clone(),
        title: r.title,
        cents: r.cents,
        every: r.every,
        next: b.days(today, today + Months::new(13)).first().copied(),
    }
}

#[cfg(test)]
#[path = "budget/tests.rs"]
mod tests;
