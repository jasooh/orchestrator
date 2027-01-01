use super::*;
use crate::merge::merge;
use crate::types::Sitting;

const LINE: &str = "Hand in the lab 1 report on Feb 5.";
const TWO: &str = "Midterms are on Feb 5 and Mar 9";

fn winter() -> Term {
    Term::from_code("1271").unwrap()
}

/// "02-05" or "02-05 23:59" or "02-05 14:30-15:20", in 2027.
fn when(text: &str) -> When {
    let (day, times) = text.split_once(' ').unwrap_or((text, ""));
    let (time, until) = times.split_once('-').unwrap_or((times, ""));
    let clock = |t: &str| (!t.is_empty()).then(|| t.to_owned());
    When {
        day: format!("2027-{day}").parse().unwrap(),
        time: clock(time),
        until: clock(until),
    }
}

fn day(text: &str) -> NaiveDate {
    when(text).day
}

fn show(w: &When) -> String {
    let time = w.time.as_ref().map(|t| format!(" {t}")).unwrap_or_default();
    let until = w.until.as_ref().map(|t| format!("-{t}")).unwrap_or_default();
    format!("{}{time}{until}", w.day.format("%m-%d"))
}

fn from(source: Source, title: &str, date: Option<&str>) -> Deadline {
    let at = date.map(|d| At::read(&when(d), winter()).unwrap());
    Deadline {
        source,
        source_id: format!("{source:?} {title}"),
        course: "CS 136".into(),
        title: title.into(),
        due_at: at.map(|a| a.due_at),
        all_day: at.is_some_and(|a| a.all_day),
        closes_at: None,
        weight: None,
        date_text: (source == Source::Outline && date.is_none()).then(|| "Week 5, Feb 1-5".into()),
        sitting: None,
        submitted: false,
    }
}

/// On LEARN still with the dates of a year ago, such as "02-05".
fn old(title: &str, due: &str, closes: Option<&str>) -> Deadline {
    let ago = |text: &str| Some(At::read(&when(text), winter()).unwrap().due_at - chrono::Duration::days(365));
    let mut d = Deadline {
        due_at: ago(due),
        closes_at: closes.and_then(ago),
        ..from(Source::LearnDropbox, title, None)
    };
    d.take_out_old(winter(), true);
    d
}

fn learn(date: &str) -> Deadline {
    from(Source::LearnDropbox, "A3", Some(date))
}

fn outline(date: &str) -> Deadline {
    from(Source::Outline, "A3", Some(date))
}

fn exam(date: &str, room: Option<&str>, seat: Option<&str>) -> Deadline {
    let ends_at = At::read(&when(date), winter()).unwrap().ends_at;
    let sitting = Sitting {
        ends_at,
        room: room.map(Into::into),
        seat: seat.map(Into::into),
        ..Sitting::default()
    };
    Deadline {
        sitting: Some(sitting),
        ..from(Source::Odyssey, "Midterm", Some(date))
    }
}

/// The app without its window: what the sites say, and what you did.
#[derive(Default, Clone)]
struct App {
    saved: Vec<Merged>,
    mine: Vec<Mine>,
    lines: Lines,
    next: i64,
}

impl App {
    fn new(items: Vec<Deadline>) -> App {
        App {
            saved: merge(items, vec![]),
            next: 1,
            ..App::default()
        }
    }

    fn with_line(line: &str) -> App {
        App {
            lines: Lines::from([("CS 136".into(), vec![Line::new(line, "Outline")])]),
            next: 1,
            ..App::default()
        }
    }

    fn view(&self) -> Vec<Entry> {
        view(&self.saved, &self.mine, &self.lines, winter())
    }

    /// A check that read everything. Gives its news as "Kind Title".
    fn check(&mut self, items: Vec<Deadline>) -> Vec<String> {
        let (before, old) = (self.view(), std::mem::replace(&mut self.saved, merge(items, vec![])));
        follow(&old, &self.saved, &mut self.mine);
        let after = self.view();
        let title = |id: &str| after.iter().find(|e| e.id == id).unwrap().title.clone();
        news(&before, &after)
            .iter()
            .map(|n| format!("{:?} {}", n.kind, title(&n.id)))
            .collect()
    }

    fn entry(&self, title: &str) -> Entry {
        let all = self.view();
        all.iter()
            .find(|e| e.title == title && !e.gone)
            .unwrap_or_else(|| panic!("no {title} in {all:#?}"))
            .clone()
    }

    fn try_to(&mut self, e: &Entry, action: Action) -> Result<(), Refused> {
        let (id, r) = change(
            &self.saved,
            &self.mine,
            &self.lines,
            winter(),
            self.next,
            &e.id,
            &e.mark,
            &action,
        )?;
        // What is saved can be read again.
        let r: Option<Mine> = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
        self.next = self.next.max(id + 1);
        self.mine.retain(|m| m.id != id);
        self.mine.extend(r);
        Ok(())
    }

    fn act(&mut self, title: &str, action: Action) -> &mut Self {
        let e = self.entry(title);
        self.try_to(&e, action).unwrap();
        self
    }

    fn refuse(&mut self, title: &str, action: Action) -> Refused {
        let e = self.entry(title);
        self.try_to(&e, action.clone()).expect_err(&format!("{action:?}"))
    }

    fn add(&mut self, title: &str, date: &str) {
        let new = New {
            course: "CS 136".into(),
            title: title.into(),
            when: when(date),
            test: false,
            room: None,
            seat: None,
        };
        self.mine.push(add(&new, self.next, winter()).unwrap());
        self.next += 1;
    }

    /// Everything about the dates of A3 in one line.
    fn a3(&self) -> String {
        line(&self.entry("A3"))
    }

    fn all(&self) -> Vec<String> {
        self.view()
            .iter()
            .filter(|e| !e.gone)
            .map(|e| format!("{} {}", e.title, e.when.as_ref().map_or("?".into(), show)))
            .collect()
    }

    fn gone(&self) -> Vec<String> {
        self.view().iter().filter(|e| e.gone).map(|e| e.title.clone()).collect()
    }
}

fn line(e: &Entry) -> String {
    let said = |all: &[Said]| {
        all.iter()
            .map(|s| format!("{} {}", s.from, show(&s.when)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut text = e.when.as_ref().map_or("?".into(), show);
    if e.open {
        text += &format!(" open[{}]", said(&e.two));
    }
    if e.picked {
        text += " picked";
    }
    if let Some(w) = &e.ext {
        text += &format!(" ext from {}", show(w));
    }
    if let Some(w) = &e.ask {
        text += &format!(" ask {}", show(w));
    }
    if !e.clash.is_empty() {
        text += &format!(" clash[{}]", said(&e.clash));
    }
    if let Some(w) = e
        .was
        .as_ref()
        .and_then(|w| w.when.as_ref())
        .filter(|w| Some(*w) != e.when.as_ref())
    {
        text += &format!(" was {}", show(w));
    }
    text
}

fn to(date: &str) -> Action {
    Action::Date {
        when: when(date),
        title: None,
        settle: false,
    }
}

// Dates and times

#[test]
fn a_date_is_read_in_waterloo_time() {
    let read = |d| At::read(&when(d), winter()).map(|a| (a.due_at.to_rfc3339(), a.all_day));
    assert_eq!(read("02-05"), Some(("2027-02-05T05:00:00+00:00".into(), true)));
    assert_eq!(read("02-05 23:59"), Some(("2027-02-06T04:59:00+00:00".into(), false)));
    // The clocks go forward on March 14.
    assert_eq!(read("03-13 23:59"), Some(("2027-03-14T04:59:00+00:00".into(), false)));
    assert_eq!(read("03-14 23:59"), Some(("2027-03-15T03:59:00+00:00".into(), false)));
    assert_eq!(
        read("03-14 02:30"),
        Some(("2027-03-14T07:30:00+00:00".into(), false)),
        "no such time: 3:30"
    );
}

#[test]
fn only_days_of_the_semester_are_taken() {
    let ok = |d: &str| {
        At::read(
            &When {
                day: d.parse().unwrap(),
                time: None,
                until: None,
            },
            winter(),
        )
        .is_some()
    };
    assert!(ok("2027-01-01") && ok("2027-04-30"));
    assert!(!ok("2026-12-31") && !ok("2027-05-01") && !ok("2026-02-05") && !ok("0027-02-05"));
    let fall = Term::from_code("1269").unwrap();
    assert_eq!(
        (fall.first(), fall.last()),
        ("2026-09-01".parse().unwrap(), "2026-12-31".parse().unwrap())
    );
}

#[test]
fn times_have_to_make_sense() {
    for bad in [
        "02-05 25:00",
        "02-05 7pm",
        "02-05 15:00-15:00",
        "02-05 15:00-14:00",
        "02-05 -14:00",
    ] {
        assert_eq!(At::read(&when(bad), winter()), None, "{bad}");
    }
    for good in [
        "02-05",
        "02-05 00:00",
        "02-05 14:30-15:20",
        "03-14 23:59",
        "03-14 01:00-04:00",
    ] {
        assert_eq!(show(&At::read(&when(good), winter()).unwrap().show()), good);
    }
}

#[test]
fn midnight_is_the_end_of_the_day_before() {
    let mut app = App::new(vec![learn("02-06 00:00")]);
    assert_eq!(app.a3(), "02-05 23:59");
    // You extend it to the day that you pick.
    app.act("A3", Action::Extend(day("02-06")));
    assert_eq!(app.a3(), "02-06 23:59 ext from 02-05 23:59");
    app.act("A3", Action::EndExtension).act("A3", Action::Ask(day("02-06")));
    assert_eq!(app.a3(), "02-05 23:59 ask 02-06 23:59");
    // It is no news that a site writes it the other way.
    assert_eq!(app.check(vec![learn("02-05 23:59")]), Vec::<String>::new());
    // Your own words for it.
    let mut app = App::default();
    app.add("Reading", "02-06 00:00");
    assert_eq!(app.all(), ["Reading 02-05 23:59"]);
    // A day without a time is that day, and an exam starts when it says.
    let one = |d: Deadline| line(&App::new(vec![d]).view()[0]);
    assert_eq!(one(learn("02-06")), "02-06");
    assert_eq!(one(exam("02-06 00:00", None, None)), "02-06 00:00");
    assert_eq!(one(exam("02-06 00:00-01:30", None, None)), "02-06 00:00-01:30");
}

#[test]
fn midnight_is_not_asked_about() {
    // The same night in other words, or either of the two days.
    for other in ["02-05 23:59", "02-05", "02-06"] {
        assert_eq!(
            App::new(vec![learn("02-06 00:00"), outline(other)]).a3(),
            "02-05 23:59",
            "{other}"
        );
        let mut app = App::new(vec![outline(other)]);
        app.act("A3", to("02-05 23:59"));
        app.check(vec![outline(other), learn("02-06 00:00")]);
        let a3 = app.a3();
        assert!(a3.starts_with("02-05 23:59") && !a3.contains('['), "{other}: {a3}");
    }
    assert_eq!(
        App::new(vec![learn("02-06 00:00"), outline("02-06 17:00")]).a3(),
        "02-05 23:59 open[LEARN 02-05 23:59, Outline 02-06 17:00]"
    );
    // What you wrote yourself is found again, and what you pick is taken.
    let mut app = App::default();
    app.add("A3", "02-05 23:59");
    app.check(vec![learn("02-06 00:00")]);
    assert_eq!(app.all(), ["A3 02-05 23:59"]);
    let mut app = App::new(vec![learn("02-06 00:00"), outline("02-08")]);
    app.act("A3", Action::Use(when("02-05 23:59")));
    assert_eq!(app.a3(), "02-05 23:59 picked");
    // A sentence that says 12:00 am is answered with its day.
    let line = "Hand in the lab 1 report on Feb 8, 12:00 am.";
    let mut app = App::with_line(line);
    let e = app.view()[0].clone();
    let days = &e.need.as_ref().unwrap().days;
    let (day, time) = (days[0].day, days[0].time.clone());
    let when = When { day, time, until: None };
    let title = Some("Lab 1".into());
    app.try_to(
        &e,
        Action::Date {
            when,
            title,
            settle: false,
        },
    )
    .unwrap();
    assert_eq!(app.all(), ["Lab 1 02-07 23:59"]);
}

#[test]
fn an_extension_over_the_clock_change_keeps_the_time() {
    let mut app = App::new(vec![learn("03-12 23:59")]);
    app.act("A3", Action::Extend(day("03-15")));
    assert_eq!(app.a3(), "03-15 23:59 ext from 03-12 23:59");
    let mut app = App::new(vec![exam("03-12 14:30-16:20", None, None)]);
    app.act("Midterm", Action::Extend(day("03-19")));
    assert_eq!(
        line(&app.entry("Midterm")),
        "03-19 14:30-16:20 ext from 03-12 14:30-16:20"
    );
}

// Extensions

#[test]
fn an_extension_stays_when_nothing_new_is_said() {
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", Action::Extend(day("02-08")));
    for _ in 0..3 {
        assert_eq!(app.check(vec![learn("02-05 23:59")]), Vec::<String>::new());
        assert_eq!(app.a3(), "02-08 23:59 ext from 02-05 23:59");
    }
    app.act("A3", Action::EndExtension);
    assert_eq!(
        (app.a3().as_str(), app.mine.len()),
        ("02-05 23:59", 0),
        "nothing of yours is left"
    );
}

#[test]
fn a_new_date_after_an_extension_is_her_choice() {
    for (new, kept, used) in [
        ("02-06 23:59", "02-08 23:59 ext from 02-06 23:59", "02-06 23:59"),
        // Only the time is another.
        ("02-05 17:00", "02-08 23:59 ext from 02-05 17:00", "02-05 17:00"),
        // Now later than your extension.
        ("02-12 23:59", "02-08 23:59 was 02-12 23:59", "02-12 23:59"),
        ("02-08 17:00", "02-08 23:59 was 02-08 17:00", "02-08 17:00"),
    ] {
        let mut app = App::new(vec![learn("02-05 23:59")]);
        app.act("A3", Action::Extend(day("02-08")));
        assert_eq!(app.check(vec![learn(new)]), ["Clash A3"]);
        assert_eq!(app.a3(), format!("02-08 23:59 ext from 02-05 23:59 clash[LEARN {new}]"));
        assert_eq!(
            app.check(vec![learn(new)]),
            Vec::<String>::new(),
            "said once, but still asked"
        );
        assert!(app.a3().contains("clash"));

        let mut other = app.clone();
        app.act("A3", Action::Keep);
        assert_eq!(app.a3(), kept);
        assert_eq!(app.check(vec![learn(new)]), Vec::<String>::new());
        assert_eq!(app.a3(), kept, "not asked again");
        other.act("A3", Action::Use(when(new)));
        assert_eq!((other.a3().as_str(), other.mine.len()), (used, 0));
    }
}

#[test]
fn a_site_that_catches_up_with_her_extension_asks_nothing() {
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", Action::Extend(day("02-08")));
    assert_eq!(app.check(vec![learn("02-08 23:59")]), Vec::<String>::new());
    assert!(!app.entry("A3").clash.iter().any(|_| true));
    assert_eq!(app.entry("A3").when, Some(when("02-08 23:59")));
    // And then moves on: that is news again.
    assert_eq!(app.check(vec![learn("02-10 23:59")]), ["Clash A3"]);
}

#[test]
fn only_a_later_day_of_the_semester_is_an_extension() {
    let mut app = App::new(vec![learn("04-20 23:59")]);
    for bad in ["04-20", "04-19", "01-05"] {
        assert_eq!(app.refuse("A3", Action::Extend(day(bad))), Refused::BadDate, "{bad}");
        assert_eq!(app.refuse("A3", Action::Ask(day(bad))), Refused::BadDate, "{bad}");
    }
    assert_eq!(
        app.refuse("A3", Action::Extend("2027-05-01".parse().unwrap())),
        Refused::BadDate
    );
    assert_eq!(
        app.refuse("A3", Action::Extend("2028-04-21".parse().unwrap())),
        Refused::BadDate
    );
    assert_eq!(app.mine, []);
    app.act("A3", Action::Extend(day("04-30")));
    assert_eq!(
        app.refuse("A3", Action::Extend(day("04-25"))),
        Refused::BadDate,
        "earlier than you have now"
    );
}

#[test]
fn a_second_extension_remembers_the_first_date() {
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", Action::Extend(day("02-08")))
        .act("A3", Action::Extend(day("02-10")));
    assert_eq!(app.a3(), "02-10 23:59 ext from 02-05 23:59");
    app.act("A3", Action::EndExtension);
    assert_eq!(app.a3(), "02-05 23:59");
}

#[test]
fn asking_changes_nothing_until_it_is_approved() {
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", Action::Ask(day("02-08")));
    assert_eq!(app.a3(), "02-05 23:59 ask 02-08 23:59");
    let mut refused = app.clone();
    refused.act("A3", Action::Refuse);
    assert_eq!((refused.a3().as_str(), refused.mine.len()), ("02-05 23:59", 0));
    app.act("A3", Action::Approve);
    assert_eq!(app.a3(), "02-08 23:59 ext from 02-05 23:59");
    assert_eq!(app.refuse("A3", Action::Approve), Refused::Changed);
}

#[test]
fn asking_while_the_date_moves() {
    let asked = |new: &str| {
        let mut app = App::new(vec![learn("02-05 23:59")]);
        app.act("A3", Action::Ask(day("02-08")));
        let news = app.check(vec![learn(new)]);
        (news, app)
    };
    // The class got one day more, you asked for three.
    let (news, mut app) = asked("02-06 17:00");
    assert_eq!(
        (news, app.a3()),
        (vec!["Moved A3".to_owned()], "02-06 17:00 ask 02-08 23:59".into())
    );
    app.act("A3", Action::Approve);
    assert_eq!(app.a3(), "02-08 17:00 ext from 02-06 17:00", "with the time it has now");
    // The class got as much as you asked for, or more. There is nothing to ask.
    for new in ["02-08 23:59", "02-10 23:59"] {
        let (_, mut app) = asked(new);
        assert_eq!(app.a3(), new);
        assert_eq!(app.refuse("A3", Action::Approve), Refused::Changed);
    }
}

#[test]
fn a_changed_day_of_something_extended_changes_the_extension() {
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", Action::Extend(day("02-08"))).act("A3", to("02-09 17:00"));
    assert_eq!(app.a3(), "02-09 17:00 ext from 02-05 23:59");
    let mut back = app.clone();
    back.act("A3", to("02-05 23:59"));
    assert_eq!((back.a3().as_str(), back.mine.len()), ("02-05 23:59", 0));
    app.act("A3", to("02-04 23:59"));
    assert_eq!(app.a3(), "02-04 23:59 was 02-05 23:59", "earlier is a correction");
}

#[test]
fn an_extension_on_top_of_a_correction() {
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", to("02-06 23:59")).act("A3", Action::Extend(day("02-09")));
    assert_eq!(app.a3(), "02-09 23:59 ext from 02-06 23:59 was 02-05 23:59");
    app.act("A3", Action::Restore);
    assert_eq!(app.a3(), "02-09 23:59 ext from 02-05 23:59", "the extension stays");
    // The site moves, you keep the extension, then end it. The date below
    // it was never asked about.
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", to("02-06 23:59")).act("A3", Action::Extend(day("02-09")));
    app.check(vec![learn("02-07 23:59")]);
    app.act("A3", Action::Keep).act("A3", Action::EndExtension);
    assert_eq!(app.a3(), "02-06 23:59 clash[LEARN 02-07 23:59] was 02-07 23:59");
}

#[test]
fn something_open_has_to_be_settled_before_an_extension() {
    let mut app = App::new(vec![learn("02-05 23:59"), outline("02-09")]);
    assert_eq!(app.a3(), "02-05 23:59 open[LEARN 02-05 23:59, Outline 02-09]");
    assert_eq!(app.refuse("A3", Action::Extend(day("02-12"))), Refused::Changed);
    app.act("A3", Action::Use(when("02-05 23:59")))
        .act("A3", Action::Extend(day("02-12")));
    assert_eq!(app.a3(), "02-12 23:59 picked ext from 02-05 23:59");
    app.check(vec![learn("02-06 23:59"), outline("02-09")]);
    assert_eq!(app.refuse("A3", Action::Extend(day("02-15"))), Refused::Changed);
    let mut undated = App::new(vec![from(Source::Outline, "Essay", None)]);
    assert_eq!(undated.refuse("Essay", Action::Extend(day("02-15"))), Refused::Changed);
}

// Sites that disagree

#[test]
fn the_earliest_date_shows_until_she_chooses() {
    let mut app = App::new(vec![learn("02-09 23:59"), outline("02-05")]);
    assert_eq!(app.a3(), "02-05 open[LEARN 02-09 23:59, Outline 02-05]");
    app.act("A3", Action::Use(when("02-09 23:59")));
    assert_eq!(app.a3(), "02-09 23:59 picked");
    assert_eq!(
        app.check(vec![learn("02-09 23:59"), outline("02-05")]),
        Vec::<String>::new()
    );
    app.act("A3", Action::Unanswer);
    assert!(app.a3().contains("open"));
}

#[test]
fn the_site_she_trusted_changing_its_mind_is_news() {
    // You chose LEARN's date. Then LEARN says what Outline said all along.
    let mut app = App::new(vec![learn("02-05 23:59"), outline("02-09")]);
    app.act("A3", Action::Use(when("02-05 23:59")));
    assert_eq!(app.check(vec![learn("02-09 23:59"), outline("02-09")]), ["Clash A3"]);
    assert_eq!(app.a3(), "02-05 23:59 clash[LEARN 02-09 23:59] was 02-09 23:59");
    // The other site changing is news as well.
    let mut app = App::new(vec![learn("02-05 23:59"), outline("02-09")]);
    app.act("A3", Action::Use(when("02-05 23:59")));
    assert_eq!(app.check(vec![learn("02-05 23:59"), outline("02-10")]), ["Clash A3"]);
    // Unless it comes round to yours.
    assert_eq!(
        app.check(vec![learn("02-05 23:59"), outline("02-05")]),
        Vec::<String>::new()
    );
    assert_eq!(app.a3(), "02-05 23:59");
}

#[test]
fn three_sites_with_three_dates() {
    let crowdmark = |d: &str| from(Source::Crowdmark, "A3", Some(d));
    let mut app = App::new(vec![learn("02-05 23:59"), crowdmark("02-06 23:59"), outline("02-09")]);
    assert_eq!(app.entry("A3").two.len(), 3);
    app.act("A3", Action::Use(when("02-06 23:59")));
    assert_eq!(app.a3(), "02-06 23:59 picked");
    // Two new ones at once are both offered.
    app.check(vec![learn("02-07 23:59"), crowdmark("02-06 23:59"), outline("02-10")]);
    assert_eq!(app.a3(), "02-06 23:59 picked clash[LEARN 02-07 23:59, Outline 02-10]");
}

#[test]
fn using_a_new_date_while_another_site_is_behind_is_remembered() {
    let mut app = App::new(vec![learn("02-05 23:59"), outline("02-05")]);
    app.act("A3", Action::Extend(day("02-08")));
    app.check(vec![learn("02-07 23:59"), outline("02-05")]);
    app.act("A3", Action::Use(when("02-07 23:59")));
    assert_eq!(
        app.a3(),
        "02-07 23:59 picked",
        "Outline's old date is not asked about again"
    );
}

#[test]
fn a_site_that_appears_with_a_date_she_knows_asks_nothing() {
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", Action::Extend(day("02-08")));
    assert_eq!(
        app.check(vec![learn("02-05 23:59"), outline("02-05")]),
        Vec::<String>::new()
    );
    assert_eq!(app.check(vec![learn("02-05 23:59"), outline("02-06")]), ["Clash A3"]);
}

#[test]
fn an_answer_to_a_question_that_has_changed_is_not_taken() {
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", Action::Extend(day("02-08")));
    app.check(vec![learn("02-06 23:59")]);
    let looked = app.entry("A3");
    app.check(vec![learn("02-07 23:59")]);
    for action in [
        Action::Keep,
        Action::Use(when("02-06 23:59")),
        Action::EndExtension,
        Action::Extend(day("02-12")),
        to("02-06 23:59"),
    ] {
        assert_eq!(app.try_to(&looked, action), Err(Refused::Changed));
    }
    assert_eq!(app.a3(), "02-08 23:59 ext from 02-05 23:59 clash[LEARN 02-07 23:59]");
    assert_eq!(
        app.refuse("A3", Action::Use(when("02-06 23:59"))),
        Refused::Changed,
        "no longer offered"
    );
}

// Corrections

#[test]
fn her_correction_stays_and_a_new_date_asks() {
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", to("02-04 17:00"));
    assert_eq!(app.a3(), "02-04 17:00 was 02-05 23:59");
    assert_eq!(app.check(vec![learn("02-05 23:59")]), Vec::<String>::new());
    assert_eq!(app.check(vec![learn("02-03 23:59")]), ["Clash A3"]);
    // Changing your own date again doesn't answer the question.
    app.act("A3", to("02-02 17:00"));
    assert!(app.a3().contains("clash[LEARN 02-03 23:59]"));
    let mut other = app.clone();
    app.act("A3", to("02-03 23:59"));
    assert_eq!((app.a3().as_str(), app.mine.len()), ("02-03 23:59", 0));
    // Unless it is meant as the answer.
    other.act(
        "A3",
        Action::Date {
            when: when("02-01 17:00"),
            title: None,
            settle: true,
        },
    );
    assert_eq!(other.a3(), "02-01 17:00 was 02-03 23:59");
}

#[test]
fn a_day_without_a_time_takes_the_time_once_there_is_one() {
    let mut app = App::new(vec![outline("02-05"), learn("02-09")]);
    app.act("A3", Action::Use(when("02-05")));
    app.check(vec![outline("02-05 17:00"), learn("02-09")]);
    assert_eq!(app.a3(), "02-05 17:00 picked");
    // Two sites with two times: the earlier, and the other is asked about.
    let mut app = App::new(vec![outline("02-05"), learn("02-09")]);
    app.act("A3", Action::Use(when("02-05")));
    app.check(vec![outline("02-05 17:00"), learn("02-05 23:59")]);
    assert_eq!(app.a3(), "02-05 17:00 picked clash[LEARN 02-05 23:59]");
    app.act("A3", Action::Keep);
    assert_eq!(app.a3(), "02-05 17:00 picked", "the time stays with your answer");
    // But not if you took the time away yourself.
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", to("02-05"));
    app.check(vec![learn("02-05 23:59")]);
    assert_eq!(app.a3(), "02-05");
}

#[test]
fn a_date_that_a_site_takes_back_stays_if_it_is_hers() {
    let undated = || from(Source::LearnDropbox, "A3", None);
    let mut app = App::new(vec![learn("02-05 23:59")]);
    assert_eq!(app.check(vec![undated()]), ["Needs A3"]);
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", Action::Extend(day("02-08")));
    assert_eq!(app.check(vec![undated()]), Vec::<String>::new());
    assert_eq!(app.entry("A3").when, Some(when("02-08 23:59")));
    assert_eq!(app.check(vec![]), Vec::<String>::new(), "or when it is gone altogether");
    assert_eq!(app.a3(), "02-08 23:59 ext from 02-05 23:59");
    // It comes back as it was, and then with another date.
    assert_eq!(app.check(vec![learn("02-05 23:59")]), Vec::<String>::new());
    assert_eq!(app.all(), ["A3 02-08 23:59"]);
    assert_eq!(app.check(vec![learn("02-06 23:59")]), ["Clash A3"]);
}

#[test]
fn a_new_room_or_seat_is_never_hidden_by_hers() {
    let mut app = App::new(vec![exam("02-05 14:30-15:20", None, None)]);
    let room = |v: &str| Action::Write {
        what: Fact::Room,
        value: v.into(),
    };
    app.act("Midterm", room("QX 118"));
    let e = app.entry("Midterm");
    assert_eq!((e.room.as_deref(), e.was.unwrap().room), (Some("QX 118"), None));
    assert_eq!(
        app.check(vec![exam("02-05 14:30-15:20", Some("qx  118"), None)]),
        Vec::<String>::new()
    );
    assert_eq!(
        app.check(vec![exam("02-05 14:30-15:20", Some("QX 204"), Some("C-12"))]),
        ["Differs Midterm"]
    );
    let e = app.entry("Midterm");
    assert_eq!((e.room.as_deref(), e.seat.as_deref()), (Some("QX 118"), Some("C-12")));
    assert_eq!(
        e.differs,
        [Differs {
            what: Fact::Room,
            from: "Odyssey".into(),
            value: "QX 204".into()
        }]
    );
    let mut other = app.clone();
    app.act("Midterm", Action::KeepWritten(Fact::Room));
    assert_eq!(
        (app.entry("Midterm").differs, app.entry("Midterm").room),
        (vec![], Some("QX 118".into()))
    );
    assert_eq!(
        app.check(vec![exam("02-05 14:30-15:20", Some("QX 300"), Some("C-12"))]),
        ["Differs Midterm"]
    );
    other.act("Midterm", Action::UseWritten(Fact::Room));
    assert_eq!(
        (other.entry("Midterm").room.as_deref(), other.mine.len()),
        (Some("QX 204"), 0)
    );
}

#[test]
fn another_room_is_told_in_the_words_of_its_site() {
    let on = "02-05 14:30-15:20";
    let mut app = App::new(vec![exam(on, None, None)]);
    let (what, value) = (Fact::Room, "QX 118".to_owned());
    app.act("Midterm", Action::Write { what, value });
    for (room, seat, said) in [
        ("QX 204", Some("C-12"), "Odyssey QX 204, seat C-12"),
        ("QX 300", None, "Odyssey QX 300"),
    ] {
        let before = app.view();
        app.check(vec![exam(on, Some(room), seat)]);
        let told = news(&before, &app.view());
        assert_eq!((told[0].kind, told[0].detail.as_deref()), (Kind::Differs, Some(said)));
    }
}

#[test]
fn a_seat_that_is_given_out_is_news() {
    let mut app = App::new(vec![exam("02-05 14:30-15:20", None, None)]);
    assert_eq!(
        app.check(vec![exam("02-05 14:30-15:20", Some("QX 204"), None)]),
        ["Place Midterm"]
    );
    assert_eq!(
        app.check(vec![exam("02-05 14:30-15:20", Some("QX 204"), Some("C-12"))]),
        ["Place Midterm"]
    );
    assert_eq!(
        app.check(vec![exam("02-05 14:30-15:20", Some("QX 204"), Some("C-12"))]),
        Vec::<String>::new()
    );
}

#[test]
fn names_can_be_changed_but_not_removed() {
    let mut app = App::new(vec![learn("02-05 23:59")]);
    let name = |v: &str| Action::Write {
        what: Fact::Title,
        value: v.into(),
    };
    assert_eq!(app.refuse("A3", name("  \n ")), Refused::NoName);
    app.act("A3", name("  Third   assignment "));
    let e = app.entry("Third assignment");
    assert_eq!(e.was.unwrap().title, "A3");
    app.act("Third assignment", name("A3"));
    assert_eq!(app.mine, [], "back to what LEARN says");
    app.act("A3", name(&"é".repeat(500)));
    assert_eq!(app.view()[0].title.chars().count(), 200);
}

// Things without a date

#[test]
fn an_answer_is_hers_until_a_site_says_otherwise() {
    let essay = |d| from(Source::Outline, "Essay", d);
    let mut app = App::new(vec![essay(None)]);
    let need = app.entry("Essay").need.unwrap();
    assert_eq!(
        (need.days.len(), need.says.as_deref(), need.line),
        (5, Some("Week 5, Feb 1-5"), false)
    );
    app.act("Essay", to("02-03"));
    assert_eq!(line(&app.entry("Essay")), "02-03 picked");
    assert_eq!(
        app.check(vec![essay(Some("02-03 17:00"))]),
        ["Moved Essay"],
        "with the time it lacked"
    );
    assert_eq!(line(&app.entry("Essay")), "02-03 17:00");
    let mut app = App::new(vec![essay(None)]);
    app.act("Essay", to("02-03"));
    assert_eq!(app.check(vec![essay(Some("02-04"))]), ["Clash Essay"]);
    app.act("Essay", Action::Unanswer);
    assert_eq!(app.all(), ["Essay 02-04"]);
    let mut app = App::new(vec![essay(None)]);
    app.act("Essay", to("02-03")).act("Essay", Action::Unanswer);
    assert_eq!((app.all(), app.mine.len()), (vec!["Essay ?".to_owned()], 0));
}

#[test]
fn not_knowing_yet_lasts_until_the_words_change() {
    let essay = |text: &str| Deadline {
        date_text: Some(text.into()),
        ..from(Source::Outline, "Essay", None)
    };
    let mut app = App::new(vec![essay("To be announced")]);
    app.act("Essay", Action::Later(true));
    let later = |app: &App| app.entry("Essay").need.unwrap().later;
    assert!(later(&app));
    assert_eq!(app.check(vec![essay("To be announced")]), Vec::<String>::new());
    assert!(later(&app));
    assert_eq!(app.check(vec![essay("Week 9")]), ["Needs Essay"]);
    assert!(!later(&app));
    app.act("Essay", Action::Later(true));
    assert_eq!(
        app.check(vec![from(Source::Outline, "Essay", Some("03-05"))]),
        ["Moved Essay"]
    );
    assert_eq!(app.all(), ["Essay 03-05"]);
}

#[test]
fn a_line_becomes_a_deadline() {
    let mut app = App::with_line(LINE);
    let e = app.entry("Lab 1");
    assert!(e.need.as_ref().is_some_and(|n| n.line && n.days.len() == 1));
    let answer = |title: &str, d: &str| Action::Date {
        when: when(d),
        title: Some(title.into()),
        settle: false,
    };
    assert_eq!(app.refuse("Lab 1", answer(" ", "02-05")), Refused::NoName);
    assert_eq!(app.refuse("Lab 1", to("02-05")), Refused::NoName);
    app.act("Lab 1", answer("Lab report", "02-05"));
    assert_eq!(app.all(), ["Lab report 02-05"]);
    app.act("Lab report", Action::Extend(day("02-08")));
    assert_eq!(line(&app.entry("Lab report")), "02-08 ext from 02-05");
    // The line leaves the outline, your deadline doesn't.
    app.lines.clear();
    assert_eq!(app.all(), ["Lab report 02-08"]);
}

#[test]
fn a_line_with_two_dates_stays_until_both_are_used() {
    let mut app = App::with_line(TWO);
    let ask = |app: &App| app.view().iter().find(|e| e.need.is_some()).cloned();
    let answer = |title: &str, d: &str| Action::Date {
        when: when(d),
        title: Some(title.into()),
        settle: false,
    };
    let e = ask(&app).unwrap();
    app.try_to(&e, answer("Midterm 1", "02-05")).unwrap();
    let e = ask(&app).unwrap();
    assert_eq!(
        e.need.as_ref().unwrap().days.iter().map(|s| s.day).collect::<Vec<_>>(),
        [day("03-09")]
    );
    app.try_to(&e, answer("Midterm 2", "03-09")).unwrap();
    assert_eq!(
        (ask(&app), app.all()),
        (None, vec!["Midterm 1 02-05".into(), "Midterm 2 03-09".into()])
    );
    // Taking back what you made of it asks about the line again.
    app.act("Midterm 2", Action::Unanswer);
    assert_eq!((app.all().len(), app.gone(), app.mine.len()), (2, vec![], 1));
    app.act("Midterm 1", Action::Delete);
    assert_eq!(ask(&app).unwrap().need.unwrap().days.len(), 2);
}

#[test]
fn a_line_that_is_no_deadline_can_be_put_away() {
    let mut app = App::with_line(LINE);
    app.act("Lab 1", Action::Delete);
    assert_eq!((app.all(), app.gone()), (vec![], vec!["Lab 1".to_owned()]));
    let e = app.view().remove(0);
    app.try_to(&e, Action::PutBack).unwrap();
    assert_eq!((app.all(), app.mine.len()), (vec!["Lab 1 ?".to_owned()], 0));
    app.act("Lab 1", Action::Later(true));
    assert!(app.entry("Lab 1").need.unwrap().later);
}

#[test]
fn a_line_that_is_published_too_is_listed_once() {
    let mut app = App::with_line(LINE);
    app.act(
        "Lab 1",
        Action::Date {
            when: when("02-05"),
            title: Some("Lab 1".into()),
            settle: false,
        },
    );
    app.check(vec![from(Source::LearnDropbox, "LAB #1", Some("02-05 23:59"))]);
    assert_eq!(app.all(), ["LAB #1 02-05 23:59"]);
    app.check(vec![from(Source::LearnDropbox, "LAB #1", Some("02-19 23:59"))]);
    assert_eq!(
        app.all(),
        ["LAB #1 02-19 23:59", "Lab 1 02-05"],
        "on another day both stay"
    );
}

// What you add

#[test]
fn what_she_adds_survives_every_check() {
    let mut app = App::new(vec![]);
    app.add("Read chapter 4", "02-05");
    app.act(
        "Read chapter 4",
        Action::Write {
            what: Fact::Title,
            value: "Read chapter 5".into(),
        },
    );
    app.act("Read chapter 5", to("02-06 17:00"));
    assert_eq!(app.check(vec![learn("02-05 23:59")]), ["New A3"]);
    let e = app.entry("Read chapter 5");
    assert_eq!(
        (line(&e).as_str(), e.added, e.was, e.from),
        ("02-06 17:00", true, None, None)
    );
    app.act("Read chapter 5", Action::Extend(day("02-08")));
    assert_eq!(line(&app.entry("Read chapter 5")), "02-08 17:00 ext from 02-06 17:00");
}

#[test]
fn adding_needs_a_name_and_a_day() {
    let new = |title: &str, d: &str, test| New {
        course: "CS 136".into(),
        title: title.into(),
        when: when(d),
        test,
        room: Some(" QX 1 ".into()),
        seat: Some(" ".into()),
    };
    assert_eq!(add(&new(" ", "02-05", false), 1, winter()), Err(Refused::NoName));
    assert_eq!(
        add(&new("Test", "02-05", true), 1, winter()),
        Err(Refused::BadDate),
        "a test needs a time"
    );
    let test = add(&new("Test", "02-05 14:00-15:00", true), 1, winter()).unwrap();
    assert_eq!((test.facts.room.as_deref(), test.facts.seat), (Some("QX 1"), None));
    assert_eq!(add(&new("Work", "02-05", false), 1, winter()).unwrap().facts.room, None);
}

#[test]
fn something_she_added_joins_the_published_one() {
    // The same day: one entry, and the time LEARN gives.
    let mut app = App::new(vec![]);
    app.add("Assignment 3", "02-05");
    app.check(vec![learn("02-05 23:59")]);
    assert_eq!((app.all(), app.mine.len()), (vec!["A3 02-05 23:59".to_owned()], 1));
    // Another day may be another thing.
    let mut app = App::new(vec![]);
    app.add("A3", "02-05");
    app.check(vec![learn("02-06 23:59")]);
    assert_eq!(app.all(), ["A3 02-06 23:59", "A3 02-05"]);
    // The same day at another time is a question.
    let mut app = App::new(vec![]);
    app.add("A3", "02-05 17:00");
    app.check(vec![learn("02-05 23:59")]);
    assert_eq!(app.a3(), "02-05 17:00 clash[LEARN 02-05 23:59] was 02-05 23:59");
    // An extension comes along.
    let mut app = App::new(vec![]);
    app.add("A3", "02-05 23:59");
    app.act("A3", Action::Extend(day("02-08")));
    app.check(vec![learn("02-05 23:59")]);
    assert_eq!(
        (app.a3().as_str(), app.all().len()),
        ("02-08 23:59 ext from 02-05 23:59", 1)
    );
    assert_eq!(app.check(vec![learn("02-06 23:59")]), ["Clash A3"]);
}

#[test]
fn a_date_that_ends_a_question_answers_what_is_said_now() {
    let mark = |d| from(Source::Crowdmark, "A3", Some(d));
    let mut app = App::new(vec![outline("02-07 17:00"), mark("02-09 23:59")]);
    app.act("A3", Action::Use(when("02-07 17:00")));
    assert_eq!(
        app.check(vec![outline("02-07 17:00"), mark("02-08 23:59")]),
        ["Clash A3"]
    );
    app.act("A3", to("02-08 23:59"));
    // Crowdmark no longer said Feb 9 when you decided, so it is news again.
    assert_eq!(
        app.check(vec![outline("02-07 17:00"), mark("02-08 23:59"), learn("02-09 23:59")]),
        ["Clash A3"]
    );
}

// Done

/// The names of what you have ticked off.
fn ticked(app: &App) -> Vec<String> {
    app.view().iter().filter(|e| e.done).map(|e| e.title.clone()).collect()
}

#[test]
fn done_things_stay_done_and_keep_their_dates() {
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", Action::Extend(day("02-08")))
        .act("A3", Action::Done(true));
    assert_eq!(
        (ticked(&app), app.a3().as_str()),
        (vec!["A3".to_owned()], "02-08 23:59 ext from 02-05 23:59")
    );
    // Also with another date, which is still told, or when another site has it too.
    assert_eq!(app.check(vec![learn("02-10 23:59")]), ["Clash A3"]);
    assert_eq!(
        app.check(vec![learn("02-10 23:59"), outline("02-10")]),
        Vec::<String>::new()
    );
    assert_eq!(ticked(&app), ["A3"]);
    app.act("A3", Action::Done(false));
    assert_eq!(
        (ticked(&app), app.a3().as_str()),
        (vec![], "02-08 23:59 ext from 02-05 23:59 clash[LEARN 02-10 23:59]")
    );
}

#[test]
fn done_and_not_done_again_leaves_nothing_behind() {
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", Action::Done(true))
        .act("A3", Action::Done(true))
        .act("A3", Action::Done(false));
    assert_eq!((ticked(&app), app.mine.len()), (vec![], 0));
}

#[test]
fn done_can_be_said_although_the_date_has_changed_since() {
    let mut app = App::new(vec![learn("02-05 23:59")]);
    let old = app.entry("A3");
    app.check(vec![learn("02-07 23:59")]);
    app.try_to(&old, Action::Done(true)).unwrap();
    assert_eq!(ticked(&app), ["A3"]);
}

#[test]
fn only_work_with_a_date_can_be_done() {
    let mut app = App::new(vec![
        exam("02-08 19:00-20:50", None, None),
        from(Source::Outline, "Essay", None),
    ]);
    assert_eq!(app.refuse("Midterm", Action::Done(true)), Refused::Changed);
    assert_eq!(app.refuse("Essay", Action::Done(true)), Refused::Changed);
    let mut app = App::with_line(LINE);
    let e = app.view().remove(0);
    assert_eq!(app.try_to(&e, Action::Done(true)), Err(Refused::Changed));
}

/// LEARN takes it until then. It may say a due date, too.
fn open_until(title: &str, closes: &str, due: Option<&str>) -> Deadline {
    Deadline {
        closes_at: Some(At::read(&when(closes), winter()).unwrap().due_at),
        ..from(Source::LearnDropbox, title, due)
    }
}

/// When it counts for, and whether that is when it closes.
fn by(app: &App) -> String {
    let e = app.entry("A3");
    format!(
        "{}{}",
        e.by().map_or("?".into(), show),
        if e.closing { " closes" } else { "" }
    )
}

#[test]
fn what_only_closes_counts_for_that_time() {
    let mut app = App::new(vec![open_until("A3", "02-05 23:59", None)]);
    assert_eq!(by(&app), "02-05 23:59 closes");
    let e = app.entry("A3");
    assert!(e.when.is_none() && e.need.is_some(), "that is no due date");
    app.act("A3", Action::Done(true));
    assert!(app.view()[0].done);
    app.act("A3", Action::Done(false));
    // Taking it as the date is an answer.
    app.act("A3", settle("02-05 23:59"));
    assert_eq!((by(&app), app.entry("A3").need), ("02-05 23:59".into(), None));
}

#[test]
fn what_closes_before_it_is_due_counts_for_that_time() {
    let mut app = App::new(vec![open_until("A3", "02-08 23:59", Some("02-05 23:59"))]);
    assert_eq!(by(&app), "02-05 23:59");
    let mut outline = outline("02-05");
    outline.weight = Some("5%".into());
    app.saved = merge(vec![open_until("A3", "02-05 23:59", None)], vec![outline.clone()]);
    assert_eq!(by(&app), "02-05");
    // The outline only says the day, and then LEARN closes in the afternoon.
    app.saved = merge(vec![open_until("A3", "02-05 17:00", None)], vec![outline.clone()]);
    assert_eq!(by(&app), "02-05 17:00 closes");
    app.saved = merge(vec![open_until("A3", "02-04 23:59", None)], vec![outline]);
    assert_eq!(by(&app), "02-04 23:59 closes");
    // You have a date of your own, such as an extension.
    app.act("A3", Action::Extend(day("02-09")));
    assert_eq!(by(&app), "02-09");
    // A test is written when it is.
    let mut quiz = open_until("Midterm", "02-04 23:59", None);
    quiz.source = Source::LearnQuiz;
    let app = App::new(vec![quiz, exam("02-08 19:00-20:50", None, None)]);
    let e = app.entry("Midterm");
    assert_eq!((e.closing, show(e.by().unwrap())), (false, "02-08 19:00-20:50".into()));
}

#[test]
fn another_closing_time_is_news_if_it_counts() {
    let only = |closes: &str| vec![open_until("A3", closes, None)];
    let mut app = App::new(vec![]);
    assert_eq!(app.check(only("02-05 23:59")), ["Needs A3"]);
    assert_eq!(app.check(only("02-05 23:59")), Vec::<String>::new());
    let before = app.view();
    app.saved = merge(only("02-03 17:00"), vec![]);
    let found = news(&before, &app.view());
    let said: Vec<_> = found.iter().map(|n| (n.kind, n.detail.as_deref())).collect();
    assert_eq!(said, [(Kind::Place, Some("Closes Wed Feb 3, 5:00 pm"))]);
    // With a date that comes first it only matters once it is late.
    let both = |closes: &str| vec![open_until("A3", closes, Some("02-05 23:59"))];
    let mut app = App::new(both("02-07 23:59"));
    assert_eq!(app.check(both("02-08 23:59")), Vec::<String>::new());
    assert_eq!(app.check(both("02-04 23:59")), ["Place A3"]);
    // Also if the date is yours.
    let mut app = App::new(only("02-05 23:59"));
    app.act("A3", settle("02-05 23:59"));
    assert_eq!(app.check(only("02-07 23:59")), Vec::<String>::new());
    assert_eq!(app.check(only("02-03 17:00")), ["Place A3"]);
    app.act("A3", Action::Done(true));
    assert_eq!(app.check(only("02-02 17:00")), Vec::<String>::new());
}

#[test]
fn work_that_turns_out_to_be_a_test_is_never_hidden_as_done() {
    let mut app = App::new(vec![Deadline {
        source_id: "m".into(),
        ..from(Source::Outline, "Midterm", Some("02-08"))
    }]);
    app.saved[0].deadline.title = "Reading check".into();
    app.act("Reading check", Action::Done(true));
    app.check(vec![Deadline {
        source_id: "m".into(),
        ..from(Source::Outline, "Midterm", Some("02-08"))
    }]);
    assert_eq!((ticked(&app), app.all()), (vec![], vec!["Midterm 02-08".to_owned()]));
}

#[test]
fn finishing_a_copy_never_finishes_the_other() {
    let other = |title: &str| Deadline {
        source_id: "o1".into(),
        ..from(Source::Outline, title, Some("02-05"))
    };
    let mut app = App::new(vec![learn("02-05 23:59"), other("Problems 3")]);
    app.act("Problems 3", Action::Done(true));
    for _ in 0..2 {
        // The outline uses LEARN's name now, so they are one.
        app.check(vec![learn("02-05 23:59"), other("A3")]);
        assert_eq!((app.all(), ticked(&app)), (vec!["A3 02-05 23:59".to_owned()], vec![]));
    }
}

#[test]
fn a_tick_of_a_device_that_was_offline_stays() {
    let both = || vec![learn("02-05 23:59"), outline("02-05")];
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", Action::Done(true));
    // The other device knew already that the outline has it too.
    app.saved = merge(both(), vec![]);
    for _ in 0..2 {
        app.check(both());
        assert_eq!(ticked(&app), ["A3"]);
    }
}

#[test]
fn what_she_wrote_herself_can_be_done_and_stays_so_once_published() {
    let mut app = App::new(vec![]);
    app.add("Read chapter 4", "02-05");
    app.act("Read chapter 4", Action::Done(true));
    assert_eq!(ticked(&app), ["Read chapter 4"]);
    app.check(vec![from(Source::Outline, "Read chapter 4", Some("02-05"))]);
    assert_eq!((app.all().len(), ticked(&app)), (1, vec!["Read chapter 4".to_owned()]));
}

#[test]
fn deleting_and_putting_back_keeps_it_done() {
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", Action::Done(true)).act("A3", Action::Delete);
    let e = app.view().remove(0);
    app.try_to(&e, Action::PutBack).unwrap();
    assert_eq!(ticked(&app), ["A3"]);
}

// Exams

#[test]
fn whether_it_is_an_exam_is_yours_to_say() {
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", Action::Test(true));
    assert_eq!(app.check(vec![learn("02-05 14:30")]), ["Moved A3"]);
    let e = app.entry("A3");
    assert!(e.test && app.try_to(&e, Action::Done(true)).is_err());
    app.act("A3", Action::Test(false));
    assert_eq!((app.entry("A3").test, app.mine.len()), (false, 0));
    // Written at home, so it can be finished.
    let mut app = App::new(vec![from(Source::Outline, "Midterm", Some("02-05 23:59"))]);
    app.act("Midterm", Action::Test(false))
        .act("Midterm", Action::Done(true));
    assert_eq!(ticked(&app), ["Midterm"]);

    // One of your own. Then a site lists it as a quiz.
    let new = New {
        course: "CS 136".into(),
        title: "A3".into(),
        when: when("02-05 14:30"),
        test: true,
        room: Some("MC 4021".into()),
        seat: None,
    };
    let mut app = App::new(vec![]);
    app.mine.push(add(&new, 1, winter()).unwrap());
    app.next = 2;
    app.check(vec![learn("02-05 14:30")]);
    let e = app.entry("A3");
    assert_eq!((e.test, e.room.as_deref(), e.added), (true, Some("MC 4021"), false));
}

// What it counts

#[test]
fn what_it_is_worth_and_its_mark_can_be_yours() {
    let item = |weight: &str| Deadline {
        weight: Some(weight.into()),
        ..outline("02-05")
    };
    let shared = "20%, shared by Assignments 1-5";
    let mut app = App::new(vec![item(shared)]);
    let now = |app: &App| {
        let e = app.entry("A3");
        (e.weight, e.score, e.worth.unwrap())
    };
    assert_eq!(now(&app), (None, None, shared.to_owned()));
    app.act("A3", Action::Worth(Some(4.0)))
        .act("A3", Action::Mark(Some(85.5)));
    for text in [shared, "25%"] {
        assert_eq!(app.check(vec![item(text)]), Vec::<String>::new());
        assert_eq!(now(&app), (Some(4.0), Some(85.5), text.to_owned()));
    }
    app.act("A3", Action::Worth(None));
    assert_eq!(now(&app).0, Some(25.0));
    // It doesn't count.
    app.act("A3", Action::Worth(Some(0.0)));
    assert_eq!(now(&app).0, Some(0.0));
    for wrong in [101.0, -1.0, f64::NAN] {
        assert!(app.try_to(&app.entry("A3"), Action::Worth(Some(wrong))).is_err());
    }
    // With a mark it is finished, unless you say no.
    assert_eq!(ticked(&app), ["A3"]);
    app.act("A3", Action::Done(false));
    assert_eq!(ticked(&app), Vec::<String>::new());
    app.act("A3", Action::Done(true));
    app.act("A3", Action::Worth(None)).act("A3", Action::Mark(None));
    assert_eq!((ticked(&app), app.mine), (vec![], vec![]));
}

// Deleting

#[test]
fn deleted_things_stay_deleted() {
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", Action::Delete);
    // Also with another date, or when another site has it too.
    for items in [
        vec![learn("02-05 23:59")],
        vec![learn("02-07 23:59")],
        vec![learn("02-07 23:59"), outline("02-09")],
        vec![outline("02-09")],
    ] {
        assert_eq!(app.check(items), Vec::<String>::new());
        assert_eq!((app.all(), app.gone()), (vec![], vec!["A3".to_owned()]));
    }
    let e = app.view().remove(0);
    app.try_to(&e, Action::PutBack).unwrap();
    assert_eq!((app.all(), app.mine.len()), (vec!["A3 02-09".to_owned()], 0));
}

#[test]
fn what_was_deleted_without_a_date_comes_back_with_one() {
    let final_exam = |id: &str, date: Option<&str>| Deadline {
        source_id: id.into(),
        date_text: date.is_none().then(|| "To be determined by the Registrar".into()),
        ..from(Source::Outline, "Final Exam", date)
    };
    let seated = || Deadline {
        title: "Final".into(),
        ..exam("04-09 09:00-11:30", Some("PAC 7"), Some("12"))
    };
    let unknown = || final_exam("f", None);
    let mut app = App::new(vec![unknown()]);
    app.act("Final Exam", Action::Delete);
    assert_eq!(app.check(vec![unknown()]), Vec::<String>::new());
    assert_eq!((app.all(), app.gone()), (vec![], vec!["Final Exam".to_owned()]));
    let without = app.clone();
    for (title, items) in [
        ("Final", vec![unknown(), seated()]),
        ("Final Exam", vec![final_exam("f", Some("04-09 09:00"))]),
        // The outline was written anew.
        ("Final Exam", vec![final_exam("g", Some("04-09 09:00"))]),
    ] {
        let mut app = without.clone();
        assert_eq!(app.check(items.clone()), [format!("New {title}")]);
        assert_eq!(app.entry(title).when.unwrap().day, day("04-09"));
        assert_eq!((app.gone(), app.check(items.clone())), (vec![], vec![]));
        // Now it is known what you delete.
        app.act(title, Action::Delete);
        for items in [items.clone(), vec![unknown()], items] {
            assert_eq!(app.check(items), Vec::<String>::new());
            assert_eq!((app.all().len(), app.gone().len()), (0, 1));
        }
    }
    // An announcement is asked about, since it isn't sure.
    let mut app = without;
    app.post(&["The final exam will be on April 9 at 9:00 am."]);
    let asked = app.view().into_iter().filter(|e| !e.gone).filter_map(|e| e.need);
    let days: Vec<NaiveDate> = asked.flat_map(|n| n.days).map(|s| s.day).collect();
    assert_eq!(days, [day("04-09")]);
}

#[test]
fn putting_something_back_brings_back_its_changes() {
    let mut app = App::new(vec![learn("02-05 23:59")]);
    app.act("A3", Action::Extend(day("02-08"))).act("A3", Action::Delete);
    let e = app.view().remove(0);
    app.try_to(&e, Action::PutBack).unwrap();
    assert_eq!(app.a3(), "02-08 23:59 ext from 02-05 23:59");
}

#[test]
fn deleting_a_copy_never_deletes_the_other() {
    // Under two names these are two entries. You delete one of them.
    let other = |title: &str| Deadline {
        source_id: "o1".into(),
        ..from(Source::Outline, title, Some("02-05"))
    };
    let mut app = App::new(vec![learn("02-05 23:59"), other("Problems 3")]);
    app.act("Problems 3", Action::Delete);
    assert_eq!(app.all(), ["A3 02-05 23:59"]);
    // Then the outline uses LEARN's name, so they become one.
    app.check(vec![learn("02-05 23:59"), other("A3")]);
    assert_eq!((app.all(), app.gone()), (vec!["A3 02-05 23:59".to_owned()], vec![]));
    app.check(vec![learn("02-05 23:59"), other("A3")]);
    assert_eq!(app.all(), ["A3 02-05 23:59"], "and in every check after that");
}

#[test]
fn two_changed_things_that_become_one_both_stay_visible() {
    let other = |title: &str| Deadline {
        source_id: "o1".into(),
        ..from(Source::Outline, title, Some("02-05"))
    };
    let mut app = App::new(vec![learn("02-05 23:59"), other("Problems 3")]);
    app.act("A3", Action::Extend(day("02-08")))
        .act("Problems 3", to("02-04"));
    app.check(vec![learn("02-05 23:59"), other("A3")]);
    let mut all = app.all();
    all.sort();
    assert_eq!(all, ["A3 02-08 23:59", "Problems 3 02-04"]);
}

#[test]
fn a_rewritten_outline_keeps_her_changes() {
    let item = |id: &str, d: &str| Deadline {
        source_id: id.into(),
        ..from(Source::Outline, "Essay", Some(d))
    };
    let mut app = App::new(vec![item("a", "02-05")]);
    app.act("Essay", Action::Extend(day("02-08")));
    app.check(vec![item("b", "02-05")]);
    assert_eq!(app.all(), ["Essay 02-08"]);
    app.check(vec![item("b", "02-06")]);
    assert_eq!(line(&app.entry("Essay")), "02-08 ext from 02-05 clash[Outline 02-06]");
}

#[test]
fn things_of_one_name_are_kept_apart() {
    let item = |id: &str, d: &str| Deadline {
        source_id: id.into(),
        ..from(Source::LearnDropbox, "Reflection", Some(d))
    };
    let mut app = App::new(vec![item("1", "02-05"), item("2", "02-12")]);
    let e = app.view().remove(0);
    app.try_to(&e, Action::Extend(day("02-09"))).unwrap();
    assert_eq!(app.all(), ["Reflection 02-09", "Reflection 02-12"]);
    app.check(vec![item("2", "02-12"), item("1", "02-05")]);
    assert_eq!(app.all(), ["Reflection 02-12", "Reflection 02-09"]);
    // The same ID in another class is another thing.
    let mut twin = item("1", "02-05");
    twin.course = "STAT 230".into();
    app.check(vec![item("1", "02-05"), item("2", "02-12"), twin]);
    assert_eq!(app.all(), ["Reflection 02-09", "Reflection 02-12", "Reflection 02-05"]);
}

#[test]
fn what_counts_as_a_test() {
    let test = |source, title: &str| is_test(&merge(vec![from(source, title, None)], vec![])[0]);
    for yes in ["Midterm", "Midterm 1", "Final Exam", "Final", "Test 2", "Mid-term"] {
        assert!(test(Source::Outline, yes), "{yes}");
    }
    for no in [
        "Final project",
        "Take-home exam",
        "Contest",
        "Quiz 1",
        "Exam booking form",
        "Practice midterm",
    ] {
        assert!(!test(Source::Outline, no), "{no}");
    }
    assert!(!test(Source::LearnDropbox, "Midterm reflection"));
    assert!(test(Source::Odyssey, "Quiz 1") || is_test(&merge(vec![exam("02-05 14:30-15:20", None, None)], vec![])[0]));
}

// Anything can happen in any order

/// A small random number generator, the same every time.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % sides as u64) as usize
    }
}

/// Plays terms with random checks and changes. After every step, a date that a
/// site gives is either yours or shown, asked about, or one you have decided on
/// after seeing it.
#[test]
fn no_date_is_ever_lost_silently() {
    for seed in 1..=3000_u64 {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let date = |dice: &mut Dice| {
            let time = ["", " 23:59", " 17:00"][dice.roll(3)];
            format!("02-{:02}{time}", 5 + dice.roll(6))
        };
        let sources = [Source::LearnDropbox, Source::Crowdmark, Source::Outline];
        let mut items: Vec<Option<Deadline>> = vec![Some(learn("02-05 23:59")), None, None];
        let mut app = App::new(items.iter().flatten().cloned().collect());
        // What each site said when you last decided about the date, and about
        // the extension on top of it.
        let mut decided: [Option<Vec<SourceDate>>; 2] = [None, None];
        let (mut gone, mut done) = (false, false);
        // Whether a site gave a date when you deleted it.
        let mut dated = false;
        let mut story = vec![];
        for _ in 0..14 {
            if dice.roll(2) == 0 {
                let which = dice.roll(3);
                let new = date(&mut dice);
                items[which] = match dice.roll(6) {
                    0 if items.iter().flatten().count() > 1 => None,
                    1 => Some(from(sources[which], "A3", None)),
                    _ => Some(from(sources[which], "A3", Some(&new))),
                };
                story.push(format!(
                    "{:?} {:?}",
                    sources[which],
                    items[which].as_ref().map(|d| d.due_at)
                ));
                app.check(items.iter().flatten().cloned().collect());
                if items.iter().all(Option::is_none) {
                    break;
                }
                gone &= dated || app.saved[0].dates.is_empty();
            } else {
                let all = app.view();
                assert_eq!(all.len(), 1, "seed {seed}: {story:#?}");
                let e = all[0].clone();
                let options = |e: &Entry| e.two.iter().chain(&e.clash).map(|s| s.when.clone()).collect::<Vec<_>>();
                let day = day(&date(&mut dice)) + chrono::Days::new(dice.roll(5) as u64);
                let action = match dice.roll(11) {
                    0 | 1 => Action::Extend(day),
                    2 => Action::Ask(day),
                    3 => Action::Approve,
                    4 => Action::Keep,
                    5 | 6 if !options(&e).is_empty() => Action::Use(options(&e)[dice.roll(options(&e).len())].clone()),
                    7 => Action::EndExtension,
                    8 => Action::Date {
                        when: when(&date(&mut dice)),
                        title: None,
                        settle: dice.roll(2) == 0,
                    },
                    9 => {
                        if gone {
                            Action::PutBack
                        } else {
                            Action::Delete
                        }
                    }
                    10 => Action::Done(!done),
                    _ => Action::Refuse,
                };
                story.push(format!("{action:?} on {}", line(&e)));
                let before = app.clone();
                if app.try_to(&e, action.clone()).is_err() {
                    assert_eq!(app.view(), before.view(), "a refused change changes nothing");
                    continue;
                }
                let extended = app.view()[0].ext.is_some();
                match action {
                    Action::Delete => (gone, dated) = (true, !app.saved[0].dates.is_empty()),
                    Action::PutBack => gone = false,
                    Action::Done(yes) => done = yes,
                    // A new date while a question is open leaves it open.
                    Action::Date { settle: false, .. } if !e.clash.is_empty() => {
                        if e.ext.is_some() && !extended {
                            decided[0] = decided[1].take();
                        }
                    }
                    Action::Extend(_) | Action::Approve | Action::Keep | Action::Use(_) | Action::Date { .. } => {
                        decided[usize::from(extended)] = Some(app.saved[0].dates.clone());
                    }
                    _ => {}
                }
            }
            let all = app.view();
            assert_eq!(all.len(), 1, "seed {seed}: {story:#?}");
            let e = &all[0];
            assert_eq!((e.gone, e.done), (gone, done), "seed {seed}: {story:#?}");
            let shown = |d: &SourceDate| {
                let said = At {
                    due_at: d.due_at,
                    all_day: d.all_day,
                    ends_at: None,
                }
                .show();
                let same =
                    |w: &When| w.day == said.day && (w.time == said.time || said.time.is_none() || w.time.is_none());
                e.when.as_ref().is_some_and(same)
                    || e.clash
                        .iter()
                        .chain(e.two.iter().filter(|_| e.open))
                        .any(|s| same(&s.when))
            };
            for d in &app.saved[0].dates {
                let day = |d: &SourceDate| {
                    At {
                        due_at: d.due_at,
                        all_day: d.all_day,
                        ends_at: None,
                    }
                    .show()
                    .day
                };
                let vague =
                    |k: &SourceDate| k.all_day && !d.all_day && e.when.as_ref().is_some_and(|w| w.day == day(d));
                let known = decided[usize::from(e.ext.is_some())]
                    .as_ref()
                    .is_some_and(|s| s.iter().any(|k| agree(k, d) && !vague(k)));
                assert!(
                    shown(d) || known,
                    "seed {seed}: {d:?} is nowhere in {}\n{story:#?}",
                    line(e)
                );
            }
        }
    }
}

// What is on the calendar already

/// What an item or line without a date is taken for, from these dated ones.
/// `*` marks a test.
fn noted(asked: &str, dated: &[&str]) -> String {
    let site = |t: &&str| {
        let (title, date) = t.split_once(" | ").unwrap();
        match title.strip_prefix('*') {
            Some(title) => Deadline {
                title: title.into(),
                source_id: title.into(),
                ..exam(date, None, None)
            },
            None => from(Source::LearnDropbox, title, Some(date)),
        }
    };
    let mut items: Vec<Deadline> = dated.iter().map(site).collect();
    let mut app = App::default();
    match asked.strip_prefix("> ") {
        Some(line) => app = App::with_line(line),
        None => items.extend(asked.split(" / ").map(|t| from(Source::Outline, t, None))),
    }
    app.saved = merge(items, vec![]);
    let all = app.view();
    // With a name so near it is one thing.
    let Some(e) = all.iter().find(|e| e.need.is_some()) else {
        return "the same".into();
    };
    let title = |id: &String| {
        all.iter()
            .find(|x| x.id == *id && x.when.is_some())
            .unwrap()
            .title
            .clone()
    };
    e.need
        .as_ref()
        .unwrap()
        .noted
        .iter()
        .map(title)
        .collect::<Vec<_>>()
        .join(" + ")
}

#[test]
fn what_has_a_date_under_another_name_is_not_asked_about() {
    for (asked, dated, is) in [
        ("Lab 2", &["Lab 2: Sensors | 02-05"][..], "the same"),
        (
            "Assignment 3",
            &["A03 - Vectors | 02-05", "A04 - Matrices | 02-12"],
            "the same",
        ),
        (
            "Project 1 Video (Team)",
            &["Project 1 report, slides, and video | 02-05"],
            "Project 1 report, slides, and video",
        ),
        (
            "Project 1 Report",
            &["Project 1 report, slides, and video | 02-05"],
            "Project 1 report, slides, and video",
        ),
        (
            "Assignments",
            &["Assignment 1 | 02-05", "Assignment 2 | 02-12"],
            "Assignment 1 + Assignment 2",
        ),
        (
            "Weekly Assignments (best 8 of 10)",
            &["A1 | 02-05", "A2 | 02-12"],
            "A1 + A2",
        ),
        (
            "WileyPLUS homework (6)",
            &["WileyPLUS HW 1 | 02-05", "WileyPLUS HW 6 due | 02-12"],
            "WileyPLUS HW 1 + WileyPLUS HW 6 due",
        ),
        (
            "Assignments and Quizzes",
            &["A1 | 02-05", "A2 | 02-12", "Q1 | 02-05", "Q2 | 02-12"],
            "A1 + A2 + Q1 + Q2",
        ),
        (
            "Midterm",
            &["*Test in the class schedule | 02-05 19:00"],
            "Test in the class schedule",
        ),
        (
            "Midterm / Final Exam",
            &["*Test in the class schedule | 02-05 19:00"],
            "Test in the class schedule",
        ),
        (
            "Final",
            &["*Final Examination | 04-12 09:00", "*Midterm 2 | 02-05 19:00"],
            "the same",
        ),
    ] {
        assert_eq!(noted(asked, dated), is, "{asked}");
    }
}

#[test]
fn what_may_be_something_else_is_still_asked_about() {
    for (asked, dated) in [
        ("Project", &["Project proposal | 02-05"][..]),
        ("Essay", &["Essay draft | 02-05"]),
        ("Project 1", &["Project 1: Proposal | 02-05"]),
        ("Project 1", &["Project 1 abstract | 02-05"]),
        ("Essay 1", &["Essay 1 (draft) | 02-05"]),
        ("Assignment 3", &["Assignment 30: Sets | 02-05", "Quiz 3: Sets | 02-05"]),
        ("Lab 1 report", &["Lab 1: Sensors | 02-05"]),
        ("Quiz 2", &["Lab 1 and quiz 2 prep | 02-05"]),
        // Only one of them is there, so it may be the wrong one.
        ("Assignments", &["Assignment 1 | 02-05"]),
        ("Assignments and Quizzes", &["A1 | 02-05", "A2 | 02-12"]),
        ("Lab reports", &["Lab 1 | 02-05", "Lab 2 | 02-12"]),
        ("Python Assignments", &["Assignment 1 | 02-05", "Assignment 2 | 02-12"]),
        (
            "Reflection (Week 1) / Reflection (Week 9)",
            &["Reflection | 02-05", "Reflections: more | 02-06"],
        ),
        ("Final Exam", &["*Test in the class schedule | 02-05 19:00"]),
        (
            "Midterm",
            &["*Test in the class schedule | 02-05 19:00", "*Lab exam | 02-06 19:00"],
        ),
        ("Midterm / Term test", &["*Test in the class schedule | 02-05 19:00"]),
        ("Lab exam", &["*Midterm | 02-05 19:00"]),
    ] {
        assert_eq!(noted(asked, dated), "", "{asked}");
    }
}

#[test]
fn a_line_about_something_on_the_calendar_is_not_asked_about() {
    for (line, dated, is) in [
        (
            "> Hand in the lab 1 report on Feb 5.",
            &["Lab 1 report | 02-05 23:59"][..],
            "Lab 1 report",
        ),
        (
            "> Submit assignment 3 by Feb 5 at 11:59 pm",
            &["A3 - Sets | 02-05 23:59"],
            "A3 - Sets",
        ),
        (
            "> Midterms are on Feb 5 and Mar 9",
            &["*Midterm 1 | 02-05 19:00", "*Midterm 2 | 03-09 19:00"],
            "Midterm 1 + Midterm 2",
        ),
        (
            "> Assignment 3 is due Feb 5, or late until Feb 8",
            &["Assignment 3 | 02-05"],
            "Assignment 3",
        ),
        (
            "> Assignment 3 is posted Jan 29 and due Feb 5",
            &["Assignment 3 | 02-05"],
            "Assignment 3",
        ),
        ("> Quiz 2 in the week of Feb 8 to 12", &["Quiz 2 | 02-10"], "Quiz 2"),
        (
            "> The final exam is in the examination period, from April 9 to April 23",
            &["*Final Examination | 04-12 09:00"],
            "Final Examination",
        ),
    ] {
        assert_eq!(noted(line, dated), is, "{line}");
    }
    for (line, dated) in [
        ("> Hand in the lab 1 report on Feb 5.", &["Lab 1 report | 02-06"][..]),
        ("> Hand in the lab 1 report on Feb 5.", &["Lab 2 report | 02-05"]),
        ("> Quiz 3 and assignment 3 are due Feb 5", &["Quiz 3 | 02-05"]),
        (
            "> Assignment 3 is due Feb 5 at 5:00 pm",
            &["Assignment 3 | 02-05 23:59"],
        ),
        ("> Assignment 3 is due Feb 5 at 5:00 pm", &["Assignment 3 | 02-05"]),
        ("> Midterms are on Feb 5 and Mar 9", &["*Midterm | 02-05 19:00"]),
        ("> Hand everything in by Feb 5", &["Assignment 3 | 02-05"]),
        ("> Labs are due every Friday", &["Lab 1 | 02-05"]),
        (
            "> The final exam is in the examination period, from April 9 to April 23",
            &["*Midterm | 02-05 19:00"],
        ),
    ] {
        assert_eq!(noted(line, dated), "", "{line}");
    }
}

#[test]
fn an_extension_or_deletion_does_not_confuse_it() {
    let mut app = App::with_line(LINE);
    app.saved = merge(
        vec![from(Source::LearnDropbox, "Lab 1 report", Some("02-05 23:59"))],
        vec![],
    );
    let asked = |app: &App| app.view().into_iter().find_map(|e| e.need).unwrap().noted.is_empty();
    assert!(!asked(&app));
    app.act("Lab 1 report", Action::Extend(day("02-12")));
    assert!(!asked(&app), "the line still means the date before");
    app.act("Lab 1 report", Action::Delete);
    assert!(asked(&app), "nothing on the calendar has it now");
}

#[test]
fn what_is_noted_is_no_news() {
    let mut app = App::new(vec![
        learn("02-05"),
        from(Source::LearnDropbox, "Lab 2: Sensors", Some("02-06")),
    ]);
    let both = || {
        vec![
            learn("02-05"),
            from(Source::LearnDropbox, "Lab 2: Sensors", Some("02-06")),
            from(Source::Outline, "Lab 2", None),
        ]
    };
    assert_eq!(app.check(both()), Vec::<String>::new());
}

#[test]
fn submitted_marks_done_until_she_says_otherwise() {
    let handed_in = || Deadline {
        submitted: true,
        ..learn("02-05 23:59")
    };
    let mut app = App::new(vec![learn("02-05 23:59")]);
    assert_eq!(app.check(vec![handed_in()]), Vec::<String>::new());
    assert_eq!((ticked(&app), app.entry("A3").submitted), (vec!["A3".to_owned()], true));
    // Unticking wins over it, and still does after another check.
    app.act("A3", Action::Done(false));
    assert_eq!(ticked(&app), Vec::<String>::new());
    app.check(vec![handed_in()]);
    assert_eq!(ticked(&app), Vec::<String>::new());
    app.act("A3", Action::Done(true));
    assert_eq!((ticked(&app), app.mine.len()), (vec!["A3".to_owned()], 0));
}

/// An app with announcements of February 2, a Tuesday.
fn posted(items: Vec<Deadline>, says: &[&str]) -> App {
    let mut app = App::new(items);
    app.post(says);
    app
}

impl App {
    fn post(&mut self, says: &[&str]) {
        let line = |text: &&str| Line {
            posted: Some(day("02-02")),
            ..Line::new(*text, "Announcement, Feb 2")
        };
        self.lines = Lines::from([("CS 136".into(), says.iter().map(line).collect())]);
    }

    /// What a check notes about the sentences. `moved` is whether a site has
    /// moved everything lately.
    fn agree(&mut self, moved: bool) {
        let agreed = agreed(&self.view(), |_, _| moved);
        for line in self.lines.values_mut().flatten() {
            let key = line.key(winter());
            let here = agreed.iter().filter(|a| a.key == key).map(|a| a.id.clone());
            line.known.extend(here.collect::<Vec<_>>());
        }
    }

    /// What announcements say about it that you haven't answered.
    fn told(&self, title: &str) -> Vec<String> {
        let show = |t: &Told| {
            let days: Vec<String> = t.days.iter().map(show).collect();
            let room = t.room.as_ref().map(|r| format!(" {r}")).unwrap_or_default();
            let what = match (t.cancelled, days.is_empty()) {
                (true, _) => "cancelled".into(),
                (_, true) => "changed".into(),
                _ => days.join(" | "),
            };
            format!("{what}{room}")
        };
        self.entry(title).told.iter().map(show).collect()
    }

    /// The questions that go with nothing on the calendar.
    fn asked(&self) -> Vec<String> {
        let all = self.view();
        let open = all.iter().filter(|e| !e.gone).filter_map(|e| e.need.as_ref());
        let open = open.filter(|n| n.line && !n.later && n.noted.is_empty());
        open.filter_map(|n| n.says.clone()).collect()
    }
}

fn settle(date: &str) -> Action {
    Action::Date {
        when: when(date),
        title: None,
        settle: true,
    }
}

#[test]
fn an_announcement_never_moves_a_date() {
    const SAYS: &str = "A3 is now due Friday, February 5 at 5pm.";
    let app = posted(vec![learn("02-04 23:59")], &[SAYS]);
    assert_eq!(app.a3(), "02-04 23:59");
    assert_eq!(app.told("A3"), ["02-05 17:00"]);
    let e = app.entry("A3");
    assert_eq!(
        (&e.told[0].from[..], &e.told[0].says[..]),
        ("Announcement, Feb 2", SAYS)
    );
    assert_eq!(app.asked(), Vec::<String>::new(), "it is asked about once");
    // One that says what is known already isn't asked about.
    let app = posted(vec![learn("02-05 17:00")], &[SAYS]);
    assert_eq!((app.told("A3").len(), app.asked().len()), (0, 0));
    assert_eq!(app.entry("A3").words[0].text, SAYS);
}

fn days(e: &Entry) -> Vec<String> {
    let days = e.need.iter().flat_map(|n| &n.days);
    days.map(|d| format!("{} {}", d.day, d.time.as_deref().unwrap_or("-")))
        .collect()
}

#[test]
fn a_date_of_another_semester_is_only_words() {
    let named = |title: &str| from(Source::LearnDropbox, title, Some("02-05 23:59"));
    let mut app = App::new(vec![named("A1"), named("A2"), old("A3", "02-09 23:59", None)]);
    let e = app.entry("A3");
    let need = e.need.clone().unwrap();
    assert_eq!(
        (e.when.clone(), need.says.as_deref(), need.old),
        (None, Some("LEARN: Feb 9, 2026"), false)
    );
    assert_eq!(days(&e), Vec::<String>::new());
    // The outline has the date, and LEARN's old one is no second one.
    let mut outline = from(Source::Outline, "A3", Some("02-09"));
    outline.date_text = Some("2, Feb 9, Logic (A3 due)".into());
    app.saved = merge(vec![named("A1"), old("A3", "02-09 23:59", None)], vec![outline]);
    let e = app.entry("A3");
    assert_eq!((show(e.when.as_ref().unwrap()), e.two.len()), ("02-09".into(), 0));
    let words: Vec<_> = e.words.iter().map(|w| (w.from.as_str(), w.text.as_str())).collect();
    assert_eq!(
        words,
        [("LEARN", "Feb 9, 2026"), ("Outline", "2, Feb 9, Logic (A3 due)")]
    );
    // The outline is no surer, and what it says isn't lost.
    let tba = Deadline {
        date_text: Some("Tentative: Feb 24".into()),
        ..from(Source::Outline, "A3", None)
    };
    app.saved = merge(vec![named("A1"), old("A3", "02-09 23:59", None)], vec![tba]);
    let e = app.entry("A3");
    let need = e.need.clone().unwrap();
    assert_eq!(
        (need.says.as_deref(), need.old),
        (Some("LEARN: Feb 9, 2026\nTentative: Feb 24"), false)
    );
    assert_eq!(days(&e), ["2027-02-24 -"]);
}

#[test]
fn old_dates_do_not_flood_the_list() {
    let asked = |items: Vec<Deadline>| -> Vec<String> {
        let all = App::new(items).view();
        assert!(all.iter().all(|e| e.need.is_some() == e.when.is_none()));
        let asked = all.iter().filter(|e| e.need.as_ref().is_some_and(|n| !n.old));
        asked.map(|e| e.title.clone()).collect()
    };
    let new = |title: &str| from(Source::LearnDropbox, title, Some("02-05 23:59"));
    let none: [&str; 0] = [];
    // A whole course from last year.
    assert_eq!(asked(vec![old("A1", "01-19", None), old("A2", "02-09", None)]), none);
    // One that was forgotten.
    assert_eq!(asked(vec![new("A1"), old("A2", "02-09", None)]), ["A2"]);
    // It has closed, too.
    assert_eq!(asked(vec![new("A1"), old("A2", "02-09", Some("02-10"))]), none);
    // The first ones have been set, the others follow.
    let most = ["A2", "A3", "A4", "A5"].map(|t| old(t, "02-09", None));
    assert_eq!(asked([vec![new("A1")], most.to_vec()].concat()), none);
    // Without any date at all it is a question of its own.
    let undated = from(Source::LearnDropbox, "Essay", None);
    assert_eq!(asked(vec![old("A1", "01-19", None), undated]), ["Essay"]);

    let mut app = App::new(vec![new("A1")]);
    assert_eq!(
        app.check(vec![new("A1"), old("A2", "02-09", Some("02-10"))]),
        none,
        "nothing to tell"
    );
    assert_eq!(app.check(vec![new("A1"), new("A2")]), ["Moved A2"]);
    let back = vec![new("A1"), old("A2", "02-09", Some("02-10"))];
    assert_eq!(
        app.check(back.clone()),
        ["Needs A2"],
        "a date is never lost without a word"
    );
    // An earlier version of the app took it for a date.
    let taken = |mut d: Deadline| {
        d.due_at = d
            .closes_at
            .map(|t| t - TimeDelta::hours(12))
            .filter(|_| d.title == "A2")
            .or(d.due_at);
        Deadline { date_text: None, ..d }
    };
    app.saved = merge(back.clone().into_iter().map(taken).collect(), vec![]);
    assert_eq!(app.check(back), none);
}

#[test]
fn an_outline_with_last_years_dates_offers_them_in_this_year() {
    let undated = |text: &str| Deadline {
        date_text: Some(text.into()),
        ..from(Source::Outline, "Midterm", None)
    };
    let days = |text: &str| days(&App::new(vec![undated(text)]).entry("Midterm"));
    assert_eq!(days("February 25, 2026 at 7 pm"), ["2027-02-25 19:00"]);
    assert_eq!(days("Mar 5 at midnight"), ["2027-03-04 23:59", "2027-03-05 23:59"]);
    assert_eq!(
        days("Section 001 due: Jan 20, 5 pm\nSection 002 due: Jan 22, 6 pm"),
        ["2027-01-20 17:00", "2027-01-22 18:00"]
    );
    // When something is given out is no day to hand it in, but a test is written then.
    assert_eq!(days("Start Date: Feb 25"), ["2027-02-25 -"]);
    let essay = Deadline {
        title: "Essay".into(),
        ..undated("Release Date: Feb 25")
    };
    let e = App::new(vec![essay]).entry("Essay");
    assert_eq!(e.need.unwrap().days, []);
    let app = App::with_line("Hand in the lab 1 report on February 5, 2026.");
    let asked: Vec<String> = app
        .view()
        .iter()
        .flat_map(|e| e.need.clone().unwrap().days)
        .map(|d| d.day.to_string())
        .collect();
    assert_eq!(asked, ["2027-02-05"]);
}

#[test]
fn an_edited_announcement_asks_again_and_keeps_the_answer() {
    let mut app = posted(vec![], &["Quiz 2 is on February 5."]);
    let e = app.view().remove(0);
    let date = |d: &str| Action::Date {
        when: when(d),
        title: Some("Quiz 2".into()),
        settle: false,
    };
    app.try_to(&e, date("02-05")).unwrap();
    assert_eq!((app.all(), app.asked().len()), (vec!["Quiz 2 02-05".to_owned()], 0));
    app.post(&["Quiz 2 is on February 9, not February 5."]);
    assert_eq!(
        (app.all().remove(0), app.told("Quiz 2")),
        ("Quiz 2 02-05".into(), vec!["02-09".to_owned()])
    );
    app.act("Quiz 2", settle("02-09"));
    assert_eq!(
        (app.all().remove(0), app.told("Quiz 2").len()),
        ("Quiz 2 02-09".into(), 0)
    );
    // It was taken down.
    app.lines.clear();
    assert_eq!(app.all(), ["Quiz 2 02-09"]);
}

#[test]
fn an_announced_day_goes_on_what_it_is_about() {
    let midterm = || exam("02-10 19:00-20:50", Some("MC 4021"), Some("112"));
    let says = "The midterm has moved to Tuesday, February 9 at 7pm in RCH 101.";
    let mut app = posted(vec![midterm()], &[says]);
    assert_eq!(app.told("Midterm"), ["02-09 19:00 RCH 101"]);
    app.act("Midterm", settle("02-09 19:00"));
    let e = app.entry("Midterm");
    assert_eq!(
        (line(&e), e.room.as_deref()),
        ("02-09 19:00 was 02-10 19:00-20:50".into(), Some("RCH 101"))
    );
    assert_eq!(
        (app.view().len(), app.told("Midterm").len()),
        (2, 0),
        "never a second midterm"
    );
    // Odyssey follows, with another room.
    let news = app.check(vec![exam("02-09 19:00-20:50", Some("RCH 301"), None)]);
    assert_eq!(news, ["Differs Midterm"]);
    assert_eq!(app.told("Midterm").len(), 0);
}

#[test]
fn an_announced_time_stays_beside_the_day_of_the_outline() {
    let days = |says: &str| {
        let midterm = Deadline {
            date_text: Some("Feb 10 (tentative)".into()),
            ..from(Source::Outline, "Midterm", None)
        };
        let need = posted(vec![midterm], &[says]).entry("Midterm").need.unwrap();
        let time = |s: &suggest::Suggestion| s.time.clone().unwrap_or_default();
        let days = need
            .days
            .iter()
            .map(|s| format!("{} {}", s.day.format("%m-%d"), time(s)));
        days.collect::<Vec<_>>()
    };
    assert_eq!(
        days("The midterm is on February 10 at 7pm in RCH 101."),
        ["02-10 19:00"]
    );
    assert_eq!(days("The midterm is on February 10."), ["02-10 "]);
    assert_eq!(days("The midterm is on February 9 at 7pm."), ["02-09 19:00", "02-10 "]);
}

#[test]
fn keeping_the_date_answers_what_was_announced() {
    let mut app = posted(
        vec![learn("02-05 23:59")],
        &["A3 is due Feb 8.", "A3 has been extended."],
    );
    assert_eq!(app.told("A3"), ["02-08", "changed"]);
    app.act("A3", Action::Keep);
    assert_eq!(
        (app.a3(), app.told("A3").len(), app.asked().len()),
        ("02-05 23:59".into(), 0, 0)
    );
    assert_eq!(app.entry("A3").words.len(), 2, "the words stay");
    app.check(vec![learn("02-05 23:59")]);
    assert_eq!(app.told("A3").len(), 0);
    // The next one asks again.
    app.post(&["A3 is due Feb 9."]);
    assert_eq!(app.told("A3"), ["02-09"]);
    assert_eq!(app.refuse("A3", Action::Use(when("02-20"))), Refused::Changed);
}

#[test]
fn a_change_without_a_day_is_answered_by_any_date() {
    let says = "Everyone gets 48 more hours for A3.";
    for action in [to("02-07 23:59"), Action::Extend(day("02-07")), Action::Keep] {
        let mut app = posted(vec![learn("02-05 23:59")], &[says]);
        assert_eq!(app.told("A3"), ["changed"]);
        app.act("A3", action);
        assert_eq!(app.told("A3").len(), 0);
    }
    // An edited name is no answer.
    let mut app = posted(vec![learn("02-05 23:59")], &[says]);
    app.act(
        "A3",
        Action::Write {
            what: Fact::Title,
            value: "Trees".into(),
        },
    );
    assert_eq!(app.told("Trees"), ["changed"]);
}

#[test]
fn a_date_of_yours_leaves_another_announced_day_open() {
    let mut app = posted(vec![learn("02-05 23:59")], &["A3 is now due Feb 8."]);
    app.act("A3", to("02-06"));
    assert_eq!(
        (app.a3(), app.told("A3")),
        ("02-06 was 02-05 23:59".into(), vec!["02-08".to_owned()])
    );
    app.act("A3", to("02-08"));
    assert_eq!(app.told("A3").len(), 0);
}

#[test]
fn something_cancelled_is_kept_or_deleted() {
    let midterm = || exam("02-10 19:00-20:50", None, None);
    let says = "The midterm is cancelled.";
    let app = posted(vec![midterm()], &[says]);
    assert_eq!(
        (app.told("Midterm"), app.all().remove(0)),
        (vec!["cancelled".to_owned()], "Midterm 02-10 19:00-20:50".into())
    );
    let mut kept = app.clone();
    kept.act("Midterm", Action::Keep);
    assert_eq!((kept.told("Midterm").len(), kept.asked().len()), (0, 0));
    let mut deleted = app.clone();
    deleted.act("Midterm", Action::Delete);
    assert_eq!((deleted.gone(), deleted.asked().len()), (vec!["Midterm".to_owned()], 0));
    // Its old day says nothing new, but another one does.
    deleted.post(&[says, "Reminder: the midterm is on February 10 at 7 pm."]);
    assert_eq!(deleted.asked().len(), 0);
    deleted.post(&[says, "The midterm is on February 17 after all."]);
    assert_eq!(deleted.asked(), ["The midterm is on February 17 after all."]);
}

#[test]
fn an_older_announcement_is_overtaken() {
    let mut app = posted(vec![learn("02-10")], &["A3 is due Feb 8.", "A3 is now due Feb 10."]);
    app.lines.get_mut("CS 136").unwrap()[1].posted = Some(day("02-04"));
    assert_eq!(app.told("A3").len(), 0);
    // But not by an older one.
    app.lines.get_mut("CS 136").unwrap()[1].posted = Some(day("02-01"));
    assert_eq!(app.told("A3"), ["02-08"]);
}

#[test]
fn what_the_calendar_said_once_is_no_news_after_a_move() {
    let mut app = posted(vec![learn("02-05")], &["A3 is due Feb 5."]);
    app.agree(false);
    assert_eq!(app.check(vec![learn("02-08")]), ["Moved A3"]);
    assert_eq!((app.told("A3").len(), app.asked().len()), (0, 0));
    // It is still news if it never said the same.
    let mut app = posted(vec![learn("02-05")], &["A3 is due Feb 6."]);
    app.agree(false);
    app.check(vec![learn("02-08")]);
    assert_eq!(app.told("A3"), ["02-06"]);
    // A line of the outline doesn't ask again either.
    let mut app = App::new(vec![learn("02-05")]);
    app.lines = Lines::from([("CS 136".into(), vec![Line::new("A3: Feb 5, in class", OUTLINE)])]);
    assert_eq!(app.asked().len(), 0);
    app.agree(false);
    app.check(vec![learn("02-08")]);
    assert_eq!(app.asked().len(), 0);
}

#[test]
fn a_change_is_answered_once_the_site_makes_it() {
    let mut app = posted(vec![learn("02-05")], &["The deadline of A3 has changed. See LEARN."]);
    app.agree(false);
    assert_eq!(app.told("A3"), ["changed"]);
    app.check(vec![learn("02-08")]);
    app.agree(true);
    assert_eq!(app.told("A3").len(), 0);
    // Not what is said to a day, which the site may have wrong.
    let mut app = posted(vec![learn("02-05")], &["A3 is moved to Feb 9."]);
    app.check(vec![learn("02-08")]);
    app.agree(true);
    assert_eq!(app.told("A3"), ["02-09"]);
}

#[test]
fn a_day_is_offered_for_what_has_none() {
    let tba = || Deadline {
        title: "Quiz 3".into(),
        source_id: "Quiz 3".into(),
        date_text: Some("TBA".into()),
        ..from(Source::Outline, "Quiz 3", None)
    };
    let mut app = App::new(vec![tba()]);
    app.act("Quiz 3", Action::Later(true));
    assert!(app.entry("Quiz 3").need.unwrap().later);
    app.post(&["Quiz 3 is on March 2 at 2:30 pm."]);
    let need = app.entry("Quiz 3").need.unwrap();
    assert_eq!(
        (need.later, need.days[0].day, need.says.as_deref()),
        (false, day("03-02"), Some("TBA"))
    );
    assert_eq!(app.asked().len(), 0);
    let mut put_off = app.clone();
    put_off.act("Quiz 3", Action::Later(true));
    assert!(put_off.entry("Quiz 3").need.unwrap().later, "you still don't know");
    app.act("Quiz 3", to("03-02 14:30"));
    assert_eq!(
        (app.all().remove(0), app.told("Quiz 3").len()),
        ("Quiz 3 03-02 14:30".into(), 0)
    );
}

#[test]
fn tomorrow_is_another_day_in_the_next_announcement() {
    let says = "There is a quiz tomorrow.";
    let mut app = posted(vec![], &[says]);
    let e = app.view().remove(0);
    let when_quiz = Action::Date {
        when: when("02-03"),
        title: Some("Quiz".into()),
        settle: false,
    };
    app.try_to(&e, when_quiz).unwrap();
    assert_eq!(app.asked().len(), 0);
    app.lines.get_mut("CS 136").unwrap()[0].posted = Some(day("02-09"));
    assert_eq!(app.asked(), [says]);
}

#[test]
fn a_test_that_was_announced_is_a_test() {
    let mut app = posted(vec![], &["Term test 2: Thursday March 18, 5:30-7:00 pm, STC 0020"]);
    let e = app.view().remove(0);
    assert_eq!(e.title, "Term test 2");
    let take = |title: &str| Action::Date {
        when: when("03-18 17:30-19:00"),
        title: Some(title.into()),
        settle: false,
    };
    let mut survey = app.clone();
    app.try_to(&e, take("Term test 2")).unwrap();
    let test = app.entry("Term test 2");
    assert_eq!(
        (test.test, test.room.as_deref(), app.all()),
        (true, Some("STC 0020"), vec!["Term test 2 03-18 17:30-19:00".to_owned()])
    );
    assert_eq!(test.words[0].from, "Announcement, Feb 2");
    survey.try_to(&e, take("Term test survey")).unwrap();
    assert!(!survey.entry("Term test survey").test);
}

#[test]
fn what_is_announced_is_news_once() {
    let midterm = || exam("02-10 19:00-20:50", None, None);
    let mut app = App::new(vec![midterm(), learn("02-05")]);
    let mut news_of = |says: &[&str]| {
        let before = app.view();
        app.post(says);
        let after = app.view();
        news(&before, &after)
            .iter()
            .map(|n| (n.kind, n.detail.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(news_of(&["The midterm is moved to February 17."]), [(Kind::Two, None)]);
    assert_eq!(news_of(&["The midterm is moved to February 17."]), []);
    assert_eq!(
        news_of(&["The midterm is cancelled."]),
        [(Kind::Place, Some("Cancelled?".into()))]
    );
    assert_eq!(
        news_of(&["A3 is extended by two days."]),
        [(Kind::Place, Some("Changed".into()))]
    );
    assert_eq!(news_of(&["The midterm is on February 10."]), []);
}

#[test]
fn a_sentence_in_two_places_is_asked_about_once() {
    let mut app = App::with_line("Quiz 2 is on February 5.");
    app.lines
        .get_mut("CS 136")
        .unwrap()
        .push(Line::new("Quiz 2 is on February 5.", "Week 1.pdf"));
    assert_eq!(app.view().len(), 1);
}

/// An entry of LEARN's calendar that may be nothing to do.
fn typed(title: &str, date: &str) -> Deadline {
    Deadline {
        date_text: Some(UNSURE.into()),
        ..from(Source::LearnCalendar, title, Some(date))
    }
}

#[test]
fn a_calendar_entry_that_may_be_nothing_is_asked_about() {
    let mut app = App::new(vec![learn("02-05 23:59")]);
    let with = |date: &str| vec![learn("02-05 23:59"), typed("Client meeting", date)];
    assert_eq!(app.check(with("02-08 14:00")), ["Needs Client meeting"]);
    let e = app.entry("Client meeting");
    let need = e.need.clone().unwrap();
    assert_eq!(
        (need.line, need.says.as_deref()),
        (true, Some("LEARN calendar: Mon Feb 8, 2:00 pm"))
    );
    assert_eq!((days(&e), e.words.len()), (vec!["2027-02-08 14:00".to_owned()], 0));

    // Once you say that it is something to do, it is LEARN's date like any other.
    app.act("Client meeting", to("02-08 14:00"));
    let e = app.entry("Client meeting");
    assert_eq!(
        (show(e.when.as_ref().unwrap()), e.words.len()),
        ("02-08 14:00".into(), 0)
    );
    assert_eq!(app.check(with("02-10 14:00")), ["Moved Client meeting"]);
    assert_eq!(app.all(), ["A3 02-05 23:59", "Client meeting 02-10 14:00"]);

    // Or you say that it isn't.
    let mut app = App::new(with("02-08 14:00"));
    app.act("Client meeting", Action::Delete);
    assert!(app.check(with("02-10 14:00")).is_empty());
    assert_eq!(app.all(), ["A3 02-05 23:59"]);

    // The outline knows it, or LEARN has a better name for it now.
    let known = from(Source::Outline, "Client meeting", Some("02-08"));
    app = App::default();
    app.saved = merge(with("02-08 14:00"), vec![known]);
    assert_eq!(app.all(), ["A3 02-05 23:59", "Client meeting 02-08 14:00"]);
    let mut app = App::new(vec![typed("Client meeting", "02-08 14:00")]);
    let better = Deadline {
        title: "Client presentation".into(),
        date_text: None,
        ..typed("Client meeting", "02-08 14:00")
    };
    app.check(vec![better]);
    assert_eq!(app.all(), ["Client presentation 02-08 14:00"]);
}

#[test]
fn a_calendar_full_of_classes_does_not_flood_the_list() {
    let topics = |n: u32| (1..=n).map(|i| typed(&format!("Graphs {i}"), &format!("02-{:02} 14:30", i + 7)));
    let asked = |n: u32| {
        let all = App::new(topics(n).collect()).view();
        assert!(all.iter().all(|e| e.need.is_some()));
        all.iter().filter(|e| e.need.as_ref().is_some_and(|n| !n.old)).count()
    };
    assert_eq!((asked(5), asked(6)), (5, 0));
}

// Days that aren't sure

/// The other days that it may be on, each with where.
fn maybe(e: &Entry) -> Vec<String> {
    let place = |m: &Maybe| [&m.room, &m.seat].map(|p| p.as_ref().map_or(String::new(), |p| format!(" {p}")));
    e.maybe
        .iter()
        .map(|m| format!("{}{}", show(&m.when), place(m).concat()))
        .collect()
}

fn midterm(date: Option<&str>, words: Option<&str>) -> Deadline {
    Deadline {
        date_text: words.map(Into::into),
        ..from(Source::Outline, "Midterm", date)
    }
}

#[test]
fn a_test_with_two_days_may_be_on_either() {
    let there = || exam("03-01 19:00-20:50", Some("M3 1006"), Some("F-9"));
    let mut app = App::new(vec![midterm(Some("02-25 19:00"), None), there()]);
    let e = app.entry("Midterm");
    assert_eq!(e.when.as_ref().map(show).unwrap(), "02-25 19:00");
    assert_eq!(maybe(&e), ["03-01 19:00-20:50 M3 1006 F-9"]);
    // The room is for the day that Odyssey gives.
    assert_eq!((e.room, e.seat), (None, None));
    app.act("Midterm", Action::Use(when("03-01 19:00")));
    let e = app.entry("Midterm");
    assert_eq!((maybe(&e).len(), e.room.as_deref()), (0, Some("M3 1006")));

    // You had chosen a day, and then its site gives another.
    let tentative = || midterm(None, Some("Thursday March 4, 7:00 PM (tentative)"));
    let mut app = App::new(vec![tentative()]);
    app.act("Midterm", to("03-04 19:00"));
    app.check(vec![tentative(), exam("03-09 19:00-20:50", Some("RCH 101"), None)]);
    let e = app.entry("Midterm");
    assert_eq!(e.when.as_ref().map(show).unwrap(), "03-04 19:00");
    assert_eq!((maybe(&e), e.room), (vec!["03-09 19:00-20:50 RCH 101".into()], None));
    app.act("Midterm", Action::Keep);
    assert_eq!(maybe(&app.entry("Midterm")), Vec::<String>::new());
}

#[test]
fn a_room_of_yours_goes_with_your_day() {
    let mut app = App::new(vec![exam("03-01 19:00", Some("M3 1006"), None)]);
    app.act("Midterm", to("03-02 09:00"));
    assert_eq!(app.entry("Midterm").room, None);
    let room = |value: &str| Action::Write {
        what: Fact::Room,
        value: value.into(),
    };
    app.act("Midterm", room("MC 2065"));
    assert_eq!(app.entry("Midterm").room.as_deref(), Some("MC 2065"));
}

#[test]
fn work_may_only_be_due_sooner() {
    // After its day it stands there as late, so a later one is not missed.
    let mut app = App::new(vec![learn("02-09 23:59"), outline("02-05")]);
    assert_eq!(maybe(&app.entry("A3")), Vec::<String>::new());
    app.act("A3", Action::Use(when("02-09 23:59")));
    app.check(vec![learn("02-08 23:59"), outline("02-05")]);
    assert_eq!(maybe(&app.entry("A3")), ["02-08 23:59"]);
    app.act("A3", Action::Done(true));
    assert_eq!(maybe(&app.entry("A3")), Vec::<String>::new());

    let says = |day: &str| format!("A3 is now due Friday, February {day} at 5pm.");
    let sooner = posted(vec![learn("02-09 23:59")], &[&says("5")]);
    assert_eq!(maybe(&sooner.entry("A3")), ["02-05 17:00"]);
    let later = posted(vec![learn("02-09 23:59")], &[&says("12")]);
    assert_eq!(maybe(&later.entry("A3")), Vec::<String>::new());
}

#[test]
fn an_announced_day_has_the_room_that_was_announced() {
    let says = "The midterm has been moved to Tuesday, March 9 at 7pm in STC 0010.";
    let app = posted(vec![exam("03-01 19:00", Some("M3 1006"), None)], &[says]);
    let e = app.entry("Midterm");
    assert_eq!(maybe(&e), ["03-09 19:00 STC 0010"]);
    assert_eq!(e.room.as_deref(), Some("M3 1006"));
}

#[test]
fn a_day_in_its_words_counts_until_it_is_answered() {
    let mut app = App::new(vec![midterm(
        None,
        Some("Tentatively Thursday March 4, 4:30 PM - 5:50 PM"),
    )]);
    assert_eq!(maybe(&app.entry("Midterm")), ["03-04 16:30"]);
    // You don't know it yet, and that is no reason to say nothing.
    app.act("Midterm", Action::Later(true));
    let e = app.entry("Midterm");
    assert!(e.need.as_ref().unwrap().later);
    assert_eq!(maybe(&e), ["03-04 16:30"]);
    app.act("Midterm", to("03-04 16:30"));
    assert_eq!(maybe(&app.entry("Midterm")), Vec::<String>::new());

    // An announcement gives the time, which the outline didn't have.
    let words = || midterm(None, Some("Thursday March 4 (tentative)"));
    let app = posted(vec![words()], &["The midterm is on Thursday, March 4 at 7pm."]);
    assert_eq!(maybe(&app.entry("Midterm")), ["03-04 19:00"]);
    // One that only closes stands there anyway.
    let quiz = Deadline {
        closes_at: At::read(&when("02-05 23:59"), winter()).map(|a| a.due_at),
        date_text: Some("Week 5, Feb 1-5".into()),
        ..from(Source::LearnQuiz, "Quiz 3", None)
    };
    assert_eq!(maybe(&App::new(vec![quiz]).entry("Quiz 3")), Vec::<String>::new());
}

#[test]
fn a_test_in_a_sentence_is_a_test() {
    let app = App::with_line("The midterm is on March 9 at 7pm.");
    let e = app.view().remove(0);
    assert!(e.test, "{e:#?}");
    assert_eq!(maybe(&e), ["03-09 19:00"]);
}

#[test]
fn what_is_in_doubt_is_said_in_two_words() {
    let doubt = |app: &App, title: &str| app.entry(title).doubt();
    let two = App::new(vec![
        midterm(Some("02-25 19:00"), None),
        exam("03-01 19:00", None, None),
    ]);
    assert_eq!(doubt(&two, "Midterm"), Some("Two dates"));
    let words = App::new(vec![midterm(None, Some("Thursday March 4 (tentative)"))]);
    assert_eq!(doubt(&words, "Midterm"), Some("Not confirmed"));
    let of = |says: &str| posted(vec![exam("03-01 19:00", None, None)], &[says]);
    assert_eq!(
        doubt(&of("The midterm on March 1 is cancelled."), "Midterm"),
        Some("Cancelled?")
    );
    assert_eq!(
        doubt(&of("The midterm on March 1 will be rescheduled."), "Midterm"),
        Some("Changed?")
    );
    assert_eq!(doubt(&App::new(vec![learn("02-05")]), "A3"), None);
}

// Rows that give a day for each of several

const POSTS: &str = "Discussion posts (4)";

fn row(title: &str, words: &str) -> Deadline {
    Deadline {
        date_text: Some(words.into()),
        weight: Some("10%".into()),
        ..from(Source::Outline, title, None)
    }
}

fn posts() -> Deadline {
    row(POSTS, "Jan 22, Feb 12, Mar 5, Mar 26 (11:59 PM)")
}

/// What is left to ask of a row: its days, and how many you have made of it.
fn left(app: &App, title: &str) -> (Vec<String>, usize) {
    let need = app.entry(title).need.unwrap();
    let days = need.days.iter().map(|s| s.day.format("%m-%d").to_string());
    (days.collect(), need.made)
}

#[test]
fn a_row_with_several_days_is_asked_about_until_all_are_used() {
    let mut app = App::new(vec![posts()]);
    assert_eq!(maybe(&app.entry(POSTS)), ["01-22", "02-12", "03-05", "03-26"]);
    app.act(POSTS, to("01-22"));
    assert_eq!(app.all(), ["Discussion posts (4) ?", "Discussion post 1 01-22"]);
    app.act(POSTS, to("03-05"));
    // Two of them are not all of them.
    assert_eq!(left(&app, POSTS), (vec!["02-12".into(), "03-26".into()], 2));
    assert_eq!(maybe(&app.entry(POSTS)), ["02-12", "03-26"]);
    app.act(POSTS, to("02-12")).act(POSTS, to("03-26"));
    let e = app.entry(POSTS);
    assert_eq!(app.all()[1..].len(), 4);
    assert_eq!((left(&app, POSTS).0.len(), maybe(&e).len()), (0, 0));
    assert_eq!((e.need.unwrap().noted.len(), e.weight), (4, Some(10.0)));
    // A check changes nothing of it.
    assert_eq!(app.check(vec![posts()]), Vec::<String>::new());
    assert_eq!(app.all()[1..].len(), 4);
    // Taking one back asks about its day again.
    app.act("Discussion post 3", Action::Unanswer);
    assert_eq!(left(&app, POSTS), (vec!["03-05".into()], 3));
    assert_eq!(app.entry(POSTS).need.unwrap().noted, Vec::<String>::new());
}

#[test]
fn a_day_of_a_row_stays_used_when_its_piece_moves() {
    let some = |days: &[&str]| days.iter().map(|d| (*d).to_owned()).collect::<Vec<_>>();
    let mut app = App::new(vec![posts()]);
    app.act(POSTS, to("02-12"));
    app.act("Discussion post 2", to("02-24"));
    assert_eq!(left(&app, POSTS), (some(&["01-22", "03-05", "03-26"]), 1));
    // Another day than the row gives, but right beside it, is for that one.
    app.act(POSTS, to("03-07"));
    assert_eq!(app.all()[1..], ["Discussion post 2 02-24", "Discussion post 3 03-07"]);
    assert_eq!(left(&app, POSTS), (some(&["01-22", "03-26"]), 2));
    // Nor is it asked about once it is deleted.
    app.act("Discussion post 3", Action::Delete);
    assert_eq!(left(&app, POSTS), (some(&["01-22", "03-26"]), 1));
}

#[test]
fn a_day_of_a_row_is_used_once() {
    let mut app = App::new(vec![posts()]);
    let e = app.entry(POSTS);
    app.try_to(&e, to("01-22")).unwrap();
    assert_eq!(app.try_to(&e, to("01-22")), Err(Refused::Changed));
}

#[test]
fn the_rest_of_a_row_can_be_put_away() {
    let mut app = App::new(vec![posts()]);
    app.act(POSTS, Action::Later(true));
    assert_eq!(maybe(&app.entry(POSTS)).len(), 4, "none is known yet");
    app.act(POSTS, Action::Later(false)).act(POSTS, to("01-22"));
    // There are no more of them.
    app.act(POSTS, Action::Later(true));
    let e = app.entry(POSTS);
    assert_eq!((maybe(&e).len(), e.need.unwrap().noted.len()), (0, 1));
    assert_eq!(app.all().len(), 2);
}

#[test]
fn what_a_site_lists_of_a_row_is_not_asked_about() {
    let post = |n: u32, date: &str| from(Source::LearnDropbox, &format!("Discussion post {n}"), Some(date));
    // Its site has moved the second by a day.
    let some = || vec![posts(), post(1, "01-22 23:59"), post(2, "02-13 23:59")];
    let mut app = App::new(some());
    assert_eq!(left(&app, POSTS), (vec!["03-05".into(), "03-26".into()], 0));
    app.act(POSTS, to("03-05"));
    assert_eq!(app.all()[3], "Discussion post 3 03-05");
    // Once they are all there it is known, and none stands there twice.
    let all = || [some(), vec![post(3, "03-05 23:59"), post(4, "03-26 23:59")]].concat();
    app.check(all());
    assert_eq!((app.all().len(), left(&app, POSTS).0.len()), (5, 0));
    assert_eq!(app.entry(POSTS).need.unwrap().noted.len(), 4);
}

#[test]
fn what_one_of_a_row_is_called() {
    let made = |title: &str, words: &str, date: &str| {
        let mut app = App::new(vec![row(title, words)]);
        app.act(title, to(date));
        let all = app.view();
        let e = all.iter().rfind(|e| e.when.is_some()).unwrap();
        (e.title.clone(), e.test, all.len())
    };
    let some = |title: &str, test: bool| (title.to_owned(), test, 2);
    assert_eq!(made("Quizzes", "Feb 3 and Mar 3", "03-03"), some("Quiz 2", false));
    assert_eq!(
        made("Assignments 2-5", "Jan 22, Feb 5, Feb 26, Mar 12", "02-26"),
        some("Assignment 4", false)
    );
    assert_eq!(made("Term tests", "Feb 3, Mar 3", "02-03"), some("Term test 1", true));
    assert_eq!(
        made("Case Studies (3)", "Jan 22, Feb 5, Feb 26", "01-22"),
        some("Case Study 1", false)
    );
    assert_eq!(
        made("Participation", "Jan 22, Feb 5, Feb 26", "02-05"),
        some("Participation 2", false)
    );
    // A day that isn't one of them.
    assert_eq!(made("Quizzes", "Feb 3 and Mar 3", "02-10"), some("Quiz", false));

    // One thing that may be on either day.
    let one = |title: &str, words: &str, date: &str| {
        let (name, _, count) = made(title, words, date);
        assert_eq!((name.as_str(), count), (title, 1));
    };
    one("Midterm", "Feb 25, Mar 1", "02-25");
    one("Midterm", "Feb 25, Feb 26, Mar 1", "02-25");
    one("Presentations", "March 16 or 18, in class", "03-18");
    one("Essay", "Draft Feb 5, final Mar 5", "03-05");
    one("Essays", "Week of March 1", "03-01");
}

#[test]
fn one_of_a_row_can_have_a_name_of_its_own() {
    let mut app = App::new(vec![posts()]);
    let named = |title: &str, date: &str| Action::Date {
        when: when(date),
        title: Some(title.into()),
        settle: false,
    };
    app.act(POSTS, named("Reflection", "01-22"))
        .act(POSTS, named(POSTS, "02-12"));
    assert_eq!(app.all()[1..], ["Reflection 01-22", "Discussion post 2 02-12"]);
}
