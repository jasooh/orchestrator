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
    begin(&db, now()).unwrap();
    let account = |name: &str, kind, balance, rate, minimum, due| Act::Account {
        id: None,
        name: name.into(),
        kind,
        balance,
        rate,
        minimum,
        due,
    };
    go(&db, account("Chequing", Kind::Chequing, 36_100, 0, 0, 1));
    go(&db, account("Savings", Kind::Savings, 220_000, 0, 0, 1));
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
fn id(db: &Connection, name: &str) -> i64 {
    all::<Account>(db)
        .unwrap()
        .into_iter()
        .find(|a| a.name == name)
        .unwrap()
        .id
}

#[test]
fn left_to_spend_is_what_the_bills_before_payday_leave() {
    let db = student();
    let v = view(&db);
    assert_eq!(
        (v.payday, v.chequing, v.due, v.aside, v.left),
        (d("02-18"), 36_100, 17_700, 0, 18_400)
    );
    let coming: Vec<_> = v.coming.iter().map(|c| (c.name.as_str(), c.day, c.cents)).collect();
    assert_eq!(
        coming[..4],
        [
            ("Spotify", d("02-08"), -1200),
            ("RBC", d("02-12"), -7000),
            ("Phone plan", d("02-14"), -4500),
            ("CIBC", d("02-15"), -5000),
        ]
    );
    assert_eq!((coming[4].0, coming[4].1), ("From savings", d("02-18")));
    let at = |day| v.forecast.iter().find(|f| f.0 == d(day)).unwrap().1;
    assert_eq!(
        (at("02-04"), at("02-08"), at("02-17"), at("02-18")),
        (36_100, 34_900, 18_400, 18_400 + coming[4].2)
    );
}

#[test]
fn a_bill_counts_until_it_is_paid() {
    let db = student();
    let bill = all::<Bill>(&db).unwrap()[0].id;
    // Late: still counted, and first.
    let late = on(&db, "02-09");
    assert!(late.coming[0].late && late.coming[0].name == "Spotify" && late.due == 17_700);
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
    assert_eq!((v.due, v.chequing, v.left), (16_500, 34_900, 18_400));
    pay(format!("card {}", id(&db, "RBC")), "02-12", 7000);
    let v = on(&db, "02-10");
    assert_eq!((v.due, v.left, v.debt.now), (9500, 18_400, 364_000 - 7000));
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
        &BTreeMap::new(),
        now(),
    )
    .unwrap();
    assert!(!on(&db, "02-16").coming.iter().any(|c| c.name == "Phone plan"));
}

#[test]
fn paydays_come_every_two_weeks_and_never_on_a_weekend() {
    let db = student();
    let mut b = Books::read(&db).unwrap();
    assert_eq!(b.paydays(d("02-04"), d("03-20")), [d("02-18"), d("03-04"), d("03-18")]);
    // On the day itself, the next one is meant. Also before the first.
    assert_eq!(
        (b.next_payday(d("02-18")), b.next_payday(d("01-01"))),
        (d("03-04"), d("01-07"))
    );
    b.basics.payday = Some(d("02-20")); // a Saturday
    assert_eq!(
        b.paydays(d("02-04"), d("03-20")),
        [d("02-05"), d("02-19"), d("03-05"), d("03-19")]
    );
    assert_eq!(b.next_payday(d("02-19")), d("03-05"));
    b.basics.payday = Some(d("02-21")); // a Sunday
    assert_eq!(
        (
            b.next_payday(d("02-18")),
            b.next_payday(d("02-19")),
            b.next_payday(d("02-20"))
        ),
        (d("02-19"), d("03-05"), d("03-05"))
    );
    b.basics.payday = None;
    for day in d("01-01").iter_days().take(400) {
        let next = b.next_payday(day);
        assert!(next > day && next.weekday() == Weekday::Fri, "{day} {next}");
    }
}

#[test]
fn a_study_term_lives_from_savings() {
    let db = student();
    go(
        &db,
        Act::Goal {
            id: None,
            text: "Shoes $140 by Apr 1".into(),
        },
    );
    let v = view(&db);
    // $620 a month without the minimums' $120: 740 - 60 of it are bills.
    assert_eq!((v.monthly_bills, v.minimums), (6000, 12_000));
    assert_eq!(
        (v.each.bills, v.each.from_savings),
        (a_payday(18_000), a_payday(18_000) + a_payday(50_000))
    );
    assert_eq!((v.goals[0].each, v.each.left), (Some(3500), a_payday(50_000) - 3500));
    assert!(v.goals_fit);
    go(
        &db,
        Act::Goal {
            id: None,
            text: "Car $9,000 by Mar 1".into(),
        },
    );
    assert!(!view(&db).goals_fit);
    go(
        &db,
        Act::Goal {
            id: None,
            text: "Someday $500".into(),
        },
    );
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
    // In red in every term before it too.
    assert_eq!(v.terms[0].ahead.as_ref().unwrap().0, "Spring 2027");
    plan(&db, "1275", |p| (p.pay, p.pay_sure) = (125_000, true));
    plan(&db, "1279", |p| {
        (p.tuition, p.osap, p.osap_sure) = (480_000, 200_000, true)
    });
    let v = on(&db, "05-05");
    let need = v.next_study.as_ref().unwrap();
    assert_eq!(
        (need.name.as_str(), need.parts[0].2, need.total),
        ("Fall 2027", 280_000, 280_000 + 4 * 68_000)
    );
    assert_eq!(v.each.pay, 125_000);
}

#[test]
fn a_work_term_pays_bills_then_next_term_then_cards() {
    let db = student();
    plan(&db, "1275", |p| (p.pay, p.pay_sure) = (125_000, true));
    plan(&db, "1279", |p| p.tuition = 280_000);
    let v = on(&db, "05-05");
    let (e, need) = (&v.each, v.next_study.as_ref().unwrap());
    assert_eq!(e.next_term, need.each);
    assert_eq!(need.saved, 220_000);
    assert!(e.cards > 0 && e.emergency == 0);
    assert_eq!(e.pay, e.bills + e.next_term + e.cards + e.left);
    assert!(
        e.left >= a_payday(v.lines.iter().map(|l| l.monthly).sum()),
        "the budget comes first"
    );
    // Too little for everything: the cards go without, then the next term.
    plan(&db, "1275", |p| (p.pay, p.pay_sure) = (50_000, true));
    let e = on(&db, "05-05").each;
    assert!(e.next_term > 0 && e.cards == 0);
    // Without debt it goes to the emergency fund.
    for name in ["RBC", "CIBC"] {
        go(&db, Act::RemoveAccount(id(&db, name)));
    }
    plan(&db, "1275", |p| (p.pay, p.pay_sure) = (200_000, true));
    let e = on(&db, "05-05").each;
    assert!(e.cards == 0 && e.emergency > 0);
}

#[test]
fn study_terms_in_a_row_are_added_together() {
    let db = student();
    plan(&db, "1279", |p| p.tuition = 300_000);
    plan(&db, "1281", |p| (p.doing, p.tuition) = (Doing::Study, 310_000));
    plan(&db, "1285", |p| p.doing = Doing::Work);
    let need = on(&db, "05-05").next_study.unwrap();
    assert_eq!(
        (need.name.as_str(), need.total),
        ("Fall 2027 and Winter 2028", 610_000 + 8 * 68_000)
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
    // Two weeks before a term it is asked about.
    assert_eq!(on(&db, "04-16").new_term, None);
    assert_eq!(on(&db, "04-17").new_term.as_deref(), Some("1275"));
    assert_eq!(on(&db, "05-20").new_term.as_deref(), Some("1275"));
}

#[test]
fn interest_and_payments() {
    let card = |owed, rate, minimum| Card {
        id: 1,
        owed,
        rate,
        minimum,
    };
    // 24% a year is 2% a month.
    let mut one = [card(100_000, 2400, 5000)];
    assert_eq!(month(&mut one, 0), (2000, 5000));
    assert_eq!(one[0].owed, 97_000);
    // The rest goes to the highest rate, and over to the next once it is gone.
    let mut two = [card(10_000, 1200, 1000), card(3000, 2400, 1000)];
    assert_eq!(month(&mut two, 6000), (160, 6000));
    assert_eq!((two[0].owed, two[1].owed), (10_100 - 1000 - 1940, 0));
}

#[test]
fn a_debt_that_interest_keeps_alive_is_never_paid_off() {
    let card = Card {
        id: 1,
        owed: 100_000,
        rate: 2400,
        minimum: 2000,
    };
    let p = payoff(vec![card], d(TODAY), |_| 0);
    assert_eq!((p.free, p.curve.len()), (None, 61));
    let p = payoff(
        vec![Card {
            minimum: 50_000,
            ..card
        }],
        d(TODAY),
        |_| 0,
    );
    assert_eq!((p.free, p.months), (Some(d("05-01")), 3));
    assert_eq!(p.curve.last().unwrap().1, 0);
    assert_eq!(p.interest, 2000 + 1040 + 61);
    assert_eq!(payoff(vec![], d(TODAY), |_| 0).months, 0);
}

#[test]
fn paying_more_ends_sooner_and_costs_less() {
    let db = student();
    go(
        &db,
        Act::Payments {
            work: 65_000,
            study: 12_000,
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
    go(&db, Act::Payments { work: 0, study: 0 });
    assert_eq!((view(&db).debt.work, view(&db).debt.study), (12_000, 12_000));
}

#[test]
fn spending_is_compared_with_the_months_before() {
    let db = student();
    let spend = |cents, category: &str, day: &str| {
        go(
            &db,
            Act::Spend {
                name: "".into(),
                cents,
                category: category.into(),
                day: d(day),
                account: None,
            },
        )
    };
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
    let v = view(&db);
    // In the savings account, where it is not for the term.
    assert_eq!((v.savings, v.aside, v.left), (214_000, 0, 18_400));
    go(&db, Act::RemoveAccount(id(&db, "Savings")));
    let v = view(&db);
    assert_eq!((v.savings, v.aside, v.left), (0, 6000, 12_400));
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
    let books = Books::read(&db).unwrap();
    assert_eq!(
        books.on_calendar(d("02-08"), d("02-18")),
        [
            (d("02-08"), "Bill due", false),
            (d("02-12"), "Bill due", false),
            (d("02-14"), "Bill due", false),
            (d("02-15"), "Bill due", false),
            (d("02-18"), "Transfer", false),
        ]
    );
    go(&db, Act::Wait(8000));
    let trial = Act::Bill {
        id: None,
        text: "Gym $35 trial until Feb 8".into(),
    };
    go(&db, trial);
    let id = all::<Bill>(&db).unwrap().last().unwrap().id;
    go(&db, Act::Trial(id, Trial::Cancel));
    let say = Books::read(&db).unwrap().to_say(d(TODAY));
    // Two bills on one day are one alert.
    assert_eq!(
        say[..3],
        [
            (d("02-06"), Say::Purchase),
            (d("02-08"), Say::Bill),
            (d("02-08"), Say::Trial)
        ]
    );
}

#[test]
fn a_new_planner_has_figures_too() {
    let db = store::open(std::path::Path::new(":memory:"), &store::Key([0; 32])).unwrap();
    begin(&db, now()).unwrap();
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
                    work: any(200_000),
                    study: any(50_000),
                },
            );
        }
        let day = d("02-04") + Days::new(any(500) as u64);
        let v = Books::read(&db).unwrap().view(day);
        assert_eq!(v.left, v.chequing - v.due - v.aside);
        assert_eq!(v.forecast[0].0, day);
        assert_eq!(v.forecast.last().unwrap().0, v.payday);
        assert!(v.payday > day && (v.payday - day).num_days() <= 16);
        assert!(v.curve.iter().all(|p| p.savings >= 0 && p.debt >= 0));
        assert!(v.curve.windows(2).all(|w| w[0].day <= w[1].day));
        let e = &v.each;
        assert_eq!(
            e.left,
            e.pay + e.from_savings - e.bills - e.next_term - e.cards - e.emergency - e.goals
        );
        if let Some(n) = &v.next_study {
            assert_eq!(n.parts.iter().map(|p| p.2).sum::<Cents>(), n.total);
            assert_eq!(n.parts.iter().map(|p| p.1).sum::<Cents>(), n.saved);
        }
    }
}
