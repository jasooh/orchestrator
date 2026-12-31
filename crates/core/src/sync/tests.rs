use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::Connection;
use serde_json::json;

use super::*;
use crate::alerts::Prefs;
use crate::merge::{merge, testing::*};
use crate::own::{About, Facts, Mine};
use crate::store::{self, Key};
use crate::{events, lines, money, statement, updates};

const T: &str = "1271";

fn db() -> Connection {
    store::open(std::path::Path::new(":memory:"), &Key([0; 32])).unwrap()
}
fn at(minute: u32) -> DateTime<Utc> {
    format!("2027-02-04T12:{minute:02}:00Z").parse().unwrap()
}
fn day() -> NaiveDate {
    "2027-02-04".parse().unwrap()
}

/// Sends everything of one device to the other.
fn send(from: &Connection, to: &Connection, now: DateTime<Utc>) {
    note_down(from, now).unwrap();
    take(to, &outgoing(from, 0).unwrap(), now).unwrap();
}
fn both(a: &Connection, b: &Connection, now: DateTime<Utc>) {
    send(a, b, now);
    send(b, a, now);
}
/// Everything that travels, as it stands in the tables.
fn all(db: &Connection) -> Tables {
    tables(db).unwrap()
}
fn event(db: &Connection, text: &str, now: DateTime<Utc>) -> i64 {
    events::set(db, None, day(), text, now).unwrap().unwrap()
}
fn texts(db: &Connection) -> Vec<String> {
    events::all(db).unwrap().into_iter().map(|e| e.text).collect()
}

fn spend(db: &Connection, cents: i64, now: DateTime<Utc>) -> i64 {
    let spend = money::Act::Spend {
        name: String::new(),
        cents,
        category: "Food".into(),
        day: day(),
        account: None,
    };
    money::act(db, spend, day(), now).unwrap()
}

/// A laptop with something of every kind.
fn full() -> Connection {
    let db = db();
    event(&db, "Volleyball 7 pm weekly", at(1));
    lines::write(&db, lines::Kind::Date, None, "Birthday Sep 23", day(), at(1)).unwrap();
    lines::set_note(&db, "<p>Likes tea</p>", at(1)).unwrap();
    spend(&db, 1250, at(1));
    let items = merge(vec![learn("1", "A3", FEB3_LATE)], vec![outline("o2", "Essay", None)]);
    store::save(&db, T, &items).unwrap();
    store::set_mine(&db, T, 5, Some(&record(5, "Essay"))).unwrap();
    store::set_setting(&db, "semester", T).unwrap();
    store::set_setting(&db, "targets 1271", r#"{"STAT 231":85.0}"#).unwrap();
    store::set_setting(&db, "hidden 1271", r#"["CS 136"]"#).unwrap();
    let what = updates::Happened {
        entry: None,
        course: "CS 136".into(),
        title: "A3".into(),
        kind: crate::own::Kind::New,
        was: None,
        now: None,
        detail: None,
    };
    updates::add(&db, T, at(1), &[what]).unwrap();
    db
}
fn record(id: i64, title: &str) -> Mine {
    serde_json::from_value(json!({
        "id": id, "course": "CS 136", "about": About::Added, "facts": Facts { title: title.into(), ..Facts::default() },
    }))
    .unwrap()
}

#[test]
fn a_new_device_gets_everything() {
    let (a, b) = (full(), db());
    send(&a, &b, at(2));
    assert_eq!(all(&b), all(&a));
    assert!(all(&a).len() >= 10, "{:?}", all(&a).keys());
    assert_eq!(store::load(&b, T).unwrap(), store::load(&a, T).unwrap());
    assert_eq!(store::mine(&b, T).unwrap(), store::mine(&a, T).unwrap());
    assert_eq!(texts(&b), ["Volleyball 7 pm weekly"]);
    assert_eq!(lines::note(&b).unwrap(), "<p>Likes tea</p>");
    assert_eq!(updates::list(&b, T).unwrap(), updates::list(&a, T).unwrap());
}

#[test]
fn what_came_from_another_device_is_not_an_edit() {
    let (a, b) = (full(), db());
    send(&a, &b, at(2));
    note_down(&b, at(3)).unwrap();
    assert_eq!(outgoing(&b, 0).unwrap(), []);
    // And nothing is written twice for its own.
    let before = outgoing(&a, 0).unwrap();
    note_down(&a, at(3)).unwrap();
    assert_eq!(outgoing(&a, 0).unwrap(), before);
}

#[test]
fn sent_twice_changes_nothing() {
    let (a, b) = (full(), db());
    send(&a, &b, at(2));
    let (is, log) = (all(&b), changes::since(&b, 0).unwrap().len());
    assert!(!take(&b, &outgoing(&a, 0).unwrap(), at(3)).unwrap());
    assert_eq!((all(&b), changes::since(&b, 0).unwrap().len()), (is, log));
}

#[test]
fn two_fields_of_one_thing_both_stay() {
    let (a, b) = (db(), db());
    let id = event(&a, "Gym 6 pm weekly", at(1));
    both(&a, &b, at(2));
    events::set(&a, Some(id), day(), "Gym 7 pm weekly", at(3)).unwrap();
    events::skip(&b, id, day(), true, at(4)).unwrap();
    both(&a, &b, at(5));
    assert_eq!(all(&a), all(&b));
    let e = &events::all(&a).unwrap()[0];
    assert_eq!((e.text.as_str(), e.skips.len()), ("Gym 7 pm weekly", 1));
}

#[test]
fn the_latest_edit_of_a_field_wins_in_either_order() {
    for laptop_first in [true, false] {
        let (a, b) = (db(), db());
        let id = event(&a, "Gym", at(1));
        both(&a, &b, at(2));
        events::set(&a, Some(id), day(), "Early", at(3)).unwrap();
        events::set(&b, Some(id), day(), "Late", at(4)).unwrap();
        if laptop_first {
            both(&a, &b, at(5));
        } else {
            both(&b, &a, at(5));
        }
        send(&a, &b, at(6));
        assert_eq!(
            (texts(&a), texts(&b)),
            (vec!["Late".to_owned()], vec!["Late".to_owned()])
        );
    }
}

#[test]
fn a_removed_thing_that_was_edited_later_comes_back_whole() {
    let (a, b) = (db(), db());
    let id = event(&a, "Gym", at(1));
    both(&a, &b, at(2));
    events::set(&a, Some(id), day(), "", at(3)).unwrap();
    events::set(&b, Some(id), day(), "Gym 8 pm", at(4)).unwrap();
    both(&a, &b, at(5));
    assert_eq!(all(&a), all(&b));
    assert_eq!(texts(&a), ["Gym 8 pm"]);

    // And one that was edited before it was removed is gone.
    events::set(&b, Some(id), day(), "Gym 9 pm", at(6)).unwrap();
    events::set(&a, Some(id), day(), "", at(7)).unwrap();
    both(&a, &b, at(8));
    assert!(texts(&a).is_empty() && texts(&b).is_empty());
}

#[test]
fn a_clock_that_is_ahead_does_not_win_for_ever() {
    let (a, b) = (db(), db());
    let id = event(&a, "Ahead", at(50));
    both(&a, &b, at(1));
    events::set(&b, Some(id), day(), "Edited after seeing it", at(2)).unwrap();
    both(&a, &b, at(3));
    assert_eq!(texts(&a), ["Edited after seeing it"]);
}

#[test]
fn what_is_private_to_a_device_stays() {
    let (a, b) = (full(), db());
    for (key, value) in [
        ("pin_wrong", "3"),
        ("user", "20123456"),
        ("alerts_sent", "[]"),
        ("files 1271", "x"),
    ] {
        store::set_setting(&a, key, value).unwrap();
    }
    send(&a, &b, at(2));
    for key in ["pin_wrong", "user", "alerts_sent", "files 1271"] {
        assert_eq!(store::setting(&b, key).unwrap(), None, "{key}");
    }
    let sent = format!("{:?}", outgoing(&a, 0).unwrap());
    assert!(!sent.contains("20123456"));
}

#[test]
fn a_target_set_on_each_device_stays() {
    let (a, b) = (db(), db());
    let set = |db: &Connection, text: &str| store::set_setting(db, "targets 1271", text).unwrap();
    set(&a, r#"{"X":80.0}"#);
    both(&a, &b, at(1));
    set(&a, r#"{"X":80.0,"Y":70.0}"#);
    set(&b, r#"{"X":90.0}"#);
    both(&a, &b, at(2));
    for db in [&a, &b] {
        assert_eq!(
            store::setting(db, "targets 1271").unwrap().unwrap(),
            r#"{"X":90.0,"Y":70.0}"#
        );
    }
    // One that is taken out goes on both.
    set(&a, r#"{"Y":70.0}"#);
    both(&a, &b, at(3));
    assert_eq!(store::setting(&b, "targets 1271").unwrap().unwrap(), r#"{"Y":70.0}"#);
}

#[test]
fn what_is_switched_off_is_off_on_every_device() {
    let (a, b) = (db(), db());
    let set = |db: &Connection, prefs: &Prefs| {
        store::set_setting(db, "alerts", &serde_json::to_string(prefs).unwrap()).unwrap();
    };
    let read =
        |db: &Connection| -> Prefs { serde_json::from_str(&store::setting(db, "alerts").unwrap().unwrap()).unwrap() };
    let on = Prefs::default();
    let off = Prefs {
        summary: None,
        quiet: None,
        check_in: None,
        ..on.clone()
    };
    set(&a, &off);
    both(&a, &b, at(1));
    assert_eq!(read(&b), off);
    set(&b, &on);
    both(&a, &b, at(2));
    assert_eq!(read(&a), on);
    set(&a, &off);
    both(&a, &b, at(3));
    assert_eq!(read(&b), off);
    // An older version left it out here. That is no edit.
    store::set_setting(&b, "alerts", r#"{"changes":true}"#).unwrap();
    note_down(&b, at(4)).unwrap();
    let sent = outgoing(&b, 0).unwrap();
    note_down(&b, at(5)).unwrap();
    assert_eq!(outgoing(&b, 0).unwrap(), sent);
}

#[test]
fn a_check_on_the_laptop_moves_its_deadlines_on_the_phone() {
    let (a, b) = (full(), db());
    both(&a, &b, at(2));
    store::save(&a, T, &merge(vec![learn("1", "A3", FEB5_LATE)], vec![])).unwrap();
    store::forget_gone(&a, T, &["CS 136"], &[]).unwrap();
    both(&a, &b, at(3));
    assert_eq!(store::load(&b, T).unwrap(), store::load(&a, T).unwrap());
    // Only how it is now is kept of what was collected.
    let of = |k: &str| {
        changes::since(&a, 0)
            .unwrap()
            .into_iter()
            .filter(|c| c.kind == k)
            .count()
    };
    let once = of("deadline");
    store::save(&a, T, &merge(vec![learn("1", "A3", FEB3_LATE)], vec![])).unwrap();
    note_down(&a, at(4)).unwrap();
    assert_eq!(of("deadline"), once);
}

#[test]
fn an_undo_never_takes_back_what_another_device_wrote() {
    let (a, b) = (db(), db());
    let rev = store::set_mine(&a, T, 5, Some(&record(5, "Mine"))).unwrap();
    let step = spend(&a, 1250, at(1));
    both(&a, &b, at(2));
    let mut other = record(5, "Mine");
    other.done = Some(true);
    store::set_mine(&b, T, 5, Some(&other)).unwrap();
    spend(&b, 300, at(3));
    both(&a, &b, at(4));
    assert!(!store::undo_mine(&a, T, 5, rev).unwrap());
    assert!(!money::undo(&a, step, at(5)).unwrap());
    assert_eq!(store::mine(&a, T).unwrap(), [other]);
}

#[test]
fn an_item_with_nothing_decided_is_not_sent() {
    let db = db();
    let mut bare = record(5, "A3");
    bare.about = About::Item(vec![(crate::types::Source::LearnDropbox, "1".into())]);
    // As an older version may have left it.
    let data = serde_json::to_string(&bare).unwrap();
    db.execute(
        "INSERT INTO mine (term, id, rev, data) VALUES (?1, 5, 1, ?2)",
        (T, data),
    )
    .unwrap();
    note_down(&db, at(1)).unwrap();
    assert_eq!(outgoing(&db, 0).unwrap(), []);
    bare.done = Some(true);
    store::set_mine(&db, T, 5, Some(&bare)).unwrap();
    assert!(all(&db).contains_key(&("mine".into(), format!("{T}/5"))));
}

#[test]
fn both_versions_of_a_note_can_be_had() {
    let (a, b) = (db(), db());
    lines::set_note(&a, "<p>Laptop</p>", at(1)).unwrap();
    lines::set_note(&b, "<p>Phone</p>", at(2)).unwrap();
    both(&a, &b, at(3));
    for db in [&a, &b] {
        assert_eq!(lines::note(db).unwrap(), "<p>Phone</p>");
        let old: Vec<_> = lines::note_versions(db).unwrap().into_iter().map(|v| v.text).collect();
        assert_eq!(old, ["<p>Laptop</p>"]);
    }
}

#[test]
fn a_joining_device_keeps_what_was_written_and_drops_what_it_collected() {
    let (a, b) = (full(), db());
    event(&b, "Dentist", at(1));
    store::save(&b, T, &merge(vec![learn("9", "Another", FEB5_LATE)], vec![])).unwrap();
    note_down(&b, at(2)).unwrap();
    joining(&b, at(2)).unwrap();
    both(&a, &b, at(3));
    assert_eq!(all(&a), all(&b));
    assert_eq!(texts(&a).len(), 2);
    assert_eq!(store::load(&a, T).unwrap().len(), 2);
}

#[test]
fn typing_the_same_note_again_loses_nothing() {
    let (a, b) = (db(), db());
    lines::set_note(&a, "<p>Tea</p>", at(1)).unwrap();
    lines::set_note(&a, "<p>Tea</p>", at(2)).unwrap();
    both(&a, &b, at(3));
    assert_eq!(lines::note(&b).unwrap(), "<p>Tea</p>");
}

#[test]
fn a_budget_to_begin_with_is_there_once() {
    let (a, b) = (db(), db());
    money::begin(&a).unwrap();
    let food = money::Act::Line {
        id: Some(1),
        name: "Food".into(),
        monthly: 20000,
    };
    money::act(&a, food, day(), at(1)).unwrap();
    // The phone is opened for the first time after that.
    money::begin(&b).unwrap();
    both(&a, &b, at(3));
    assert_eq!(all(&a), all(&b));
    let names: Vec<_> = money::all::<money::Line>(&a)
        .unwrap()
        .into_iter()
        .map(|l| l.name)
        .collect();
    let mut once = names.clone();
    once.dedup();
    assert_eq!(names, once);
    assert_eq!(money::all::<money::Line>(&b).unwrap()[0].monthly, 20000);
}

#[test]
fn the_pin_is_the_same_on_every_device() {
    let (a, b) = (db(), db());
    store::set_setting(&a, PIN, "hash").unwrap();
    joining(&b, at(1)).unwrap();
    both(&a, &b, at(2));
    assert_eq!(store::setting(&b, PIN).unwrap().as_deref(), Some("hash"));
    // One that joins with a PIN and money of its own is never left without.
    let c = db();
    store::set_setting(&c, PIN, "other").unwrap();
    joining(&c, at(3)).unwrap();
    both(&db(), &c, at(4));
    assert_eq!(store::setting(&c, PIN).unwrap().as_deref(), Some("other"));
}

// ---- Money that two devices know of ----

/// Two devices with $1,000 in the same account since yesterday.
fn with_an_account() -> (Connection, Connection) {
    let (laptop, phone) = (db(), db());
    let account = money::Act::Account {
        id: None,
        name: "Chequing".into(),
        kind: money::Kind::Chequing,
        balance: Some(100_000),
        rate: 0,
        minimum: 0,
        due: 1,
    };
    money::act(&laptop, account, day().pred_opt().unwrap(), at(1)).unwrap();
    both(&laptop, &phone, at(2));
    (laptop, phone)
}

/// Reads a bank file with one line.
fn read_file(db: &Connection, name: &str, cents: i64, now: DateTime<Utc>) {
    let account = money::all::<money::Account>(db).unwrap()[0].id;
    let row = statement::Row {
        day: day(),
        name: name.into(),
        cents,
    };
    let (file, decided) = ((statement::Bank::Rbc, None), money::Decided::default());
    money::import(db, account, file, &[row], &decided, day(), now).unwrap();
}

/// What was spent, and what is left in the account.
fn spent(db: &Connection) -> (Vec<(String, i64, Option<String>)>, i64) {
    let (accounts, entries) = (
        money::all::<money::Account>(db).unwrap(),
        money::all::<money::Entry>(db).unwrap(),
    );
    let left = money::balance_of(&accounts[0], &accounts, &entries);
    let entries = entries.into_iter().map(|e| (e.name, e.cents, e.category));
    (entries.collect(), left)
}

#[test]
fn a_purchase_that_one_device_wrote_down_and_the_other_read_from_the_bank_is_one() {
    let (laptop, phone) = with_an_account();
    spend(&phone, 1250, at(3));
    read_file(&laptop, "BTG 2231 KW", -1250, at(5));
    both(&laptop, &phone, at(6));
    let one = vec![("BTG 2231 KW".to_owned(), -1250, Some("Food".to_owned()))];
    assert_eq!(spent(&phone), (one.clone(), 98_750));
    assert_eq!(spent(&laptop), (one, 98_750));
    // They agree, and there is nothing left to do.
    both(&laptop, &phone, at(7));
    assert_eq!(all(&laptop), all(&phone));
    let log = |db| changes::since(db, 0).unwrap().len();
    let before = (log(&laptop), log(&phone));
    both(&laptop, &phone, at(8));
    assert_eq!((log(&laptop), log(&phone)), before);
}

#[test]
fn one_that_was_written_down_after_the_file_was_read_is_another_one() {
    let (laptop, phone) = with_an_account();
    read_file(&laptop, "BTG 2231 KW", -1250, at(3));
    spend(&phone, 1250, at(5));
    both(&laptop, &phone, at(6));
    both(&laptop, &phone, at(7));
    assert_eq!((spent(&laptop).0.len(), spent(&laptop).1), (2, 97_500));
    assert_eq!(all(&laptop), all(&phone));
}

#[test]
fn what_was_ticked_off_on_both_is_one_even_if_the_bank_has_it_on_one() {
    let (laptop, phone) = with_an_account();
    let text = "Phone plan $50 on 4".to_owned();
    let bill = money::act(&laptop, money::Act::Bill { id: None, text }, day(), at(2));
    bill.unwrap();
    both(&laptop, &phone, at(2));
    let bill = money::all::<money::Bill>(&phone).unwrap()[0].id;
    let tick = || money::Act::Pay {
        what: format!("bill {bill}"),
        due: day(),
        cents: 5000,
    };
    money::act(&laptop, tick(), day(), at(3)).unwrap();
    read_file(&laptop, "FIDO MOBILE", -5000, at(4));
    // Later than on the laptop, and before it knows of that.
    money::act(&phone, tick(), day(), at(5)).unwrap();
    both(&laptop, &phone, at(6));
    both(&laptop, &phone, at(7));
    for db in [&laptop, &phone] {
        assert_eq!((spent(db).0.len(), spent(db).1), (1, 95_000), "{:?}", spent(db).0);
    }
    assert_eq!(all(&laptop), all(&phone));
}

#[test]
fn whenever_two_devices_sync_every_purchase_counts_once() {
    // The same numbers each time.
    let mut last = 7_u64;
    let mut below = |n: u64| {
        last = last
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (last >> 33) % n
    };
    for round in 0..150 {
        let (laptop, phone) = with_an_account();
        let account = money::all::<money::Account>(&laptop).unwrap()[0].id;
        let devices = [&laptop, &phone];
        // Of each: the amount, whether it was written down, and who read it.
        let mut made: Vec<(i64, bool, [bool; 2])> = vec![];
        for step in 0..24 {
            let now = at(3 + step * 2);
            let which = below(2) as usize;
            match below(6) {
                0..=2 => {
                    let cents = 1000 + 37 * made.len() as i64;
                    let written = below(4) > 0;
                    if written {
                        spend(devices[which], cents, now);
                    }
                    made.push((cents, written, [false; 2]));
                }
                3 => {
                    let rows: Vec<statement::Row> = made
                        .iter_mut()
                        .filter(|m| !m.2[which])
                        .map(|m| {
                            m.2[which] = true;
                            statement::Row {
                                day: day(),
                                name: format!("PLACE {}", m.0),
                                cents: -m.0,
                            }
                        })
                        .collect();
                    let (file, decided) = ((statement::Bank::Rbc, None), money::Decided::default());
                    money::import(devices[which], account, file, &rows, &decided, day(), now).unwrap();
                }
                4 => send(devices[which], devices[1 - which], now),
                _ => both(devices[which], devices[1 - which], now),
            }
        }
        both(&laptop, &phone, at(55));
        both(&laptop, &phone, at(56));
        assert_eq!(all(&laptop), all(&phone), "round {round}");
        let known = made.iter().filter(|m| m.1 || m.2 != [false; 2]);
        let mut known: Vec<i64> = known.map(|m| -m.0).collect();
        known.sort_unstable();
        let mut counted: Vec<i64> = spent(&laptop).0.iter().map(|e| e.1).collect();
        counted.sort_unstable();
        assert_eq!(counted, known, "round {round}");
    }
}
