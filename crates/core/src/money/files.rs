//! What bank files bring: which of it is new, what it is, and what of it was
//! written by hand before.

use super::*;

/// How far the day in a bank file can be from the day it was written down, and
/// from the day that something was ticked off or due.
const FAR: i64 = 3;

/// What stays the same in a bank's name for a place: "SOBEYS #12 WATERLOO" is
/// "SOBEYS WATERLOO". Empty if the bank only says how it was paid.
pub fn key(name: &str) -> String {
    const OWN: [&str; 16] = [
        "CONTACTLESS",
        "INTERAC",
        "PURCHASE",
        "POINT",
        "OF",
        "SALE",
        "RETAIL",
        "ONLINE",
        "INTERNET",
        "WWW",
        "BANKING",
        "MISC",
        "PAYMENT",
        "DEBIT",
        "ELECTRONIC",
        "FUNDS",
    ];
    let mut words = words(name);
    words.retain(|w| !OWN.contains(&w.as_str()));
    // For whom comes after how.
    let most = if words.iter().any(|w| HOW.contains(&w.as_str())) {
        4
    } else {
        3
    };
    words.truncate(most);
    words.join(" ")
}

/// Words that say how money was sent, not to whom.
const HOW: [&str; 4] = ["TRANSFER", "SENT", "RECEIVED", "AUTODEPOSIT"];

/// In capitals, without numbers and what is a part of one, such as "AB1234".
fn words(name: &str) -> Vec<String> {
    static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\p{Alphabetic}'&]+").unwrap());
    let name = name.to_uppercase();
    let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
    let word = |m: &regex::Match| {
        let at_number = digit(name[..m.start()].chars().last()) || digit(name[m.end()..].chars().next());
        let long = m.as_str().chars().count();
        long > 3 || (long > 1 && !at_number)
    };
    let words = WORD.find_iter(&name).filter(word);
    words.map(|m| m.as_str().to_owned()).collect()
}

pub(super) fn rule(db: &Connection, key: &str) -> Result<Rule> {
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

pub(super) fn learn(db: &Connection, e: &Edit, name: &str, category: &str) -> Result<()> {
    let key = key(name);
    // Without a name it is something else each time.
    if key.split(' ').all(|w| w.is_empty() || HOW.contains(&w)) {
        return Ok(());
    }
    let mut rule = rule(db, &key)?;
    rule.category = Some(category.into());
    e.put(&rule)
}

/// Whether a bank's name is that of a bill.
pub(crate) fn called(key: &str, title: &str) -> bool {
    let title = words(title).concat();
    let words: Vec<&str> = key.split(' ').collect();
    title.len() >= 3 && (0..words.len()).any(|n| words[n..].concat().starts_with(&title))
}

/// Everything that a line of a file is compared with.
struct Known {
    accounts: Vec<Account>,
    entries: Vec<Entry>,
    rules: Vec<Rule>,
    bills: Vec<Bill>,
    lines: Vec<Line>,
}

impl Known {
    fn read(db: &Connection) -> Result<Known> {
        Ok(Known {
            accounts: all(db)?,
            entries: all(db)?,
            rules: all(db)?,
            bills: all(db)?,
            lines: all(db)?,
        })
    }

    fn of(&self, e: &Entry) -> Option<&Account> {
        self.accounts.iter().find(|a| belongs(e, a, &self.accounts))
    }

    fn guess(&self, row: &Row, of: &Account, bank: Bank) -> Option<String> {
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
        static MOVED: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(?i)\b(?:www|banking|internet) transfer\b|^transfer\b|\btransfer (?:to|from)\b").unwrap()
        });
        static TO_SOMEONE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\be-?\s?transfer\b").unwrap());

        let name = key(&row.name);
        if let Some(c) = self
            .rules
            .iter()
            .find(|r| r.key == name)
            .and_then(|r| r.category.clone())
        {
            return Some(c);
        }
        let out = row.cents < 0;
        let owed = matches!(of.kind, Kind::Card | Kind::Loan);
        if !owed && MOVED.is_match(&row.name) && !TO_SOMEONE.is_match(&row.name) {
            return self.moved(row, of, bank).map(Into::into);
        }
        let fixed = if owed && !out && PAID.is_match(&row.name) {
            Some(PAYMENT)
        } else if CHARGE.is_match(&row.name) {
            match (out, owed) {
                (true, _) => Some(INTEREST),
                (false, false) => Some(INCOME),
                _ => None,
            }
        } else if of.kind == Kind::Chequing && out && PAY_CARD.is_match(&row.name) {
            Some(PAYMENT)
        } else if of.kind == Kind::Chequing && !out && PAY_IN.is_match(&row.name) {
            Some(INCOME)
        } else {
            None
        };
        if fixed.is_some() {
            return fixed.map(Into::into);
        }
        if out && self.bills.iter().any(|b| called(&name, &b.read().title)) {
            return Some(BILLS.into());
        }
        let (category, _) = WORDS.iter().find(|(_, words)| words.is_match(&row.name))?;
        let there = FIXED.contains(category) || self.lines.iter().any(|l| l.name == *category);
        there.then(|| (*category).to_owned())
    }

    /// A bank calls what goes to savings and to its own card the same.
    fn moved(&self, row: &Row, of: &Account, bank: Bank) -> Option<&'static str> {
        if of.kind != Kind::Chequing || row.cents > 0 {
            return Some(TRANSFER);
        }
        let paid = |e: &&Entry| {
            let card = self.of(e).is_some_and(|a| a.kind == Kind::Card);
            let same = e.cents == -row.cents && (e.day - row.day).num_days().abs() <= NEAR;
            card && same && e.pays.is_none() && e.category.as_deref() == Some(PAYMENT)
        };
        if self.entries.iter().any(|e| paid(&e)) {
            return Some(PAYMENT);
        }
        let its_own = |a: &&Account| {
            let name = if bank == Bank::Rbc { "RBC" } else { "CIBC" };
            let its = a.file.as_ref().is_some_and(|f| f.0 == bank) || a.name.to_uppercase().contains(name);
            a.kind == Kind::Card && its
        };
        // If the file of the card is there for those days, it wasn't for that.
        let there = |a: &Account| {
            let days = self
                .entries
                .iter()
                .filter(|e| e.bank && e.account == Some(a.id))
                .map(|e| e.day);
            let around = |d: NaiveDate| (d - row.day).num_days();
            days.clone().any(|d| around(d) <= 0) && days.into_iter().any(|d| around(d) >= NEAR)
        };
        let unclear = self.accounts.iter().filter(its_own).any(|a| !there(a));
        (!unclear).then_some(TRANSFER)
    }
}

/// Spending, money that moves, or income. `None` isn't known yet.
fn sort(category: Option<&str>) -> Option<u8> {
    category.map(|c| match c {
        PAYMENT | TRANSFER => 1,
        INCOME => 2,
        _ => 0,
    })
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
    /// How much was written then, if it isn't the same amount.
    pub wrote: Option<Cents>,
    /// It could be something else, or several could be.
    pub unsure: bool,
    /// Whether its name says what it is.
    #[serde(skip)]
    pub says_it: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Preview {
    pub rows: Vec<Seen>,
    /// How many are saved already.
    pub again: usize,
    /// Written by hand for those days, and not in the file.
    pub missing: Vec<Entry>,
}

pub fn preview(db: &Connection, account: i64, bank: Bank, rows: &[Row]) -> Result<Preview> {
    let known = Known::read(db)?;
    let mut seen = Preview {
        rows: vec![],
        again: 0,
        missing: vec![],
    };
    let Some(of) = known.accounts.iter().find(|a| a.id == account) else {
        return Ok(seen);
    };
    // Two equal purchases on one day are two, so they are counted.
    let mut there: BTreeMap<(NaiveDate, &str, Cents), usize> = BTreeMap::new();
    for e in known.entries.iter().filter(|e| e.bank && e.account == Some(of.id)) {
        *there.entry((e.day, &e.name, e.cents)).or_default() += 1;
    }
    for (n, row) in rows.iter().enumerate() {
        let same = there.get_mut(&(row.day, row.name.as_str(), row.cents));
        if let Some(left) = same.filter(|l| **l > 0) {
            *left -= 1;
            seen.again += 1;
            continue;
        }
        let category = known.guess(row, of, bank);
        seen.rows.push(Seen {
            n,
            day: row.day,
            name: row.name.clone(),
            cents: row.cents,
            says_it: category.is_some(),
            category,
            logged: None,
            wrote: None,
            unsure: false,
        });
    }

    let by_hand: Vec<&Entry> = known
        .entries
        .iter()
        .filter(|e| !e.bank && (e.account == Some(of.id) || (e.account.is_none() && of.kind != Kind::Savings)))
        .collect();
    let mut used = BTreeSet::new();
    // First what costs the same, then what costs about as much.
    for exact in [true, false] {
        for row in seen.rows.iter_mut().filter(|r| r.logged.is_none()) {
            let ticked = |e: &Entry| e.pays.is_some();
            let far = |e: &Entry| {
                let days = [Some(e.day), e.pays.as_ref().map(|p| p.1)];
                let days = days.into_iter().flatten();
                days.map(|d| (d - row.day).num_days().abs()).min().unwrap_or_default()
            };
            let of_a_kind = |e: &Entry| {
                let (was, is) = (e.category.as_deref(), row.category.as_deref());
                if exact || ticked(e) {
                    sort(was).is_none() || sort(is).is_none() || sort(was) == sort(is)
                } else {
                    was.is_none() || is.is_none() || was == is
                }
            };
            let mut same: Vec<&&Entry> = by_hand
                .iter()
                .filter(|e| !used.contains(&e.id) && of_a_kind(e))
                .filter(|e| far(e) <= if ticked(e) { NEAR } else { FAR })
                .filter(|e| {
                    if exact {
                        e.cents == row.cents
                    } else {
                        near(e.cents, row.cents)
                    }
                })
                .collect();
            same.sort_by_key(|e| (far(e), (e.cents - row.cents).abs()));
            let Some(e) = same.first() else { continue };
            used.insert(e.id);
            let sure = if exact {
                same.iter().all(|o| o.category == e.category)
            } else {
                ticked(e) && row.category.is_some()
            };
            row.logged = Some(e.id);
            row.wrote = (!exact).then_some(e.cents);
            row.unsure = !sure;
            row.category = e.category.clone().or(row.category.take());
        }
    }
    let days = rows.iter().map(|r| r.day);
    let days = days.clone().min()..=days.max();
    let missing = by_hand
        .into_iter()
        .filter(|e| belongs(e, of, &known.accounts) && days.contains(&Some(e.day)) && !used.contains(&e.id));
    seen.missing = missing.cloned().collect();
    Ok(seen)
}

/// Whether one can be the other, rounded or with a tip.
fn near(a: Cents, b: Cents) -> bool {
    let most = a.abs().max(b.abs());
    a.signum() == b.signum() && (a - b).abs() <= (most * 15 / 100).max(100)
}

/// What was decided about a line of the file.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Given {
    pub category: Option<String>,
    /// It is not the one that was written by hand.
    pub separate: bool,
}

/// What was decided about a file.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Decided {
    /// By the place in the file.
    pub rows: BTreeMap<usize, Given>,
    /// What was written by hand, isn't in it, and is to be deleted.
    pub gone: Vec<i64>,
    /// How much there is or is owed now, if it was typed.
    pub balance: Option<Cents>,
}

/// Saves what is new.
pub fn import(
    db: &Connection,
    account: i64,
    file: (Bank, Option<String>),
    rows: &[Row],
    decided: &Decided,
    today: NaiveDate,
    now: DateTime<Utc>,
) -> Result<i64> {
    edit(db, now, |e| {
        let Some(mut of) = one::<Account>(db, account)? else {
            return Ok(());
        };
        let (entries, known) = (all::<Entry>(db)?, transfers(db)?);
        let seen = preview(db, account, file.0, rows)?;
        for gone in seen.missing.iter().filter(|m| decided.gone.contains(&m.id)) {
            remove(db, e, gone.id, today)?;
        }
        let mut new = vec![];
        for row in seen.rows {
            let given = decided.rows.get(&row.n);
            let separate = given.is_some_and(|g| g.separate);
            let old = entries.iter().find(|e| Some(e.id) == row.logged && !separate);
            let picked = given.and_then(|g| g.category.clone());
            // From what was picked, or was written by hand for it.
            let is = picked.as_ref().or(row.category.as_ref());
            if let Some(c) = is.filter(|c| Some(*c) != row.category.as_ref() || (old.is_some() && !row.says_it)) {
                learn(db, e, &row.name, c)?;
            }
            if let Some(old) = old {
                e.remove::<Entry>(old.id)?;
                // As much came in on the other side.
                let half = |o: &&Entry| {
                    !o.bank && o.id != old.id && o.pays == old.pays && old.pays.is_some() && o.cents == -old.cents
                };
                if let Some(other) = entries.iter().find(half).filter(|_| old.cents != row.cents) {
                    let cents = -row.cents;
                    e.put(&Entry { cents, ..other.clone() })?;
                }
            }
            let same = format!("{account} {} {} {}", row.day, row.cents, row.name);
            let entry = Entry {
                id: number(db, &same)?,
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
                alone: (old.is_none() && !separate).then_some(now),
                saved: old.map_or(0, |o| o.saved),
            };
            e.put(&entry)?;
            both_there(db, e, &entry.pays)?;
            new.push(entry.id);
        }
        for id in new {
            pair(db, e, id)?;
        }
        share(db, e, &known, today)?;
        of.file = Some(file);
        if let Some(balance) = decided.balance {
            let owed = matches!(of.kind, Kind::Card | Kind::Loan);
            typed(db, &mut of, if owed { -balance } else { balance }, today, now)?;
        }
        e.put(&of)
    })
}

/// What would be typed for the account after that: what is in it, or owed on it.
/// Nothing is saved.
pub fn after(
    db: &Connection,
    account: i64,
    file: (Bank, Option<String>),
    rows: &[Row],
    decided: &Decided,
    today: NaiveDate,
    now: DateTime<Utc>,
) -> Result<Cents> {
    // Not committed, so all of it is taken back at the end.
    let _all = rusqlite::Transaction::new_unchecked(db, rusqlite::TransactionBehavior::Immediate)?;
    import(db, account, file, rows, decided, today, now)?;
    let (accounts, entries) = (all::<Account>(db)?, all::<Entry>(db)?);
    let Some(of) = accounts.iter().find(|a| a.id == account) else {
        return Ok(0);
    };
    let balance = balance_of(of, &accounts, &entries);
    Ok(if matches!(of.kind, Kind::Card | Kind::Loan) {
        -balance
    } else {
        balance
    })
}

// ---- Money that moves, in both of its accounts ----

/// Marks both halves, if the second was only written down because of the first.
/// Once a bank has that too, it is "move".
const HALF: &str = "half ";

/// Both halves are from a bank now.
fn both_there(db: &Connection, e: &Edit, pays: &Option<(String, NaiveDate)>) -> Result<()> {
    let Some((of, day)) = pays.as_ref().and_then(|p| Some((p.0.strip_prefix(HALF)?, p.1))) else {
        return Ok(());
    };
    for half in all::<Entry>(db)?.into_iter().filter(|x| x.pays == *pays) {
        let pays = Some((format!("move {of}"), day));
        e.put(&Entry { pays, ..half })?;
    }
    Ok(())
}

/// Finds the other half of money that moved. If its account can't have it yet,
/// it is written down.
pub(super) fn pair(db: &Connection, e: &Edit, id: i64) -> Result<()> {
    let known = Known::read(db)?;
    let Some(x) = known.entries.iter().find(|e| e.id == id) else {
        return Ok(());
    };
    let moves = |c: Option<&str>| matches!(c, Some(PAYMENT | TRANSFER));
    let Some(of) = known.of(x).filter(|_| x.pays.is_none() && moves(x.category.as_deref())) else {
        return Ok(());
    };
    let owed = |a: &Account| matches!(a.kind, Kind::Card | Kind::Loan);
    let is_half = |o: &Entry| o.pays.as_ref().is_some_and(|p| p.0.starts_with(HALF));
    let other = |o: &&Entry| {
        let there = known.of(o).is_some_and(|a| a.id != of.id && !(owed(a) && owed(of)));
        // What was only written down because of it isn't its real other half.
        let free = o.pays.is_none() || (is_half(o) && o.bank);
        let near = (o.day - x.day).num_days().abs() <= NEAR;
        there && free && near && o.cents == -x.cents && (o.category.is_none() || moves(o.category.as_deref()))
    };
    let mut others: Vec<&Entry> = known.entries.iter().filter(other).collect();
    others.sort_by_key(|o| (o.category.is_none(), (o.day - x.day).num_days().abs()));
    if let Some(o) = others.first() {
        let on_card = owed(of) || known.of(o).is_some_and(owed);
        let category = Some(if on_card { PAYMENT } else { TRANSFER }.to_owned());
        let old = unpair(db, e, o)?;
        let pays = Some((format!("move {}", x.id), x.day));
        for half in [x, &old] {
            let (category, pays) = (category.clone(), pays.clone());
            e.put(&Entry {
                category,
                pays,
                ..half.clone()
            })?;
        }
        return Ok(());
    }

    let there = |a: &Account| known.entries.iter().any(|e| e.bank && e.account == Some(a.id));
    let to = match of.kind {
        // Which card it was for isn't known here.
        Kind::Chequing if x.category.as_deref() == Some(TRANSFER) => {
            let mut savings = known.accounts.iter().filter(|a| a.kind == Kind::Savings);
            let only = savings.next().filter(|_| savings.next().is_none());
            only.filter(|a| !there(a) && x.day > a.on)
        }
        Kind::Chequing => None,
        _ => chequing(&known.accounts).filter(|a| known_to(a, &known.entries) < x.day),
    };
    let Some(to) = to.filter(|_| !owed(of) || x.cents > 0) else {
        return Ok(());
    };
    let pays = Some((format!("{HALF}{}", x.id), x.day));
    e.put(&Entry {
        id: number(db, &format!("{HALF}{}", x.id))?,
        account: Some(to.id),
        name: of.name.clone(),
        cents: -x.cents,
        bank: false,
        logged: None,
        pays: pays.clone(),
        alone: None,
        saved: 0,
        ..x.clone()
    })?;
    e.put(&Entry { pays, ..x.clone() })
}

/// Takes back what was only written down because of it.
pub(super) fn unpair(db: &Connection, e: &Edit, x: &Entry) -> Result<Entry> {
    if !x.pays.as_ref().is_some_and(|p| p.0.starts_with(HALF)) {
        return Ok(x.clone());
    }
    let half = |o: &Entry| !o.bank && o.id != x.id && o.pays == x.pays;
    if let Some(o) = all::<Entry>(db)?.into_iter().find(half) {
        e.remove::<Entry>(o.id)?;
    }
    let alone = Entry {
        pays: None,
        ..x.clone()
    };
    e.put(&alone)?;
    Ok(alone)
}

// ---- What two devices know ----

/// What was written by hand on one device, and read from a bank file on another
/// that didn't know of it, is one. So is what was ticked off on both, if one of
/// them has it from the bank by now.
pub fn settle(db: &Connection, now: DateTime<Utc>) -> Result<()> {
    let known = Known::read(db)?;
    let mut by_hand: Vec<&Entry> = known.entries.iter().filter(|e| !e.bank).collect();
    let mut same = vec![];
    for bank in known.entries.iter().filter(|e| e.bank) {
        let is_it = |h: &&Entry| {
            let here = known.of(bank);
            let mine =
                h.account == bank.account || here.is_some_and(|a| h.account.is_none() && a.kind != Kind::Savings);
            let ticked = h.pays.is_some() && h.pays == bank.pays;
            let read = bank
                .alone
                .is_some_and(|read| h.logged.is_none_or(|wrote| wrote <= read));
            let (was, is) = (sort(h.category.as_deref()), sort(bank.category.as_deref()));
            let like = was.is_none() || is.is_none() || was == is;
            let near = (h.day - bank.day).num_days().abs() <= FAR;
            mine && h.cents == bank.cents && (ticked || (read && like && near))
        };
        if let Some(n) = by_hand.iter().position(is_it) {
            same.push((bank, by_hand.remove(n)));
        }
    }
    if same.is_empty() {
        return Ok(());
    }
    edit(db, now, |e| {
        for (bank, hand) in same {
            e.remove::<Entry>(hand.id)?;
            let here = known.of(hand).map(|a| a.id) == known.of(bank).map(|a| a.id);
            let pays = hand.pays.clone().or(bank.pays.clone());
            e.put(&Entry {
                category: bank.category.clone().or(hand.category.clone()),
                logged: bank.logged.or(hand.logged.filter(|_| here)),
                pays: pays.clone(),
                alone: None,
                saved: bank.saved.max(hand.saved),
                ..bank.clone()
            })?;
            both_there(db, e, &pays)?;
        }
        Ok(())
    })
    .map(drop)
}

// ---- What repeats ----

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
            let name = key.to_lowercase();
            let (first, rest) = name.split_at(name.chars().next().map_or(0, char::len_utf8));
            let name = first.to_uppercase() + rest;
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
