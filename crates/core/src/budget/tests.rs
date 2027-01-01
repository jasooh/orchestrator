use super::*;
use crate::statement::{Bank, Row};
use crate::store;

fn d(day: &str) -> NaiveDate {
    let day = if day.len() == 5 {
        format!("2027-{day}")
    } else {
        day.into()
    };
    day.parse().unwrap()
}
const TODAY: &str = "02-04";

/// Winter 2027, a study term, with the amounts of the mockups.
fn student() -> Connection {
    let db = store::open(std::path::Path::new(":memory:"), &store::Key([0; 32])).unwrap();
    begin(&db).unwrap();
    let account = |name: &str, kind, balance, rate, minimum, due| Act::Account {
        id: None,
        name: name.into(),
        kind,
        balance: Some(balance),
        rate,
        minimum,
        due,
    };
    go(&db, account("Chequing", Kind::Chequing, 36_100, 0, 0, 1));
    go(&db, account("Savings", Kind::Savings, 230_000, 0, 0, 1));
    go(&db, account("RBC", Kind::Card, 235_000, 2299, 7000, 12));
    go(&db, account("CIBC", Kind::Card, 129_000, 2099, 5000, 15));
    for text in [
        "Spotify $12 on the 8th",
        "Phone plan $45 on the 14th",
        "iCloud $3 on the 20th",
    ] {
        go(
            &db,
            Act::Bill {
                id: None,
                text: text.into(),
            },
        );
    }
    go(
        &db,
        Act::Basics {
            payday: Some(d("02-18")),
            emergency: 0,
            emergency_goal: 100_000,
        },
    );
    for (line, monthly) in all::<Line>(&db)
        .unwrap()
        .into_iter()
        .zip([20_000, 12_000, 6000, 12_000])
    {
        go(
            &db,
            Act::Line {
                id: Some(line.id),
                name: line.name,
                monthly,
            },
        );
    }
    plan(&db, "1271", |p| (p.tuition, p.tuition_paid) = (480_000, true));
    db
}
fn now() -> DateTime<Utc> {
    noon(d(TODAY))
}
fn go(db: &Connection, a: Act) {
    act(db, a, d(TODAY), now()).unwrap();
}
fn plan(db: &Connection, code: &str, with: impl FnOnce(&mut TermPlan)) {
    let term = Term::from_code(code).unwrap();
    let doing = if ["1275", "1281"].contains(&code) {
        Doing::Work
    } else {
        Doing::Study
    };
    let mut p = unplanned(term, doing);
    with(&mut p);
    go(db, Act::Term(p));
}
fn view(db: &Connection) -> View {
    on(db, TODAY)
}
fn on(db: &Connection, day: &str) -> View {
    Books::read(db).unwrap().view(d(day))
}
/// Types what is in an account, or owed on it, on some day.
fn typed(db: &Connection, day: &str, name: &str, cents: Cents) {
    typed_at(db, d(day), name, cents, noon(d(day)));
}
fn typed_at(db: &Connection, day: NaiveDate, name: &str, cents: Cents, at: DateTime<Utc>) {
    let a = all::<Account>(db)
        .unwrap()
        .into_iter()
        .find(|a| a.name == name)
        .unwrap();
    let again = Act::Account {
        id: Some(a.id),
        name: a.name,
        kind: a.kind,
        balance: Some(cents),
        rate: a.rate,
        minimum: a.minimum,
        due: a.due,
    };
    act(db, again, day, at).unwrap();
}
fn spend(db: &Connection, cents: Cents, category: &str, day: &str, account: Option<i64>) {
    let (name, category) = ("".into(), category.into());
    let spend = Act::Spend {
        name,
        cents,
        category,
        day: d(day),
        account,
    };
    act(db, spend, d(day), noon(d(day))).unwrap();
}
fn id(db: &Connection, name: &str) -> i64 {
    all::<Account>(db)
        .unwrap()
        .into_iter()
        .find(|a| a.name == name)
        .unwrap()
        .id
}

#[test]
fn left_to_spend_is_the_budget_until_payday_once_bills_are_paid() {
    let db = student();
    let v = view(&db);
    // $177 of bills and $250 for two weeks: $66 more than there is.
    assert_eq!(
        (v.payday, v.until, v.chequing, v.due, v.aside, v.left),
        (d("02-18"), d("02-18"), 36_100, 17_700, -6600, 25_000)
    );
    assert_eq!(
        listed(&v)[..5],
        [
            ("From savings", d("02-04"), 6600),
            ("Spotify", d("02-08"), -1200),
            ("RBC", d("02-12"), -7000),
            ("Phone plan", d("02-14"), -4500),
            ("CIBC", d("02-15"), -5000),
        ]
    );
    let next = &v.coming[5];
    assert_eq!(
        (next.name.as_str(), next.day, &next.what),
        ("From savings", d("02-18"), &None)
    );
    let at = |day| v.forecast.iter().find(|f| f.0 == d(day)).unwrap().1;
    assert_eq!(
        (at("02-04"), at("02-07"), at("02-08"), at("02-17"), at("02-18")),
        (36_100, 42_700, 41_500, 25_000, 25_000 + next.cents)
    );
    // What is spent comes off it, and moving money changes nothing.
    let v = tick(&db, "02-04", "From savings");
    assert_eq!((v.chequing, v.savings, v.aside, v.left), (42_700, 223_400, 0, 25_000));
    spend(&db, 4000, "Food", "02-06", None);
    assert_eq!(on(&db, "02-06").left, 21_000);
}

#[test]
fn a_bill_counts_until_it_is_paid() {
    let db = student();
    let bill = all::<Bill>(&db).unwrap()[0].id;
    // Late: still counted, and first.
    let late = on(&db, "02-09");
    assert!(late.coming[0].late && late.coming[0].name == "Spotify");
    assert_eq!((late.due, late.left), (17_700, 25_000));
    let pay = |what: String, day: &str, cents| {
        act(
            &db,
            Act::Pay {
                what,
                due: d(day),
                cents,
            },
            d("02-09"),
            noon(d("02-09")),
        )
        .unwrap()
    };
    pay(format!("bill {bill}"), "02-08", 1200);
    let v = on(&db, "02-09");
    assert_eq!((v.due, v.chequing, v.left), (16_500, 34_900, 25_000));
    pay(format!("card {}", id(&db, "RBC")), "02-12", 7000);
    let v = on(&db, "02-10");
    assert_eq!((v.due, v.left, v.debt.now), (9500, 25_000, 364_000 - 7000));
    // The next month's are new ones.
    assert!(on(&db, "03-06")
        .coming
        .iter()
        .any(|c| c.name == "Spotify" && c.day == d("03-08")));
    // The bank file says that it was paid.
    let rows = [Row {
        day: d("02-15"),
        name: "PHONE PLAN CO".into(),
        cents: -4500,
    }];
    import(
        &db,
        id(&db, "Chequing"),
        (Bank::Rbc, None),
        &rows,
        &Decided::default(),
        d("02-15"),
        now(),
    )
    .unwrap();
    assert!(!on(&db, "02-16").coming.iter().any(|c| c.name == "Phone plan"));
}

fn next(b: &Books, day: NaiveDate) -> NaiveDate {
    b.paydays(day, day + Days::new(300))[0]
}

#[test]
fn paydays_come_every_two_weeks_and_never_on_a_weekend() {
    let db = student();
    let mut b = Books::read(&db).unwrap();
    assert_eq!(b.paydays(d("02-04"), d("03-20")), [d("02-18"), d("03-04"), d("03-18")]);
    // On the day itself, the next one is meant. None come before the first.
    assert_eq!((next(&b, d("02-18")), next(&b, d("01-01"))), (d("03-04"), d("02-18")));
    b.basics.payday = Some(d("02-20")); // a Saturday
    assert_eq!(b.paydays(d("02-04"), d("03-20")), [d("02-19"), d("03-05"), d("03-19")]);
    assert_eq!(next(&b, d("02-19")), d("03-05"));
    b.basics.payday = Some(d("02-21")); // a Sunday
    assert_eq!(
        (next(&b, d("02-18")), next(&b, d("02-19")), next(&b, d("02-20"))),
        (d("02-19"), d("03-05"), d("03-05"))
    );
    b.basics.payday = None;
    for day in d("01-01").iter_days().take(400) {
        let next = next(&b, day);
        assert!(next > day && next.weekday() == Weekday::Fri, "{day} {next}");
    }
}

#[test]
fn a_study_term_lives_from_savings() {
    let db = student();
    let goal = |text: &str| {
        let text = text.into();
        go(&db, Act::Goal { id: None, text });
    };
    goal("Shoes $140 by Apr 1");
    let v = view(&db);
    assert_eq!((v.monthly_bills, v.minimums), (6000, 12_000));
    // By February 18 all but today's $17.85 is spent. Until March 4 there is $3
    // for iCloud, and $244.81 to spend. Of the savings, whole dollars.
    let e = &v.each;
    assert_eq!((e.chequing, e.bills, e.from_savings), (1785, 300, 23_000));
    assert_eq!((v.goals[0].each, e.goals, e.left), (Some(3500), 3500, 24_481 - 3500));
    assert!(v.goals_fit);
    goal("Car $9,000 by Mar 1");
    assert!(!view(&db).goals_fit);
    goal("Someday $500");
    assert_eq!(view(&db).goals[2].each, None);
}

#[test]
fn nothing_counts_until_it_is_sure() {
    let db = student();
    plan(&db, "1275", |p| p.pay = 125_000);
    plan(&db, "1279", |p| (p.tuition, p.osap) = (480_000, 200_000));
    let v = on(&db, "05-05");
    assert_eq!((v.each.pay, v.next_study.as_ref().unwrap().parts[0].2), (0, 480_000));
    assert!(v.terms[1].short > 0);
    // Said in every term before it too, and that it is only not sure yet.
    let short = v.terms[0].ahead.as_ref().unwrap();
    assert_eq!((short.term.as_str(), short.unsure), ("Spring 2027", true));
    plan(&db, "1275", |p| (p.pay, p.pay_sure) = (125_000, true));
    plan(&db, "1279", |p| {
        (p.tuition, p.osap, p.osap_sure) = (480_000, 200_000, true)
    });
    let v = on(&db, "05-05");
    let need = v.next_study.as_ref().unwrap();
    assert_eq!((need.name.as_str(), need.parts[0].2), ("Fall 2027", 280_000));
    // A new job doesn't pay in its first two weeks, unless it is known to.
    assert_eq!((v.payday, v.each.pay), (d("05-13"), 0));
    let v = on(&db, "05-14");
    assert_eq!((v.payday, v.each.pay), (d("05-27"), 125_000));
    plan(&db, "1275", |p| {
        (p.pay, p.pay_sure, p.payday) = (125_000, true, Some(d("05-07")))
    });
    let v = on(&db, "05-05");
    assert_eq!((v.payday, v.each.pay), (d("05-07"), 125_000));
    assert_eq!(on(&db, "05-07").payday, d("05-21"));
}

/// May 20 of a work term that pays from May 27 on, with a study term after it.
fn working() -> Connection {
    let db = student();
    plan(&db, "1275", |p| (p.pay, p.pay_sure) = (125_000, true));
    plan(&db, "1279", |p| p.tuition = 280_000);
    for name in ["RBC", "CIBC"] {
        tick(&db, "05-16", name);
    }
    for (name, cents) in [
        ("Chequing", 30_000),
        ("Savings", 220_000),
        ("RBC", 235_000),
        ("CIBC", 129_000),
    ] {
        typed(&db, "05-20", name, cents);
    }
    db
}

#[test]
fn a_work_term_pays_bills_then_next_term_then_cards() {
    let db = working();
    let v = on(&db, "05-20");
    let (e, need) = (&v.each, v.next_study.as_ref().unwrap());
    // Without pay from September 2 to January 20, and 7 paydays before that.
    let parts: Vec<_> = need.parts.iter().map(|p| (p.0.as_str(), p.2)).collect();
    assert_eq!(
        parts[..3],
        [("Tuition", 280_000), ("Card payments", 60_000), ("Bills", 29_700)]
    );
    assert_eq!(
        (need.total, need.saved, need.paydays, need.each),
        (598_679, 220_000, 7, 54_100)
    );
    // Until June 10 there is Spotify, and $230.65 to spend.
    assert_eq!((e.pay, e.bills, e.next_term, e.emergency), (125_000, 1200, 54_100, 0));
    assert!(e.cards > 0 && (23_064..23_165).contains(&e.left), "{e:?}");
    // Too little for everything: the cards go without, then the next term.
    plan(&db, "1275", |p| (p.pay, p.pay_sure) = (50_000, true));
    let e = on(&db, "05-20").each;
    assert!(e.next_term > 0 && e.next_term < 54_100 && e.cards == 0, "{e:?}");
    // Without debt it goes to the emergency fund.
    for name in ["RBC", "CIBC"] {
        go(&db, Act::RemoveAccount(id(&db, name)));
    }
    plan(&db, "1275", |p| (p.pay, p.pay_sure) = (200_000, true));
    let e = on(&db, "05-20").each;
    assert!(e.cards == 0 && e.emergency > 0);
}

#[test]
fn study_terms_in_a_row_are_added_together() {
    let db = student();
    plan(&db, "1279", |p| p.tuition = 300_000);
    plan(&db, "1281", |p| (p.doing, p.tuition) = (Doing::Study, 310_000));
    plan(&db, "1285", |p| p.doing = Doing::Work);
    let need = on(&db, "05-05").next_study.unwrap();
    // From September 2 to May 25, when the job after it pays for the first time.
    assert_eq!(
        (need.name.as_str(), need.total),
        (
            "Fall 2027 and Winter 2028",
            610_000 + 9 * 12_000 + 9 * 6000 + 8 * 50_000 + 38_709 - 1666
        )
    );
    assert_eq!(need.parts.iter().map(|p| p.2).sum::<Cents>(), need.total);
    assert_eq!(need.parts.iter().map(|p| p.1).sum::<Cents>(), need.saved);
}

#[test]
fn terms_that_were_not_planned_are_guessed() {
    let db = student();
    let v = view(&db);
    let doing: Vec<_> = v
        .terms
        .iter()
        .map(|t| (t.name.as_str(), t.plan.doing, t.planned))
        .collect();
    assert_eq!(
        doing,
        [
            ("Winter 2027", Doing::Study, true),
            ("Spring 2027", Doing::Work, false),
            ("Fall 2027", Doing::Study, false),
            ("Winter 2028", Doing::Work, false),
            ("Spring 2028", Doing::Study, false),
        ]
    );
    assert_eq!(v.terms[2].plan.tuition, 480_000);
    // Five weeks before a term it is asked about, while tuition isn't due yet.
    let asked = |day| on(&db, day).new_term;
    assert_eq!((asked("03-26"), asked("03-27").as_deref()), (None, Some("1275")));
    assert_eq!(asked("05-20").as_deref(), Some("1275"));
    // In a work term, what the study term after it costs has to be known at once.
    plan(&db, "1275", |p| p.pay = 125_000);
    assert_eq!(asked("05-20").as_deref(), Some("1279"));
    plan(&db, "1279", |p| p.tuition = 480_000);
    assert_eq!(asked("05-20"), None);
}

fn cards(of: &[(i64, Cents, i64, Cents)]) -> Cards {
    let card = |&(id, owed, rate, minimum)| ahead::Card {
        id,
        owed,
        rate,
        minimum,
        due: 15,
        accrued: 0,
    };
    Cards(of.iter().map(card).collect())
}

#[test]
fn an_extra_payment_goes_to_the_highest_rate_first() {
    let mut two = cards(&[(1, 10_000, 1200, 1000), (2, 3000, 2400, 1000)]);
    assert_eq!((two.owed(), two.minimums(), two.first()), (13_000, 2000, Some(2)));
    assert_eq!(two.split(5000), [(2, 3000), (1, 2000)]);
    assert_eq!((two.extra(5000), two.owed(), two.minimums()), (5000, 8000, 1000));
    // No more than there is.
    assert_eq!((two.extra(90_000), two.owed(), two.first()), (8000, 0, None));
}

#[test]
fn a_debt_that_interest_keeps_alive_is_never_paid_off() {
    // 24% of $1,000 is $240 a year.
    let p = least(cards(&[(1, 100_000, 2400, 1500)]), d(TODAY), &[]);
    assert_eq!((p.free, p.curve.len()), (None, 61));
    // $500 on February 15 and on March 15. Interest is by the day: $11.18 for
    // February from today on, $4.83 for March.
    let p = least(cards(&[(1, 100_000, 2400, 50_000)]), d(TODAY), &[]);
    let curve = [
        (d("02-04"), 100_000),
        (d("03-01"), 51_118),
        (d("04-01"), 1601),
        (d("04-15"), 0),
    ];
    assert_eq!(p.curve, curve);
    assert_eq!((p.free, p.months, p.interest), (Some(d("04-15")), 3, 1118 + 483));
    // One that is paid already isn't paid twice.
    let p = least(cards(&[(1, 100_000, 2400, 50_000)]), d(TODAY), &[(1, d("02-15"))]);
    assert_eq!(p.free, Some(d("05-15")));
    assert_eq!(least(cards(&[]), d(TODAY), &[]).months, 0);
}

#[test]
fn paying_more_ends_sooner_and_costs_less() {
    let db = student();
    go(
        &db,
        Act::Payments {
            work: Some(65_000),
            study: Some(12_000),
        },
    );
    let v = view(&db);
    assert!(v.debt.planned.free < v.debt.minimum.free && v.debt.planned.interest < v.debt.minimum.interest);
    assert_eq!((v.debt.now, v.debt.most), (364_000, 364_000));
    // The graph of the terms says the same as the one of the debt.
    let end = v.terms[0].debt;
    assert_eq!(v.debt.planned.curve.iter().find(|c| c.0 == d("05-01")).unwrap().1, end);
    let books = Books::read(&db).unwrap();
    let (some, more) = (
        books.sooner(d(TODAY), 8000).unwrap(),
        books.sooner(d(TODAY), 80_000).unwrap(),
    );
    assert!(some > 0 && more > some, "{some} {more}");
    // Less than the minimum isn't possible.
    go(
        &db,
        Act::Payments {
            work: Some(0),
            study: Some(0),
        },
    );
    assert_eq!((view(&db).debt.work, view(&db).debt.study), (12_000, 12_000));
}

#[test]
fn spending_is_compared_with_the_months_before() {
    let db = student();
    let spend = |cents, category: &str, day: &str| spend(&db, cents, category, day, None);
    spend(2000, "Food", "02-01");
    spend(3000, "Food", "01-20");
    assert_eq!(
        view(&db).spending,
        [Spending {
            category: Some("Food".into()),
            cents: 5000,
            average: None
        }]
    );
    spend(9000, "Food", "2026-10-08");
    spend(500, "Dates", "02-02");
    let v = view(&db);
    assert_eq!(v.spending[0].average, Some(3000));
    assert_eq!(v.spending[1].average, Some(0));
    // The budget goes by the calendar month.
    assert_eq!(v.lines[0].spent, 2000);
}

#[test]
fn money_that_is_set_aside_is_not_left_to_spend() {
    let db = student();
    go(
        &db,
        Act::Goal {
            id: None,
            text: "Shoes $140 by Apr 1".into(),
        },
    );
    let goal = all::<Goal>(&db).unwrap()[0].id;
    go(&db, Act::Saved(goal, 6000));
    // In the savings account, where it is not for the term.
    let v = view(&db);
    assert_eq!((v.savings, v.left), (224_000, 25_000));
    // Without one it is in the chequing account. What is there has to pay for
    // the minimums until May.
    go(&db, Act::RemoveAccount(id(&db, "Savings")));
    let v = view(&db);
    assert_eq!((v.savings, v.aside, v.left), (0, 18_400, 0));
    let set = [("For later".to_owned(), 12_400), ("Goals".to_owned(), 6000)];
    assert_eq!(v.set, set);
}

#[test]
fn a_trial_is_asked_about_until_it_ends() {
    let db = student();
    go(
        &db,
        Act::Bill {
            id: None,
            text: "Gym $35 trial until Feb 11".into(),
        },
    );
    let v = view(&db);
    assert_eq!(
        (v.trials.len(), v.trials[0].ends, v.trials[0].title.as_str()),
        (1, d("02-11"), "Gym")
    );
    assert!(on(&db, "02-12").trials.is_empty());
    let id = v.trials[0].id;
    go(&db, Act::Trial(id, Trial::Cancel));
    assert!(view(&db).trials[0].cancel);
    go(&db, Act::Trial(id, Trial::Keep));
    assert!(view(&db).trials.is_empty());
}

#[test]
fn the_calendar_tells_no_names_or_amounts() {
    let db = student();
    plan(&db, "1275", |p| {
        (p.doing, p.tuition, p.tuition_due) = (Doing::Study, 480_000, Some(d("04-28")));
    });
    let calendar = |from: &str, to: &str, today: &str| {
        let books = Books::read(&db).unwrap();
        books.on_calendar(d(from), d(to), d(today))
    };
    assert_eq!(
        calendar("02-08", "02-18", TODAY),
        [
            (d("02-08"), "Bill due", false),
            (d("02-12"), "Card payment due", false),
            (d("02-14"), "Bill due", false),
            (d("02-15"), "Card payment due", false),
            (d("02-18"), "Transfer", false),
        ]
    );
    let end = calendar("04-28", "04-30", TODAY);
    assert!(end.contains(&(d("04-28"), "Tuition due", false)));
    assert!(end.contains(&(d("04-30"), "Tax return due", false)));
    // Today also has what should have been done by now, but not every bill.
    let late: Vec<_> = calendar("02-13", "02-13", "02-13");
    assert_eq!(late, [(d("02-13"), "Card payment late", false)]);
    tick(&db, "02-13", "RBC");
    assert_eq!(calendar("02-13", "02-13", "02-13"), []);
    assert_eq!(
        calendar("02-12", "02-12", "02-13"),
        [(d("02-12"), "Card payment due", true)]
    );
}

#[test]
fn there_are_alerts_about_what_is_still_to_do() {
    let db = student();
    go(&db, Act::Wait(8000));
    let trial = |text: &str| {
        let text = text.into();
        go(&db, Act::Bill { id: None, text });
        all::<Bill>(&db).unwrap().last().unwrap().id
    };
    // Whether it is cancelled or was never thought about: it isn't a bill yet.
    let id = trial("Gym $35 trial until Feb 8");
    go(&db, Act::Trial(id, Trial::Cancel));
    trial("Films $17 trial until Feb 9");
    plan(&db, "1275", |p| {
        (p.doing, p.tuition, p.tuition_due) = (Doing::Study, 480_000, Some(d("03-01")));
    });
    let say = |day: &str| Books::read(&db).unwrap().to_say(d(day));
    let here = say(TODAY);
    assert_eq!(
        here[..7],
        [
            (d("02-06"), Say::Purchase),
            (d("02-07"), Say::CheckIn),
            (d("02-08"), Say::Bill),
            (d("02-08"), Say::Trial),
            (d("02-09"), Say::Trial),
            (d("02-12"), Say::Card),
            (d("02-14"), Say::Bill),
        ]
    );
    assert!(here.contains(&(d("03-01"), Say::Tuition)) && here.contains(&(d("04-30"), Say::Tax)));
    // A payment that was forgotten is still there, a bill isn't.
    let late = say("02-16");
    assert_eq!(late[..2], [(d("02-12"), Say::Card), (d("02-15"), Say::Card)]);
    assert!(late.iter().all(|s| s.0 >= d("02-16") || s.1 == Say::Card));
    act(&db, Act::Filed(2026), d("03-01"), noon(d("03-01"))).unwrap();
    act(&db, Act::CheckedIn, d("03-07"), noon(d("03-07"))).unwrap();
    let done = say("03-07");
    assert!(done.contains(&(d("03-14"), Say::CheckIn)) && !done.contains(&(d("03-07"), Say::CheckIn)));
    assert!(done.contains(&(d("2028-04-30"), Say::Tax)));
    // Someone who has nothing in Money isn't asked for anything.
    let db = store::open(std::path::Path::new(":memory:"), &store::Key([0; 32])).unwrap();
    begin(&db).unwrap();
    assert_eq!(Books::read(&db).unwrap().to_say(d(TODAY)), []);
    assert_eq!(
        Books::read(&db).unwrap().on_calendar(d("02-01"), d("05-31"), d(TODAY)),
        []
    );
}

#[test]
fn a_refund_needs_a_category_too() {
    let db = student();
    let (name, day) = ("AMAZON.CA REFUND".to_string(), d("02-04"));
    let rows = [Row { day, name, cents: 6000 }];
    let of = (Bank::Rbc, None);
    let chequing = id(&db, "Chequing");
    import(&db, chequing, of, &rows, &Decided::default(), day, noon(day)).unwrap();
    let v = on(&db, "02-04");
    assert_eq!((v.uncategorized, v.entries[0].category.clone()), (1, None));
}

#[test]
fn there_is_a_check_in_from_every_sunday_until_it_is_done() {
    // From Thursday on.
    let db = student();
    spend(&db, 3000, "Food", "02-05", None);
    spend(&db, 2000, "Dates", "02-06", Some(id(&db, "RBC")));
    spend(&db, 1200, BILLS, "02-06", None);
    // Nobody buys interest.
    spend(&db, 4100, INTEREST, "02-06", Some(id(&db, "RBC")));
    assert_eq!(on(&db, "02-06").check_in, None);
    let first = on(&db, "02-07").check_in.unwrap();
    // $500 a month is $125 in a week of February.
    assert_eq!(
        (first.day, first.spent, first.budget, first.on_cards),
        (d("02-07"), 5000, 12_500, 2000)
    );
    // It stays the same one until it is done.
    spend(&db, 9000, "Food", "02-09", None);
    assert_eq!(on(&db, "02-10").check_in, Some(first));
    act(&db, Act::CheckedIn, d("02-10"), noon(d("02-10"))).unwrap();
    assert_eq!(on(&db, "02-13").check_in, None);
    assert_eq!(on(&db, "02-14").check_in.unwrap().spent, 9000);
    // There is nothing to look back at on the first day.
    let new = store::open(std::path::Path::new(":memory:"), &store::Key([0; 32])).unwrap();
    begin(&new).unwrap();
    assert_eq!(on(&new, "02-10").check_in, None);
    typed_new(&new, "02-08");
    assert_eq!(on(&new, "02-10").check_in, None);
    assert!(on(&new, "02-14").check_in.is_some());
}
/// A chequing account that is added on some day.
fn typed_new(db: &Connection, day: &str) {
    let account = Act::Account {
        id: None,
        name: "Chequing".into(),
        kind: Kind::Chequing,
        balance: Some(50_000),
        rate: 0,
        minimum: 0,
        due: 1,
    };
    act(db, account, d(day), noon(d(day))).unwrap();
}

#[test]
fn the_tax_return_is_asked_for_from_march_until_it_is_filed() {
    let db = student();
    assert_eq!(on(&db, "02-28").tax, None);
    let tax = on(&db, "03-01").tax.unwrap();
    assert_eq!((tax.year, tax.by), (2026, d("04-30")));
    assert_eq!(on(&db, "05-20").tax.unwrap().year, 2026);
    act(&db, Act::Filed(2026), d("05-20"), noon(d("05-20"))).unwrap();
    assert_eq!(on(&db, "05-21").tax, None);
    assert_eq!(on(&db, "2028-02-29").tax, None);
    assert_eq!(on(&db, "2028-03-01").tax.unwrap().year, 2027);
}

#[test]
fn grants_and_loans_both_pay_tuition_and_only_loans_are_owed() {
    let db = worker();
    plan(&db, "1275", |p| {
        (p.doing, p.tuition) = (Doing::Study, 480_000);
        (p.osap, p.grant, p.osap_sure) = (120_000, 80_000, true);
    });
    let v = view(&db);
    assert_eq!(v.next_study.as_ref().unwrap().parts[0].2, 280_000);
    assert_eq!((v.terms[0].loans, v.terms[1].loans), (0, 120_000));
    // What was borrowed before is owed too.
    let loan = |cents, day: &str, old: Option<i64>| {
        let account = Act::Account {
            id: old,
            name: "OSAP".into(),
            kind: Kind::Loan,
            balance: Some(cents),
            rate: 0,
            minimum: 0,
            due: 1,
        };
        act(&db, account, d(day), noon(d(day))).unwrap();
    };
    loan(900_000, TODAY, None);
    let v = view(&db);
    assert_eq!((v.terms[0].loans, v.terms[1].loans), (900_000, 1_020_000));
    // Once the term has begun and what is owed was typed again, that has it.
    let begun = |db: &Connection| on(db, "05-10").terms[0].loans;
    assert_eq!(begun(&db), 1_020_000);
    loan(1_020_000, "05-05", Some(id(&db, "OSAP")));
    assert_eq!(begun(&db), 1_020_000);
}

#[test]
fn a_new_planner_has_figures_too() {
    let db = store::open(std::path::Path::new(":memory:"), &store::Key([0; 32])).unwrap();
    begin(&db).unwrap();
    for day in d("01-01").iter_days().take(800) {
        let v = Books::read(&db).unwrap().view(day);
        assert_eq!((v.left, v.debt.now, v.debt.planned.months), (0, 0, 0));
    }
}

/// Any amounts, on any day: the figures always agree with each other.
#[test]
fn figures_agree_whatever_is_typed() {
    let mut seed = 7u64;
    let mut any = move |most: i64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((seed >> 33) as i64) % most
    };
    for _ in 0..60 {
        let db = student();
        for code in ["1271", "1275", "1279", "1281", "1285"] {
            plan(&db, code, |p| {
                p.doing = [Doing::Study, Doing::Work, Doing::Off][any(3) as usize];
                (p.tuition, p.osap, p.pay, p.rent) = (any(900_000), any(900_000), any(300_000), any(90_000));
                (p.tuition_paid, p.osap_sure, p.pay_sure, p.rent_mine) =
                    (any(2) == 0, any(2) == 0, any(2) == 0, any(2) == 0);
            });
        }
        if any(2) == 0 {
            go(
                &db,
                Act::Payments {
                    work: Some(any(200_000)).filter(|w| w % 2 == 0),
                    study: Some(any(50_000)).filter(|s| s % 2 == 0),
                },
            );
        }
        let day = d("02-04") + Days::new(any(500) as u64);
        let v = Books::read(&db).unwrap().view(day);
        assert_eq!(v.left, v.chequing - v.due - v.aside);
        assert_eq!(v.aside, v.set.iter().map(|s| s.1).sum::<Cents>());
        assert!(v.until == v.payday || v.until == day);
        assert_eq!(v.forecast[0].0, day);
        assert_eq!(v.forecast.last().unwrap().0, v.payday);
        assert!(v.payday > day && (v.payday - day).num_days() <= 16);
        assert!(v.curve.iter().all(|p| p.savings >= 0 && p.debt >= 0));
        assert!(v.curve.windows(2).all(|w| w[0].day <= w[1].day));
        let e = &v.each;
        assert_eq!(
            e.left,
            e.chequing + e.pay + e.from_savings - e.bills - e.next_term - e.cards - e.emergency - e.goals - e.later
        );
        if let Some(n) = &v.next_study {
            assert_eq!(n.parts.iter().map(|p| p.2).sum::<Cents>(), n.total);
            assert_eq!(n.parts.iter().map(|p| p.1).sum::<Cents>(), n.saved);
        }
    }
}

/// Winter 2027 as a work term, paid on February 12, with a study term after it.
fn worker() -> Connection {
    let db = store::open(std::path::Path::new(":memory:"), &store::Key([0; 32])).unwrap();
    begin(&db).unwrap();
    let account = |name: &str, kind, balance, rate, minimum, due| Act::Account {
        id: None,
        name: name.into(),
        kind,
        balance: Some(balance),
        rate,
        minimum,
        due,
    };
    go(&db, account("Chequing", Kind::Chequing, 30_000, 0, 0, 1));
    go(&db, account("Savings", Kind::Savings, 100_000, 0, 0, 1));
    go(&db, account("RBC", Kind::Card, 900_000, 2099, 17_000, 2));
    go(&db, account("CIBC", Kind::Card, 700_000, 1999, 13_000, 3));
    let text = "Phone $45 20th".into();
    go(&db, Act::Bill { id: None, text });
    go(
        &db,
        Act::Basics {
            payday: Some(d("02-12")),
            emergency: 0,
            emergency_goal: 0,
        },
    );
    for (line, monthly) in all::<Line>(&db).unwrap().into_iter().zip([30_000, 12_000, 6000, 8000]) {
        let (id, name) = (Some(line.id), line.name);
        go(&db, Act::Line { id, name, monthly });
    }
    plan(&db, "1271", |p| {
        (p.doing, p.pay, p.pay_sure) = (Doing::Work, 170_000, true)
    });
    plan(&db, "1275", |p| {
        (p.doing, p.tuition, p.osap, p.osap_sure) = (Doing::Study, 480_000, 200_000, true)
    });
    go(
        &db,
        Act::Payments {
            work: Some(80_000),
            study: Some(30_000),
        },
    );
    db
}
/// Ticks off what the list has under that name.
fn tick(db: &Connection, day: &str, name: &str) -> View {
    let v = on(db, day);
    let c = v.coming.iter().find(|c| c.name == name).cloned();
    let c = c.unwrap_or_else(|| panic!("{day}, no {name}: {:?}", listed(&v)));
    let pay = Act::Pay {
        what: c.what.unwrap(),
        due: c.day,
        cents: c.cents.abs(),
    };
    act(db, pay, d(day), noon(d(day))).unwrap();
    on(db, day)
}
fn listed(v: &View) -> Vec<(&str, NaiveDate, Cents)> {
    v.coming.iter().map(|c| (c.name.as_str(), c.day, c.cents)).collect()
}

#[test]
fn what_a_payday_is_for_is_not_left_to_spend() {
    let db = worker();
    // From May 7 to September 24 there is no pay. That costs $6,785.95: tuition
    // 2,800, phone 225, minimums 1,200 and the budget 2,560.95.
    let need = on(&db, "02-10").next_study.unwrap();
    assert_eq!((need.total, need.paydays), (678_595, 6));
    // Until the pay is there, what is there has to last until it is: $160 for
    // the days since the balance was typed. The rest is for the next term.
    let before = on(&db, "02-12");
    assert_eq!(
        listed(&before),
        [
            ("To savings", d("02-04"), -14_000),
            ("Pay", d("02-12"), 170_000),
            ("Phone", d("02-20"), -4500),
            ("Pay", d("02-26"), 170_000)
        ]
    );
    assert_eq!(
        (before.until, before.chequing, before.left),
        (d("02-12"), 30_000, 16_000)
    );
    // $5,785.95 is missing, for 6 paydays: $965 on each. $500 a month beyond the
    // minimums is $230.77. The next pay is $54.47 too little for the same again:
    // it pays for both minimums, and $258.70 to spend.
    let paid = tick(&db, "02-12", "Pay");
    assert_eq!(
        listed(&paid),
        [
            ("To savings", d("02-12"), -96_500),
            ("Extra on RBC", d("02-12"), -23_000),
            ("Phone", d("02-20"), -4500),
            ("Pay", d("02-26"), 170_000)
        ]
    );
    let left = 200_000 - 96_500 - 23_000 - 4500 - 5447;
    assert_eq!((paid.until, paid.left), (d("02-26"), left));
    assert_eq!((paid.chequing, paid.aside), (200_000, 96_500 + 23_000 + 5447));
    // Doing it changes where the money is, and nothing else.
    let saved = tick(&db, "02-12", "To savings");
    assert_eq!((saved.savings, saved.left), (196_500, left));
    let done = tick(&db, "02-12", "Extra on RBC");
    assert_eq!((done.debt.now, done.left), (1_600_000 - 23_000, left));
    assert_eq!((done.each.next_term, done.each.cards), (96_500, 23_000));
    assert_eq!(listed(&done).len(), 2);
    assert_eq!((done.chequing, done.aside), (left + 4500 + 5447, 5447));
}

/// The same with one card that is nearly paid off, whose minimum is due on the
/// 20th, and everything that is left goes to it.
fn nearly_free(owed: Cents) -> Connection {
    let db = worker();
    go(&db, Act::RemoveAccount(id(&db, "CIBC")));
    let card = Act::Account {
        id: Some(id(&db, "RBC")),
        name: "RBC".into(),
        kind: Kind::Card,
        balance: Some(owed),
        rate: 2099,
        minimum: 5000,
        due: 20,
    };
    go(&db, card);
    let basics = Act::Basics {
        payday: Some(d("02-12")),
        emergency: 0,
        emergency_goal: 30_000,
    };
    go(&db, basics);
    let (work, study) = (None, None);
    go(&db, Act::Payments { work, study });
    tick(&db, "02-12", "Pay");
    db
}

#[test]
fn a_minimum_that_is_the_last_of_a_card_pays_it_off_too() {
    let db = nearly_free(20_000);
    let v = on(&db, "02-12");
    // $50 of the $200 is paid on the 20th anyway, so the debt will be gone. The
    // emergency fund gets its $300 on this payday already, and the next term
    // needs no minimums: $965 a payday is $765 without them.
    assert_eq!(
        listed(&v)[..4],
        [
            ("To savings", d("02-12"), -76_500 - 30_000),
            ("Extra on RBC", d("02-12"), -15_000),
            ("Phone", d("02-20"), -4500),
            ("RBC", d("02-20"), -5000),
        ]
    );
    let left = v.left;
    // In any order.
    for names in [
        ["RBC", "Extra on RBC", "To savings"],
        ["To savings", "Extra on RBC", "RBC"],
    ] {
        let db = nearly_free(20_000);
        for name in names {
            assert_eq!(tick(&db, "02-12", name).left, left, "{name}");
        }
        let v = on(&db, "02-12");
        assert_eq!((v.debt.now, v.basics.emergency), (0, 30_000));
    }
}

#[test]
fn what_is_bought_with_a_card_since_is_for_the_next_payday() {
    let db = nearly_free(20_000);
    let before = on(&db, "02-13");
    let left = before.left;
    let card = Some(id(&db, "RBC"));
    spend(&db, 8000, "Food", "02-13", card);
    let v = on(&db, "02-13");
    let rows = |v: &View| -> Vec<(String, Cents)> {
        let mine = v.coming.iter().filter(|c| c.day == d("02-12"));
        mine.map(|c| (c.name.clone(), c.cents)).collect()
    };
    // It is kept for that, and what was planned stays as it was.
    assert_eq!((v.left, v.debt.now), (left - 8000, 28_000));
    assert_eq!(rows(&v), rows(&before));
    assert!(v.set.contains(&("On cards".into(), 8000)));
    for name in ["Extra on RBC", "RBC", "To savings"] {
        assert_eq!(tick(&db, "02-13", name).left, left - 8000, "{name}");
    }
    assert_eq!(on(&db, "02-13").debt.now, 8000);
}

#[test]
fn a_card_is_paid_back_like_cash_in_a_study_term() {
    // More than enough for the term, just enough, and too little.
    for savings in [230_000, 180_000, 120_000] {
        // Before the first payday that the planner knows, and after it.
        for (day, payday) in [("02-05", "02-18"), ("02-19", "03-04")] {
            let with = |card: Option<&str>| {
                let db = student();
                typed(&db, TODAY, "Savings", savings);
                for name in ["Spotify", "RBC", "Phone plan", "CIBC"] {
                    tick(&db, "02-04", name);
                }
                spend(&db, 20_000, "Food", day, card.map(|name| id(&db, name)));
                let v = on(&db, payday);
                let left = (on(&db, day).left, v.left);
                (left, row(&v, "Extra on RBC").unwrap_or(0))
            };
            let (cash, card) = (with(None), with(Some("RBC")));
            assert_eq!(card, (cash.0, cash.1 + 20_000), "{savings} {day}");
        }
    }
}

#[test]
fn tuition_that_savings_are_too_little_for_is_paid_with_the_pay() {
    let row = |v: &View, name: &str| v.coming.iter().find(|c| c.name == name).map(|c| c.cents);
    // $1,500 is due on the payday, and there is $1,000 for it. With the $3,985.95
    // for the rest of that term, $4,485.95 is missing: $748 on each of 6 paydays.
    let begun = || {
        let db = worker();
        plan(&db, "1275", |p| {
            (p.doing, p.tuition, p.osap, p.osap_sure) = (Doing::Study, 350_000, 200_000, true);
            p.tuition_due = Some(d("02-12"));
        });
        let v = tick(&db, "02-12", "Pay");
        assert_eq!((v.savings, row(&v, "To savings")), (100_000, Some(-74_800)));
        (v.left, db)
    };
    // One after the other, as it really is.
    let done = |db: &Connection, name: &str, second: i64| {
        let c = on(db, "02-12").coming.into_iter().find(|c| c.name == name).unwrap();
        let (what, due, cents) = (c.what.unwrap(), c.day, c.cents.abs());
        let at = noon(d("02-12")) + chrono::TimeDelta::seconds(second);
        act(db, Act::Pay { what, due, cents }, d("02-12"), at).unwrap();
        on(db, "02-12")
    };
    let (left, db) = begun();
    for (n, name) in ["To savings", TUITION].into_iter().enumerate() {
        assert_eq!(done(&db, name, n as i64).left, left, "{name}");
    }
    let v = on(&db, "02-12");
    assert_eq!((v.savings, v.chequing), (24_800, 200_000 - 74_800));
    // The other way round, $500 of it is from this pay, and only the rest is
    // still to be saved. It isn't owed back once there is something in savings.
    let (left, db) = begun();
    let v = done(&db, TUITION, 0);
    assert_eq!((v.left, v.savings, row(&v, "To savings")), (left, 0, Some(-24_800)));
    let v = done(&db, "To savings", 1);
    assert_eq!((v.left, v.savings, v.chequing), (left, 24_800, 200_000 - 74_800));
    assert_eq!((row(&v, "To savings"), row(&v, "From savings")), (None, None));
    // What is there for something else stays, as long as chequing has enough.
    let (_, db) = begun();
    go(
        &db,
        Act::Basics {
            payday: Some(d("02-12")),
            emergency: 40_000,
            emergency_goal: 40_000,
        },
    );
    done(&db, TUITION, 0);
    let there = |name: &str| {
        let (accounts, entries) = (all::<Account>(&db).unwrap(), all::<Entry>(&db).unwrap());
        let a = accounts.iter().find(|a| a.name == name).unwrap();
        crate::money::balance_of(a, &accounts, &entries)
    };
    assert_eq!((there("Savings"), there("Chequing")), (40_000, 200_000 - 90_000));
}

/// Writes down that money was moved, without a tick.
fn by_hand_on(db: &Connection, day: &str, (from, to): (&str, &str), cents: Cents) {
    let (from, to, day) = (id(db, from), id(db, to), d(day));
    act(db, Act::Move { from, to, cents, day }, day, noon(day)).unwrap();
}
#[test]
fn savings_can_be_moved_in_parts() {
    // Some of it by hand, some because it is on the list.
    let moved = |by_hand: Cents| {
        let db = nearly_free(20_000);
        let text = "Trip $90 by Mar 26".into();
        go(&db, Act::Goal { id: None, text });
        let mut left = vec![on(&db, "02-12").left];
        if by_hand > 0 {
            by_hand_on(&db, "02-12", ("Chequing", "Savings"), by_hand);
            left.push(on(&db, "02-12").left);
        }
        let v = tick(&db, "02-12", "To savings");
        left.push(v.left);
        (left, v.basics.emergency, v.goals[0].saved, v.savings)
    };
    let (left, emergency, goal, savings) = moved(0);
    // Four paydays until then.
    assert_eq!((left[0], emergency, goal), (left[1], 30_000, 2250));
    // The next term comes first, so the rest is for all of the others.
    for by_hand in [20_000, 90_000] {
        let parts = moved(by_hand);
        assert_eq!((parts.1, parts.2, parts.3), (emergency, goal, savings), "{by_hand}");
        assert_eq!(parts.0, [left[0]; 3], "{by_hand}");
    }
}

/// A worker with a goal. Savings have to help out if the pay is small.
fn saver(pay: Cents) -> (Connection, View) {
    let db = worker();
    plan(&db, "1271", |p| (p.doing, p.pay, p.pay_sure) = (Doing::Work, pay, true));
    typed(&db, "02-11", "Chequing", 1000);
    let text = "Trip $90 by Mar 26".into();
    go(&db, Act::Goal { id: None, text });
    let v = tick(&db, "02-12", "Pay");
    (db, v)
}
#[test]
fn goals_get_their_part_whoever_moved_the_money() {
    for (pay, name) in [(170_000, "To savings"), (20_000, "From savings")] {
        let (db, before) = saver(pay);
        let into = if name == "To savings" { 1 } else { -1 };
        let cents = into * row(&before, name).unwrap();
        let ticked = tick(&db, "02-12", name);
        assert_eq!((ticked.goals[0].saved, ticked.left), (2250, before.left), "{name}");

        // By hand, all at once or in parts.
        let (from, to) = match into {
            1 => ("Chequing", "Savings"),
            _ => ("Savings", "Chequing"),
        };
        for parts in [vec![cents.abs()], vec![5000, cents.abs() - 5000]] {
            let (db, _) = saver(pay);
            for cents in parts {
                by_hand_on(&db, "02-12", (from, to), cents);
            }
            let v = on(&db, "02-12");
            assert_eq!(row(&v, name), None, "{name}");
            let there = (v.goals[0].saved, v.savings, v.left);
            assert_eq!(there, (2250, ticked.savings, before.left), "{name}");
        }

        // It didn't happen after all.
        let moved = all::<Entry>(&db).unwrap();
        let moved = moved.iter().find(|e| e.category.as_deref() == Some(TRANSFER));
        let day = d("02-13");
        act(&db, Act::RemoveEntry(moved.unwrap().id), day, noon(day)).unwrap();
        let v = on(&db, "02-13");
        assert_eq!((v.goals[0].saved, v.left), (0, before.left), "{name}");
        assert_eq!(row(&v, name), Some(cents.abs()), "{name}");

        // Or it is deleted because the bank doesn't have it.
        let (db, _) = saver(pay);
        tick(&db, "02-12", name);
        let entries = all::<Entry>(&db).unwrap();
        let moved = entries
            .iter()
            .find(|e| e.category.as_deref() == Some(TRANSFER))
            .unwrap();
        let shop = |day: &str| Row {
            day: d(day),
            name: "SHOP".into(),
            cents: -100,
        };
        let rows = [shop("02-10"), shop("02-19")];
        let decided = Decided {
            gone: vec![moved.id],
            ..Decided::default()
        };
        let day = d("02-20");
        import(
            &db,
            moved.account.unwrap(),
            (Bank::Rbc, None),
            &rows,
            &decided,
            day,
            noon(day),
        )
        .unwrap();
        assert_eq!(on(&db, "02-20").goals[0].saved, 0, "{name}");

        // Or a bank says so, in either account.
        for (account, sign) in [("Chequing", -1), ("Savings", 1)] {
            let (db, _) = saver(pay);
            let row_of = |day: &str, cents| Row {
                day: d(day),
                name: "WWW TRANSFER 1204".into(),
                cents,
            };
            let rows = [row_of("02-13", sign * cents)];
            let of = id(&db, account);
            let category = Some(TRANSFER.to_owned());
            let given = Given {
                category,
                separate: false,
            };
            let decided = Decided {
                rows: [(0, given)].into(),
                ..Decided::default()
            };
            let day = d("02-14");
            import(&db, of, (Bank::Rbc, None), &rows, &decided, day, noon(day)).unwrap();
            let v = on(&db, "02-14");
            assert_eq!(row(&v, name), None, "{name}, {account}");
            let there = (v.goals[0].saved, v.savings);
            assert_eq!(there, (2250, ticked.savings), "{name}, {account}");

            // That was something else.
            let entries = all::<Entry>(&db).unwrap();
            let moved = entries.iter().find(|e| e.bank).unwrap().id;
            act(&db, Act::Category(moved, "Food".into()), day, noon(day)).unwrap();
            assert_eq!(on(&db, "02-14").goals[0].saved, 0, "{name}, {account}");
        }
    }
}

#[test]
fn no_more_is_left_than_there_is() {
    // The next pay is two weeks late, and nothing says that savings help out.
    let db = worker();
    for name in ["Pay", "To savings", "Extra on RBC"] {
        tick(&db, "02-12", name);
    }
    for day in ["02-25", "02-28", "03-11"] {
        let v = on(&db, day);
        assert!(v.left <= v.chequing - v.due, "{day}: {} of {}", v.left, v.chequing);
        assert!(v.set.iter().all(|s| s.1 >= 0), "{day}: {:?}", v.set);
    }
}

#[test]
fn a_payday_waits_until_it_is_dealt_with() {
    let db = worker();
    tick(&db, "02-12", "Pay");
    // Nothing was moved by the next one: both are to be done.
    let v = tick(&db, "02-26", "Pay");
    let mine: Vec<_> = listed(&v).into_iter().filter(|c| c.1 == d("02-26")).collect();
    assert_eq!(
        mine,
        [
            ("To savings", d("02-26"), -192_900),
            ("Extra on RBC", d("02-26"), -46_100)
        ]
    );
    let v = tick(&db, "02-26", "To savings");
    assert!(!v.coming.iter().any(|c| c.name == "To savings"));
    // A pay that isn't there yet is late, and nothing of it is kept.
    let v = on(&db, "03-13");
    let pay = v.coming.iter().find(|c| c.name == "Pay").unwrap();
    assert!(pay.late && pay.day == d("03-12"));
    assert_eq!(v.set, [("Extra on RBC".to_owned(), 46_100)]);
}

#[test]
fn a_bank_file_or_a_typed_balance_tells_what_was_done() {
    let db = worker();
    let bring = |name: &str, day: &str, text: &str, cents| {
        let rows = [Row {
            day: d(day),
            name: text.into(),
            cents,
        }];
        let file = (Bank::Rbc, None);
        import(
            &db,
            id(&db, name),
            file,
            &rows,
            &Decided::default(),
            d(day),
            noon(d(day)),
        )
        .unwrap();
    };
    let names = |day: &str| -> Vec<String> { on(&db, day).coming.into_iter().map(|c| c.name).collect() };
    // Not exactly what was planned.
    bring("Chequing", "02-12", "DIRECT DEPOSIT ACME", 168_423);
    assert_eq!(names("02-13"), ["To savings", "Extra on RBC", "Phone", "Pay"]);
    bring("Savings", "02-15", "WWW TRANSFER", 90_000);
    let sent = all::<Entry>(&db).unwrap().last().unwrap().id;
    act(&db, Act::Category(sent, TRANSFER.into()), d("02-15"), noon(d("02-15"))).unwrap();
    assert_eq!(names("02-15"), ["Extra on RBC", "Phone", "Pay"]);
    // $170 of it is for March 2, and the rest is extra.
    bring("RBC", "02-16", "PAYMENT - THANK YOU", 40_000);
    assert_eq!(names("02-16"), ["Phone", "Pay"]);

    // A balance that was typed on the day or later has the pay. It doesn't say
    // whether the rest was done.
    for day in ["02-12", "02-13"] {
        let there = ["To savings", "Extra on RBC", "Phone", "Pay"];
        let db = worker();
        typed(&db, day, "Chequing", 200_000);
        let v = on(&db, day);
        let names: Vec<_> = v.coming.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, there, "{day}");
    }
}

#[test]
fn what_the_next_pays_are_too_little_for_is_kept() {
    let db = worker();
    // A pay of $400 leaves $75 after the phone and the budget, and is $159 too
    // little for the card minimums and the budget. That goes back and forth, and
    // on April 23 it is $203 behind. $140 of today's $300 isn't needed before
    // the next payday, so $63 is missing, which savings have.
    plan(&db, "1271", |p| {
        (p.doing, p.pay, p.pay_sure) = (Doing::Work, 40_000, true)
    });
    let v = on(&db, "02-10");
    assert_eq!((v.chequing, v.due, v.left), (30_000, 0, 16_000));
    assert_eq!(v.set, [("For later".to_owned(), 14_000)]);
    // Without them: of the $1,729 to spend until May 7, that is $5.86 of today's
    // $160.
    typed(&db, TODAY, "Savings", 0);
    let v = on(&db, "02-10");
    assert_eq!((v.chequing, v.due, v.left), (30_000, 0, 15_414));
    assert_eq!(v.set, [("For later".to_owned(), 14_586)]);
}

#[test]
fn tuition_is_paid_from_savings_when_it_is_due() {
    let db = worker();
    typed(&db, "04-24", "Savings", 700_000);
    typed(&db, "04-24", "Chequing", 100_000);
    let rows = |v: &View| -> Vec<_> { v.coming.iter().filter(|c| c.name == "Tuition").cloned().collect() };
    // The day is never guessed. When the term has begun it is due in any case.
    assert!(rows(&on(&db, "04-29")).is_empty());
    let begun = rows(&on(&db, "05-03"));
    assert_eq!(
        (begun[0].day, begun[0].late, begun[0].cents),
        (d("05-01"), true, -280_000)
    );
    plan(&db, "1275", |p| {
        (p.doing, p.tuition, p.osap, p.osap_sure) = (Doing::Study, 480_000, 200_000, true);
        p.tuition_due = Some(d("04-28"));
    });
    assert!(rows(&on(&db, "04-10")).is_empty());
    let before = on(&db, "04-26");
    assert_eq!(rows(&before)[0].day, d("04-28"));
    // It comes out of savings, so what is left to spend is the same.
    let after = tick(&db, "04-26", "Tuition");
    assert_eq!((after.savings, after.chequing), (420_000, before.chequing));
    assert_eq!((after.left, after.due), (before.left, before.due));
    assert!(rows(&after).is_empty() && after.terms[1].plan.tuition_paid);
    // Paid from chequing, savings have to make up for it.
    let db = worker();
    typed(&db, "04-24", "Savings", 700_000);
    typed(&db, "04-24", "Chequing", 100_000);
    let before = on(&db, "04-26");
    spend(&db, 280_000, TUITION, "04-26", None);
    let after = on(&db, "04-26");
    assert_eq!((after.left, after.chequing), (before.left, before.chequing - 280_000));
    let row = after.coming.iter().find(|c| c.name == "From savings").unwrap();
    let was = before
        .coming
        .iter()
        .find(|c| c.name == "To savings")
        .map_or(0, |c| -c.cents);
    assert_eq!(row.cents, 280_000 - was);
}

/// Does what the list says when it is due, spends the budget and what is left
/// beyond it, and is charged interest.
fn live(db: &Connection, from: NaiveDate, to: NaiveDate) {
    let mut accrued: BTreeMap<i64, i64> = BTreeMap::new();
    for day in from.iter_days().take_while(|x| *x <= to) {
        let v = loop {
            let mut v = Books::read(db).unwrap().view(day);
            let Some(n) = v.coming.iter().position(|c| c.day <= day && c.what.is_some()) else {
                break v;
            };
            let c = v.coming.remove(n);
            let (what, cents) = (c.what.unwrap(), c.cents.abs());
            act(
                db,
                Act::Pay {
                    what,
                    due: c.day,
                    cents,
                },
                day,
                noon(day),
            )
            .unwrap();
        };
        let (books, text) = (Books::read(db).unwrap(), day.to_string());
        let free = v.left - books.budget_for(day, v.until);
        if v.terms[0].plan.doing == Doing::Work && free > 0 {
            spend(db, free, "Other", &text, None);
        }
        spend(db, books.budget_for(day, day + Days::new(1)), "Food", &text, None);
        for a in v.accounts.iter().filter(|a| a.kind == Kind::Card) {
            *accrued.entry(a.id).or_default() -= a.balance * a.rate;
            if (day + Days::new(1)).day() == 1 {
                let cents = accrued.remove(&a.id).unwrap() / 3_650_000;
                spend(db, cents, INTEREST, &text, Some(a.id));
            }
        }
    }
}

/// A work term, a study term and half a work term, compared with what was said
/// on the first day.
fn ends_where_it_said(pay: Act) {
    let db = worker();
    plan(&db, "1279", |p| {
        (p.doing, p.pay, p.pay_sure) = (Doing::Work, 170_000, true)
    });
    plan(&db, "1281", |p| (p.doing, p.tuition) = (Doing::Study, 300_000));
    go(&db, pay);
    let said = view(&db);
    let mut from = d(TODAY);
    for to in ["04-30", "08-31", "10-31"] {
        live(&db, from, d(to));
        let is = on(&db, to);
        let point = said.curve.iter().rfind(|p| p.day == d(to)).unwrap();
        assert_eq!(point.savings, is.savings, "{to}");
        let off = (point.debt - is.debt.now).abs();
        assert!(off < 4000, "{to}: {} {}", point.debt, is.debt.now);
        from = d(to) + Days::new(1);
    }
    assert!(said.debt.now > on(&db, "10-31").debt.now + 200_000);
}

#[test]
fn living_by_the_plan_ends_where_it_said() {
    let (work, study) = (Some(80_000), Some(30_000));
    ends_where_it_said(Act::Payments { work, study });
}

#[test]
fn paying_all_that_is_left_ends_where_it_said() {
    let (work, study) = (None, None);
    ends_where_it_said(Act::Payments { work, study });
}

/// The amount of something on the list, without its sign.
fn row(v: &View, name: &str) -> Option<Cents> {
    let c = v.coming.iter().find(|c| c.name == name && c.what.is_some());
    c.map(|c| c.cents.abs())
}
/// Ticks something off with an amount of its own.
fn tick_with(db: &Connection, day: &str, name: &str, cents: Cents) -> View {
    let c = on(db, day).coming.into_iter().find(|c| c.name == name).unwrap();
    let (what, due) = (c.what.unwrap(), c.day);
    act(db, Act::Pay { what, due, cents }, d(day), noon(d(day))).unwrap();
    on(db, day)
}

#[test]
fn a_purchase_that_a_minimum_pays_counts_once() {
    // Nothing is owed on the card, so its next minimum is only what was bought.
    let db = nearly_free(0);
    let before = on(&db, "02-13");
    spend(&db, 3_000, "Food", "02-13", Some(id(&db, "RBC")));
    let bought = on(&db, "02-13");
    assert_eq!((row(&bought, "RBC"), row(&before, "RBC")), (Some(3_000), None));
    assert_eq!(bought.left, before.left - 3_000);
    assert_eq!(bought.set, before.set);
    let paid = tick(&db, "02-13", "RBC");
    assert_eq!(
        (paid.left, &paid.set, row(&paid, "RBC")),
        (bought.left, &bought.set, None)
    );
    // Nor is it asked for again on the payday after that.
    let next = |db: &Connection| {
        tick(db, "02-26", "Pay");
        listed(&on(db, "02-26"))
            .into_iter()
            .map(|c| c.0.to_owned())
            .collect::<Vec<_>>()
    };
    let after = next(&db);
    assert!(!after.contains(&"Extra on RBC".to_owned()), "{after:?}");
}

#[test]
fn what_a_smaller_amount_saved_leaves_for_a_card_is_no_purchase() {
    let db = nearly_free(300_000);
    spend(&db, 8_000, "Food", "02-12", Some(id(&db, "RBC")));
    let planned = on(&db, "02-12");
    let less = row(&planned, "To savings").unwrap() - 20_000;
    let v = tick_with(&db, "02-12", "To savings", less);
    let extra = row(&v, "Extra on RBC").unwrap();
    assert!(extra > row(&planned, "Extra on RBC").unwrap());
    let done = tick(&db, "02-12", "Extra on RBC");
    assert_eq!((done.left, done.set), (v.left, vec![("On cards".to_owned(), 8_000)]));
}

#[test]
fn savings_are_there_before_the_budget_is_cut() {
    // The job pays $200 every two weeks, and what has to be paid is more.
    let db = student();
    let text = "Gym $70 on the 20th".into();
    go(&db, Act::Bill { id: None, text });
    plan(&db, "1271", |p| {
        (p.doing, p.pay, p.pay_sure) = (Doing::Work, 20_000, true)
    });
    let v = view(&db);
    assert_eq!((v.left, v.set), (25_000, vec![("From savings".to_owned(), -6600)]));
    // What is due after the next payday and paid now comes from savings too.
    let early = tick(&db, TODAY, "Spotify");
    assert_eq!(
        (early.left, early.set),
        (25_000, vec![("From savings".to_owned(), -6600)])
    );
    let (before, after) = (on(&db, "02-17"), tick(&db, "02-17", "Gym"));
    assert_eq!(after.left, before.left);
    // Once they are gone, each day gets less.
    typed(&db, "02-17", "Savings", 0);
    assert!(on(&db, "02-17").left < before.left);
}

#[test]
fn what_is_paid_early_does_not_pay_for_purchases_too() {
    let db = nearly_free(300_000);
    let text = "Gym $70 on the 27th".into();
    go(&db, Act::Bill { id: None, text });
    spend(&db, 8_000, "Food", "02-12", Some(id(&db, "RBC")));
    let extra = tick(&db, "02-20", "Extra on RBC");
    assert_eq!(extra.set.last(), Some(&("On cards".to_owned(), 8_000)));
    // It is due after the next payday, so it comes out of this one's money.
    let early = tick(&db, "02-20", "Gym");
    assert!(early.left <= extra.left, "{} {}", early.left, extra.left);
    let close = |v: &View| {
        v.set
            .last()
            .is_some_and(|s| s.0 == "On cards" && (s.1 - 8_000).abs() < 100)
    };
    assert!(close(&early), "{:?}", early.set);
    let saved = tick(&db, "02-20", "To savings");
    assert!(close(&saved) && (saved.left - early.left).abs() < 100);
}

/// What is done on the day that pay came is still done on its payday.
#[test]
fn pay_that_comes_early_is_the_pay_of_its_payday() {
    let db = worker();
    for name in ["Pay", "To savings"] {
        tick(&db, "02-12", name);
    }
    let early = Act::Receive {
        name: "Payroll".into(),
        cents: 170_000,
        day: d("02-22"),
        account: None,
    };
    act(&db, early, d("02-22"), noon(d("02-22"))).unwrap();
    let v = tick(&db, "02-22", "To savings");
    assert_eq!(v.until, d("03-12"));
    for later in ["02-25", "02-26", "03-01"] {
        let v2 = on(&db, later);
        assert_eq!((v2.left, &v2.set, v2.until), (v.left, &v.set, v.until), "{later}");
    }
}

/// Late pay isn't also the next one.
#[test]
fn pay_that_is_ticked_late_is_not_the_next_pay_too() {
    let db = worker();
    let v = tick(&db, "02-22", "Pay");
    assert_eq!((v.until, v.coming.last().unwrap().day), (d("02-26"), d("02-26")));
}

#[test]
fn something_that_was_given_back_was_not_spent() {
    let db = student();
    let card = Some(id(&db, "RBC"));
    spend(&db, 9000, "Food", "02-05", card);
    let get = |cents, category: &str| {
        let back = Act::Receive {
            name: "Returned".into(),
            cents,
            day: d("02-06"),
            account: card,
        };
        act(&db, back, d("02-06"), noon(d("02-06"))).unwrap();
        let last = all::<Entry>(&db).unwrap().last().unwrap().id;
        act(&db, Act::Category(last, category.into()), d("02-06"), noon(d("02-06"))).unwrap();
        let v = on(&db, "02-07");
        let line = v.lines.iter().find(|l| l.name == "Food").unwrap().spent;
        let food = v.spending.iter().find(|s| s.category.as_deref() == Some("Food"));
        (line, food.map(|s| s.cents))
    };
    let before = on(&db, "02-07").lines.iter().find(|l| l.name == "Food").unwrap().spent;
    assert_eq!(get(2000, "Food"), (before - 2000, Some(before - 2000)));
    // More than was spent doesn't make more to spend this month.
    assert_eq!(get(900_000, "Food"), (0, None));
}

// ---- What a typed balance says ----

/// What the planner has for an account, as it would be typed.
fn has(db: &Connection, day: &str, name: &str) -> Cents {
    let v = on(db, day);
    let a = v.accounts.iter().find(|a| a.name == name).unwrap();
    if matches!(a.kind, Kind::Card | Kind::Loan) {
        -a.balance
    } else {
        a.balance
    }
}
/// Types a balance that is so much more than that, or less.
fn off_by(db: &Connection, day: &str, name: &str, cents: Cents) {
    typed(db, day, name, has(db, day, name) + cents);
}
/// The payday of February 12 is dealt with, and the phone.
fn paid_up(db: &Connection) {
    for name in ["Pay", "To savings", "Extra on RBC", "Phone"] {
        tick(db, "02-12", name);
    }
}
fn late(v: &View) -> Vec<&str> {
    let late = v.coming.iter().filter(|c| c.late);
    late.map(|c| c.name.as_str()).collect()
}

#[test]
fn a_minimum_that_was_not_paid_stays_whatever_is_typed() {
    let db = worker();
    paid_up(&db);
    tick(&db, "02-26", "Pay");
    // They were due on March 2 and 3.
    let before = on(&db, "03-05");
    assert_eq!(late(&before), ["RBC", "CIBC"]);
    for name in ["Chequing", "RBC", "CIBC"] {
        off_by(&db, "03-05", name, 0);
        let v = on(&db, "03-05");
        assert_eq!((v.left, late(&v)), (before.left, vec!["RBC", "CIBC"]), "{name}");
    }
    let books = Books::read(&db).unwrap();
    let all = books.on_calendar(d("03-02"), d("03-03"), d("03-05"));
    assert_eq!(all.iter().map(|x| x.2).collect::<Vec<_>>(), [false, false]);
    let said = books.to_say(d("03-05"));
    assert_eq!(said.iter().filter(|s| s.1 == Say::Card && s.0 < d("03-05")).count(), 2);
}

/// Ticked after a balance was typed that has it already.
#[test]
fn what_is_ticked_late_is_not_paid_twice() {
    let db = worker();
    paid_up(&db);
    for name in ["Pay", "To savings", "Extra on RBC"] {
        tick(&db, "02-26", name);
    }
    let before = on(&db, "03-07");
    let (there, owed) = (before.chequing, [has(&db, "03-07", "RBC"), has(&db, "03-07", "CIBC")]);
    // Both were paid, and interest was charged on one. There was a coffee too.
    off_by(&db, "03-07", "Chequing", -30_000 - 600);
    off_by(&db, "03-07", "RBC", -17_000);
    off_by(&db, "03-07", "CIBC", -13_000 + 11_500);
    assert_eq!(late(&on(&db, "03-07")), ["RBC", "CIBC"]);
    for name in ["RBC", "CIBC"] {
        tick(&db, "03-08", name);
    }
    let v = on(&db, "03-08");
    assert_eq!((v.left, late(&v)), (before.left - 600, vec![]));
    assert_eq!(v.chequing, there - 30_600);
    let now = [has(&db, "03-08", "RBC"), has(&db, "03-08", "CIBC")];
    assert_eq!(now, [owed[0] - 17_000, owed[1] - 13_000 + 11_500]);
    // One that is paid after it is paid after it.
    let db = worker();
    paid_up(&db);
    tick(&db, "02-26", "Pay");
    off_by(&db, "03-07", "Chequing", -2000);
    let there = on(&db, "03-08").chequing;
    assert_eq!(tick(&db, "03-08", "RBC").chequing, there - 17_000);
}

/// The same for what a payday is for, and for something that was bought.
#[test]
fn what_was_done_before_a_balance_is_in_it() {
    let db = worker();
    tick(&db, "02-12", "Pay");
    let before = on(&db, "02-14");
    off_by(&db, "02-14", "Chequing", -96_500 - 23_000 - 3000);
    // What was kept for later is gone too.
    let later = 5447;
    assert!(before.set.contains(&("For later".into(), later)));
    assert_eq!(on(&db, "02-14").left, before.left + later - 122_500);
    let there = on(&db, "02-14").chequing;
    tick(&db, "02-14", "To savings");
    tick(&db, "02-15", "Extra on RBC");
    spend(&db, 3000, "Dates", "02-13", None);
    let v = on(&db, "02-15");
    assert_eq!((v.chequing, v.left), (there, before.left - 3000));
    assert_eq!((v.savings, v.debt.now), (196_500, 1_600_000 - 23_000));
    // What is bought now isn't.
    spend(&db, 3000, "Dates", "02-15", None);
    assert_eq!(on(&db, "02-15").chequing, there - 3000);
}

/// It was paid on Monday, and the savings were typed on Wednesday.
#[test]
fn tuition_is_not_paid_twice_either() {
    for (name, left) in [("Savings", 0), ("Chequing", 480_000)] {
        let db = worker();
        typed(&db, TODAY, "Savings", 700_000);
        plan(&db, "1275", |p| {
            (p.doing, p.tuition, p.tuition_due) = (Doing::Study, 480_000, Some(d("02-08")))
        });
        if name == "Chequing" {
            typed(&db, TODAY, "Chequing", 500_000);
        }
        let other = if name == "Savings" { "Chequing" } else { "Savings" };
        // What has to come from savings, without what goes there.
        let net = |day| {
            let v = on(&db, day);
            row(&v, "From savings").unwrap_or_default() - row(&v, "To savings").unwrap_or_default()
        };
        let before = net("02-11");
        let (there, others) = (has(&db, "02-10", name), has(&db, "02-10", other));
        off_by(&db, "02-10", name, -480_000);
        tick(&db, "02-11", "Tuition");
        assert_eq!(has(&db, "02-11", name), there - 480_000, "{name}");
        assert_eq!(has(&db, "02-11", other), others, "{name}");
        assert!(
            (net("02-11") - before - left).abs() < 100,
            "{name} {before} {}",
            net("02-11")
        );
    }
}

/// Nobody knows what was paid on a card before it was added.
#[test]
fn nothing_is_asked_about_the_time_before_a_card() {
    let db = worker();
    paid_up(&db);
    for day in ["02-14", "02-21"] {
        off_by(&db, day, "Chequing", 0);
        off_by(&db, day, "RBC", 2000);
    }
    assert_eq!(late(&on(&db, "02-21")), Vec::<&str>::new());
}

/// However the money was spent, and whatever is still to do.
#[test]
fn a_balance_that_is_right_changes_nothing() {
    for (work, done) in [(None, 1), (None, 3), (Some(80_000), 2), (Some(80_000), 3)] {
        let db = worker();
        let study = Some(30_000);
        go(&db, Act::Payments { work, study });
        for name in ["Pay", "To savings", "Extra on RBC"].into_iter().take(done) {
            tick(&db, "02-12", name);
        }
        tick(&db, "02-12", "Phone");
        let left = on(&db, "02-13").left;
        spend(&db, 8000, "Food", "02-13", Some(id(&db, "RBC")));
        spend(&db, 6000, "Food", "02-13", None);
        assert_eq!(on(&db, "02-13").left, left - 14_000);
        for day in ["02-14", "02-21"] {
            let before = on(&db, day);
            assert!(before.set.contains(&("On cards".into(), 8000)));
            for name in ["Chequing", "Savings", "RBC", "CIBC"] {
                off_by(&db, day, name, 0);
                let v = on(&db, day);
                assert_eq!(
                    (v.left, &v.set),
                    (before.left, &before.set),
                    "{work:?} {done} {day} {name}"
                );
                assert_eq!(listed(&v), listed(&before));
            }
        }
    }
}

/// What is missing was spent, also if nobody wrote it down.
#[test]
fn a_balance_with_less_was_spent_from() {
    for done in [1, 3] {
        let db = worker();
        for name in ["Pay", "To savings", "Extra on RBC"].into_iter().take(done) {
            tick(&db, "02-12", name);
        }
        let before = on(&db, "02-19");
        off_by(&db, "02-19", "Chequing", -5000);
        let v = on(&db, "02-19");
        assert_eq!((v.left, listed(&v)), (before.left - 5000, listed(&before)), "{done}");
    }
}

#[test]
fn a_balance_has_the_pay_that_came_early() {
    let db = worker();
    paid_up(&db);
    // Friday the 26th is a payday, and it comes on Thursday.
    off_by(&db, "02-25", "Chequing", 170_000);
    let v = on(&db, "02-25");
    let there = v.chequing;
    assert_eq!((v.until, listed(&v)[0].0), (d("03-12"), "To savings"));
    for day in ["02-26", "02-27"] {
        let v2 = on(&db, day);
        assert_eq!((v2.chequing, v2.left, v2.until), (there, v.left, v.until), "{day}");
        assert!(!v2.coming.iter().any(|c| c.name == "Pay" && c.day < d("03-12")));
    }
    // On the Sunday before it was something else, and so is half of that.
    for (day, cents) in [("02-21", 170_000), ("02-25", 80_000), ("02-25", 400_000)] {
        let db = worker();
        paid_up(&db);
        off_by(&db, day, "Chequing", cents);
        let pay = on(&db, "02-26").coming.into_iter().find(|c| c.name == "Pay").unwrap();
        assert_eq!((pay.day, pay.what.as_deref()), (d("02-26"), Some(PAY)), "{day} {cents}");
    }
}

/// It can be ticked off on those days too.
#[test]
fn pay_has_a_box_some_days_before() {
    let db = worker();
    paid_up(&db);
    let pay = |day: &str| on(&db, day).coming.into_iter().find(|c| c.name == "Pay").unwrap();
    assert_eq!((pay("02-20").what, pay("02-21").what.as_deref()), (None, Some(PAY)));
    let v = tick(&db, "02-25", "Pay");
    assert_eq!((v.until, v.coming.last().unwrap().day), (d("03-12"), d("03-12")));
}

#[test]
fn a_balance_without_the_pay_does_not_hide_that_it_is_late() {
    let db = worker();
    paid_up(&db);
    spend(&db, 75_000, "Other", "02-20", None);
    let before = on(&db, "02-28");
    assert_eq!(late(&before), ["Pay"]);
    off_by(&db, "02-28", "Chequing", 0);
    let v = on(&db, "02-28");
    assert_eq!((v.left, late(&v)), (before.left, vec!["Pay"]));
    // It comes on March 4.
    let there = v.chequing;
    assert_eq!(tick(&db, "03-04", "Pay").chequing, there + 170_000);
    // The one after that is late too. That doesn't take back the first.
    for (day, more) in [("03-05", -165_000), ("03-14", -2000)] {
        off_by(&db, day, "Chequing", more);
    }
    let waits: Vec<_> = on(&db, "03-14")
        .coming
        .into_iter()
        .filter(|c| c.name == "Pay" && c.late)
        .collect();
    assert_eq!((waits.len(), waits[0].day), (1, d("03-12")));
    // A balance that has it says so, also if nobody ticks.
    let db = worker();
    paid_up(&db);
    off_by(&db, "03-07", "Chequing", 170_000 - 9000);
    off_by(&db, "03-10", "Chequing", -230_000);
    assert_eq!(late(&on(&db, "03-10")), ["RBC", "CIBC"]);
}

#[test]
fn a_payday_is_not_late_in_the_morning() {
    let db = worker();
    paid_up(&db);
    spend(&db, 75_000, "Other", "02-20", None);
    let (before, payday) = (on(&db, "02-25"), on(&db, "02-26"));
    assert_eq!((payday.left, payday.due), (before.left, 0));
    assert_eq!(listed(&payday)[0], ("Pay", d("02-26"), 170_000));
    assert_eq!(row(&payday, "From savings"), None);
    // The next day, the cards of March 2 and 3 can't count on it any more.
    let late = on(&db, "02-27");
    assert_eq!((late.left, late.due), (late.chequing - 30_000, 30_000));
    assert!(row(&late, "From savings").is_some());
}

// ---- Too much was spent ----

#[test]
fn savings_are_offered_if_chequing_can_not_pay_its_bills() {
    let db = worker();
    paid_up(&db);
    let before = on(&db, "02-15");
    // $54.47 of it is for later, so there is nothing to worry about yet.
    spend(&db, before.left + 3000, "Other", "02-15", None);
    let v = on(&db, "02-15");
    assert_eq!((v.left, row(&v, "From savings")), (0, None));
    assert_eq!(v.set, [("For later".into(), 2447)]);
    spend(&db, 7050, "Other", "02-15", None);
    let v = on(&db, "02-15");
    // It isn't counted before it is done.
    assert_eq!((v.left, row(&v, "From savings")), (2447 - 7050, Some(4700)));
    assert_eq!(v.set, []);
    off_by(&db, "02-16", "Chequing", 0);
    assert_eq!(row(&on(&db, "02-16"), "From savings"), Some(4700));
    let done = tick(&db, "02-16", "From savings");
    assert_eq!((done.left, row(&done, "From savings")), (0, None));
    assert!(done.chequing >= done.due);
    // No more than there is, and what is for a goal isn't.
    let db = worker();
    let text = "Laptop $990 by Dec 1".into();
    go(&db, Act::Goal { id: None, text });
    let goal = all::<Goal>(&db).unwrap()[0].id;
    paid_up(&db);
    go(&db, Act::Saved(goal, has(&db, "02-12", "Savings") - 4000));
    spend(&db, on(&db, "02-15").chequing + 15_000, "Other", "02-15", None);
    assert_eq!(row(&on(&db, "02-15"), "From savings"), Some(4000));
}

// ---- What was saved for is bought ----

/// A goal that has what it needs, which is more than `worker` has saved.
fn laptop(db: &Connection) -> i64 {
    let text = "Laptop $500 by Dec 1".into();
    go(db, Act::Goal { id: None, text });
    let goal = all::<Goal>(db).unwrap()[0].id;
    go(db, Act::Saved(goal, 50_000));
    if all::<Account>(db).unwrap().iter().any(|a| a.name == "Savings") {
        typed(db, TODAY, "Savings", has(db, TODAY, "Savings") + 50_000);
    }
    goal
}
fn bought(db: &Connection, day: &str, goal: i64, cents: Cents, account: Option<&str>) -> View {
    let account = account.map(|a| id(db, a));
    let what = Act::Bought { goal, cents, account };
    act(db, what, d(day), noon(d(day))).unwrap();
    on(db, day)
}
fn chosen(db: &Connection, work: Option<Cents>) {
    go(db, Act::Payments { work, study: None });
}

#[test]
fn what_was_saved_for_is_paid_from_savings() {
    for work in [None, Some(100_000)] {
        // Someone else buys nothing.
        let other = worker();
        chosen(&other, work);
        paid_up(&other);
        let other = tick(&other, "02-26", "Pay");
        for account in [None, Some("RBC"), Some("Savings")] {
            let db = worker();
            chosen(&db, work);
            let goal = laptop(&db);
            paid_up(&db);
            let (before, there) = (on(&db, "02-15"), has(&db, "02-15", "Savings"));
            let after = bought(&db, "02-15", goal, 50_000, account);
            assert!(after.goals.is_empty());
            assert_eq!((after.left, after.due), (before.left, before.due), "{account:?}");
            let spent = |v: &View| v.lines.iter().map(|l| l.spent).sum::<Cents>();
            assert_eq!(spent(&after), spent(&before));
            let on_cards = after.set.iter().any(|s| *s == ("On cards".into(), 50_000));
            assert_eq!(on_cards, account == Some("RBC"));
            if account == Some("Savings") {
                assert_eq!(row(&after, "From savings"), None);
            } else {
                assert_eq!(row(&after, "From savings"), Some(50_000));
                assert_eq!(tick(&db, "02-16", "From savings").left, before.left);
            }
            assert_eq!(has(&db, "02-16", "Savings"), there - 50_000);
            // The card is paid with it on the next payday. All else is the same.
            let next = tick(&db, "02-26", "Pay");
            assert_eq!(next.left, other.left, "{account:?}");
            let more = if account == Some("RBC") { 50_000 } else { 0 };
            let rows: Vec<_> = listed(&other)
                .into_iter()
                .map(|r| {
                    if r.0 == "Extra on RBC" {
                        (r.0, r.1, r.2 - more)
                    } else {
                        r
                    }
                })
                .collect();
            assert_eq!(listed(&next), rows, "{account:?} {work:?}");
        }
    }
}

#[test]
fn what_costs_more_than_was_saved_is_spent() {
    let after = |cents| {
        let db = worker();
        let goal = laptop(&db);
        paid_up(&db);
        let before = on(&db, "02-15").left;
        let after = bought(&db, "02-15", goal, cents, None);
        (after.left - before, row(&after, "From savings"))
    };
    assert_eq!(after(61_000), (-11_000, Some(50_000)));
    // What is over is for the next term.
    let (more, moved) = after(45_000);
    assert_eq!(moved, Some(45_000));
    assert!((0..=5000).contains(&more));
}

#[test]
fn what_was_bought_is_not_written_twice() {
    let db = worker();
    let goal = laptop(&db);
    paid_up(&db);
    let before = on(&db, "02-15");
    spend(&db, 50_000, "Other", "02-13", None);
    spend(&db, 50_000, "Other", "02-13", Some(id(&db, "CIBC")));
    let count = all::<Entry>(&db).unwrap().len();
    let after = bought(&db, "02-15", goal, 50_000, None);
    assert_eq!(all::<Entry>(&db).unwrap().len(), count);
    assert_eq!(after.chequing, before.chequing - 50_000);
    // The other one is just spent.
    assert_eq!(after.left, before.left - 50_000);
}

#[test]
fn what_was_saved_for_can_be_in_chequing() {
    for account in [None, Some("RBC")] {
        let db = worker();
        go(&db, Act::RemoveAccount(id(&db, "Savings")));
        let goal = laptop(&db);
        tick(&db, "02-12", "Pay");
        let before = on(&db, "02-15");
        let after = bought(&db, "02-15", goal, 50_000, account);
        assert_eq!(
            (after.left, row(&after, "From savings")),
            (before.left, None),
            "{account:?}"
        );
    }
}

// ---- The last terms ----

#[test]
fn the_last_term_is_a_study_term() {
    let db = worker();
    plan(&db, "1275", |p| {
        (p.doing, p.tuition, p.osap, p.osap_sure) = (Doing::Study, 480_000, 200_000, true)
    });
    let doing = |db: &Connection| -> Vec<Doing> { view(db).terms.iter().map(|t| t.plan.doing).collect() };
    let (w, s) = (Doing::Work, Doing::Study);
    assert_eq!(doing(&db), [w, s, w, s, w]);
    let one = view(&db).next_study.unwrap();
    // Nobody graduates from a job, and after that there is only work.
    go(&db, Act::Graduation(Some(1279)));
    assert_eq!(doing(&db), [w, s, s, w, w]);
    let both = view(&db).next_study.unwrap();
    assert_eq!(
        (one.name.as_str(), both.name.as_str()),
        ("Spring 2027", "Spring 2027 and Fall 2027")
    );
    assert!(both.total > one.total + 280_000, "{} {}", both.total, one.total);
    assert!(both.each > one.each);
    // Unless it is typed that it is one.
    plan(&db, "1279", |p| p.doing = Doing::Work);
    assert_eq!(doing(&db), [w, s, w, w, w]);
}

/// Any planner, on any day: doing what the list says changes where money is,
/// never what is left to spend, and it isn't listed again.
#[test]
fn what_is_done_never_changes_what_is_left() {
    // More of them, or others: ROUNDS=2500 FROM=40
    let number = |name: &str, or| std::env::var(name).map_or(or, |n| n.parse().unwrap());
    let (from, rounds) = (number("FROM", 0), number("ROUNDS", 40u64));
    let wrong: Vec<String> = std::thread::scope(|s| {
        let some = |n| {
            s.spawn(move || {
                // Those that were wrong once are always looked at. In the first
                // two, more came out of savings than was needed. In the second, a
                // card was paid before the pay for it was there. In the third, a
                // move that was nearly all done was open again. In the last, a
                // minimum paid for what was bought after the card was paid off.
                (from..from + rounds)
                    .chain([13551, 4040, 9992, 20424])
                    .filter(|r| r % 4 == n)
                    .flat_map(a_round)
                    .collect::<Vec<_>>()
            })
        };
        let all: Vec<_> = (0..4).map(some).collect();
        all.into_iter().flat_map(|t| t.join().unwrap()).collect()
    });
    let some = wrong[..wrong.len().min(9)].join("\n");
    assert!(wrong.is_empty(), "{} wrong\n{some}", wrong.len());
}
fn a_round(round: u64) -> Vec<String> {
    let mut seed = round + 11;
    let mut any = move |most: i64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((seed >> 33) as i64) % most
    };
    any(9);
    let mut wrong = vec![];
    let db = if any(2) == 0 { student() } else { worker() };
    for code in ["1271", "1275", "1279"] {
        plan(&db, code, |p| {
            p.doing = [Doing::Study, Doing::Work, Doing::Off][any(3) as usize];
            (p.tuition, p.osap, p.pay, p.rent) = (any(600_000), any(600_000), any(300_000), any(90_000));
            (p.tuition_paid, p.osap_sure, p.pay_sure, p.rent_mine) =
                (any(2) == 0, any(2) == 0, any(3) > 0, any(2) == 0);
            let first = Term::from_code(code).unwrap().first();
            p.tuition_due = (any(2) == 0).then(|| first - Days::new(any(30) as u64));
        });
    }
    let work = Some(any(200_000)).filter(|w| w % 2 == 0);
    let study = Some(any(50_000)).filter(|s| s % 2 == 0);
    go(&db, Act::Payments { work, study });
    if any(3) == 0 {
        for text in ["Shoes $140 by Apr 1", "Trip $900 by Aug 1"] {
            let text = text.into();
            go(&db, Act::Goal { id: None, text });
        }
    }
    if any(3) == 0 {
        let mut accounts = all::<Account>(&db).unwrap();
        accounts.retain(|a| a.kind != Kind::Chequing);
        accounts.sort_by(|a, b| a.name.cmp(&b.name));
        go(&db, Act::RemoveAccount(accounts[any(3) as usize].id));
    }
    let mut day = d("02-05") + Days::new(any(30) as u64);
    for _ in 0..4 {
        let text = day.to_string();
        for _ in 0..any(4) {
            let cards = all::<Account>(&db)
                .unwrap()
                .into_iter()
                .filter(|a| a.kind == Kind::Card);
            let card = cards.min_by(|a, b| a.name.cmp(&b.name));
            let account = card.map(|a| a.id).filter(|_| any(2) == 0);
            spend(&db, any(9000), "Food", &text, account);
        }
        let mut before = on(&db, &text);
        let mut done = vec![];
        for _ in 0..12 {
            let rows: Vec<_> = before.coming.iter().filter(|c| c.what.is_some()).cloned().collect();
            if rows.is_empty() {
                break;
            }
            let c = rows[any(rows.len() as i64) as usize].clone();
            let (what, due, cents) = (c.what.clone().unwrap(), c.day, c.cents.abs());
            let pay = what.clone();
            let at = noon(day) + chrono::TimeDelta::seconds(done.len() as i64);
            act(&db, Act::Pay { what: pay, due, cents }, day, at).unwrap();
            let after = on(&db, &text);
            done.push(format!("{} {cents}", c.name));
            // Something that is only due after the next payday is paid early
            // with what there is to spend. It never makes that more.
            let fees = what.starts_with(FEES);
            let early = due >= before.until && !fees;
            let to_save = before.coming.iter().find(|c| c.name == "To savings");
            let too_much = fees && before.savings - to_save.map_or(0, |c| c.cents) < cents;
            // A move counts as done with nine tenths of it. If more has to be
            // moved after all, the rest is asked for again too.
            let from_savings = |m: &View| {
                m.coming
                    .iter()
                    .find(|c| c.name == "From savings")
                    .map_or(0, |c| c.cents)
            };
            let let_go = match (from_savings(&before), from_savings(&after)) {
                (0, asked) => (asked - cents).max(0),
                _ => 0,
            };
            let more = after.left - before.left;
            // Savings that are only offered make up for what is missing.
            let offer = what == USE && before.left < 0 && (before.left..200).contains(&after.left);
            // If far more came from savings than was needed, it isn't asked back
            // but stays for later. What was spent too much comes out of that.
            let asks = |m: &View| m.coming.iter().any(|c| c.name == "To savings");
            let stays = before.left < 0 && after.left == 0 && asks(&before) && !asks(&after);
            let fine = what == PAY || too_much || offer || stays;
            if !fine && (more > 300 + let_go || (more < -300 && !early)) {
                wrong.push(format!(
                    "{round} {day} {done:?}: left {} -> {}\n   {:?}\n   {:?}\n   {:?}",
                    before.left, after.left, before.set, after.set, before.terms[0].plan
                ));
            }
            if after.coming.iter().any(|a| a.what == c.what && a.day == c.day) {
                wrong.push(format!("{round} {day} {done:?}: listed again"));
            }
            before = after;
        }
        // Typing what there is changes nothing either. Only a bill that nobody
        // ticked is taken as paid by then.
        let bill = |c: &Coming| c.what.as_ref().is_some_and(|w| w.starts_with("bill")) && c.day < day;
        if !before.coming.iter().any(bill) {
            for a in all::<Account>(&db).unwrap() {
                let at = noon(day) + chrono::TimeDelta::hours(1);
                typed_at(&db, day, &a.name, has(&db, &text, &a.name), at);
            }
            let after = on(&db, &text);
            if (after.left, listed(&after)) != (before.left, listed(&before)) {
                wrong.push(format!(
                    "{round} {day} typed: left {} -> {}\n   {:?}\n   {:?}",
                    before.left,
                    after.left,
                    listed(&before),
                    listed(&after)
                ));
            }
        }
        // Buying what was saved for isn't spending.
        if let Some(goal) = all::<Goal>(&db).unwrap().pop() {
            let cents = 100 * (1 + any(600));
            let mut accounts = all::<Account>(&db).unwrap();
            accounts.retain(|a| a.kind != Kind::Savings || has(&db, &text, &a.name) >= cents);
            accounts.sort_by(|a, b| a.name.cmp(&b.name));
            let account = Some(accounts[any(accounts.len() as i64) as usize].id);
            let at = |m| noon(day) + chrono::TimeDelta::hours(2) + chrono::TimeDelta::minutes(m);
            act(&db, Act::Saved(goal.id, cents), day, at(0)).unwrap();
            let before = on(&db, &text);
            let what = Act::Bought {
                goal: goal.id,
                cents,
                account,
            };
            act(&db, what, day, at(1)).unwrap();
            let after = on(&db, &text);
            // What this payday had for it can be spent.
            let share = before.goals.iter().find(|g| g.id == goal.id).unwrap().each;
            let later = before.set.iter().filter(|s| s.0 == "For later").map(|s| s.1);
            // So can what was paid on a card beyond the plan, if this was bought
            // with one.
            let on = |v: &View| v.set.iter().filter(|s| s.0 == "On cards").map(|s| s.1).sum::<Cents>();
            let more = on(&after) - on(&before);
            let paid = if more > 0 { cents - more } else { 0 };
            let put = goal.put.map_or(0, |p| p.1);
            let share = share.unwrap_or_default() + later.sum::<Cents>() + paid + put;
            if !(-300..=share + 300).contains(&(after.left - before.left)) {
                let of = &accounts.iter().find(|a| Some(a.id) == account).unwrap().name;
                wrong.push(format!(
                    "{round} {day} bought {cents} {of}: left {} -> {}\n   {:?} {}\n   {:?} {}\n   {:?}",
                    before.left, after.left, before.set, before.savings, after.set, after.savings, after.terms[0].plan,
                ));
            }
        }
        day = day + Days::new(3 + any(20) as u64);
    }
    wrong
}
