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
        balance,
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
fn bring(db: &Connection, id: i64, rows: &[Row]) {
    import(db, id, RBC, rows, &BTreeMap::new(), at(60)).unwrap();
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
    // A new name changes no balance, a new balance starts over.
    let again = |name: &str, balance| Act::Account {
        id: Some(id),
        name: name.into(),
        kind: Kind::Chequing,
        balance,
        rate: 0,
        minimum: 0,
        due: 1,
    };
    act(&db, again("Main", 34_750), d("02-06"), at(3000)).unwrap();
    assert_eq!(
        (balance(&db, id), all::<Account>(&db).unwrap()[0].on),
        (34_750, d("02-04"))
    );
    act(&db, again("Main", 40_000), d("02-06"), at(3001)).unwrap();
    assert_eq!(balance(&db, id), 40_000);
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
    let seen = preview(&db, Kind::Card, Some(id), &more).unwrap();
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
    let seen = preview(&db, Kind::Card, Some(card), &rows).unwrap().rows;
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
        preview(&db, Kind::Card, Some(card), &[row(day, "PLACE", -900)])
            .unwrap()
            .rows
            .remove(0)
    };
    assert!(one("02-14").logged.is_none() && one("02-13").unsure);
    let separate = BTreeMap::from([(
        0,
        Given {
            category: None,
            separate: true,
        },
    )]);
    import(&db, card, RBC, &[row("02-10", "PLACE", -900)], &separate, at(70)).unwrap();
    assert_eq!(super::all::<Entry>(&db).unwrap().len(), 5);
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
    let guess = |kind, name: &str, cents| {
        preview(&db, kind, None, &[row("02-05", name, cents)])
            .unwrap()
            .rows
            .remove(0)
            .category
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
    ] {
        assert_eq!(guess(kind, name, cents).as_deref(), is, "{name}");
    }
    let card = account(&db, "Card", Kind::Card, 0);
    let given = BTreeMap::from([(
        0,
        Given {
            category: Some("Dates".into()),
            separate: false,
        },
    )]);
    import(&db, card, RBC, &[row("02-05", "ACTIVITY 4471", -2200)], &given, at(5)).unwrap();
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
        &BTreeMap::new(),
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
