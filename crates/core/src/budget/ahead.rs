//! Day by day from tomorrow on, as it goes if everything is done as planned.
//! On each payday all money that is there gets a purpose, in this order: bills
//! and card minimums, the budget, the next term without pay, the cards, the
//! emergency fund. Every figure about later comes from here, and so does the
//! list of what to do now, so that no two can disagree.

use super::paydays::{Due, Pays};
use super::*;

/// After this many years a debt counts as never paid off.
const YEARS: usize = 50;
/// A day's interest is counted in these parts of a cent.
const PARTS: i64 = 365 * 10_000;
/// Days of a month, on average.
const MONTH: f64 = 30.4;

// ---- Cards ----

#[derive(Debug, Clone, Copy)]
pub(super) struct Card {
    pub id: i64,
    pub owed: Cents,
    pub rate: i64,
    pub minimum: Cents,
    pub due: u32,
    /// Interest that isn't charged yet.
    pub accrued: i64,
}

impl Card {
    /// Gives how much of it was needed.
    fn pay(&mut self, cents: Cents) -> Cents {
        let paid = cents.clamp(0, self.owed);
        self.owed -= paid;
        paid
    }

    fn least(&self) -> Cents {
        self.minimum.min(self.owed)
    }
}

/// All cards, while they are paid off.
#[derive(Debug, Clone, Default)]
pub(super) struct Cards(pub Vec<Card>);

impl Cards {
    pub fn owed(&self) -> Cents {
        self.0.iter().map(|c| c.owed).sum()
    }

    /// The least that has to be paid in a month.
    pub fn minimums(&self) -> Cents {
        self.0.iter().map(Card::least).sum()
    }

    pub fn least(&self, id: i64) -> Cents {
        self.0.iter().find(|c| c.id == id).map_or(0, Card::least)
    }

    /// Where extra payments go: the highest rate that something is owed at.
    pub fn first(&self) -> Option<i64> {
        let owed = self.0.iter().rev().filter(|c| c.owed > 0);
        owed.max_by_key(|c| c.rate).map(|c| c.id)
    }

    /// Gives how much of it was needed.
    pub fn pay(&mut self, id: i64, cents: Cents) -> Cents {
        self.0.iter_mut().find(|c| c.id == id).map_or(0, |c| c.pay(cents))
    }

    pub fn owe(&mut self, id: i64, cents: Cents) {
        if let Some(c) = self.0.iter_mut().find(|c| c.id == id) {
            c.owed = (c.owed + cents).max(0);
        }
    }

    /// How much of an extra payment goes where: the highest rate first.
    pub fn split(&self, cents: Cents) -> Vec<(i64, Cents)> {
        let (mut cards, mut rest, mut parts) = (self.clone(), cents, vec![]);
        while let Some(id) = cards.first().filter(|_| rest > 0) {
            let part = cards.pay(id, rest);
            rest -= part;
            parts.push((id, part));
        }
        parts
    }

    /// Gives how much was needed of it.
    pub fn extra(&mut self, cents: Cents) -> Cents {
        self.pay_all(&self.split(cents))
    }

    pub fn pay_all(&mut self, parts: &[(i64, Cents)]) -> Cents {
        parts.iter().map(|(id, cents)| self.pay(*id, *cents)).sum()
    }

    /// A day goes by. Its interest is charged at the end of the month.
    fn night(&mut self, day: NaiveDate) {
        for card in &mut self.0 {
            card.accrued += card.owed * card.rate;
            if last_of_month(day) {
                let cents = (card.accrued + PARTS / 2).div_euclid(PARTS);
                card.accrued -= cents * PARTS;
                card.owed += cents;
            }
        }
    }
}

fn last_of_month(day: NaiveDate) -> bool {
    (day + Days::new(1)).day() == 1
}

/// Watches a debt to its end.
struct Follow {
    today: NaiveDate,
    owed: Cents,
    paid: Cents,
    p: Payoff,
}

impl Follow {
    fn new(today: NaiveDate, cards: &Cards) -> Follow {
        let owed = cards.owed();
        let curve = vec![(today, owed)];
        let p = Payoff {
            curve,
            ..Payoff::default()
        };
        Follow {
            today,
            owed,
            paid: 0,
            p,
        }
    }

    /// `used` was paid. If that was the last of it, how much of a usual payment
    /// it took tells how much sooner it could have been, in so many days.
    fn paid(&mut self, day: NaiveDate, used: Cents, usual: Cents, days: f64, cards: &Cards) {
        self.paid += used;
        if used > 0 && cards.owed() == 0 && self.p.free.is_none() {
            self.p.curve.push((day, 0));
            self.p.free = Some(day);
            let spare = 1.0 - used as f64 / usual.max(used) as f64;
            self.p.exact = (day - self.today).num_days() as f64 - days * spare;
        }
    }

    fn night(&mut self, day: NaiveDate, cards: &Cards) {
        if last_of_month(day) && self.p.free.is_none() && self.owed > 0 {
            self.p.curve.push((day + Days::new(1), cards.owed()));
        }
    }

    fn end(mut self, cards: &Cards) -> Payoff {
        self.p.interest = self.paid + cards.owed() - self.owed;
        match self.p.free {
            Some(day) => self.p.months = ((day - self.today).num_days() as f64 / MONTH).ceil().max(1.0) as usize,
            None => self.p.curve.truncate(61),
        }
        self.p
    }
}

/// If only the minimums are paid. `met` are those that were paid already.
pub(super) fn least(mut cards: Cards, today: NaiveDate, met: &[(i64, NaiveDate)]) -> Payoff {
    let mut follow = Follow::new(today, &cards);
    for day in today.iter_days().skip(1).take(YEARS * 365) {
        if cards.owed() == 0 {
            break;
        }
        for c in cards.0.clone() {
            if in_month(day, c.due) == day && !met.contains(&(c.id, day)) {
                let used = cards.pay(c.id, c.minimum);
                follow.paid(day, used, c.minimum, MONTH, &cards);
            }
        }
        cards.night(day);
        follow.night(day, &cards);
    }
    follow.end(&cards)
}

// ---- From one payday to the next ----

/// The time from one payday to the next.
#[derive(Debug, Clone)]
pub(super) struct Slot {
    pub day: NaiveDate,
    /// The next payday.
    pub until: NaiveDate,
    /// The term that it begins in, by its place among the plans.
    pub term: usize,
    /// Whether a job pays then. If not, money comes from savings.
    pub works: bool,
    /// The pay, once it is sure.
    pub sure: Cents,
    /// And as it was typed.
    pub hoped: Cents,
    /// What falls due in it and isn't paid yet.
    pub dues: Vec<Due>,
}

impl Slot {
    pub fn pay(&self, way: Way) -> Cents {
        match (self.works, way.hoped) {
            (false, _) => 0,
            (true, true) => self.hoped,
            (true, false) => self.sure,
        }
    }

    pub fn costs(&self, cards: &Cards) -> Cents {
        self.dues.iter().map(|d| d.costs(cards)).sum()
    }

    /// The same, and pays the minimums.
    pub fn settle(&self, cards: &mut Cards) -> Cents {
        let pay = |d: &Due| match d.pays {
            Pays::Card(id) => cards.pay(id, d.cents),
            _ => d.cents,
        };
        self.dues.iter().map(pay).sum()
    }

    /// How much of an extra payment goes where. What the minimums pay isn't
    /// paid twice.
    pub fn split(&self, cards: &Cards, extra: Cents) -> Vec<(i64, Cents)> {
        let mut cards = cards.clone();
        self.settle(&mut cards);
        cards.split(extra)
    }
}

/// To pay on the cards each month, with the minimums. `None` is everything that
/// is left in a work term, and no more than the minimums in others.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Pace {
    pub work: Option<Cents>,
    pub study: Option<Cents>,
}

/// What a plan goes by.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Way {
    pub pace: Pace,
    /// Also counts pay and OSAP that aren't sure.
    pub hoped: bool,
}

/// What there is.
#[derive(Debug, Clone, Default)]
pub(super) struct Purse {
    pub chequing: Cents,
    /// For terms without pay, in savings accounts. Less than nothing if some of
    /// what is to be saved on this payday was needed for tuition already.
    pub saved: Cents,
    pub emergency: Cents,
    pub cards: Cards,
    /// Paid on them already beyond the minimums, which `cards` doesn't have yet.
    pub paid: Cents,
    /// Bought with a card since the last payday, so to be paid on this one.
    pub bought: Cents,
    /// Earlier paydays that nothing was saved on, and nothing paid on the cards.
    pub missed: (i64, i64),
}

/// What is still to be paid for each term, and when. Less than nothing if OSAP
/// is more than tuition.
pub(super) type Tuition = Vec<(NaiveDate, Cents)>;

/// What the money that is there on a payday is for.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct Step {
    pub from_savings: Cents,
    pub next_term: Cents,
    pub extra: Cents,
    pub emergency: Cents,
    /// Stays in chequing for what comes after the next payday.
    pub later: Cents,
    /// To spend until the next payday, with the budget.
    pub spend: Cents,
}

/// Which of it is still to be done.
#[derive(Debug, Clone, Copy)]
pub(super) struct Open {
    pub save: bool,
    pub extra: bool,
}
pub(super) const ALL: Open = Open {
    save: true,
    extra: true,
};

/// A payday, and what is known of the time from there on.
#[derive(Clone, Copy)]
pub(super) struct Ahead<'a> {
    /// The first is the one that it is about.
    pub slots: &'a [Slot],
    /// The budget counts from this day on.
    pub from: NaiveDate,
    pub tuition: &'a Tuition,
    pub way: Way,
}

/// What the time without pay costs that comes after some paydays.
#[derive(Debug, Clone, Default)]
pub(super) struct Run {
    /// The first of those paydays.
    pub paid: usize,
    /// Its first and last term, by their place among the plans.
    pub terms: (usize, usize),
    /// From here on the money has to be there.
    pub from: NaiveDate,
    pub until: NaiveDate,
    /// Tuition that has to be paid before that.
    pub early: Vec<(NaiveDate, Cents)>,
    pub tuition: Cents,
    pub cards: Cents,
    pub bills: Cents,
    pub rent: Cents,
    pub budget: Cents,
}

impl Run {
    pub fn total(&self) -> Cents {
        (self.tuition + self.cards + self.bills + self.rent + self.budget).max(0)
    }

    /// What has to be saved on each payday from here on, with so much saved.
    /// `more` are paydays to make up for, or less than none if this one is done.
    pub fn each(&self, slots: &[Slot], saved: Cents, way: Way, more: i64) -> Cents {
        let among = |by: NaiveDate| (paydays_before(slots, by, way) as i64 + more).max(1) as usize;
        let mut each = share(self.total() - saved, among(self.from));
        let mut fees = 0;
        for (day, cents) in &self.early {
            fees += cents;
            each = each.max(share(fees - saved, among(*day)));
        }
        each
    }
}

/// The paydays up to a day that can save for the next time without pay.
pub(super) fn paydays_before(slots: &[Slot], by: NaiveDate, way: Way) -> usize {
    let here = slots.iter().take_while(|s| s.works && s.day <= by);
    here.filter(|s| s.pay(way) > 0).count()
}

impl Books {
    /// The part of the monthly budget for some days, without the last one.
    pub(super) fn budget_for(&self, from: NaiveDate, until: NaiveDate) -> Cents {
        part_of(self.budget(), from, until)
    }

    /// The next time without pay after a payday. In such a time, the one after
    /// the paydays that come next.
    pub(super) fn run(&self, to: Ahead, cards: &Cards) -> Option<Run> {
        let slots = to.slots;
        let paid = slots.iter().position(|s| s.works)?;
        let first = paid + slots[paid..].iter().position(|s| !s.works)?;
        let here: Vec<&Slot> = slots[first..].iter().take_while(|s| !s.works).collect();
        let last = here.last()?;
        // A term that starts between two paydays belongs to it too.
        let terms = (slots[first - 1].term.max(slots[paid].term) + 1).min(slots[first].term);
        let study = to.way.pace.study;
        let extra = study.map_or(0, |s| a_payday(s - cards.minimums()).max(0));
        let to_pay = &to.tuition[terms..=last.term];
        let from = here[0].day;
        let mut run = Run {
            paid,
            terms: (terms, last.term),
            from,
            until: last.until,
            early: to_pay.iter().filter(|t| t.1 > 0 && t.0 < from).copied().collect(),
            tuition: to_pay.iter().map(|t| t.1).sum(),
            cards: extra * here.len() as i64,
            budget: self.budget_for(from, last.until),
            ..Run::default()
        };
        for d in here.iter().flat_map(|s| &s.dues) {
            let into = match d.pays {
                Pays::Card(_) => &mut run.cards,
                Pays::Rent => &mut run.rent,
                Pays::Bill => &mut run.bills,
            };
            *into += d.costs(cards);
        }
        Some(run)
    }

    /// `at` has the pay in it already. The minimums that are due until the next
    /// payday are paid on their days, whatever else goes to the cards.
    pub(super) fn step(&self, at: &Purse, to: Ahead, open: Open) -> Step {
        if to.slots[0].pay(to.way) == 0 {
            return self.live_on(at, to, open);
        }
        let mut cards = at.cards.clone();
        let costs = to.slots[0].settle(&mut cards);
        // A card that is paid off by it needs no minimums later, which leaves more
        // for the others. So it is planned as if all were, and then again with
        // those that aren't, until it is as it was planned.
        let mut after = Cards::default();
        loop {
            let step = self.allot(at, costs, cards.owed(), &after, to, open);
            let mut now = cards.clone();
            now.extra(step.extra + at.paid);
            if now.minimums() <= after.minimums() {
                return step;
            }
            after = now;
        }
    }

    /// `owed` can still be paid on the cards, which will be as in `cards`.
    fn allot(&self, at: &Purse, costs: Cents, owed: Cents, cards: &Cards, to: Ahead, open: Open) -> Step {
        let slot = &to.slots[0];
        let budget = self.budget_for(to.from, slot.until);
        // What would be there on the next payday if nothing else were done.
        let mut level = at.chequing - costs - budget;
        let run = self.run(to, cards);
        let each_of = |saved, more| run.as_ref().map_or(0, |r| r.each(to.slots, saved, to.way, more));
        let chosen = |w: Cents| a_payday(w - cards.minimums()).max(0);
        let each = to.way.pace.work.map_or(0, chosen);

        // How far the next paydays can't pay for what has to be, and how much
        // budget there is until then.
        let next = to.slots[1..].iter().take_while(|s| s.pay(to.way) > 0);
        let next = next.map(|s| {
            let part = self.budget_for(s.day, s.until);
            (s.pay(to.way) - s.costs(cards) - part, part)
        });
        let next: Vec<(Cents, Cents)> = next.collect();
        let (mut living, mut low) = (0, 0);
        let (mut budgets, mut until_low) = (budget, budget);
        for (over, part) in &next {
            budgets += part;
            living += over;
            if living < low {
                (low, until_low) = (living, budgets);
            }
        }

        let mut s = Step::default();
        if level < 0 && open.save {
            // Before anything is overdrawn, savings are there.
            s.from_savings = dollars_up(-level).min(at.saved.max(0));
            level += s.from_savings;
        }
        if open.save {
            // What wasn't saved on an earlier payday is saved on this one. Without
            // a savings account it stays where it is, and all of it.
            let missed = at.missed.0;
            let now = if self.saves() {
                dollars_up(each_of(at.saved, missed) * (1 + missed))
            } else {
                run.as_ref().map_or(0, |r| r.total() - at.saved)
            };
            s.next_term = now.min(level + low).max(-at.saved).max(0);
            level -= s.next_term;
        }
        // And how far they can't pay for everything that is planned.
        let share = dollars_up(each_of(at.saved + s.next_term, -1));
        let mut lowest = 0;
        next.iter().fold(0, |sum, (over, _)| {
            let sum = sum + over - share - each;
            lowest = lowest.min(sum);
            sum
        });
        let mut room = (level + lowest).max(0);
        if open.extra {
            let most = match to.way.pace.work {
                Some(_) => each * (1 + at.missed.1) + at.bought,
                // Without a budget nobody knows what is needed.
                None if self.budget() == 0 => 0,
                None => room,
            };
            s.extra = dollars(most.min(room)).min(owed);
            level -= s.extra;
            room -= s.extra;
        }
        if open.save && owed <= s.extra + at.paid {
            s.emergency = dollars((self.basics.emergency_goal - at.emergency).min(room)).max(0);
            level -= s.emergency;
        }
        let free = if level + lowest >= 0 {
            level + lowest
        } else {
            // Savings are there on the next paydays too. If not even the budget
            // can be paid with them, each day gets less of it.
            let there = (at.saved + s.next_term - s.from_savings).max(0);
            (level + low + there).min(0) * budget / until_low.max(1)
        };
        // Looking ahead alone never leaves less than nothing.
        s.spend = (budget + free).max((budget + level).min(0));
        s.later = budget + level - s.spend;
        s
    }

    /// Without pay, what there is has to last until there is pay again.
    fn live_on(&self, at: &Purse, to: Ahead, open: Open) -> Step {
        let slot = &to.slots[0];
        // That is when the next job begins. If this one's pay isn't sure, that is
        // after the time without pay that comes after it.
        let mut works = slot.works;
        let like = |s: &&Slot| {
            works &= s.works;
            s.pay(to.way) == 0 && s.works == works
        };
        let rest: Vec<&Slot> = to.slots[1..].iter().take_while(like).collect();
        let last = rest.last().map_or(slot, |s| s);
        let budget = self.budget_for(to.from, slot.until);
        let budget_later = self.budget_for(slot.until, last.until);
        let mut cards = at.cards.clone();
        let costs = slot.settle(&mut cards);
        let costs_later: Cents = rest.iter().map(|s| s.costs(&at.cards)).sum();
        let tuition = &to.tuition[slot.term..=last.term];
        let to_pay: Cents = tuition.iter().map(|t| t.1).sum();
        let times = 1 + rest.len() as i64;
        let study = to.way.pace.study;
        let wanted = study.map_or(0, |s| a_payday(s - at.cards.minimums()).max(0));

        // What was bought with a card was spent then, as with cash. The first
        // thing to go without is what cards get beyond that and the minimums, and
        // then a part of the budget, the same each day.
        let paid = (-at.saved).max(0);
        let (chequing, saved) = (at.chequing - paid, at.saved + paid);
        let there = chequing + saved - costs - costs_later - to_pay;
        let bought = if open.extra { at.bought.min(there.max(0)) } else { 0 };
        let over = there - bought - budget - budget_later;
        let wanted = wanted.min(over.max(0) / times);
        let extra = if open.extra {
            dollars(bought + wanted).min(cards.owed())
        } else {
            0
        };
        let missing = (-over).clamp(0, budget + budget_later);
        let less = |part: Cents| part - missing * part / (budget + budget_later).max(1);
        let mut spend = less(budget);

        let want = costs + spend + extra;
        // Tuition that is due by then comes out of savings first.
        let fees = tuition.iter().filter(|t| t.0 < slot.until && t.1 > 0).map(|t| t.1);
        let there = saved - fees.sum::<Cents>();
        let from_savings = if open.save {
            dollars_up((want - chequing).max(0)).min(there.max(0))
        } else {
            0
        };
        // What is over stays for later. Without a budget nobody knows what is
        // needed, so only what has to be paid is kept.
        let level = chequing + from_savings - want;
        let after = costs_later + to_pay + wanted.min(extra) * (times - 1);
        let later = match self.budget() {
            0 => (after - (saved - from_savings)).clamp(0, level.max(0)),
            _ => level.max(0),
        };
        spend += level - later;
        Step {
            from_savings,
            next_term: paid,
            extra,
            later,
            spend,
            ..Step::default()
        }
    }
}

/// What falls due from tomorrow on. What was due before that is taken as paid,
/// unless it waits for a pay that isn't there yet.
fn to_come(slots: &[Slot], today: NaiveDate) -> impl Iterator<Item = &Due> {
    let first = slots[0].dues.iter().filter(move |d| d.day > today);
    first.chain(slots[1..].iter().flat_map(|s| &s.dues))
}

/// So much a month, for some days without the last one.
pub(super) fn part_of(monthly: Cents, from: NaiveDate, until: NaiveDate) -> Cents {
    let before = |day: NaiveDate| {
        let months = i64::from(day.year()) * 12 + i64::from(day.month0());
        monthly * months + monthly * i64::from(day.day0()) / i64::from(in_month(day, 31).day())
    };
    before(until) - before(from)
}

// ---- Day by day ----

/// How a term ends.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct End {
    pub saved: Cents,
    pub debt: Cents,
    pub short: Cents,
    /// Paid on the cards beyond the minimums, and on how many paydays with pay.
    pub extra: Cents,
    pub paydays: i64,
}

pub(super) struct Walk {
    /// Of each term, as far as it goes.
    pub ends: Vec<End>,
    pub points: Vec<Point>,
    pub debt: Payoff,
    /// The next payday: which one, how much is in chequing by then, and what is
    /// done.
    pub next: Option<(usize, Cents, Step)>,
    /// What is saved when a job pays for the first time.
    pub saved: Option<Cents>,
}

impl Books {
    /// `from` is how it is once everything is done that is due by now. It goes
    /// through the first terms, and if `on`, until the debt is gone.
    pub(super) fn walk(
        &self,
        today: NaiveDate,
        plans: &[Planned],
        slots: &[Slot],
        from: &Purse,
        way: Way,
        on: bool,
    ) -> Walk {
        let mut at = from.clone();
        let mut tuition = self.tuition(plans, today, way.hoped);
        let mut follow = Follow::new(today, &at.cards);
        let mut dues = to_come(slots, today).peekable();
        let point = |day, at: &Purse| Point {
            day,
            savings: at.saved,
            debt: at.cards.owed(),
        };
        let mut walk = Walk {
            ends: vec![],
            points: vec![point(today, &at)],
            debt: Payoff::default(),
            next: None,
            saved: None,
        };
        let mut next = 1;
        for (n, p) in plans.iter().enumerate() {
            if n >= TERMS && (!on || at.cards.owed() == 0) {
                break;
            }
            let mut end = End::default();
            let days = p.term.first().max(today + Days::new(1)).iter_days();
            for day in days.take_while(|d| *d <= p.term.last()) {
                for t in tuition.iter_mut().skip(n).take(2) {
                    if t.1 != 0 && t.0 <= day {
                        // From savings first. What is over is saved.
                        let cents = std::mem::take(&mut t.1);
                        let saved = cents.min(at.saved);
                        at.saved -= saved;
                        at.chequing -= cents - saved;
                    }
                }
                if n > 0 && n < TERMS && day == p.term.first() {
                    walk.points.push(point(day, &at));
                }
                while next < slots.len() && slots[next].day <= day {
                    let before = at.chequing;
                    if slots[next].works {
                        walk.saved.get_or_insert(at.saved);
                    }
                    let to = Ahead {
                        slots: &slots[next..],
                        from: day,
                        tuition: &tuition,
                        way,
                    };
                    let step = self.payday(&mut at, to);
                    if slots[next].pay(way) > 0 || step.extra > 0 {
                        end.paydays += 1;
                        end.extra += step.extra;
                        follow.paid(day, step.extra, end.extra / end.paydays, 14.0, &at.cards);
                    }
                    walk.next.get_or_insert((next, before, step));
                    next += 1;
                }
                while let Some(due) = dues.next_if(|d| d.day <= day) {
                    at.chequing -= match due.pays {
                        Pays::Card(id) => {
                            let used = at.cards.pay(id, due.cents);
                            follow.paid(day, used, due.cents, MONTH, &at.cards);
                            used
                        }
                        _ => due.cents,
                    };
                }
                at.chequing -= self.budget_for(day, day + Days::new(1));
                at.cards.night(day);
                follow.night(day, &at.cards);
                if at.chequing < 0 {
                    // Savings are there for that, as far as they go.
                    let there = at.saved.clamp(0, -at.chequing);
                    at.saved -= there;
                    end.short -= at.chequing + there;
                    at.chequing = 0;
                }
                if n < TERMS && last_of_month(day) {
                    walk.points.push(point(day, &at));
                }
            }
            (end.saved, end.debt) = (at.saved, at.cards.owed());
            walk.ends.push(end);
        }
        walk.debt = follow.end(&at.cards);
        walk
    }

    /// A payday comes, and everything is done that is planned for it.
    fn payday(&self, at: &mut Purse, to: Ahead) -> Step {
        let slot = &to.slots[0];
        let pay = slot.pay(to.way);
        if slot.works && pay == 0 && to.way.hoped {
            // Nothing is known of that job, so it is taken to pay for what the
            // time costs, and for the cards what was chosen.
            at.chequing += slot.costs(&at.cards) + self.budget_for(to.from, slot.until);
            let chosen = to.way.pace.work.map_or(0, |w| a_payday(w - at.cards.minimums()));
            let parts = slot.split(&at.cards, chosen);
            return Step {
                extra: at.cards.pay_all(&parts),
                ..Step::default()
            };
        }
        at.chequing += pay;
        let mut s = self.step(at, to, ALL);
        let parts = slot.split(&at.cards, s.extra);
        s.extra = at.cards.pay_all(&parts);
        at.saved += s.next_term - s.from_savings;
        at.emergency += s.emergency;
        at.chequing += s.from_savings - s.next_term - s.emergency - s.extra;
        if pay > 0 {
            // What is free beyond the budget is spent.
            at.chequing -= (s.spend - self.budget_for(to.from, slot.until)).max(0);
        }
        (at.bought, at.missed) = (0, (0, 0));
        s
    }

    /// What has to be paid each month of a work term, with the minimums, to owe
    /// nothing after a day. It isn't asked whether there is that much.
    pub(super) fn needed_by(&self, today: NaiveDate, slots: &[Slot], cards: &Cards, by: NaiveDate) -> Option<Cents> {
        let left = |work: Cents| {
            let mut cards = cards.clone();
            let mut next = slots.iter().skip(1).peekable();
            let mut dues = to_come(slots, today).peekable();
            for day in today.iter_days().skip(1).take_while(|d| *d <= by) {
                while let Some(s) = next.next_if(|s| s.day <= day) {
                    if s.works {
                        cards.extra(a_payday(work - cards.minimums()));
                    }
                }
                while let Some(due) = dues.next_if(|d| d.day <= day) {
                    if let Pays::Card(id) = due.pays {
                        cards.pay(id, due.cents);
                    }
                }
                cards.night(day);
            }
            cards.owed()
        };
        let (mut low, mut high) = (0, 20 * cards.owed());
        if left(high) > 0 {
            return None;
        }
        while high - low > 100 {
            let middle = (low + high) / 2;
            if left(middle) > 0 {
                low = middle;
            } else {
                high = middle;
            }
        }
        Some(dollars_up(high).max(cards.minimums()))
    }
}
