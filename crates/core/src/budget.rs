//! Every figure of the Money screen, worked out from what is saved. Nothing
//! here reads a clock.

use std::collections::BTreeMap;

use chrono::{DateTime, Datelike, Days, Months, NaiveDate, Utc, Weekday};
use rusqlite::{Connection, Result};
use serde::Serialize;

use crate::money::*;
use crate::term::Term;

/// How many terms are looked ahead, with this one.
const TERMS: usize = 5;
/// Bills this late are asked about. Older ones are taken as paid.
const LATE: i64 = 30;
/// After this many months a debt counts as never paid off.
const NEVER: usize = 600;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct View {
    pub accounts: Vec<Held>,
    pub payday: NaiveDate,
    /// Whether a payday was typed. Otherwise it is guessed.
    pub payday_known: bool,
    pub chequing: Cents,
    /// Bills and card minimums before the next payday.
    pub due: Cents,
    /// Goals and the emergency fund, as far as they are in the chequing account.
    pub aside: Cents,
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
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Coming {
    /// Names the bill or card, for ticking it off. `None` for income.
    pub what: Option<String>,
    pub name: String,
    pub day: NaiveDate,
    /// Negative if it goes out.
    pub cents: Cents,
    pub late: bool,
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
    /// Money that is missing in this term.
    pub short: Cents,
    /// The first term from here on that money is missing in.
    pub ahead: Option<(String, Cents)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Point {
    pub day: NaiveDate,
    pub savings: Cents,
    pub debt: Cents,
}

/// Where the money of each payday goes.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Payday {
    pub pay: Cents,
    pub from_savings: Cents,
    pub bills: Cents,
    pub next_term: Cents,
    pub cards: Cents,
    pub emergency: Cents,
    pub goals: Cents,
    pub left: Cents,
}

/// What the next study terms cost.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Needed {
    pub name: String,
    pub by: NaiveDate,
    pub total: Cents,
    pub saved: Cents,
    pub each: Cents,
    /// Name, saved and needed.
    pub parts: Vec<(String, Cents, Cents)>,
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
    /// To pay each month.
    pub work: Cents,
    pub study: Cents,
    pub planned: Payoff,
    pub minimum: Payoff,
    /// The first day of the month that `cards` is about.
    pub month: NaiveDate,
    pub cards: Vec<CardMonth>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Payoff {
    pub curve: Vec<(NaiveDate, Cents)>,
    /// `None` if it is never paid off.
    pub free: Option<NaiveDate>,
    pub months: usize,
    pub interest: Cents,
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

/// A month's amount as that of one payday, of which a year has 26.
fn a_payday(monthly: Cents) -> Cents {
    (monthly * 12 + 25).div_euclid(26)
}

fn share(rest: Cents, among: usize) -> Cents {
    let among = among.max(1) as i64;
    (rest.max(0) + among - 1) / among
}

/// One on a weekend is paid on the Friday before.
fn workday(day: NaiveDate) -> NaiveDate {
    match day.weekday() {
        Weekday::Sat => day - Days::new(1),
        Weekday::Sun => day - Days::new(2),
        _ => day,
    }
}

#[derive(Clone, Copy)]
struct Card {
    id: i64,
    owed: Cents,
    rate: i64,
    minimum: Cents,
}

/// One month of interest and payments: every minimum, and the rest of `total`
/// on the highest rate. Gives the interest and what was paid.
fn month(cards: &mut [Card], total: Cents) -> (Cents, Cents) {
    let (mut interest, mut paid) = (0, 0);
    for c in cards.iter_mut() {
        let i = (c.owed * c.rate + 60_000) / 120_000;
        c.owed += i;
        interest += i;
        let p = c.minimum.min(c.owed);
        c.owed -= p;
        paid += p;
    }
    let mut extra = (total - paid).max(0);
    let mut order: Vec<usize> = (0..cards.len()).collect();
    order.sort_by_key(|&n| std::cmp::Reverse(cards[n].rate));
    for n in order {
        let p = extra.min(cards[n].owed);
        cards[n].owed -= p;
        extra -= p;
        paid += p;
    }
    (interest, paid)
}

fn owed(cards: &[Card]) -> Cents {
    cards.iter().map(|c| c.owed).sum()
}

fn months_from(today: NaiveDate) -> impl Iterator<Item = NaiveDate> {
    let first = in_month(today, 1);
    (0..).map(move |n| first + Months::new(n))
}

fn payoff(mut cards: Vec<Card>, today: NaiveDate, total: impl Fn(NaiveDate) -> Cents) -> Payoff {
    let mut p = Payoff {
        curve: vec![(today, owed(&cards))],
        ..Payoff::default()
    };
    for (n, first) in months_from(today).take(NEVER).enumerate() {
        let before = owed(&cards);
        if before == 0 {
            break;
        }
        let end = first + Months::new(1);
        let most = total(first);
        let (interest, paid) = month(&mut cards, most);
        p.interest += interest;
        p.months = n + 1;
        p.curve.push((end, owed(&cards)));
        if owed(&cards) == 0 {
            p.free = Some(end);
            // How much of the last month's payment was needed.
            let could = most.max(cards.iter().map(|c| c.minimum).sum()).max(1);
            p.exact = n as f64 + (paid as f64 / could as f64).min(1.0);
        }
    }
    if p.free.is_none() && p.months > 0 {
        p.curve.truncate(61);
    }
    p
}

const BILL: &str = "Bill due";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Say {
    Bill,
    Trial,
    Purchase,
}

struct Due {
    what: String,
    name: String,
    day: NaiveDate,
    cents: Cents,
    paid: bool,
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
            basics: all(db)?.into_iter().next().unwrap_or(Basics {
                id: 1,
                payday: None,
                emergency: 0,
                emergency_goal: 0,
                work: None,
                study: None,
            }),
        })
    }

    fn balance(&self, a: &Account) -> Cents {
        balance_of(a, &self.accounts, &self.entries)
    }

    fn total(&self, kind: Kind) -> Cents {
        let of = self.accounts.iter().filter(|a| a.kind == kind);
        of.map(|a| self.balance(a)).sum()
    }

    fn cards(&self) -> Vec<Card> {
        let cards = self.accounts.iter().filter(|a| a.kind == Kind::Card);
        cards
            .map(|a| Card {
                id: a.id,
                owed: (-self.balance(a)).max(0),
                rate: a.rate,
                minimum: a.minimum,
            })
            .collect()
    }

    /// Paydays after one day, up to and with another.
    fn paydays(&self, after: NaiveDate, to: NaiveDate) -> Vec<NaiveDate> {
        let one = self.basics.payday.unwrap_or_else(|| {
            let first = Term::at(noon(after)).first();
            // The first Friday of the term.
            first + Days::new((11 - u64::from(first.weekday().num_days_from_monday())) % 7)
        });
        // Up to two days are lost to a weekend, so one more is looked at.
        // None come before the one that was typed.
        let start = one + chrono::TimeDelta::days((after - one).num_days().div_euclid(14).max(0) * 14);
        (0..)
            .map(|n| workday(start + Days::new(14 * n)))
            .take_while(|d| *d <= to)
            .filter(|d| *d > after)
            .collect()
    }

    fn next_payday(&self, today: NaiveDate) -> NaiveDate {
        let typed = self.basics.payday.unwrap_or(today);
        self.paydays(today, today.max(typed) + Days::new(20))[0]
    }

    /// Bills and card payments that are due in some days, paid or not.
    fn dues(&self, from: NaiveDate, to: NaiveDate) -> Vec<Due> {
        let mut all = vec![];
        let typed_on = chequing(&self.accounts).map(|a| a.on);
        let ticked = |what: &str, day| {
            self.entries
                .iter()
                .any(|e| e.pays.as_ref().is_some_and(|p| p.0 == what && p.1 == day))
        };
        for bill in &self.bills {
            let r = bill.read();
            let what = format!("bill {}", bill.id);
            for day in bill.days(from.max(bill.typed), to) {
                // A balance typed later has it already.
                let settled = typed_on.is_some_and(|on| day < on);
                let seen = || {
                    self.entries.iter().any(|e| {
                        e.bank && spent(e) && called(&key(&e.name), &r.title) && (e.day - day).num_days().abs() <= 5
                    })
                };
                all.push(Due {
                    paid: settled || ticked(&what, day) || seen(),
                    what: what.clone(),
                    name: r.title.clone(),
                    day,
                    cents: r.cents.unwrap_or_default(),
                });
            }
        }
        for a in self.accounts.iter().filter(|a| a.kind == Kind::Card && a.minimum > 0) {
            let now = (-self.balance(a)).max(0);
            let what = format!("card {}", a.id);
            let days = months_from(from).map(|m| in_month(m, a.due));
            for day in days.take_while(|d| *d <= to).filter(|d| *d >= from) {
                let since = |e: &&Entry| {
                    e.account == Some(a.id) && e.cents > 0 && e.day <= day && (day - e.day).num_days() < 25
                };
                let sent: Cents = self.entries.iter().filter(since).map(|e| e.cents).sum();
                let paid = day < a.on || ticked(&what, day) || sent >= a.minimum;
                if now == 0 && !paid {
                    continue;
                }
                all.push(Due {
                    paid,
                    what: what.clone(),
                    name: a.name.clone(),
                    day,
                    cents: a.minimum.min(now),
                });
            }
        }
        all.sort_by_key(|d| d.day);
        all
    }

    fn unpaid(&self, today: NaiveDate, to: NaiveDate) -> Vec<Due> {
        let mut dues = self.dues(today - Days::new(LATE as u64), to);
        dues.retain(|d| !d.paid);
        dues
    }

    /// Each term from this one on, and whether it was planned. Others are
    /// guessed: work after study, and what the last such term cost.
    fn plans(&self, today: NaiveDate, count: usize) -> Vec<(Term, TermPlan, bool)> {
        let mut term = Term::at(noon(today));
        let mut all: Vec<(Term, TermPlan, bool)> = vec![];
        for _ in 0..count {
            let id: i64 = term.code().parse().expect("a number");
            let plan = match self.terms.iter().find(|p| p.id == id) {
                Some(p) => (p.clone(), true),
                None => {
                    let doing = match all.last().map(|(_, p, _)| p.doing) {
                        Some(Doing::Study) => Doing::Work,
                        _ => Doing::Study,
                    };
                    let mut new = unplanned(term, doing);
                    let before = |p: &&TermPlan| p.doing == doing && p.id < id;
                    if let Some(like) = self.terms.iter().filter(before).max_by_key(|p| p.id) {
                        (new.tuition, new.rent, new.rent_mine) = (like.tuition, like.rent, like.rent_mine);
                        (new.osap, new.pay) = (like.osap, like.pay);
                    }
                    (new, false)
                }
            };
            all.push((term, plan.0, plan.1));
            term = Term::at(noon(term.last() + Days::new(1)));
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

    /// What a month costs, without cards.
    fn living(&self, plan: &TermPlan) -> Cents {
        let rent = if plan.rent_mine { plan.rent } else { 0 };
        self.monthly_bills() + self.budget() + rent
    }

    fn savings(&self) -> (Cents, Cents) {
        let kept = self.basics.emergency + self.goals.iter().map(|g| g.saved).sum::<Cents>();
        let there = self.total(Kind::Savings);
        ((there - kept).max(0), (kept - there.max(0)).max(0))
    }

    pub fn view(&self, today: NaiveDate) -> View {
        let payday = self.next_payday(today);
        let cards = self.cards();
        let minimums: Cents = cards.iter().map(|c| c.minimum.min(c.owed)).sum();
        let (savings, aside) = self.savings();
        let plans = self.plans(today, TERMS);
        let (this, plan) = (plans[0].0, &plans[0].1);
        let next_study = self.needed(&plans, savings, minimums, today);

        let work = self.basics.work.unwrap_or_else(|| {
            let of = plans.iter().position(|p| p.1.doing == Doing::Work);
            let spare = of.map_or(0, |n| {
                let left = self.run(&plans, n, minimums).map_or(0, |(run, need)| {
                    let have = if n == 0 { savings } else { 0 };
                    share(
                        need - have,
                        months_between(today.max(plans[n].0.first()), plans[run].0.first()),
                    )
                });
                income(&plans[n].1) - self.living(&plans[n].1) - minimums - left
            });
            minimums + spare.max(0)
        });
        let work = work.max(minimums);
        let study = self.basics.study.unwrap_or(minimums).max(minimums);
        let (terms, curve) = self.ahead(&plans, cards.clone(), savings, (work, study), today);

        let goals: Vec<GoalView> = self
            .goals
            .iter()
            .map(|g| {
                let r = g.read();
                let each = r
                    .cents
                    .zip(r.by)
                    .map(|(cents, by)| share(cents - g.saved, self.paydays(today, by).len()));
                GoalView {
                    id: g.id,
                    text: g.text.clone(),
                    title: r.title,
                    cents: r.cents,
                    by: r.by,
                    saved: g.saved,
                    each,
                }
            })
            .collect();
        let goal_share: Cents = goals.iter().filter_map(|g| g.each).sum();
        let each = self.each(
            plan,
            savings,
            minimums,
            next_study.as_ref(),
            work,
            owed(&cards) > 0,
            goal_share,
        );

        let unpaid = self.unpaid(today, payday - Days::new(1));
        let chequing = self.total(Kind::Chequing);
        let due: Cents = unpaid.iter().map(|d| d.cents).sum();
        let mut coming: Vec<Coming> = unpaid
            .iter()
            .map(|d| Coming {
                what: Some(d.what.clone()),
                name: d.name.clone(),
                day: d.day,
                cents: -d.cents,
                late: d.day < today,
            })
            .collect();
        for (name, cents) in [("Pay", each.pay), ("From savings", each.from_savings)] {
            if cents > 0 {
                coming.push(Coming {
                    what: None,
                    name: name.into(),
                    day: payday,
                    cents,
                    late: false,
                });
            }
        }
        let mut forecast = vec![];
        for day in today.iter_days().take_while(|d| *d <= payday) {
            let by_then = coming.iter().filter(|c| c.day <= day);
            forecast.push((day, chequing + by_then.map(|c| c.cents).sum::<Cents>()));
        }

        let mut entries = self.entries.clone();
        entries.sort_by_key(|e| std::cmp::Reverse(e.day));
        let uncategorized = entries.iter().filter(|e| e.category.is_none() && e.cents < 0).count();
        // Those that need a category are never left out.
        let mut shown = 0;
        entries.retain(|e| {
            shown += 1;
            shown <= 40 || (e.category.is_none() && e.cents < 0)
        });
        let next_term = &plans[1];
        let soon = (next_term.0.first() - today).num_days() <= 14;
        let new_term = if !plans[0].2 {
            Some(this.code())
        } else {
            (soon && !next_term.2).then(|| next_term.0.code())
        };
        let names = self.lines.iter().map(|l| l.name.clone());

        View {
            accounts: self.accounts.iter().map(|a| self.held(a)).collect(),
            payday,
            payday_known: self.basics.payday.is_some(),
            chequing,
            due,
            aside,
            left: chequing - due - aside,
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
            minimums,
            lines: self.lines.iter().map(|l| self.line(l, today)).collect(),
            savings,
            terms,
            curve,
            goals_fit: goal_share == 0 || each.left >= 0,
            each,
            next_study,
            goals,
            basics: self.basics.clone(),
            debt: self.debt(&cards, today, work, study),
            waits: self.waits.clone(),
            new_term,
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
        }
    }

    fn line(&self, l: &Line, today: NaiveDate) -> LineView {
        let here = |e: &&Entry| {
            spent(e)
                && e.category.as_deref() == Some(&l.name)
                && in_month(e.day, 1) == in_month(today, 1)
                && e.day <= today
        };
        LineView {
            id: l.id,
            name: l.name.clone(),
            monthly: l.monthly,
            spent: -self.entries.iter().filter(here).map(|e| e.cents).sum::<Cents>(),
        }
    }

    /// The last 30 days, next to up to 90 before that.
    fn spending(&self, today: NaiveDate) -> Vec<Spending> {
        let mut now: BTreeMap<Option<String>, Cents> = BTreeMap::new();
        let mut before: BTreeMap<Option<String>, Cents> = BTreeMap::new();
        let mut oldest = 0;
        for e in self.entries.iter().filter(|e| spent(e)) {
            let ago = (today - e.day).num_days();
            let into = match ago {
                0..30 => &mut now,
                30..120 => {
                    oldest = oldest.max(ago - 29);
                    &mut before
                }
                _ => continue,
            };
            *into.entry(e.category.clone()).or_default() -= e.cents;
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

    /// The next study terms in a row after one term: the first of them, and
    /// what they cost together.
    fn run(&self, plans: &[(Term, TermPlan, bool)], after: usize, minimums: Cents) -> Option<(usize, Cents)> {
        let first = (after + 1..plans.len()).find(|&n| plans[n].1.doing == Doing::Study)?;
        let run = plans[first..].iter().take_while(|p| p.1.doing == Doing::Study);
        let cost = run.map(|p| to_pay(&p.1) + 4 * (self.living(&p.1) + minimums)).sum();
        Some((first, cost))
    }

    fn needed(
        &self,
        plans: &[(Term, TermPlan, bool)],
        savings: Cents,
        minimums: Cents,
        today: NaiveDate,
    ) -> Option<Needed> {
        let (first, total) = self.run(plans, 0, minimums)?;
        let run: Vec<_> = plans[first..]
            .iter()
            .take_while(|p| p.1.doing == Doing::Study)
            .collect();
        let months = 4 * run.len() as i64;
        // This term comes first if it lives from savings too.
        let mut saved = savings;
        if plans[0].1.doing != Doing::Work {
            let rest = months_between(today, plans[0].0.last() + Days::new(1)) as i64;
            saved -= rest * (self.living(&plans[0].1) + minimums) + to_pay(&plans[0].1);
        }
        let saved = saved.clamp(0, total);
        let start = run[0].0.first();
        let paydays = self.paydays(today, start - Days::new(1));
        let mut parts = vec![("Tuition".to_owned(), run.iter().map(|p| to_pay(&p.1)).sum())];
        parts.push(("Card payments".into(), months * minimums));
        parts.push((BILLS.into(), months * self.monthly_bills()));
        let rent = |p: &&(Term, TermPlan, bool)| if p.1.rent_mine { 4 * p.1.rent } else { 0 };
        parts.push(("Rent".into(), run.iter().copied().map(|p| rent(&p)).sum()));
        parts.extend(self.lines.iter().map(|l| (l.name.clone(), months * l.monthly)));
        let mut rest = saved;
        let names: Vec<String> = run.iter().map(|p| p.0.name()).collect();
        Some(Needed {
            name: names.join(" and "),
            by: paydays.last().copied().unwrap_or(start),
            total,
            saved,
            each: share(total - saved, paydays.len()),
            parts: parts
                .into_iter()
                .filter(|(_, cents)| *cents > 0)
                .map(|(name, cents)| {
                    let have = rest.min(cents);
                    rest -= have;
                    (name, have, cents)
                })
                .collect(),
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn each(
        &self,
        plan: &TermPlan,
        savings: Cents,
        minimums: Cents,
        next: Option<&Needed>,
        work: Cents,
        debt: bool,
        goals: Cents,
    ) -> Payday {
        let rent = if plan.rent_mine { plan.rent } else { 0 };
        let bills = a_payday(self.monthly_bills() + minimums + rent);
        let budget = a_payday(self.budget());
        if plan.doing != Doing::Work {
            let from_savings = (bills + budget).min(savings);
            return Payday {
                from_savings,
                bills,
                goals,
                left: from_savings - bills - goals,
                ..Payday::default()
            };
        }
        let pay = if plan.pay_sure { plan.pay } else { 0 };
        // In the order of the design: bills, budget, next term, cards, emergency.
        let mut rest = (pay - bills - budget).max(0);
        let mut take = |most: Cents| {
            let taken = rest.min(most.max(0));
            rest -= taken;
            taken
        };
        let next_term = take(next.map_or(0, |n| n.each));
        let cards = if debt { take(a_payday(work - minimums)) } else { 0 };
        let emergency = if debt {
            0
        } else {
            take(self.basics.emergency_goal - self.basics.emergency)
        };
        Payday {
            pay,
            bills,
            next_term,
            cards,
            emergency,
            goals,
            left: pay - bills - next_term - cards - emergency - goals,
            ..Payday::default()
        }
    }

    /// Month by month to the end of the last term.
    fn ahead(
        &self,
        plans: &[(Term, TermPlan, bool)],
        mut cards: Vec<Card>,
        mut savings: Cents,
        (work, study): (Cents, Cents),
        today: NaiveDate,
    ) -> (Vec<TermView>, Vec<Point>) {
        let mut curve = vec![Point {
            day: today,
            savings,
            debt: owed(&cards),
        }];
        let mut views: Vec<TermView> = vec![];
        for (n, (term, plan, planned)) in plans.iter().enumerate() {
            let mut short = 0;
            let mut take = |savings: &mut Cents, cents: Cents| {
                *savings += cents;
                if *savings < 0 {
                    short -= *savings;
                    *savings = 0;
                }
            };
            take(&mut savings, -to_pay(plan));
            if n > 0 {
                curve.push(Point {
                    day: term.first(),
                    savings,
                    debt: owed(&cards),
                });
            }
            for first in months_from(term.first()).take(4) {
                let end = first + Months::new(1);
                if end <= today {
                    continue;
                }
                let (days, left) = ((end - first).num_days(), (end - first.max(today)).num_days());
                let total = if plan.doing == Doing::Work { work } else { study };
                let (_, paid) = month(&mut cards, total);
                let living = (income(plan) - self.living(plan)) * left / days;
                take(&mut savings, living - paid);
                curve.push(Point {
                    day: end - Days::new(1),
                    savings,
                    debt: owed(&cards),
                });
            }
            views.push(TermView {
                code: term.code(),
                name: term.name(),
                plan: plan.clone(),
                planned: *planned,
                savings,
                debt: owed(&cards),
                short,
                ahead: None,
            });
        }
        let mut next = None;
        for v in views.iter_mut().rev() {
            // A guess counts no job, so it would always be short.
            if v.planned && v.short > 0 {
                next = Some((v.name.clone(), v.short));
            }
            v.ahead = next.clone();
        }
        (views, curve)
    }

    /// What is paid in a month, going by its term.
    fn total_in(&self, today: NaiveDate, work: Cents, study: Cents) -> impl Fn(NaiveDate) -> Cents {
        // Terms far ahead go on like those before.
        let plans = self.plans(today, NEVER / 4 + 2);
        move |month| {
            let n = plans.iter().position(|p| p.0.contains(month));
            match n.map(|n| plans[n].1.doing) {
                Some(Doing::Work) => work,
                _ => study,
            }
        }
    }

    fn debt(&self, cards: &[Card], today: NaiveDate, work: Cents, study: Cents) -> Debt {
        let month = in_month(today, 1) - Months::new(1);
        let first = cards.iter().filter(|c| c.owed > 0).max_by_key(|c| c.rate).map(|c| c.id);
        let of = |c: &Card| {
            let here: Vec<&Entry> = self
                .entries
                .iter()
                .filter(|e| e.account == Some(c.id) && in_month(e.day, 1) == month)
                .collect();
            let interest = |e: &&&Entry| e.category.as_deref() == Some(INTEREST);
            let sum = |of: &dyn Fn(&&&Entry) -> bool| here.iter().filter(of).map(|e| e.cents).sum::<Cents>();
            CardMonth {
                id: c.id,
                first: first == Some(c.id),
                spent: -sum(&|e| !interest(e) && e.category.as_deref() != Some(PAYMENT)),
                interest: -sum(&interest),
                paid: sum(&|e| e.category.as_deref() == Some(PAYMENT)),
                known: !here.is_empty(),
            }
        };
        let owes = self.accounts.iter().filter(|a| a.kind == Kind::Card);
        Debt {
            now: owed(cards),
            most: owes.map(|a| a.most.max(-self.balance(a))).sum(),
            work,
            study,
            planned: payoff(cards.to_vec(), today, self.total_in(today, work, study)),
            minimum: payoff(cards.to_vec(), today, |_| 0),
            month,
            cards: cards.iter().map(of).collect(),
        }
    }

    /// How many days sooner the cards are paid off with some more now. `None`
    /// if there is no debt, or no end to it.
    pub fn sooner(&self, today: NaiveDate, cents: Cents) -> Option<i64> {
        let v = self.view(today);
        v.debt.planned.free?;
        let mut cards = self.cards();
        let mut rest = cents.max(0);
        cards.sort_by_key(|c| std::cmp::Reverse(c.rate));
        for c in &mut cards {
            let p = rest.min(c.owed);
            c.owed -= p;
            rest -= p;
        }
        let then = payoff(cards, today, self.total_in(today, v.debt.work, v.debt.study));
        (v.debt.now > 0).then(|| ((v.debt.planned.exact - then.exact) * 30.4).round().max(0.0) as i64)
    }

    /// What the calendar shows, and whether it is done: neither names nor
    /// amounts, since it isn't locked.
    pub fn on_calendar(&self, from: NaiveDate, to: NaiveDate) -> Vec<(NaiveDate, &'static str, bool)> {
        let mut all: Vec<_> = self.dues(from, to).into_iter().map(|d| (d.day, BILL, d.paid)).collect();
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
        all
    }

    /// What there are alerts about, from today on.
    pub fn to_say(&self, today: NaiveDate) -> Vec<(NaiveDate, Say)> {
        let dues = self.dues(today, today + Days::new(31)).into_iter().filter(|d| !d.paid);
        let mut all: Vec<_> = dues.map(|d| (d.day, Say::Bill)).collect();
        let ends = self.trials(today).into_iter().filter(|t| t.cancel);
        all.extend(ends.map(|t| (t.ends, Say::Trial)));
        all.extend(self.waits.iter().map(|w| (w.until, Say::Purchase)));
        all.sort();
        all.dedup();
        all
    }
}

fn noon(day: NaiveDate) -> DateTime<Utc> {
    day.and_hms_opt(17, 0, 0).expect("a time").and_utc()
}

/// What is left of tuition. A grant or loan counts once it is sure.
fn to_pay(plan: &TermPlan) -> Cents {
    if plan.tuition_paid || plan.doing != Doing::Study {
        return 0;
    }
    (plan.tuition - if plan.osap_sure { plan.osap } else { 0 }).max(0)
}

/// Pay in a month, once it is sure.
fn income(plan: &TermPlan) -> Cents {
    if plan.doing == Doing::Work && plan.pay_sure {
        plan.pay * 26 / 12
    } else {
        0
    }
}

/// Whole months, at least one, with the one that has begun.
fn months_between(from: NaiveDate, to: NaiveDate) -> usize {
    let n = (to.year() - from.year()) * 12 + to.month() as i32 - from.month() as i32;
    n.max(1) as usize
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
