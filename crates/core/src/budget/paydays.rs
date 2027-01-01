//! When the paydays are, what falls due between them, and what there is still
//! to do about the last one.

use std::collections::BTreeSet;

use super::ahead::{Ahead, Cards, Open, Purse, Slot, Tuition, Way, ALL};
use super::*;

/// For so many days it is looked up what was paid already.
const LOOKED_UP: u64 = 45;

pub(super) fn following(term: Term) -> Term {
    Term::at(noon(term.last() + Days::new(1)))
}
pub(super) fn before(term: Term) -> Term {
    Term::at(noon(term.first() - Days::new(1)))
}

/// Not to the cent, but it was that.
fn as_planned(done: Cents, planned: Cents) -> bool {
    planned == 0 || (done.signum() == planned.signum() && done.abs() * 10 >= planned.abs() * 9)
}

// ---- What falls due ----

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Pays {
    Bill,
    Rent,
    Card(i64),
}

#[derive(Debug, Clone)]
pub(super) struct Due {
    pub what: String,
    pub name: String,
    pub day: NaiveDate,
    pub cents: Cents,
    pub paid: bool,
    /// Nobody said so, but a bill takes itself.
    pub taken: bool,
    pub pays: Pays,
}

impl Due {
    /// Nothing more is due on a card that is paid off.
    pub fn costs(&self, cards: &Cards) -> Cents {
        match self.pays {
            Pays::Card(id) => self.cents.min(cards.least(id)),
            _ => self.cents,
        }
    }
}

/// What was paid on a card: how much of the minimum of which day, and what went
/// beyond the minimums.
#[derive(Default)]
struct PaidOn {
    least: BTreeMap<NaiveDate, Cents>,
    extra: Vec<(NaiveDate, Cents)>,
}

impl PaidOn {
    fn extra_since(&self, day: NaiveDate) -> Cents {
        self.extra.iter().filter(|x| x.0 >= day).map(|x| x.1).sum()
    }
}

impl Books {
    fn ticked(&self, what: &str, day: NaiveDate) -> bool {
        let is = |p: &(String, NaiveDate)| p.0 == what && p.1 == day;
        self.entries.iter().any(|e| e.pays.as_ref().is_some_and(is))
    }

    /// Bills, rent and the least for each card, whether paid or not.
    fn schedule(&self, from: NaiveDate, to: NaiveDate, rents: impl Iterator<Item = (Term, Cents)>) -> Vec<Due> {
        let mut all = vec![];
        for bill in self.bills.iter().filter(|b| b.trial != Some(Trial::Cancel)) {
            let r = bill.read();
            for day in bill.days(from.max(bill.typed), to) {
                all.push(Due {
                    what: format!("bill {}", bill.id),
                    name: r.title.clone(),
                    day,
                    cents: r.cents.unwrap_or_default(),
                    paid: false,
                    taken: false,
                    pays: Pays::Bill,
                });
            }
        }
        for (term, cents) in rents.filter(|r| r.1 > 0) {
            for day in months_from(term.first()).take(4) {
                all.push(Due {
                    what: RENT.into(),
                    name: "Rent".into(),
                    day,
                    cents,
                    paid: false,
                    taken: false,
                    pays: Pays::Rent,
                });
            }
        }
        for a in self.accounts.iter().filter(|a| a.kind == Kind::Card && a.minimum > 0) {
            for day in months_from(from).map(|m| in_month(m, a.due)).take_while(|d| *d <= to) {
                all.push(Due {
                    what: format!("card {}", a.id),
                    name: a.name.clone(),
                    day,
                    cents: a.minimum,
                    paid: false,
                    taken: false,
                    pays: Pays::Card(a.id),
                });
            }
        }
        all.retain(|d| d.day >= from && d.day <= to);
        all.sort_by_key(|d| d.day);
        all
    }

    /// The same, and whether each is paid.
    pub(super) fn dues(&self, from: NaiveDate, to: NaiveDate) -> Vec<Due> {
        let of = |p: &TermPlan| Some((Term::from_code(&p.id.to_string())?, rent(p)));
        let mut all = self.schedule(from, to, self.terms.iter().filter_map(of));
        let account = chequing(&self.accounts);
        for d in &mut all {
            // Nobody knows what was done before the first balance was typed.
            let known = d.pays == Pays::Bill || account.is_none_or(|a| d.day >= a.first().on);
            d.paid = self.ticked(&d.what, d.day) || !known;
        }
        for a in self.accounts.iter().filter(|a| a.kind == Kind::Card) {
            let (sent, owed) = (self.paid_on(a), (-self.balance(a)).max(0));
            for d in all.iter_mut().filter(|d| d.pays == Pays::Card(a.id)) {
                let there = sent.least.get(&d.day).copied().unwrap_or_default();
                d.paid = self.ticked(&d.what, d.day) || d.day < a.first().on || as_planned(there, d.cents);
                d.cents = (d.cents - there).min(owed);
            }
        }
        self.look_up(&mut all, from, to);
        // A balance that was typed later doesn't have a bill any more. Anything
        // else has to be done by somebody.
        for d in all.iter_mut().filter(|d| !d.paid && d.pays == Pays::Bill) {
            d.taken = account.is_some_and(|a| d.day < a.on);
            d.paid = d.taken;
        }
        all.retain(|d| d.paid || d.cents > 0 || d.pays == Pays::Bill);
        all
    }

    /// Bills that weren't ticked, but are there: first by their name, then by
    /// their amount. Each payment is one bill.
    fn look_up(&self, all: &mut [Due], from: NaiveDate, to: NaiveDate) {
        let near = |e: &&Entry| e.day + Days::new(NEAR as u64) >= from && e.day <= to + Days::new(NEAR as u64);
        let rows = self
            .entries
            .iter()
            .filter(near)
            .filter(|e| spent(e) && e.pays.is_none());
        let rows: Vec<(&Entry, String)> = rows.map(|e| (e, key(&e.name))).collect();
        let mut used = BTreeSet::new();
        for by_name in [true, false] {
            for d in all.iter_mut().filter(|d| !d.paid && !matches!(d.pays, Pays::Card(_))) {
                let is_it = |(e, key): &&(&Entry, String)| match (by_name, d.pays) {
                    (true, Pays::Bill) => called(key, &d.name),
                    (true, _) => e.cents == -d.cents,
                    (false, _) => {
                        e.category.as_deref() == Some(BILLS) && (e.cents + d.cents).abs() * 100 <= d.cents * 15
                    }
                };
                let near = |r: &&(&Entry, String)| (r.0.day - d.day).num_days().abs() <= NEAR;
                let free = |r: &&(&Entry, String)| !used.contains(&r.0.id);
                if let Some((e, _)) = rows.iter().filter(near).filter(free).find(is_it) {
                    d.paid = true;
                    used.insert(e.id);
                }
            }
        }
    }

    pub(super) fn unpaid(&self, today: NaiveDate, to: NaiveDate) -> Vec<Due> {
        let mut dues = self.dues(today - Days::new(LATE), to);
        dues.retain(|d| !d.paid);
        dues
    }

    /// What was ticked is for its day. Anything else is for the oldest minimum
    /// that is open by then, and what is over is extra.
    fn paid_on(&self, a: &Account) -> PaidOn {
        let payment = |e: &&Entry| {
            let is = |c: &str| c == PAYMENT || c == TRANSFER;
            e.account == Some(a.id) && e.cents > 0 && e.category.as_deref().is_some_and(is)
        };
        let mut rows: Vec<&Entry> = self.entries.iter().filter(payment).collect();
        rows.sort_by_key(|e| (e.pays.is_none(), e.day));
        let least = format!("card {}", a.id);
        let mut to = PaidOn::default();
        for e in rows {
            let days: Vec<NaiveDate> = match &e.pays {
                Some((what, due)) if *what == least => vec![*due],
                Some((what, _)) if what.starts_with(EXTRA) => vec![],
                _ => {
                    let days = months_from(e.day - Months::new(1)).map(|m| in_month(m, a.due));
                    let open = |d: &NaiveDate| (*d - e.day).num_days() >= -(LATE as i64) && *d >= a.first().on;
                    days.take(4)
                        .filter(|d| (*d - e.day).num_days() <= EARLY && open(d))
                        .collect()
                }
            };
            let mut rest = e.cents;
            for day in days {
                let there = to.least.entry(day).or_default();
                let part = (a.minimum - *there).clamp(0, rest);
                *there += part;
                rest -= part;
            }
            if rest > 0 {
                to.extra.push((e.day, rest));
            }
        }
        to
    }
}

// ---- Paydays ----

/// The day that a pay came, and the day that a balance which shows it was typed
/// on, if nobody wrote it down.
#[derive(Debug, Clone, Copy)]
pub(super) struct Came {
    pub day: NaiveDate,
    pub by: Option<NaiveDate>,
}

impl Came {
    pub fn on(day: NaiveDate) -> Came {
        Came { day, by: None }
    }
}

/// The time that has begun, and each payday after it.
pub(super) struct Slots {
    pub all: Vec<Slot>,
    /// When the money of the first came, which can be before its payday.
    pub came: NaiveDate,
    /// Whether it began with a payday. If not, it began when the planner did.
    pub paid: bool,
    /// The times before that, up to a month back, and whether they had pay.
    pub before: Vec<(NaiveDate, NaiveDate, bool)>,
    /// When the last of them began, or the planner did in it.
    pub last: NaiveDate,
    /// Pay that should be there by now, and isn't. It is planned as if it came
    /// today, in one.
    pub waits: Vec<(NaiveDate, Cents)>,
    /// The balances that show a pay which nobody wrote down, and how much.
    pub shown: Vec<(NaiveDate, Cents)>,
}

impl Books {
    pub(super) fn typed(&self, term: Term) -> Option<&TermPlan> {
        self.terms.iter().find(|p| p.id.to_string() == term.code())
    }

    /// The first payday that is known of a term. None come before it.
    fn first_payday(&self, term: Term) -> Option<NaiveDate> {
        let plan = self.typed(term).filter(|p| p.doing == Doing::Work);
        let own = plan.and_then(|p| p.payday);
        own.or(self.basics.payday.filter(|d| term.contains(*d)))
    }

    /// Every two weeks, as if none were on a weekend.
    fn in_term(&self, term: Term) -> Vec<NaiveDate> {
        let (first, typed) = (self.first_payday(term), self.basics.payday);
        let one = first
            .max(typed.filter(|d| *d <= term.last()))
            .or(typed)
            .unwrap_or_else(|| {
                // The first Friday of the term.
                let day = u64::from(term.first().weekday().num_days_from_monday());
                term.first() + Days::new((11 - day) % 7)
            });
        let from = first.unwrap_or(term.first()).max(term.first());
        let weeks = -(one - from).num_days().div_euclid(14);
        let start = one + chrono::TimeDelta::days(weeks * 14);
        let days = (0..).map(|n| start + Days::new(14 * n));
        days.take_while(|d| *d <= term.last()).collect()
    }

    /// Paydays after one day, up to and with another.
    pub(super) fn paydays(&self, after: NaiveDate, to: NaiveDate) -> Vec<NaiveDate> {
        let mut all = vec![];
        let mut term = Term::at(noon(after));
        // One on a weekend can come before its term begins.
        while term.first() <= to + Days::new(2) {
            all.extend(self.in_term(term).into_iter().map(workday));
            term = following(term);
        }
        all.retain(|d| *d > after && *d <= to);
        all.dedup();
        all
    }

    pub(super) fn payday_known(&self) -> bool {
        self.basics.payday.is_some() || self.terms.iter().any(|p| p.payday.is_some())
    }

    /// The day that its pay came in.
    fn came(&self, s: &Slot) -> Option<Came> {
        let Some(a) = chequing(&self.accounts) else {
            return Some(Came::on(s.day));
        };
        let ticked = |e: &&Entry| e.pays.as_ref().is_some_and(|p| p.0 == PAY && p.1 == s.day);
        let other =
            |e: &Entry| e.pays.is_some() || e.category.as_deref().is_some_and(|c| [TRANSFER, PAYMENT].contains(&c));
        let is_it = |e: &&Entry| {
            let near = (e.day - s.day).num_days().abs() <= NEAR;
            near && e.cents * 2 >= s.sure && !other(e) && belongs(e, a, &self.accounts)
        };
        let ticked = self.entries.iter().find(ticked);
        let written = ticked.or_else(|| self.entries.iter().find(is_it));
        match written {
            Some(e) => Some(Came::on(e.day)),
            None => self.shown(s).filter(|_| self.payday_known()),
        }
    }

    pub(super) fn slots(&self, today: NaiveDate, plans: &[Planned]) -> Slots {
        let mut days: Vec<Slot> = vec![];
        let earlier = before(plans[0].term);
        let earlier = self.typed(earlier).map(|plan| (0, earlier, plan));
        let mut worked = false;
        for (n, term, plan) in earlier
            .into_iter()
            .chain(plans.iter().enumerate().map(|(n, p)| (n, p.term, &p.plan)))
        {
            let works = plan.doing == Doing::Work;
            // A new job doesn't pay in its first two weeks, unless it is known to.
            let from = if worked || self.first_payday(term).is_some() {
                term.first()
            } else {
                term.first() + Days::new(14)
            };
            for day in self.in_term(term) {
                let works = works && day >= from;
                let slot = Slot {
                    day: workday(day),
                    until: day,
                    term: n,
                    works,
                    sure: if works { income(plan) } else { 0 },
                    hoped: if works { plan.pay } else { 0 },
                    dues: vec![],
                };
                // Two on one day are one, with the pay.
                match days.last() {
                    Some(last) if last.day < slot.day => {}
                    Some(last) if last.works => continue,
                    _ => drop(days.pop()),
                }
                days.push(slot);
            }
            worked = works;
        }

        let there = |s: &Slot| {
            let old = (today - s.day).num_days() > LATE as i64;
            s.sure == 0 || old || !self.payday_known() || self.came(s).is_some()
        };
        let mut begun = days.partition_point(|s| s.day <= today);
        let early = |s: &Slot| s.sure > 0 && (s.day - today).num_days() <= NEAR && self.came(s).is_some();
        begun += usize::from(days.get(begun).is_some_and(early));
        let mut all = days.split_off(begun);
        let last = days.iter().rposition(there);
        let waits = days.split_off(last.map_or(0, |n| n + 1));
        if let Some(last) = waits.last() {
            let sum = |of: fn(&Slot) -> Cents| waits.iter().map(of).sum();
            all.insert(
                0,
                Slot {
                    day: today,
                    sure: sum(|s| s.sure),
                    hoped: sum(|s| s.hoped),
                    ..last.clone()
                },
            );
        }

        let since = chequing(&self.accounts).map_or(today, |a| a.first().on);
        let first = match (days.last(), all.first()) {
            (Some(last), _) => last.clone(),
            // As the next one is, but without its pay.
            (None, Some(next)) => Slot {
                day: since.min(today),
                term: 0,
                ..next.clone()
            },
            (None, None) => unreachable!("there is always a next one"),
        };
        let shown = days.iter().filter(|s| s.sure > 0);
        let shown = shown.filter_map(|s| Some((self.came(s)?.by?, s.sure))).collect();
        let month = first.day - Days::new(LATE);
        let ago = days.windows(2).filter(|w| w[0].day >= month.max(since));
        let before = ago.map(|w| (w[0].day, w[1].day, w[0].sure > 0)).collect();
        let last = days.iter().rev().nth(1).map_or(since, |s| s.day.max(since));
        all.insert(0, first);
        for n in 1..all.len() {
            all[n - 1].until = all[n].day;
        }
        let end = all.last_mut().expect("the first one");
        end.until = end.day + Days::new(14);

        let near = today + Days::new(LOOKED_UP);
        let mut dues = self.unpaid(today, near);
        let rents = plans.iter().map(|p| (p.term, rent(&p.plan)));
        dues.extend(self.schedule(near + Days::new(1), plans[plans.len() - 1].term.last(), rents));
        // Who waits for a late pay can't count on it for the bills of the next
        // days.
        let late = waits.first().is_some_and(|s| s.day < today);
        let first = match all.get(1).filter(|_| late) {
            Some(next) => next.until.min(today + Days::new(NEAR as u64 + 1)),
            None => all[0].until,
        };
        let mut n = 0;
        for due in dues {
            while n + 1 < all.len() && due.day >= if n == 0 { first } else { all[n].until } {
                n += 1;
            }
            all[n].dues.push(due);
        }
        let came = days.last().filter(|s| s.sure > 0).and_then(|s| self.came(s));
        Slots {
            came: came.map_or(all[0].day, |c| c.day.min(all[0].day)),
            all,
            paid: !days.is_empty(),
            before,
            last,
            waits: waits.into_iter().map(|s| (s.day, s.sure)).collect(),
            shown,
        }
    }
}

// ---- Now ----

/// When something was done. What a bank file has comes first on its day.
type At = (NaiveDate, Option<DateTime<Utc>>);

/// What is still to come from savings for tuition and goals, and what was saved
/// beside that, from what was paid and what was moved to savings.
fn saved_beside(paid: &[(At, Cents)], moves: &[(At, bool, Cents)]) -> (Cents, Cents) {
    let paid = paid.iter().map(|p| (p.0, None, p.1));
    let moves = moves.iter().map(|m| (m.0, Some(m.1), m.2));
    let mut all: Vec<_> = paid.chain(moves).collect();
    all.sort_by_key(|a| a.0);
    // What came from savings before it was needed is `ready`.
    let (mut open, mut ready, mut out) = (0, 0, 0);
    for (_, planned, cents) in all {
        match planned {
            None => {
                let used = ready.clamp(0, cents.max(0));
                (open, ready) = (open + cents - used, ready - used);
            }
            // What is planned has all that was open then in it.
            Some(true) => {
                let all = open.max(0);
                (open, out) = (open - all, out + all + cents);
            }
            Some(false) if cents > 0 => out += cents,
            Some(false) => {
                let used = open.clamp(0, -cents);
                (open, ready) = (open - used, ready - cents - used);
            }
        }
    }
    (open.max(0), out - ready)
}

/// What moved in some days.
#[derive(Default)]
struct Moved {
    /// Spent from chequing, without bills.
    spent: Cents,
    /// Out of chequing and into savings, which should be the same.
    out: Cents,
    into: Cents,
    /// Out of chequing for cards.
    cards: Cents,
    /// Tuition that was paid from chequing and is still to come from savings.
    fees: Cents,
    /// What was saved for and bought with a card, which is still to be paid.
    on_cards: Cents,
}

impl Moved {
    /// By either account.
    fn saved(&self) -> Cents {
        if self.out.abs() > self.into.abs() {
            self.out
        } else {
            self.into
        }
    }
}

pub(super) struct Now {
    /// When the time began that it is about.
    pub payday: NaiveDate,
    /// What is still to do about the last payday.
    pub rows: Vec<Coming>,
    /// The cards after that.
    pub cards: Cards,
    /// Bills and card minimums until the next payday.
    pub due: Cents,
    /// What else in the chequing account isn't for spending.
    pub aside: Vec<(String, Cents)>,
    pub left: Cents,
    /// How it is once everything is done.
    pub purse: Purse,
    /// What is needed from savings. Of what goes there, how much is for each
    /// goal, and for emergencies.
    pub from_savings: Cents,
    pub next_term: Cents,
    pub goals: Vec<(i64, Cents)>,
    pub emergency: Cents,
    /// Moved there for it already. `None` once all of it is done.
    pub moved: Option<Cents>,
}

/// What was put into something on a payday, or on one after it.
fn put_since(payday: NaiveDate, put: Option<(NaiveDate, Cents)>) -> Cents {
    put.filter(|p| p.0 >= payday).map_or(0, |p| p.1)
}

impl Books {
    /// From one day on, before another. `counts` says whose balance has it.
    fn moved(&self, from: NaiveDate, until: NaiveDate, counts: fn(&Entry, &Account, &[Account]) -> bool) -> Moved {
        let mut m = Moved::default();
        let saves = self.saves();
        // What was moved to savings, by either account, and when.
        let mut moves = (vec![], vec![]);
        // When tuition and goals were paid.
        let (mut paid, mut goals) = (vec![], 0);
        for a in &self.accounts {
            let here = |e: &&Entry| e.day >= from && e.day < until && counts(e, a, &self.accounts);
            for e in self.entries.iter().filter(here) {
                let at = (e.day, e.logged);
                let planned = e.pays.as_ref().is_some_and(|p| p.0 == USE || p.0 == SAVE);
                // What was saved for comes out of savings, like tuition.
                let goal = e.from_goal();
                if goal > 0 && a.kind != Kind::Savings {
                    if saves {
                        goals += goal;
                        paid.push((at, goal));
                    }
                    if a.kind == Kind::Card {
                        m.on_cards += goal;
                    }
                }
                match (a.kind, e.category.as_deref()) {
                    (Kind::Chequing, Some(TRANSFER)) => moves.0.push((at, planned, -e.cents)),
                    (Kind::Savings, Some(TRANSFER)) => moves.1.push((at, planned, e.cents)),
                    (Kind::Chequing, Some(TUITION)) if saves => {
                        paid.push((at, -e.cents));
                    }
                    (Kind::Chequing, Some(PAYMENT)) => m.cards -= e.cents,
                    // Something that was given back isn't spent.
                    (Kind::Chequing, Some(c)) if !FIXED.contains(&c) => m.spent -= e.cents + goal,
                    (Kind::Chequing, None) if e.cents < 0 => m.spent -= e.cents + goal,
                    _ => {}
                }
            }
        }
        let (open, out) = saved_beside(&paid, &moves.0);
        (m.out, m.into) = (out, saved_beside(&paid, &moves.1).1);
        // What there was too little for in savings by then was paid with this
        // pay, which is as if it had been saved before. What a goal has was kept
        // in chequing then.
        let last = paid.iter().map(|p| p.0).max();
        let after = moves
            .1
            .iter()
            .filter(|m| last.is_some_and(|l| m.0 > l))
            .map(|m| m.2.max(0));
        let there = (self.savings().0 - after.sum::<Cents>()).max(0);
        m.fees = open.min(there);
        let with_pay = (open - m.fees - goals).max(0);
        m.out += with_pay;
        m.into += with_pay;
        m
    }

    /// Bought with each card from one day on, before another.
    fn bought(&self, from: NaiveDate, until: NaiveDate) -> Vec<(i64, Cents)> {
        let not = |c: &str| [PAYMENT, TRANSFER, INTEREST, INCOME].contains(&c);
        let on = |a: &Account| {
            let rows = self.entries.iter().filter(|e| e.account == Some(a.id));
            let rows = rows.filter(|e| e.day >= from && e.day < until);
            let rows = rows.filter(|e| !e.category.as_deref().is_some_and(not));
            (a.id, -rows.map(|e| e.cents).sum::<Cents>().min(0))
        };
        let cards = self.accounts.iter().filter(|a| a.kind == Kind::Card);
        cards.map(on).collect()
    }

    /// Owed on a card when a day began.
    fn owed_at(&self, a: &Account, day: NaiveDate) -> Cents {
        let since = self.entries.iter();
        let since = since.filter(|e| e.day >= day && known(e, a, &self.accounts));
        (since.map(|e| e.cents).sum::<Cents>() - self.balance(a)).max(0)
    }

    /// For each goal, a part of what there is to spend on a payday.
    fn for_goals(&self, day: NaiveDate, spend: Cents) -> Vec<(i64, Cents)> {
        let mut rest = spend.max(0);
        let mut all = vec![];
        for g in &self.goals {
            let before = g.saved - put_since(day, g.put);
            let share = self.goal_share(g, before, day - Days::new(1));
            let part = share.unwrap_or_default().min(rest);
            rest -= part;
            all.push((g.id, part));
        }
        all.retain(|g| g.1 > 0);
        all
    }

    /// What a goal needs on each payday after a day, with some of it saved.
    /// `None` without an amount or a date.
    pub(super) fn goal_share(&self, g: &Goal, saved: Cents, after: NaiveDate) -> Option<Cents> {
        let r = g.read();
        let (cents, by) = r.cents.zip(r.by)?;
        Some(share(cents - saved, self.paydays(after, by).len()))
    }

    pub(super) fn now(&self, today: NaiveDate, slots: &Slots, tuition: &Tuition, way: Way) -> Now {
        let slot = &slots.all[0];
        let payday = slots.came.min(today);
        let since = chequing(&self.accounts).map_or(payday, |a| a.first().on.max(payday));
        let (saved, missing) = self.savings();
        let total = self.total(Kind::Chequing);
        let chosen = if slot.works { way.pace.work } else { way.pace.study }.is_some();
        // What is bought with a card has to be paid on the next payday. If
        // everything goes to the cards then, that happens by itself.
        let by_itself = slot.works && !chosen;
        let tomorrow = today + Days::new(1);
        let mut bought = self.bought(if by_itself { since } else { payday }, tomorrow);
        let end = NaiveDate::MAX;
        let mut moved = self.moved(since, end, known);
        moved.spent += self.gone(since, &slots.shown);
        let sent: Vec<(&Account, PaidOn)> = self
            .accounts
            .iter()
            .filter(|a| a.kind == Kind::Card)
            .map(|a| (a, self.paid_on(a)))
            .collect();
        let extra: Cents = sent.iter().map(|s| s.1.extra_since(since)).sum();
        // Only what the chequing account shows can be put back into it.
        let extra_out = extra.min(moved.cards.max(0));
        let before = if by_itself {
            0
        } else {
            let owed = sent.iter().map(|s| self.owed_at(s.0, payday));
            let bought = self.bought(slots.last, payday).into_iter().map(|b| b.1);
            bought.zip(owed).map(|(bought, owed)| bought.min(owed)).sum()
        };
        // What was owed before that. The minimum of a card that owed less than it
        // has paid some of what was bought since.
        // Nor is what was paid beyond all of that an extra.
        let mut old: Vec<Cents> = vec![];
        let mut by_extra: Vec<Cents> = vec![];
        let mut by_minimums = 0;
        for ((a, paid), (_, cents)) in sent.iter().zip(&mut bought) {
            let extra = paid.extra_since(since);
            let owed = (extra - self.balance(a)).max(0);
            by_minimums += (*cents - owed).max(0);
            *cents = owed.min(*cents);
            old.push(owed - *cents);
            by_extra.push((extra - (owed - *cents)).clamp(0, *cents));
            *cents -= by_extra[by_extra.len() - 1];
        }
        let by_minimums = by_minimums.min(moved.cards - extra_out).max(0);
        let for_bought: Cents = by_extra.iter().sum();
        let missed = |done: &dyn Fn(NaiveDate, NaiveDate) -> bool| {
            // If this pay came early, what was done since is for this one.
            let not = |b: &&(NaiveDate, NaiveDate, bool)| b.2 && !done(b.0, b.1.min(payday));
            slots.before.iter().filter(not).count() as i64
        };
        let missed = (
            missed(&|from, to| self.moved(from, to, belongs).saved() > 0),
            missed(&|from, to| sent.iter().any(|s| s.1.extra.iter().any(|x| x.0 >= from && x.0 < to))),
        );

        // What goals and the emergency fund got of it already.
        let to_goals: Cents = self.goals.iter().map(|g| put_since(slot.day, g.put)).sum();
        let to_fund = put_since(slot.day, self.basics.put);

        // How it was before anything of the plan was done. Goals come out of
        // what there is to spend, so without that they are still missing.
        let at = |open: Open| {
            // What is bought since then is for the next payday.
            let mut cards = self.cards();
            for (card, owed) in cards.0.iter_mut().zip(&old) {
                card.owed = *owed;
            }
            Purse {
                chequing: total - missing + moved.spent + moved.fees - moved.on_cards
                    + by_minimums
                    + if open.save { moved.out } else { to_goals }
                    + if open.extra {
                        extra_out
                    } else {
                        for_bought.min(extra_out)
                    },
                saved: saved - moved.fees - if open.save { moved.into - to_goals - to_fund } else { 0 },
                emergency: self.basics.emergency - if open.save { to_fund } else { 0 },
                cards,
                paid: if open.extra { 0 } else { extra - for_bought },
                bought: before,
                missed,
            }
        };
        let mut open = Open {
            // A chosen amount is for paydays.
            extra: slots.paid || !chosen,
            ..ALL
        };
        let to = Ahead {
            slots: &slots.all,
            from: since,
            tuition,
            way,
        };
        let plan = |open: Open| {
            let from = at(open);
            let step = self.step(&from, to, open);
            let goals = if open.save && slots.paid && self.saves() {
                self.for_goals(slot.day, step.spend)
            } else {
                vec![]
            };
            (from, step, goals)
        };
        let (mut from, mut step, mut goals) = plan(open);
        let to_save = |s: &ahead::Step, goals: &[(i64, Cents)]| {
            s.next_term + s.emergency + goals.iter().map(|g| g.1).sum::<Cents>() - s.from_savings
        };

        // Which of it is done.
        let ticked = |what: &str| {
            let is = |p: &(String, NaiveDate)| p.0 == what && p.1 >= slot.day;
            self.entries.iter().any(|e| e.pays.as_ref().is_some_and(is))
        };
        let all_moved = self.moved(payday, end, belongs).saved();
        let planned = to_save(&step, &goals);
        let mut kept = 0;
        if ticked(SAVE) || ticked(USE) || as_planned(all_moved, planned) {
            if planned < 0 {
                // What this pay has for goals is still here, unless they got it.
                let share: Cents = goals.iter().map(|g| g.1).sum();
                kept = (share - to_goals).max(0);
            }
            open.save = false;
            (from, step, goals) = plan(open);
        }
        // The extra is what is left after what was really saved. More than that
        // has paid for what was bought.
        let all_extra = sent.iter().map(|s| s.1.extra_since(payday)).sum::<Cents>() - for_bought;
        let mut over = all_extra - step.extra;
        let mut parts = slot.split(&from.cards, step.extra);
        let all = parts.len();
        parts.retain(|p| !ticked(&format!("{EXTRA} {}", p.0)));
        // If only some are ticked, the others are still to be done.
        if parts.is_empty() || (parts.len() == all && as_planned(all_extra, step.extra)) {
            open.extra = false;
            let to_spend = step.spend;
            (from, step, goals) = plan(open);
            // Unless less is saved for it.
            over = over.min(to_spend - step.spend);
        }

        // What is still to do. Without a savings account, what is for the next
        // term stays where it is.
        let mut todo: Vec<(Option<String>, String, Cents)> = vec![];
        let save = to_save(&step, &goals) - moved.fees - if open.save { moved.out } else { 0 };
        match save {
            0 => {}
            _ if !self.saves() => todo.push((None, "Next term".into(), save)),
            1.. => todo.push((Some(SAVE.into()), "To savings".into(), save)),
            _ => todo.push((Some(USE.into()), "From savings".into(), save)),
        }
        if open.extra {
            let mut rest = step.extra - (extra_out - for_bought).max(0);
            for (id, cents) in slot.split(&from.cards, step.extra) {
                let mut all = sent.iter().zip(&by_extra);
                let (on, for_bought) = all.find(|s| s.0 .0.id == id).expect("a card");
                let done = on.1.extra_since(since) - for_bought;
                let cents = (cents - done).clamp(0, rest.max(0));
                rest -= cents;
                let what = format!("{EXTRA} {id}");
                if cents > 0 && !ticked(&what) {
                    todo.push((Some(what), format!("Extra on {}", on.0.name), cents));
                }
            }
        }
        let mut cards = self.cards();
        let due = slot.settle(&mut cards.clone());
        // Some of what was bought is in the minimums until then too.
        let in_due = due - slot.settle(&mut from.cards.clone());
        if open.extra {
            cards = from.cards.clone();
            cards.pay_all(&slot.split(&cards, step.extra));
            for (id, cents) in &bought {
                cards.owe(*id, *cents);
            }
        }
        let on_cards = (bought.iter().map(|b| b.1).sum::<Cents>() - in_due - over.max(0)).max(0);
        // Nothing is kept for later that isn't there.
        let there = total - due - missing - on_cards - todo.iter().map(|t| t.2).sum::<Cents>();
        let later = (step.later + kept).clamp(0, there.max(0));
        for (name, cents) in [("On cards", on_cards), ("For later", later), ("Goals", missing)] {
            if cents != 0 {
                todo.push((None, name.into(), cents));
            }
        }
        let left = there - later;
        // Nobody moves cents.
        let rows = todo
            .iter()
            .filter(|t| t.0.is_some() && t.2.abs() >= 100)
            .map(|t| Coming {
                what: t.0.clone(),
                name: t.1.clone(),
                day: slot.day,
                cents: -t.2,
                late: false,
            });
        let mut rows: Vec<Coming> = rows.collect();
        // Chequing can't pay what is due, even if nothing else is done. Savings
        // can, but it isn't counted on before it is moved.
        let (mut out, mut back) = (0, 0);
        for c in &rows {
            *if c.cents < 0 { &mut out } else { &mut back } += c.cents.abs();
        }
        if self.saves() && total + back < due {
            let most = saved.max(0) / 100 * 100 - back;
            let cents = dollars_up(-left - out).min(most);
            match rows.iter_mut().find(|c| c.cents > 0) {
                _ if cents <= 0 => {}
                Some(c) => c.cents += cents,
                None => rows.push(Coming {
                    what: Some(USE.into()),
                    name: "From savings".into(),
                    day: slot.day,
                    cents,
                    late: false,
                }),
            }
        }
        let aside = todo.into_iter().map(|t| (t.1, t.2)).collect();

        // How it goes on from here.
        let planned = cards.clone();
        let mut late = slot.clone();
        late.dues.retain(|d| d.day <= today);
        let mut chequing = left + due + on_cards + later - late.settle(&mut cards);
        if slot.works && !(by_itself && self.budget() > 0 && cards.owed() > 0) {
            // What is free beyond the budget is spent.
            chequing -= (left - self.budget_for(tomorrow.min(slot.until), slot.until)).max(0);
        }
        Now {
            payday: slot.day,
            cards: planned,
            rows,
            due,
            aside,
            left,
            purse: Purse {
                chequing,
                saved: from.saved + step.next_term - step.from_savings,
                emergency: self.basics.emergency + step.emergency,
                cards,
                paid: 0,
                bought: if by_itself { 0 } else { on_cards },
                missed: (0, 0),
            },
            from_savings: step.from_savings,
            next_term: step.next_term,
            goals,
            emergency: step.emergency,
            moved: open.save.then_some(moved.out + moved.fees),
        }
    }

    /// Money went to or from savings, by all moves but the ones that are `known`:
    /// gives what of it is for goals and for emergencies to be saved with it.
    pub fn share_new(
        mut self,
        known: &BTreeSet<i64>,
        today: NaiveDate,
        goal: impl FnMut(&Goal) -> Result<()>,
        basics: impl FnOnce(&Basics) -> Result<()>,
    ) -> Result<()> {
        let to_savings = |of: &Books| {
            let slots = of.slots(today, &of.plans(today, TERMS));
            let moved = of.moved(slots.came.min(today), NaiveDate::MAX, belongs);
            moved.saved() + moved.fees
        };
        let all = to_savings(&self);
        // How it was before.
        self.entries.retain(|e| !is_transfer(e) || known.contains(&e.id));
        match all - to_savings(&self) {
            0 => Ok(()),
            cents => self.share_out(today, cents, goal, basics),
        }
    }

    /// The same for `cents` that aren't written down yet. With none, it is as if
    /// that hadn't been done before.
    pub fn share_out(
        &self,
        today: NaiveDate,
        cents: Cents,
        mut goal: impl FnMut(&Goal) -> Result<()>,
        basics: impl FnOnce(&Basics) -> Result<()>,
    ) -> Result<()> {
        let plans = self.plans(today, TERMS);
        let (slots, tuition) = (self.slots(today, &plans), self.tuition(&plans, today, false));
        let now = self.now(today, &slots, &tuition, self.way(false));
        // The next term first. What was moved before for the same payday counts
        // with it, however it was shared out then.
        let Some(moved) = now.moved else {
            return Ok(());
        };
        let mut rest = match moved + cents {
            0 => 0,
            moved => (moved + now.from_savings - now.next_term).max(0),
        };
        let mut part = |cents: Cents| {
            let part = cents.min(rest);
            rest -= part;
            part
        };
        let emergency = part(now.emergency);
        let before = put_since(now.payday, self.basics.put);
        if emergency != before {
            basics(&Basics {
                emergency: self.basics.emergency - before + emergency,
                put: Some((now.payday, emergency)),
                ..self.basics.clone()
            })?;
        }
        for g in &self.goals {
            let mine = now.goals.iter().find(|n| n.0 == g.id);
            let cents = part(mine.map_or(0, |n| n.1));
            let before = put_since(now.payday, g.put);
            if cents != before {
                goal(&Goal {
                    saved: g.saved - before + cents,
                    put: Some((now.payday, cents)),
                    ..g.clone()
                })?;
            }
        }
        Ok(())
    }
}
