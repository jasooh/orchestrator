//! What a balance that was typed says that nobody wrote down. Only its amount
//! says so: it could just as well be typed before something was done.

use super::ahead::Slot;
use super::paydays::{Came, Pays};
use super::*;

/// Whoever wrote nothing down for so many days doesn't say that pay is missing.
const WEEKS: i64 = 14;

/// From one balance that was typed to the next.
#[derive(Debug, Clone, Copy)]
pub struct Since {
    pub after: NaiveDate,
    pub on: NaiveDate,
    /// There was so much more than all that was written down comes to. Less than
    /// nothing if something is missing.
    pub more: Cents,
}

impl Books {
    pub(super) fn since_typed(&self, a: &Account) -> Vec<Since> {
        let all: Vec<Typed> = a.before.iter().copied().chain([a.typed()]).collect();
        let between = |w: &[Typed]| {
            let here = |e: &&Entry| belongs(e, a, &self.accounts) && w[0].is_before(e) && !w[1].is_before(e);
            let written: Cents = self.entries.iter().filter(here).map(|e| e.cents).sum();
            // Bills take themselves, and nobody has to tick them.
            let bills = match a.kind {
                Kind::Chequing => self.dues(w[0].on, w[1].on - Days::new(1)),
                _ => vec![],
            };
            let taken = bills
                .iter()
                .filter(|d| d.pays == Pays::Bill && d.taken)
                .map(|d| d.cents);
            Since {
                after: w[0].on,
                on: w[1].on,
                more: w[1].balance - w[0].balance - written + taken.sum::<Cents>(),
            }
        };
        all.windows(2).map(between).collect()
    }

    /// Whether a balance has the pay of a payday. After that day, whatever is
    /// there without a word is the rest of it. Some days before, it has to be
    /// about as much.
    pub(super) fn shown(&self, s: &Slot) -> Option<Came> {
        let a = chequing(&self.accounts)?;
        let first = a.first();
        if first.on > s.day || (first.on == s.day && first.balance >= s.sure) {
            return Some(Came::on(s.day));
        }
        let has = |t: &Since| match (s.day - t.on).num_days() {
            ..=0 if (t.on - t.after).num_days() > WEEKS => t.more.abs() >= 100,
            ..=0 => t.more * 10 >= s.sure,
            1..NEAR => t.more * 2 >= s.sure && t.more * 2 <= s.sure * 3,
            _ => false,
        };
        let t = self.since_typed(a).into_iter().find(has)?;
        Some(Came {
            day: t.on.min(s.day),
            by: Some(t.on),
        })
    }

    /// What is missing in chequing since a day, without a word. Nobody knows how
    /// much of a pay was gone when a balance showed it.
    pub(super) fn gone(&self, after: NaiveDate, pays: &[(NaiveDate, Cents)]) -> Cents {
        let Some(a) = chequing(&self.accounts) else {
            return 0;
        };
        let all = self.since_typed(a).into_iter().filter(|t| t.on > after);
        let all = all.filter(|t| !pays.iter().any(|p| p.0 == t.on));
        (-all.map(|t| t.more).sum::<Cents>()).max(0)
    }

    /// The day of a balance that has something already, with `cents` more or
    /// less than without it. `fits` says in which of them it can be.
    pub fn had(
        &self,
        account: i64,
        cents: Cents,
        today: NaiveDate,
        fits: impl Fn(&Since) -> bool,
    ) -> Option<NaiveDate> {
        let a = self.accounts.iter().find(|a| a.id == account)?;
        let pays = match a.kind {
            Kind::Chequing => self.slots(today, &self.plans(today, TERMS)).shown,
            _ => vec![],
        };
        let all = self.since_typed(a).into_iter().map(|t| {
            let pays = pays.iter().filter(|p| p.0 == t.on).map(|p| p.1);
            let more = t.more - pays.sum::<Cents>();
            Since { more, ..t }
        });
        let as_much = |t: &Since| t.more.signum() == cents.signum() && t.more.abs() * 10 >= cents.abs() * 9;
        let mut all = all.filter(as_much);
        all.find(fits).map(|t| t.on)
    }
}
