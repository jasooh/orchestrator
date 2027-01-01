use super::*;

fn db() -> Connection {
    let db = store::open(std::path::Path::new(":memory:"), &store::Key([0; 32])).unwrap();
    begin(&db).unwrap();
    db
}
fn d(day: &str) -> NaiveDate {
    format!("2027-{day}").parse().unwrap()
}
/// Minutes after noon on February 4.
fn at(m: i64) -> DateTime<Utc> {
    "2027-02-04T17:00:00Z".parse::<DateTime<Utc>>().unwrap() + chrono::TimeDelta::minutes(m)
}
fn account(db: &Connection, name: &str, kind: Kind, balance: Cents) -> i64 {
    let new = Act::Account {
        id: None,
        name: name.into(),
        kind,
        balance: Some(balance),
        rate: 2299,
        minimum: 7000,
        due: 12,
    };
    act(db, new, d("02-04"), at(1)).unwrap();
    all::<Account>(db).unwrap().last().unwrap().id
}
fn balance(db: &Connection, id: i64) -> Cents {
    let accounts = all::<Account>(db).unwrap();
    balance_of(
        accounts.iter().find(|a| a.id == id).unwrap(),
        &accounts,
        &all(db).unwrap(),
    )
}
fn spend(db: &Connection, cents: Cents, category: &str, day: &str, m: i64) -> i64 {
    let s = Act::Spend {
        name: "".into(),
        cents,
        category: category.into(),
        day: d(day),
        account: None,
    };
    act(db, s, d("02-04"), at(m)).unwrap()
}
fn row(day: &str, name: &str, cents: Cents) -> Row {
    Row {
        day: d(day),
        name: name.into(),
        cents,
    }
}
const RBC: (Bank, Option<String>) = (Bank::Rbc, None);
fn bring_with(db: &Connection, id: i64, rows: &[Row], decided: &Decided) -> i64 {
    import(db, id, RBC, rows, decided, d("02-04"), at(60)).unwrap()
}
fn bring(db: &Connection, id: i64, rows: &[Row]) {
    bring_with(db, id, rows, &Decided::default());
}
fn seen(db: &Connection, id: i64, rows: &[Row]) -> Preview {
    preview(db, id, RBC.0, rows).unwrap()
}
/// What was said about the first line.
fn said(category: Option<&str>, separate: bool) -> Decided {
    let category = category.map(Into::into);
    let rows = BTreeMap::from([(0, Given { category, separate })]);
    Decided {
        rows,
        ..Decided::default()
    }
}
fn entries(db: &Connection) -> Vec<Entry> {
    all(db).unwrap()
}
fn tick(db: &Connection, what: &str, due: &str, cents: Cents, m: i64) {
    let what = what.into();
    act(
        db,
        Act::Pay {
            what,
            due: d(due),
            cents,
        },
        d("02-04"),
        at(m),
    )
    .unwrap();
}
fn bill(text: &str) -> Bill {
    Bill {
        id: 1,
        text: text.into(),
        typed: d("02-04"),
        trial: None,
    }
}

#[test]
fn bills_are_read_as_typed() {
    use Every::*;
    for (text, title, cents, first, every, trial) in [
        (
            "Phone plan $45 on the 14th",
            "Phone plan",
            Some(4500),
            Some("02-14"),
            Month,
            false,
        ),
        (
            "Spotify $12.99 monthly 2nd",
            "Spotify",
            Some(1299),
            Some("03-02"),
            Month,
            false,
        ),
        (
            "iCloud $3/month Feb 20",
            "iCloud",
            Some(300),
            Some("02-20"),
            Month,
            false,
        ),
        (
            "Amazon $99 a year Mar 1",
            "Amazon",
            Some(9900),
            Some("03-01"),
            Year,
            false,
        ),
        ("Gym $35 from Feb 11", "Gym", Some(3500), Some("02-11"), Month, true),
        (
            "Gym $35 free trial until Feb 11",
            "Gym",
            Some(3500),
            Some("02-11"),
            Month,
            true,
        ),
        (
            "Video free trial until Feb 9 then $17",
            "Video",
            Some(1700),
            Some("02-09"),
            Month,
            true,
        ),
        (
            "Deposit $1,200 once Mar 3",
            "Deposit",
            Some(120_000),
            Some("03-03"),
            Once,
            false,
        ),
        ("Phone plan", "Phone plan", None, None, Month, false),
        ("Rent $700", "Rent", Some(70_000), None, Month, false),
    ] {
        let r = bill(text).read();
        assert_eq!(
            (r.title.as_str(), r.cents, r.first, r.every, r.trial),
            (title, cents, first.map(d), every, trial),
            "{text}"
        );
    }
}

#[test]
fn the_31st_is_the_last_day_of_a_shorter_month() {
    let days = bill("Rent $700 on the 31st").days(d("02-01"), d("05-31"));
    assert_eq!(days, [d("02-28"), d("03-31"), d("04-30"), d("05-31")]);
    let yearly = bill("Amazon $99 yearly Mar 1").days(d("01-01"), "2029-03-01".parse().unwrap());
    assert_eq!(yearly.len(), 3);
    assert_eq!(bill("Deposit $5 once Mar 3").days(d("02-01"), d("12-31")), [d("03-03")]);
    assert_eq!(bill("Nothing on the 3rd").days(d("02-01"), d("12-31")), []);
}

#[test]
fn goals_are_read_as_typed() {
    let read = |text: &str| {
        Goal {
            id: 1,
            text: text.into(),
            typed: d("02-04"),
            saved: 0,
            put: None,
        }
        .read()
    };
    let r = read("Laptop $900 by Aug 20");
    assert_eq!(
        (r.title.as_str(), r.cents, r.by),
        ("Laptop", Some(90_000), Some(d("08-20")))
    );
    let r = read("Trip $1,500.50");
    assert_eq!((r.title.as_str(), r.cents, r.by), ("Trip", Some(150_050), None));
    assert_eq!(read("Something").cents, None);
}

#[test]
fn a_balance_is_what_was_typed_and_everything_since() {
    let db = db();
    let id = account(&db, "Chequing", Kind::Chequing, 36_100);
    // On the same day, but after the balance was typed.
    spend(&db, 1000, "Food", "02-04", 5);
    assert_eq!(balance(&db, id), 35_100);
    // Of that day and before, so in the balance already.
    bring(
        &db,
        id,
        &[
            row("02-03", "SOBEYS", -500),
            row("02-04", "GRT", -350),
            row("02-05", "GRT", -350),
        ],
    );
    assert_eq!(balance(&db, id), 34_750);
    // The bank has it now too: still once.
    bring(&db, id, &[row("02-04", "TIM HORTONS", -1000)]);
    assert_eq!(balance(&db, id), 34_750);
    // A new name says nothing about the balance. One that is typed is as of that
    // day, also if it is the same.
    let again = |name: &str, balance| Act::Account {
        id: Some(id),
        name: name.into(),
        kind: Kind::Chequing,
        balance,
        rate: 0,
        minimum: 0,
        due: 1,
    };
    for (balance_typed, now, on) in [
        (None, 34_750, "02-04"),
        (Some(34_750), 34_750, "02-06"),
        (Some(40_000), 40_000, "02-06"),
    ] {
        act(&db, again("Main", balance_typed), d("02-06"), at(3000)).unwrap();
        assert_eq!((balance(&db, id), all::<Account>(&db).unwrap()[0].on), (now, d(on)));
    }
}

#[test]
fn the_same_file_twice_adds_nothing_and_equal_purchases_both_stay() {
    let db = db();
    let id = account(&db, "Card", Kind::Card, 235_000);
    let rows = [
        row("02-05", "GRT", -350),
        row("02-05", "GRT", -350),
        row("02-06", "SOBEYS #12", -4318),
    ];
    bring(&db, id, &rows);
    assert_eq!(balance(&db, id), -235_000 - 5018);
    bring(&db, id, &rows);
    assert_eq!(all::<Entry>(&db).unwrap().len(), 3);
    // A later file that begins with some of the same.
    let more = [
        row("02-05", "GRT", -350),
        row("02-05", "GRT", -350),
        row("02-05", "GRT", -350),
        row("02-07", "GRT", -350),
    ];
    let seen = seen(&db, id, &more);
    assert_eq!(
        (seen.again, seen.rows.iter().map(|r| r.n).collect::<Vec<_>>()),
        (2, vec![2, 3])
    );
}

#[test]
fn what_was_written_by_hand_is_found_again() {
    let db = db();
    let card = account(&db, "Card", Kind::Card, 0);
    spend(&db, 2740, "Dates", "02-05", 5);
    let rows = [row("02-07", "UBER EATS", -2740), row("02-07", "UBER EATS", -2740)];
    let seen = seen(&db, card, &rows).rows;
    // Only once, and with what was picked for it.
    assert!(seen[0].logged.is_some() && seen[1].logged.is_none());
    assert_eq!(
        (seen[0].category.as_deref(), seen[1].category.as_deref()),
        (Some("Dates"), Some("Food"))
    );
    bring(&db, card, &rows);
    let all = all::<Entry>(&db).unwrap();
    assert_eq!((all.len(), all.iter().all(|e| e.bank)), (2, true));
    assert_eq!(balance(&db, card), -5480);

    // Four days off is another one, and two different ones are asked about.
    spend(&db, 900, "Food", "02-10", 6);
    spend(&db, 900, "Dates", "02-10", 7);
    let one = |day| {
        preview(&db, card, RBC.0, &[row(day, "PLACE", -900)])
            .unwrap()
            .rows
            .remove(0)
    };
    assert!(one("02-14").logged.is_none() && one("02-13").unsure);
    bring_with(&db, card, &[row("02-10", "PLACE", -900)], &said(None, true));
    assert_eq!(super::all::<Entry>(&db).unwrap().len(), 5);
}

#[test]
fn a_bank_file_keeps_what_was_saved_for() {
    let db = db();
    let chequing = account(&db, "Chequing", Kind::Chequing, 200_000);
    let text = "Laptop $500 by Dec 1".into();
    let goal = Act::Goal { id: None, text };
    act(&db, goal, d("02-04"), at(2)).unwrap();
    let goal = all::<Goal>(&db).unwrap()[0].id;
    act(&db, Act::Saved(goal, 50_000), d("02-04"), at(3)).unwrap();
    let (cents, account) = (50_000, None);
    act(&db, Act::Bought { goal, cents, account }, d("02-04"), at(4)).unwrap();
    bring(&db, chequing, &[row("02-04", "BEST BUY #944", -50_000)]);
    let is = |all: &[Entry]| {
        let e = &all[0];
        assert_eq!((all.len(), e.bank, e.saved, spending(e)), (1, true, 50_000, 0));
    };
    is(&entries(&db));
    // The phone wrote it, and only the laptop had the file.
    let bank = entries(&db).remove(0);
    let by_hand = Entry {
        id: 9,
        account: None,
        bank: false,
        logged: Some(at(4)),
        ..bank.clone()
    };
    let bank = Entry {
        saved: 0,
        logged: None,
        alone: Some(at(60)),
        ..bank
    };
    edit(&db, at(61), |e| e.put(&bank).and_then(|()| e.put(&by_hand))).unwrap();
    settle(&db, at(62)).unwrap();
    is(&entries(&db));
}

#[test]
fn categories_are_guessed_and_learned() {
    let db = db();
    act(
        &db,
        Act::Bill {
            id: None,
            text: "Spotify $12 on the 8th".into(),
        },
        d("02-04"),
        at(1),
    )
    .unwrap();
    let card = account(&db, "Card", Kind::Card, 0);
    let chequing = account(&db, "Chequing", Kind::Chequing, 0);
    let guess = |kind, name: &str, cents| {
        let id = if kind == Kind::Card { card } else { chequing };
        seen(&db, id, &[row("02-05", name, cents)]).rows.remove(0).category
    };
    for (kind, name, cents, is) in [
        (Kind::Card, "SOBEYS #12 WATERLOO", -4318, Some("Food")),
        (Kind::Card, "GRT KITCHENER", -350, Some("Transport")),
        (Kind::Card, "PAYMENT - THANK YOU", 18_000, Some(PAYMENT)),
        (Kind::Chequing, "ONLINE BANKING PAYMENT VISA", -18_000, Some(PAYMENT)),
        (Kind::Card, "PURCHASE INTEREST 22.99%", -4502, Some(INTEREST)),
        (Kind::Chequing, "PAYROLL DEPOSIT", 125_000, Some(INCOME)),
        (Kind::Card, "SPOTIFY P1234", -1200, Some(BILLS)),
        (Kind::Card, "ACTIVITY 4471", -2200, None),
        (
            Kind::Chequing,
            "Online Banking transfer - 1234",
            -30_000,
            Some(TRANSFER),
        ),
        (
            Kind::Chequing,
            "Internet Banking INTERNET TRANSFER 000000123456",
            30_000,
            Some(TRANSFER),
        ),
        (Kind::Chequing, "WWW TRANSFER 1234", -30_000, Some(TRANSFER)),
        // To someone, for something.
        (Kind::Chequing, "e-Transfer sent Sam Lee", -2000, None),
        (
            Kind::Chequing,
            "Internet Banking E-TRANSFER 0123456 Sam Lee",
            -2000,
            None,
        ),
        (
            Kind::Chequing,
            "Electronic Funds Transfer PAY MADE UP INC",
            125_000,
            Some(INCOME),
        ),
        (Kind::Chequing, "Deposit interest", 12, Some(INCOME)),
    ] {
        assert_eq!(guess(kind, name, cents).as_deref(), is, "{name}");
    }
    bring_with(
        &db,
        card,
        &[row("02-05", "ACTIVITY 4471", -2200)],
        &said(Some("Dates"), false),
    );
    assert_eq!(guess(Kind::Card, "ACTIVITY 9901", -100).as_deref(), Some("Dates"));
    // Its new name goes everywhere.
    let line = all::<Line>(&db)
        .unwrap()
        .into_iter()
        .find(|l| l.name == "Dates")
        .unwrap();
    act(
        &db,
        Act::Line {
            id: Some(line.id),
            name: "Going out".into(),
            monthly: 100,
        },
        d("02-04"),
        at(6),
    )
    .unwrap();
    assert_eq!(guess(Kind::Card, "ACTIVITY 9901", -100).as_deref(), Some("Going out"));
    assert_eq!(all::<Entry>(&db).unwrap()[0].category.as_deref(), Some("Going out"));
}

#[test]
fn card_payments_are_not_spending() {
    let db = db();
    let (bank, card) = (
        account(&db, "Chequing", Kind::Chequing, 50_000),
        account(&db, "RBC", Kind::Card, 235_000),
    );
    let what = format!("card {card}");
    act(
        &db,
        Act::Pay {
            what: what.clone(),
            due: d("02-12"),
            cents: 7000,
        },
        d("02-10"),
        at(9000),
    )
    .unwrap();
    assert_eq!((balance(&db, bank), balance(&db, card)), (43_000, -228_000));
    assert!(!all::<Entry>(&db).unwrap().iter().any(spent));
    // Then both banks say so.
    bring(&db, bank, &[row("02-11", "VISA PAYMENT", -7000)]);
    bring(&db, card, &[row("02-11", "PAYMENT", 7000)]);
    assert_eq!((balance(&db, bank), balance(&db, card)), (43_000, -228_000));
    let entries = all::<Entry>(&db).unwrap();
    assert!(entries.len() == 2 && entries.iter().all(|e| e.pays.as_ref().is_some_and(|p| p.0 == what)));
}

#[test]
fn an_edit_is_undone_as_one_and_in_its_place() {
    let db = db();
    let names = || {
        all::<Line>(&db)
            .unwrap()
            .into_iter()
            .map(|l| l.name)
            .collect::<Vec<_>>()
    };
    let before = names();
    let id = all::<Line>(&db).unwrap()[1].id;
    let step = act(
        &db,
        Act::Line {
            id: Some(id),
            name: "".into(),
            monthly: 0,
        },
        d("02-04"),
        at(1),
    )
    .unwrap();
    assert_eq!(names().len(), 3);
    assert!(undo(&db, step, at(2)).unwrap());
    assert_eq!(names(), before);
    assert!(!undo(&db, step, at(3)).unwrap());

    let card = account(&db, "Card", Kind::Card, 100);
    spend(&db, 350, "Food", "02-05", 5);
    let step = import(
        &db,
        card,
        RBC,
        &[row("02-05", "GRT", -350), row("02-06", "GRT", -350)],
        &Decided::default(),
        d("02-04"),
        at(6),
    )
    .unwrap();
    assert!(undo(&db, step, at(7)).unwrap());
    let left = all::<Entry>(&db).unwrap();
    assert!(left.len() == 1 && !left[0].bank);
    let step = act(&db, Act::RemoveAccount(card), d("02-04"), at(8)).unwrap();
    spend(&db, 1, "Food", "02-05", 9);
    assert!(!undo(&db, step, at(10)).unwrap(), "something else came after");
}

#[test]
fn what_repeats_is_suggested_once() {
    let entry = |day: &str, name: &str, cents| Entry {
        id: 1,
        account: None,
        day: d(day),
        name: name.into(),
        cents,
        category: None,
        bank: true,
        logged: None,
        pays: None,
        alone: None,
        saved: 0,
    };
    let entries = [
        entry("01-08", "SPOTIFY P1", -1200),
        entry("02-08", "SPOTIFY P2", -1200),
        entry("01-05", "SOBEYS", -4000),
        entry("01-12", "SOBEYS", -4000),
        entry("02-08", "SOBEYS", -4000),
        entry("02-08", "GYM", -3500),
    ];
    let found = repeating(&entries, &[], &[], d("02-10"));
    assert_eq!(found.len(), 1);
    assert_eq!(
        (found[0].text.as_str(), found[0].cents),
        ("Spotify $12.00 on the 8th", 1200)
    );
    let typed = bill(&found[0].text).read();
    assert_eq!((typed.cents, typed.first), (Some(1200), Some(d("02-08"))));
    assert_eq!(
        repeating(&entries, &[bill("Spotify $12 on the 8th")], &[], d("02-10")),
        []
    );
    let no = Rule {
        id: 1,
        key: found[0].key.clone(),
        category: None,
        not_a_bill: true,
    };
    assert_eq!(repeating(&entries, &[], &[no], d("02-10")), []);
}

#[test]
fn quick_spending_leaves_chequing_and_can_be_taken_back() {
    let db = db();
    let id = account(&db, "Chequing", Kind::Chequing, 50_000);
    let spent = quick_spend(&db, "", 1250, "Food", d("02-04"), at(2)).unwrap();
    assert_eq!(balance(&db, id), 48_750);
    let q = quick(&db, d("02-04")).unwrap();
    assert_eq!(q.lines, ["Food", "Dates", "Transport", "Other"]);
    assert_eq!(q.week.len(), 7);
    assert_eq!((q.week[0], q.week[6]), ((d("01-29"), false), (d("02-04"), true)));
    // Only what was just added by hand, as this isn't behind the PIN.
    unspend(&db, spent, at(30)).unwrap();
    assert_eq!(balance(&db, id), 48_750);
    unspend(&db, spent, at(5)).unwrap();
    assert_eq!(balance(&db, id), 50_000);
    bring(&db, id, &[row("02-04", "SOBEYS", -500)]);
    let bank = all::<Entry>(&db).unwrap()[0].id;
    unspend(&db, bank, at(60)).unwrap();
    assert_eq!(all::<Entry>(&db).unwrap().len(), 1);
    // Each time it is the new one, whatever is there already.
    for cents in 1..20 {
        let new = quick_spend(&db, "", cents, "Food", d("02-04"), at(70)).unwrap();
        assert_eq!(one::<Entry>(&db, new).unwrap().unwrap().cents, -cents);
    }
}

#[test]
fn a_day_without_spending_can_be_noted() {
    let db = db();
    let today = |db: &Connection| quick(db, d("02-04")).unwrap().week[6].1;
    none_on(&db, d("02-04"), true).unwrap();
    assert!(today(&db));
    assert!(!quick(&db, d("02-05")).unwrap().week[6].1);
    none_on(&db, d("02-04"), false).unwrap();
    assert!(!today(&db));
    none_on(&db, d("02-04"), true).unwrap();
    clear(&db).unwrap();
    assert!(!today(&db));
}

#[test]
fn what_was_logged_is_found_in_whichever_account_paid() {
    let db = db();
    let chequing = account(&db, "Chequing", Kind::Chequing, 50_000);
    let card = account(&db, "Card", Kind::Card, 0);
    quick_spend(&db, "", 1250, "Dates", d("02-04"), at(2)).unwrap();
    bring(&db, card, &[row("02-05", "BAO SANDWICH", -1250)]);
    assert_eq!((balance(&db, chequing), balance(&db, card)), (50_000, -1250));
    let entries = all::<Entry>(&db).unwrap();
    assert_eq!((entries.len(), entries[0].category.as_deref()), (1, Some("Dates")));
}

#[test]
fn quick_buttons_have_no_made_up_amounts_and_can_be_changed() {
    let db = db();
    begin(&db).unwrap();
    let first = quick(&db, d("02-04")).unwrap();
    assert_eq!(first.buttons.len(), 4);
    assert!(first
        .buttons
        .iter()
        .all(|b| b.cents == 0 && first.lines.contains(&b.category)));
    let b = |name: &str, cents| Button {
        name: name.into(),
        cents,
        category: "Food".into(),
    };
    set_buttons(
        &db,
        &[b(" Coffee ", 425), b("  ", 100), b("Bagel", -5), b(&"x".repeat(40), 0)],
    )
    .unwrap();
    let now = quick(&db, d("02-04")).unwrap().buttons;
    let names: Vec<_> = now.iter().map(|b| (b.name.as_str(), b.cents)).collect();
    assert_eq!(names, [("Coffee", 425), ("Bagel", 0), (&"x".repeat(12), 0)]);
    // None is a choice too.
    set_buttons(&db, &[]).unwrap();
    assert!(quick(&db, d("02-04")).unwrap().buttons.is_empty());

    quick_spend(&db, "Coffee", 425, "Food", d("02-04"), at(2)).unwrap();
    assert_eq!(all::<Entry>(&db).unwrap()[0].name, "Coffee");
}

#[test]
fn money_moves_between_accounts_without_being_spent() {
    let db = db();
    let [chequing, savings, card] = [
        ("Chequing", Kind::Chequing, 100_000),
        ("Savings", Kind::Savings, 50_000),
        ("Visa", Kind::Card, 80_000),
    ]
    .map(|(name, kind, balance)| account(&db, name, kind, balance));
    let send = |to, cents| Act::Move {
        from: chequing,
        to,
        cents,
        day: d("02-04"),
    };
    let there = || [chequing, savings, card].map(|a| balance(&db, a));
    act(&db, send(savings, 20_000), d("02-04"), at(5)).unwrap();
    assert_eq!(there(), [80_000, 70_000, -80_000]);
    let step = act(&db, send(card, 30_000), d("02-04"), at(6)).unwrap();
    assert_eq!(there(), [50_000, 70_000, -50_000]);
    let all_of_it = all::<Entry>(&db).unwrap();
    assert!(all_of_it.iter().all(|e| !spent(e)));
    let said: Vec<_> = all_of_it
        .iter()
        .map(|e| (e.name.as_str(), e.category.as_deref()))
        .collect();
    assert_eq!(
        said,
        [
            ("Savings", Some(TRANSFER)),
            ("Chequing", Some(TRANSFER)),
            ("Visa", Some(PAYMENT)),
            ("Chequing", Some(PAYMENT)),
        ]
    );
    assert!(undo(&db, step, at(7)).unwrap());
    assert_eq!(there(), [80_000, 70_000, -80_000]);
    // Each bank finds its own half again.
    bring(&db, chequing, &[row("02-05", "WWW TRANSFER 1234", -20_000)]);
    bring(&db, savings, &[row("02-05", "WWW TRANSFER 1234", 20_000)]);
    assert_eq!(there(), [80_000, 70_000, -80_000]);
    // Nowhere, or to itself, is no move.
    let before = all::<Entry>(&db).unwrap();
    for (from, to) in [(chequing, chequing), (chequing, 99), (99, savings)] {
        let day = d("02-04");
        act(
            &db,
            Act::Move {
                from,
                to,
                cents: 100,
                day,
            },
            day,
            at(8),
        )
        .unwrap();
    }
    assert_eq!(all::<Entry>(&db).unwrap(), before);
}

#[test]
fn both_halves_of_a_payment_are_deleted_together() {
    let db = db();
    let (chequing, card) = (
        account(&db, "Chequing", Kind::Chequing, 100_000),
        account(&db, "Visa", Kind::Card, 80_000),
    );
    let there = || (balance(&db, chequing), balance(&db, card));
    let pay = Act::Pay {
        what: format!("card {card}"),
        due: d("02-12"),
        cents: 7000,
    };
    let send = Act::Move {
        from: chequing,
        to: card,
        cents: 7000,
        day: d("02-04"),
    };
    for a in [pay, send] {
        act(&db, a, d("02-04"), at(5)).unwrap();
        assert_eq!(there(), (93_000, -73_000));
        let last = all::<Entry>(&db).unwrap().last().unwrap().id;
        act(&db, Act::RemoveEntry(last), d("02-04"), at(6)).unwrap();
        assert_eq!(there(), (100_000, -80_000));
    }
}

#[test]
fn a_tick_has_the_same_number_on_every_device() {
    let db = db();
    account(&db, "Chequing", Kind::Chequing, 100_000);
    let card = account(&db, "Visa", Kind::Card, 80_000);
    let ids = || entries(&db).iter().map(|e| e.id).collect::<Vec<_>>();
    let what = format!("card {card}");
    tick(&db, &what, "02-12", 7000, 5);
    let first = ids();
    // Paid in two parts, there are two.
    tick(&db, &what, "02-12", 2000, 6);
    let both = ids();
    assert_eq!(both.len(), 4);
    for id in &both {
        act(&db, Act::RemoveEntry(*id), d("02-04"), at(7)).unwrap();
    }
    tick(&db, &what, "02-12", 9000, 8);
    assert_eq!(ids(), first);
    assert!(both.iter().all(|id| (1..1 << 53).contains(id)));
}

#[test]
fn only_one_is_deleted_of_two_that_were_ticked() {
    let db = db();
    let chequing = account(&db, "Chequing", Kind::Chequing, 100_000);
    let card = account(&db, "Visa", Kind::Card, 80_000);
    let new = Act::Bill {
        id: None,
        text: "Phone $45 14th".into(),
    };
    act(&db, new, d("02-04"), at(2)).unwrap();
    let phone = all::<Bill>(&db).unwrap()[0].id;
    // As two devices do that haven't heard of each other.
    for (what, cents) in [(format!("bill {phone}"), 4500), (format!("card {card}"), 7000)] {
        let before = (balance(&db, chequing), balance(&db, card));
        let tick = Act::Pay {
            what,
            due: d("02-14"),
            cents,
        };
        act(&db, tick.clone(), d("02-04"), at(5)).unwrap();
        let once = (balance(&db, chequing), balance(&db, card));
        act(&db, tick, d("02-04"), at(6)).unwrap();
        let last = all::<Entry>(&db).unwrap().last().unwrap().id;
        act(&db, Act::RemoveEntry(last), d("02-04"), at(7)).unwrap();
        assert_eq!((balance(&db, chequing), balance(&db, card)), once);
        assert_ne!(once, before);
    }
}

#[test]
fn income_can_be_written_by_hand() {
    let db = db();
    let (chequing, savings) = (
        account(&db, "Chequing", Kind::Chequing, 100_000),
        account(&db, "Savings", Kind::Savings, 0),
    );
    let get = |name: &str, account| Act::Receive {
        name: name.into(),
        cents: 25_000,
        day: d("02-04"),
        account,
    };
    act(&db, get("OSAP", None), d("02-04"), at(5)).unwrap();
    act(&db, get("", Some(savings)), d("02-04"), at(6)).unwrap();
    assert_eq!((balance(&db, chequing), balance(&db, savings)), (125_000, 25_000));
    let said: Vec<_> = all::<Entry>(&db)
        .unwrap()
        .into_iter()
        .map(|e| (e.name, e.category))
        .collect();
    let income = Some(INCOME.to_owned());
    assert_eq!(said, [("OSAP".into(), income.clone()), (INCOME.into(), income)]);
}

#[test]
fn only_what_names_a_place_is_learned() {
    for (name, is) in [
        ("SOBEYS #12 WATERLOO ON", "SOBEYS WATERLOO ON"),
        ("7-ELEVEN 90", "ELEVEN"),
        ("Interac purchase - 1234", ""),
        ("ATM withdrawal - AB123456", "ATM WITHDRAWAL"),
        ("Internet Banking E-TRANSFER 012345 Sam Lee", "TRANSFER SAM LEE"),
    ] {
        assert_eq!(key(name), is);
    }
    let db = db();
    let id = account(&db, "Chequing", Kind::Chequing, 100_000);
    let category = |name: &str| seen(&db, id, &[row("02-20", name, -2000)]).rows.remove(0).category;
    for name in [
        "Online Banking transfer - 1234",
        "e-Transfer sent Sam Lee",
        "e-Transfer sent",
    ] {
        bring_with(&db, id, &[row("02-05", name, -900)], &said(Some("Dates"), false));
    }
    assert_eq!(category("e-Transfer sent Sam Lee").as_deref(), Some("Dates"));
    assert_eq!(category("e-Transfer sent Alex Roe"), None);
    assert_eq!(category("Online Banking transfer - 9876").as_deref(), Some(TRANSFER));
}

#[test]
fn a_bill_is_found_at_the_start_of_a_word() {
    for (name, title, is) in [
        ("NETFLIX.COM", "Netflix", true),
        ("YOU TUBE PREMIUM", "YouTube", true),
        ("AMZN PRIME VIDEO", "Prime", true),
        ("COFFEE SHOP", "Fee", false),
        ("BURGERS", "Go", false),
    ] {
        assert_eq!(called(&key(name), title), is, "{name}, {title}");
    }
}

#[test]
fn a_payment_from_chequing_finds_its_card() {
    // The bank calls both the same: money that goes to savings, and to its card.
    let name = "Online Banking transfer - 1234";
    let to_card = [row("02-11", "PAYMENT - THANK YOU", 20_000)];
    let from_chequing = [row("02-10", name, -20_000), row("02-12", name, -30_000)];
    let is = |db: &Connection| {
        let rows = entries(db).into_iter().filter(|e| e.name == name);
        rows.map(|e| e.category).collect::<Vec<_>>()
    };
    let moved = [Some(PAYMENT.to_owned()), Some(TRANSFER.to_owned())];
    for card_first in [true, false] {
        let db = db();
        let chequing = account(&db, "Chequing", Kind::Chequing, 100_000);
        let card = account(&db, "Visa", Kind::Card, 80_000);
        if card_first {
            bring(&db, card, &to_card);
            assert_eq!(seen(&db, chequing, &from_chequing).rows[0].category, moved[0]);
        }
        let mut decided = said(None, false);
        decided
            .rows
            .insert(1, said(Some(TRANSFER), false).rows.remove(&0).unwrap());
        bring_with(&db, chequing, &from_chequing, &decided);
        if !card_first {
            bring(&db, card, &to_card);
        }
        assert_eq!(is(&db), moved);
        assert_eq!((balance(&db, chequing), balance(&db, card)), (50_000, -60_000));
        assert_eq!(entries(&db).len(), 3);
    }
}

#[test]
fn a_transfer_that_can_be_for_a_card_is_asked_about() {
    let db = db();
    let chequing = account(&db, "Chequing", Kind::Chequing, 100_000);
    let rows = [row("02-10", "Online Banking transfer - 1234", -20_000)];
    let is = |bank| preview(&db, chequing, bank, &rows).unwrap().rows.remove(0).category;
    assert_eq!(is(Bank::Rbc).as_deref(), Some(TRANSFER));
    let card = account(&db, "RBC Visa", Kind::Card, 80_000);
    assert_eq!(is(Bank::Rbc), None);
    assert_eq!(is(Bank::Cibc).as_deref(), Some(TRANSFER));
    // Its own file says that it wasn't paid in those days.
    bring(&db, card, &[row("02-01", "SOBEYS", -100), row("02-16", "SOBEYS", -100)]);
    assert_eq!(is(Bank::Rbc).as_deref(), Some(TRANSFER));
}

#[test]
fn what_only_one_file_has_happens_to_the_other_account_too() {
    let db = db();
    let chequing = account(&db, "Chequing", Kind::Chequing, 100_000);
    let savings = account(&db, "Savings", Kind::Savings, 50_000);
    let card = account(&db, "Visa", Kind::Card, 80_000);
    let there = || (balance(&db, chequing), balance(&db, savings), balance(&db, card));
    // What was paid before the balance was typed is in it.
    let paid = |day, cents| row(day, "PAYMENT - THANK YOU", cents);
    bring(&db, card, &[paid("02-01", 1000), paid("02-10", 20_000)]);
    assert_eq!(there(), (80_000, 50_000, -60_000));
    // Then the other bank says so too.
    let sent = |day, cents| row(day, "Online Banking transfer - 1234", cents);
    let mut decided = said(None, false);
    decided
        .rows
        .insert(1, said(Some(TRANSFER), false).rows.remove(&0).unwrap());
    bring_with(
        &db,
        chequing,
        &[sent("02-09", -20_000), sent("02-12", -30_000)],
        &decided,
    );
    assert_eq!(there(), (50_000, 80_000, -60_000));
    assert_eq!(entries(&db).iter().filter(|e| !e.bank && e.day > d("02-04")).count(), 1);
    // The bank's file is there for those days, and doesn't have it.
    bring(&db, card, &[paid("02-11", 700)]);
    assert_eq!(there(), (50_000, 80_000, -59_300));
    // Deleting it deletes both.
    let last = entries(&db).into_iter().find(|e| e.cents == -30_000).unwrap();
    act(&db, Act::RemoveEntry(last.id), d("02-04"), at(90)).unwrap();
    assert_eq!(there(), (80_000, 50_000, -59_300));
}

#[test]
fn amounts_that_are_near_are_asked_about() {
    let db = db();
    let card = account(&db, "Card", Kind::Card, 0);
    for (cents, category) in [(4500, "Food"), (500, "Food"), (480, "Transport")] {
        spend(&db, cents, category, "02-05", 5);
    }
    let rows = [
        row("02-06", "BAO SANDWICH", -5085),
        row("02-06", "SOBEYS", -480),
        row("02-06", "GRT", -500),
        row("02-06", "UNIQLO", -9000),
    ];
    let all = seen(&db, card, &rows).rows;
    let was = |n: usize| {
        let by_hand = entries(&db).into_iter().find(|e| Some(e.id) == all[n].logged);
        (by_hand.map(|e| -e.cents), all[n].wrote, all[n].unsure)
    };
    assert_eq!(was(0), (Some(4500), Some(-4500), true));
    assert_eq!(all[0].category.as_deref(), Some("Food"));
    // The same amount is the same purchase, whatever a place usually is.
    assert_eq!((was(1), was(2)), ((Some(480), None, false), (Some(500), None, false)));
    assert_eq!(was(3), (None, None, false));
    // What the bank says is what it cost.
    bring(&db, card, &rows);
    assert_eq!(balance(&db, card), -5085 - 480 - 500 - 9000);
    assert!(entries(&db).iter().all(|e| e.bank));
    // Something else for about as much is something else.
    spend(&db, 2000, "Transport", "02-10", 6);
    assert_eq!(seen(&db, card, &[row("02-10", "SOBEYS", -2100)]).rows[0].logged, None);
}

#[test]
fn what_was_ticked_is_found_by_what_it_is() {
    let db = db();
    let chequing = account(&db, "Chequing", Kind::Chequing, 100_000);
    let card = account(&db, "Visa", Kind::Card, 80_000);
    tick(&db, "pay", "02-05", 230_000, 5);
    tick(&db, &format!("card {card}"), "02-12", 7000, 6);
    spend(&db, 7100, "Food", "02-04", 7);
    let rows = [
        row("02-05", "SOBEYS", -7000),
        row("02-05", "ONLINE BANKING PAYMENT VISA", -7100),
        row("02-08", "PAYROLL DEPOSIT", 231_245),
    ];
    let all = seen(&db, chequing, &rows).rows;
    let was: Vec<_> = all.iter().map(|r| (r.logged.is_some(), r.wrote, r.unsure)).collect();
    assert_eq!(
        was,
        [
            (true, Some(-7100), true),
            (true, Some(-7000), false),
            (true, Some(230_000), false)
        ]
    );
    bring(&db, chequing, &rows);
    assert_eq!(balance(&db, chequing), 100_000 - 7000 - 7100 + 231_245);
    // The card got as much as was sent.
    assert_eq!(balance(&db, card), -80_000 + 7100);
}

#[test]
fn what_the_file_does_not_have_is_shown() {
    let db = db();
    let chequing = account(&db, "Chequing", Kind::Chequing, 100_000);
    let card = account(&db, "Visa", Kind::Card, 80_000);
    spend(&db, 500, "Food", "02-05", 5);
    spend(&db, 1300, "Dates", "02-06", 6);
    spend(&db, 900, "Food", "02-09", 7);
    tick(&db, &format!("card {card}"), "02-12", 7000, 8);
    let rows = [
        row("02-04", "GRT", -350),
        row("02-05", "SOBEYS", -500),
        row("02-07", "GRT", -350),
    ];
    let missing = |id| -> Vec<Cents> { seen(&db, id, &rows).missing.iter().map(|e| e.cents).collect() };
    // It could be from chequing or from a card, so a card's file doesn't say.
    assert_eq!((missing(chequing), missing(card)), (vec![-1300, -7000], vec![7000]));
    let gone: Vec<i64> = seen(&db, chequing, &rows).missing.iter().map(|e| e.id).collect();
    let decided = Decided {
        gone,
        ..Decided::default()
    };
    let step = bring_with(&db, chequing, &rows, &decided);
    // The other half went too.
    assert_eq!(balance(&db, card), -80_000);
    assert_eq!(balance(&db, chequing), 100_000 - 500 - 350 - 900);
    undo(&db, step, at(70)).unwrap();
    assert_eq!(balance(&db, card), -73_000);
}

#[test]
fn how_much_there_is_after_a_file_is_known_before_and_can_be_typed() {
    let db = db();
    let card = account(&db, "Visa", Kind::Card, 80_000);
    spend(&db, 500, "Food", "02-05", 5);
    // Those of the day that the balance was typed can be in it or not.
    let rows = [row("02-04", "UNIQLO", -9000), row("02-06", "SOBEYS", -520)];
    let before = entries(&db);
    let after = |decided: &Decided| after(&db, card, RBC, &rows, decided, d("02-07"), at(60)).unwrap();
    assert_eq!(after(&Decided::default()), 80_520);
    assert_eq!(entries(&db), before);
    let typed = Decided {
        balance: Some(89_520),
        ..Decided::default()
    };
    assert_eq!(after(&typed), 89_520);
    import(&db, card, RBC, &rows, &typed, d("02-07"), at(60)).unwrap();
    assert_eq!(balance(&db, card), -89_520);
    let set = all::<Account>(&db).unwrap().remove(0);
    assert_eq!((set.on, set.name.as_str(), set.file), (d("02-07"), "Visa", Some(RBC)));
    // What is shown before saving can be given back as it is.
    let rows = [row("02-08", "SOBEYS", -1000)];
    let shown = files::after(&db, card, RBC, &rows, &Decided::default(), d("02-08"), at(70)).unwrap();
    let same = Decided {
        balance: Some(shown),
        ..Decided::default()
    };
    import(&db, card, RBC, &rows, &same, d("02-08"), at(70)).unwrap();
    assert_eq!((shown, balance(&db, card)), (90_520, -90_520));
}

#[test]
fn a_slip_is_not_the_most_that_was_ever_owed() {
    let db = db();
    let id = account(&db, "Visa", Kind::Card, 2_300_000);
    let type_it = |balance, day: &str| {
        let again = Act::Account {
            id: Some(id),
            name: "Visa".into(),
            kind: Kind::Card,
            balance: Some(balance),
            rate: 0,
            minimum: 0,
            due: 1,
        };
        act(&db, again, d(day), at(30)).unwrap();
        all::<Account>(&db).unwrap()[0].most
    };
    assert_eq!(type_it(230_000, "02-04"), 230_000);
    assert_eq!(type_it(210_000, "02-20"), 230_000);
    assert_eq!(type_it(2_050_000, "03-01"), 2_050_000);
    assert_eq!(type_it(205_000, "03-01"), 230_000);
    // What was bought since counts too.
    let buy = Act::Spend {
        name: "Laptop".into(),
        cents: 90_000,
        category: "Other".into(),
        day: d("03-02"),
        account: Some(id),
    };
    act(&db, buy, d("03-02"), at(90)).unwrap();
    assert_eq!(type_it(100_000, "03-20"), 295_000);
}

#[test]
fn a_tick_joins_what_the_bank_already_has() {
    let db = db();
    let chequing = account(&db, "Chequing", Kind::Chequing, 100_000);
    let card = account(&db, "CIBC", Kind::Card, 80_000);
    let bill = Act::Bill {
        id: None,
        text: "Phone $45 on the 14th".into(),
    };
    act(&db, bill, d("02-04"), at(2)).unwrap();
    let phone = all::<Bill>(&db).unwrap()[0].id;
    let rows = [row("02-10", "VISA CIBC", -20_000), row("02-13", "FIZZ MOBILE", -4500)];
    bring(&db, chequing, &rows);
    assert_eq!((balance(&db, chequing), balance(&db, card)), (75_500, -80_000));
    // Only the card has it now, since chequing had it before.
    tick(&db, &format!("card {card}"), "02-12", 20_000, 70);
    tick(&db, &format!("bill {phone}"), "02-14", 4500, 71);
    assert_eq!((balance(&db, chequing), balance(&db, card)), (75_500, -60_000));
    let joined: Vec<_> = entries(&db).into_iter().filter(|e| e.bank).collect();
    assert!(joined.iter().all(|e| e.pays.is_some()));
    assert_eq!(joined[1].category.as_deref(), Some(BILLS));
    // The next one is another one, also if one of that much left long before.
    bring(&db, chequing, &[row("02-15", "VISA CIBC", -20_000)]);
    assert_eq!((balance(&db, chequing), balance(&db, card)), (55_500, -60_000));
    tick(&db, &format!("card {card}"), "03-12", 20_000, 72);
    assert_eq!((balance(&db, chequing), balance(&db, card)), (35_500, -40_000));
}

#[test]
fn the_term_that_the_cards_are_paid_off_by_can_be_set() {
    let db = db();
    let is = || all::<Basics>(&db).unwrap()[0].graduation;
    act(
        &db,
        Act::Payments {
            work: Some(5),
            study: None,
        },
        d("02-04"),
        at(1),
    )
    .unwrap();
    act(&db, Act::Graduation(Some(1281)), d("02-04"), at(2)).unwrap();
    assert_eq!((is(), all::<Basics>(&db).unwrap()[0].work), (Some(1281), Some(5)));
    act(&db, Act::Graduation(None), d("02-04"), at(3)).unwrap();
    assert_eq!(is(), None);
}

#[test]
fn a_transfer_that_was_for_the_card_after_all_did_not_reach_savings() {
    let db = db();
    let chequing = account(&db, "Chequing", Kind::Chequing, 100_000);
    let savings = account(&db, "Savings", Kind::Savings, 50_000);
    let card = account(&db, "Visa", Kind::Card, 80_000);
    let there = || (balance(&db, chequing), balance(&db, savings), balance(&db, card));
    let sent = row("02-10", "Online Banking transfer - 1234", -20_000);
    bring(&db, chequing, std::slice::from_ref(&sent));
    assert_eq!(there(), (80_000, 70_000, -80_000));
    bring(&db, card, &[row("02-11", "PAYMENT - THANK YOU", 20_000)]);
    assert_eq!(there(), (80_000, 50_000, -60_000));
    // As if it had been said by hand.
    let id = entries(&db).iter().find(|e| e.name == sent.name).unwrap().id;
    for (category, savings) in [("Food", 50_000), (TRANSFER, 70_000), ("Food", 50_000)] {
        let db = self::db();
        let chequing = account(&db, "Chequing", Kind::Chequing, 100_000);
        let to = account(&db, "Savings", Kind::Savings, 50_000);
        bring(&db, chequing, std::slice::from_ref(&sent));
        let id = entries(&db).iter().find(|e| e.bank).unwrap().id;
        for c in ["Food", category] {
            act(&db, Act::Category(id, c.into()), d("02-04"), at(70)).unwrap();
        }
        assert_eq!(
            (balance(&db, chequing), balance(&db, to)),
            (80_000, savings),
            "{category}"
        );
    }
    assert!(id > 0);
}

#[test]
fn with_two_savings_accounts_nobody_knows_which() {
    let db = db();
    let chequing = account(&db, "Chequing", Kind::Chequing, 100_000);
    for name in ["Savings", "Trip"] {
        account(&db, name, Kind::Savings, 50_000);
    }
    bring(
        &db,
        chequing,
        &[row("02-10", "Online Banking transfer - 1234", -20_000)],
    );
    assert_eq!(entries(&db).len(), 1);
}

#[test]
fn what_was_written_by_hand_says_what_a_place_is() {
    let db = db();
    let card = account(&db, "Card", Kind::Card, 0);
    spend(&db, 1250, "Dates", "02-05", 5);
    bring(&db, card, &[row("02-05", "ACTIVITY 4471", -1250)]);
    let next = seen(&db, card, &[row("02-20", "ACTIVITY 9901", -900)]).rows.remove(0);
    assert_eq!(next.category.as_deref(), Some("Dates"));
    // It doesn't change what is known.
    spend(&db, 700, "Dates", "02-06", 6);
    bring(&db, card, &[row("02-06", "SOBEYS", -700)]);
    let next = seen(&db, card, &[row("02-20", "SOBEYS", -900)]).rows.remove(0);
    assert_eq!(next.category.as_deref(), Some("Food"));
}

#[test]
fn a_name_can_begin_with_an_accent() {
    let of = |day| Entry {
        id: 1,
        account: None,
        day: d(day),
        name: "ÉPICERIE BIO".into(),
        cents: -2000,
        category: None,
        bank: true,
        logged: None,
        pays: None,
        alone: None,
        saved: 0,
    };
    let found = repeating(&[of("01-08"), of("02-08")], &[], &[], d("02-10"));
    assert_eq!(found[0].text, "Épicerie bio $20.00 on the 8th");
}

#[test]
fn two_payments_in_a_week_are_two() {
    let db = db();
    let chequing = account(&db, "Chequing", Kind::Chequing, 100_000);
    let card = account(&db, "Visa", Kind::Card, 80_000);
    bring(&db, card, &[row("02-10", "PAYMENT - THANK YOU", 20_000)]);
    bring(&db, chequing, &[row("02-09", "VISA CIBC", -20_000)]);
    assert_eq!((balance(&db, chequing), balance(&db, card)), (80_000, -60_000));
    bring(&db, card, &[row("02-13", "PAYMENT - THANK YOU", 20_000)]);
    assert_eq!((balance(&db, chequing), balance(&db, card)), (60_000, -40_000));
}

#[test]
fn a_payday_before_the_first_one_of_its_term_is_the_first() {
    let db = db();
    let term = TermPlan {
        id: 1271,
        doing: Doing::Work,
        tuition: 0,
        tuition_paid: false,
        osap: 0,
        grant: 0,
        osap_sure: false,
        pay: 150_000,
        pay_sure: true,
        rent: 0,
        rent_mine: false,
        tuition_due: None,
        payday: Some(d("02-19")),
    };
    act(&db, Act::Term(term), d("02-04"), at(1)).unwrap();
    let type_in = |day: &str, emergency, minute| {
        let payday = Some(d(day));
        let basics = Act::Basics {
            payday,
            emergency,
            emergency_goal: 0,
        };
        let step = act(&db, basics, d("02-04"), at(minute)).unwrap();
        (step, all::<TermPlan>(&db).unwrap()[0].payday)
    };
    let (step, first) = type_in("02-12", 0, 2);
    assert_eq!(first, Some(d("02-12")));
    undo(&db, step, at(3)).unwrap();
    assert_eq!(all::<TermPlan>(&db).unwrap()[0].payday, Some(d("02-19")));
    // A later one is only one of them, and one that was there before says nothing new.
    assert_eq!(type_in("03-05", 0, 4).1, Some(d("02-19")));
    type_in("02-12", 0, 5);
    let typed = TermPlan {
        payday: Some(d("02-26")),
        ..all::<TermPlan>(&db).unwrap().remove(0)
    };
    act(&db, Act::Term(typed), d("02-04"), at(6)).unwrap();
    assert_eq!(type_in("02-12", 5_000, 7).1, Some(d("02-26")));
}

#[test]
fn how_often_a_bill_comes_can_be_changed() {
    let db = db();
    let text = "Co-op fee $700 May 25".to_owned();
    act(&db, Act::Bill { id: None, text }, d("02-04"), at(1)).unwrap();
    let id = all::<Bill>(&db).unwrap()[0].id;
    let set = |every, minute| {
        act(&db, Act::Every(id, every), d("02-04"), at(minute)).unwrap();
        let bill = all::<Bill>(&db).unwrap().remove(0);
        let r = bill.read();
        assert_eq!(
            (r.title.as_str(), r.cents, r.first),
            ("Co-op fee", Some(70_000), Some(d("05-25")))
        );
        assert_eq!(r.every, every);
        bill.text
    };
    assert_eq!(set(Every::Once, 2), "Co-op fee $700 May 25 once");
    assert_eq!(set(Every::Year, 3), "Co-op fee $700 May 25 yearly");
    assert_eq!(set(Every::Month, 4), "Co-op fee $700 May 25");
    // However it was typed.
    let text = "Co-op fee $700/yr May 25".to_owned();
    act(&db, Act::Bill { id: Some(id), text }, d("02-04"), at(5)).unwrap();
    assert_eq!(set(Every::Once, 6), "Co-op fee $700 May 25 once");
}
