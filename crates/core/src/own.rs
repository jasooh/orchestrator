//! What the student sees: the saved deadlines with everything you decided on
//! top. Your changes are kept apart from what the sites say, so checking again
//! can never overwrite them, and they never hide that a site says something
//! new. Nothing here reads a clock or the database.
//!
//! The rule for dates: yours stays until you say otherwise. When a site gives
//! a date you have not seen, and it is not yours, you are asked.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, NaiveDate, NaiveTime, TimeDelta, Utc};
use chrono_tz::America::Toronto;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use crate::exam::alike;
use crate::grades;
use crate::heard;
use crate::merge::{self, agree, Merged, SourceDate};
use crate::noted;
use crate::outline::is_start;
use crate::suggest::{self, Suggestion};
use crate::term::Term;
use crate::told::{self, Part};
use crate::types::{old_date, split_old_date, Deadline, Source, UNSURE};

/// A date in Waterloo time, for the main window. Times are like "23:59".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct When {
    pub day: NaiveDate,
    #[serde(default)]
    pub time: Option<String>,
    #[serde(default)]
    pub until: Option<String>,
}

impl When {
    /// Without a time it is the end of the day.
    fn is_before(&self, other: &When) -> bool {
        let at = |w: &When| (w.day, w.time.clone().unwrap_or_else(|| "23:59".into()));
        at(self) < at(other)
    }

    /// "Wed Feb 3, 5:00 pm"
    fn text(&self) -> String {
        let time = self.time.as_deref().map(|t| NaiveTime::parse_from_str(t, "%H:%M"));
        let time = time.and_then(Result::ok).map(|t| t.format(", %-I:%M %P").to_string());
        format!("{}{}", self.day.format("%a %b %-d"), time.unwrap_or_default())
    }
}

/// The same date as it is stored.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct At {
    pub due_at: DateTime<Utc>,
    /// `due_at` is then the start of the day in Waterloo.
    pub all_day: bool,
    #[serde(default)]
    pub ends_at: Option<DateTime<Utc>>,
}

/// Waterloo time to UTC. A time that the clocks skip in March is read as an
/// hour later, and one that comes twice in November as the first.
fn utc(day: NaiveDate, clock: NaiveTime) -> Option<DateTime<Utc>> {
    let local = day.and_time(clock);
    let at = local.and_local_timezone(Toronto).earliest();
    let at = at.or_else(|| (local + TimeDelta::hours(1)).and_local_timezone(Toronto).earliest());
    Some(at?.with_timezone(&Utc))
}

fn day_of(at: DateTime<Utc>) -> NaiveDate {
    at.with_timezone(&Toronto).date_naive()
}

impl At {
    fn day(&self) -> NaiveDate {
        day_of(self.due_at)
    }

    /// As you see it: what is due on Friday at 12:00 am is due on Thursday
    /// night. A test does start then, and so does what has an end.
    fn seen(self, test: bool) -> At {
        let midnight = self.due_at.with_timezone(&Toronto).time() == NaiveTime::MIN;
        let night = midnight && !self.all_day && self.ends_at.is_none() && !test;
        At {
            due_at: self.due_at - TimeDelta::minutes(i64::from(night)),
            ..self
        }
    }

    /// The same clock times on another day, also when the clocks have changed
    /// in between.
    fn on(&self, day: NaiveDate) -> Option<At> {
        let clock = |t: DateTime<Utc>| t.with_timezone(&Toronto).time();
        let ends_at = self.ends_at.map(|t| utc(day, clock(t))).unwrap_or(None);
        Some(At {
            due_at: utc(day, clock(self.due_at))?,
            all_day: self.all_day,
            ends_at,
        })
    }

    /// `None` if there is no such time, it ends before it starts, or the day is
    /// outside the semester.
    pub fn read(when: &When, term: Term) -> Option<At> {
        let clock = |text: &Option<String>| match text {
            Some(t) => NaiveTime::parse_from_str(t, "%H:%M").ok().map(Some),
            None => Some(None),
        };
        let (time, until) = (clock(&when.time)?, clock(&when.until)?);
        let in_order = until.is_none_or(|end| time.is_some_and(|start| start < end));
        if !term.contains(when.day) || !in_order {
            return None;
        }
        let ends_at = match until {
            Some(end) => Some(utc(when.day, end)?),
            None => None,
        };
        Some(At {
            due_at: utc(when.day, time.unwrap_or(NaiveTime::MIN))?,
            all_day: time.is_none(),
            ends_at,
        })
    }

    pub fn show(&self) -> When {
        let clock = |t: DateTime<Utc>| t.with_timezone(&Toronto).format("%H:%M").to_string();
        // An end on another day can't be shown as a time of this one.
        let until = self
            .ends_at
            .filter(|e| *e > self.due_at && day_of(*e) == self.day() && !self.all_day);
        When {
            day: self.day(),
            time: (!self.all_day).then(|| clock(self.due_at)),
            until: until.map(clock),
        }
    }

    fn agrees(&self, said: &SourceDate) -> bool {
        same_date(
            &SourceDate {
                source: said.source,
                due_at: self.due_at,
                all_day: self.all_day,
            },
            said,
        )
    }
}

/// Whether two dates are the same to you: Friday at 12:00 am is Thursday at
/// 11:59 pm, and goes with either day.
fn same_date(a: &SourceDate, b: &SourceDate) -> bool {
    let seen = |d: &SourceDate| SourceDate {
        due_at: at_of(None, d).due_at,
        ..d.clone()
    };
    agree(a, b) || agree(&seen(a), &seen(b))
}

/// What a change is about.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum About {
    /// Something that the sites have. All their IDs for it, the main one first.
    Item(Vec<(Source, String)>),
    /// A line of the outline that the app could not place.
    Line(String),
    /// Something you wrote yourself.
    Added,
}

impl About {
    /// The number of an item's record. Every device works out the same one, so
    /// that edits made apart meet.
    fn number(&self, course: &str) -> Option<i64> {
        let About::Item(ids) = self else { return None };
        let text = serde_json::to_string(&(course, ids.first()?)).ok()?;
        let start = Sha256::digest(text)[..8].try_into().ok()?;
        // As large as those of `store::next_id`.
        Some((u64::from_be_bytes(start) % 9_007_199_254_740_991) as i64 + 1)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Facts {
    pub title: String,
    pub at: Option<At>,
    pub room: Option<String>,
    pub seat: Option<String>,
    pub test: bool,
}

/// A name, room or seat you changed, and what the sites said when you did.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Edit {
    pub value: Option<String>,
    pub seen: Option<String>,
}

/// A date you gave, and what each site said when you did.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Dated {
    pub at: At,
    pub seen: Vec<SourceDate>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Extension {
    pub at: At,
    /// When it was due before.
    pub from: At,
    pub seen: Vec<SourceDate>,
}

/// Everything you decided about one thing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mine {
    pub id: i64,
    pub course: String,
    pub about: About,
    /// Your own words for a line or something you added. For an item, what the
    /// sites said last, in case they stop saying it.
    pub facts: Facts,
    #[serde(default)]
    pub title: Option<Edit>,
    #[serde(default)]
    pub room: Option<Edit>,
    #[serde(default)]
    pub seat: Option<Edit>,
    #[serde(default)]
    pub date: Option<Dated>,
    #[serde(default)]
    pub ext: Option<Extension>,
    /// A date you asked for. It counts for nothing until it is approved.
    #[serde(default)]
    pub ask: Option<At>,
    #[serde(default)]
    pub gone: bool,
    /// Whether you say it is finished. No check changes that.
    #[serde(default)]
    pub done: Option<bool>,
    /// You don't know the date yet. Holds what the outline said then.
    #[serde(default)]
    pub later: Option<String>,
    /// What it counts and its mark, in percent. No site changes them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worth: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<f64>,
    /// You said that a calendar entry is something to do.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sure: bool,
    /// Whether it is an exam, if you say otherwise than its site.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub test: Option<bool>,
    /// What announcements and PDFs said about it that you have answered.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub heard: Vec<String>,
}

/// What an item's record holds besides your decisions.
const BARE: [&str; 4] = ["id", "course", "about", "facts"];

/// Whether no decision is in the record of an item. That is the same as none.
pub(crate) fn is_bare(record: &Map<String, Value>) -> bool {
    let item = record.get("about").is_some_and(|a| a.get("Item").is_some());
    item && record.keys().all(|name| BARE.contains(&name.as_str()))
}

/// The record of an item once nothing is decided. Its removal is written down
/// like this, and not as such, since another device may have decided something.
pub(crate) fn bare(record: &Value) -> Option<Value> {
    let mut fields = record.as_object()?.clone();
    fields.retain(|name, _| BARE.contains(&name.as_str()));
    is_bare(&fields).then_some(Value::Object(fields))
}

impl Mine {
    fn new(id: i64, course: &str, about: About, facts: Facts) -> Mine {
        Mine {
            id,
            course: course.into(),
            about,
            facts,
            title: None,
            room: None,
            seat: None,
            date: None,
            ext: None,
            ask: None,
            gone: false,
            done: None,
            later: None,
            worth: None,
            mark: None,
            sure: false,
            test: None,
            heard: vec![],
        }
    }

    fn is_item(&self) -> bool {
        matches!(self.about, About::Item(_))
    }

    /// Whether nothing is left of your changes to an item.
    /// 0 is given for nothing.
    fn is_marked(&self) -> bool {
        self.mark.is_some_and(|m| m > 0.0)
    }

    fn is_void(&self) -> bool {
        self.is_item() && *self == Mine::new(self.id, &self.course, self.about.clone(), self.facts.clone())
    }

    fn knows(&self, m: &Merged) -> bool {
        matches!(&self.about, About::Item(ids) if self.course == m.deadline.course && m.sources.iter().any(|s| ids.contains(s)))
    }
}

/// A sentence with a date that the app could not place.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub text: String,
    /// Such as "Outline", "Announcement, Feb 2" or the name of a PDF.
    pub from: String,
    /// The day an announcement was posted, which "tomorrow" is counted from.
    #[serde(default)]
    pub posted: Option<NaiveDate>,
    /// What has had the same date on its site before. If the site moves it
    /// then, it is the sentence that is old.
    #[serde(skip)]
    pub known: Vec<String>,
}

/// Where the lines are from that the app could not place in an outline.
const OUTLINE: &str = "Outline";

impl Line {
    pub fn new(text: impl Into<String>, from: impl Into<String>) -> Line {
        Line {
            text: text.into(),
            from: from.into(),
            posted: None,
            known: vec![],
        }
    }

    /// What your answer is kept under. "The quiz is tomorrow" is another quiz
    /// in the next announcement.
    pub fn key(&self, term: Term) -> String {
        match self.posted {
            Some(day) if told::is_relative(&self.text, term) => format!("{}\n{day}", self.text),
            _ => self.text.clone(),
        }
    }

    /// What it says, for each piece of work.
    fn parts(&self, term: Term) -> Vec<Part> {
        let parts = told::read(&self.text, self.posted, term);
        // "Due February 5" in the PDF of an assignment.
        if self.posted.is_none() && parts.iter().all(|p| p.names.is_empty()) {
            return told::read(&format!("{}: {}", self.from, self.text), None, term);
        }
        parts
    }
}

/// The unclear lines of each course.
pub type Lines = BTreeMap<String, Vec<Line>>;

/// A date and who says so.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Said {
    pub from: String,
    pub when: When,
}

/// A room or seat that differs from the one you wrote.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Differs {
    pub what: Fact,
    pub from: String,
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fact {
    Title,
    Room,
    Seat,
}

/// What the sites said, where you changed it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Was {
    pub title: String,
    pub when: Option<When>,
    pub room: Option<String>,
    pub seat: Option<String>,
}

/// A day that something may be on, and where it is then.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Maybe {
    pub when: When,
    pub room: Option<String>,
    pub seat: Option<String>,
}

/// Something without a date.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Need {
    /// The outline's words.
    pub says: Option<String>,
    /// Days the words may mean. Only ever offered.
    pub days: Vec<suggest::Suggestion>,
    /// You said that you don't know yet.
    pub later: bool,
    /// Its site only has the date of another semester, as for most of the
    /// course. That is one thing to know, not many to ask.
    pub old: bool,
    /// The app is not sure that this is a deadline at all.
    pub line: bool,
    /// The IDs of what it is on the calendar as. It isn't asked about then.
    pub noted: Vec<String>,
    /// The words give a day for each of several, as beside "Quizzes".
    pub each: bool,
    /// How many of them you have put on the calendar.
    pub made: usize,
}

/// Something that an announcement or a PDF says about it and the calendar
/// doesn't. It stands until you have answered it.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Told {
    pub from: String,
    pub says: String,
    /// The days it may mean. Empty if it only says that something changes.
    pub days: Vec<When>,
    pub room: Option<String>,
    pub cancelled: bool,
    #[serde(skip)]
    keys: Vec<String>,
}

/// A sentence that is about something, whether it is news or not.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Words {
    pub from: String,
    pub text: String,
    /// Empty for what stands beside its date on its site.
    #[serde(skip)]
    key: String,
    #[serde(skip)]
    posted: Option<NaiveDate>,
}

/// One thing in the main window.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Entry {
    pub id: String,
    /// Changes whenever the dates shown do, so that an answer to a question
    /// that has since changed is not taken.
    pub mark: String,
    pub course: String,
    pub title: String,
    pub test: bool,
    /// Yours, or what the sites say. The earliest, if they disagree.
    pub when: Option<When>,
    /// The other days that it may be on, in order, until you have answered. Of
    /// work only the ones before its date: after that it stands there as late,
    /// but a test is over.
    pub maybe: Vec<Maybe>,
    /// Where it is on that day. A site's room is only for the day that it gives.
    pub room: Option<String>,
    pub seat: Option<String>,
    pub sequence: Option<String>,
    pub directions: Vec<String>,
    /// In the words of its outline.
    pub worth: Option<String>,
    /// What it counts, in percent. `None` if that isn't known of it alone.
    pub weight: Option<f64>,
    /// Its mark in percent, if you wrote one.
    pub score: Option<f64>,
    /// You wrote what it counts.
    #[serde(skip)]
    pub weighed: bool,
    /// The site that has it. `None` for your own.
    pub from: Option<String>,
    /// Every different date, if the sites disagree.
    pub two: Vec<Said>,
    /// You have not chosen between them yet.
    pub open: bool,
    /// You have settled the date, where the sites disagree or give none.
    pub picked: bool,
    pub was: Option<Was>,
    /// The date before an extension.
    pub ext: Option<When>,
    pub ask: Option<When>,
    /// Dates published since you decided, that are not yours.
    pub clash: Vec<Said>,
    pub differs: Vec<Differs>,
    pub added: bool,
    pub gone: bool,
    /// Finished, as you say, or as LEARN does if you haven't said. Never a test,
    /// which is over by itself.
    pub done: bool,
    /// Handed in or marked, as its site says.
    pub submitted: bool,
    /// Its site doesn't list it any more.
    pub unlisted: bool,
    /// When its site stops taking it.
    pub closes: Option<When>,
    /// That is all its site says, or it comes before the date. So it is what
    /// counts.
    pub closing: bool,
    pub need: Option<Need>,
    pub told: Vec<Told>,
    /// Every sentence about it, so that you can see where a date is from.
    pub words: Vec<Words>,
    #[serde(skip)]
    sources: Vec<(Source, String)>,
    #[serde(skip)]
    record: Option<i64>,
    #[serde(skip)]
    line: Option<String>,
    /// The sentence that you took it from.
    #[serde(skip)]
    made_from: Option<String>,
}

impl Entry {
    /// When it is due, or when it closes if that is what counts.
    pub fn by(&self) -> Option<&When> {
        if self.closing { &self.closes } else { &self.when }.as_ref()
    }

    /// Written at its time, and not only open until then.
    pub fn is_exam(&self) -> bool {
        self.test && !self.closing
    }

    /// What is in doubt about its day, in two words.
    pub fn doubt(&self) -> Option<&'static str> {
        let told = |f: fn(&Told) -> bool| self.told.iter().any(f);
        match () {
            _ if self.need.is_some() => (!self.closing).then_some("Not confirmed"),
            _ if told(|t| t.cancelled) => Some("Cancelled?"),
            _ if self.open || !self.clash.is_empty() || told(|t| !t.days.is_empty()) => Some("Two dates"),
            _ => (!self.told.is_empty()).then_some("Changed?"),
        }
    }

    /// Every day that it has to be thought of, in order.
    pub fn days(&self) -> Vec<Maybe> {
        let known = self.by().map(|when| Maybe {
            when: when.clone(),
            room: self.room.clone(),
            seat: self.seat.clone(),
        });
        let mut all: Vec<Maybe> = known.into_iter().chain(self.maybe.iter().cloned()).collect();
        all.sort_by_key(|m| (m.when.day, m.when.time.clone()));
        all
    }

    /// Puts what is announced, and what the words beside it may mean, with the
    /// days that its sites give.
    fn find_days(&mut self) {
        let offered = self.need.iter().filter(|n| !n.old && n.noted.is_empty());
        let offered = offered.flat_map(|n| &n.days).map(|s| Maybe {
            when: When {
                day: s.day,
                time: s.time.clone(),
                until: s.until.clone(),
            },
            room: None,
            seat: None,
        });
        let announced = self.told.iter().flat_map(|t| {
            t.days.iter().map(|when| Maybe {
                when: when.clone(),
                room: t.room.clone(),
                seat: None,
            })
        });
        let known = self.by();
        let mut found: Vec<Maybe> = vec![];
        for m in self.maybe.iter().cloned().chain(announced).chain(offered) {
            // A day without a time adds nothing to that day with one.
            let same = |w: &When| w.day == m.when.day && (w.time == m.when.time || m.when.time.is_none());
            let missed = self.test || known.is_none_or(|w| !self.closing && m.when.is_before(w));
            if known.is_some_and(same) || !missed || found.iter().any(|f| same(&f.when)) {
                continue;
            }
            found.retain(|f| f.when.day != m.when.day || f.when.time.is_some());
            found.push(m);
        }
        found.sort_by_key(|m| (m.when.day, m.when.time.clone()));
        self.maybe = if self.gone || self.done { vec![] } else { found };
    }

    /// Its site stops taking it before the date that it has here.
    fn closes_early(&self) -> bool {
        let both = self.closes.as_ref().zip(self.when.as_ref());
        both.is_some_and(|(closes, when)| closes.is_before(when))
    }

    /// Whether this is what one of your records is about.
    pub fn is_record(&self, id: i64) -> bool {
        self.record == Some(id)
    }

    /// What you make of this row is kept under.
    fn row_key(&self) -> Option<String> {
        let outline = self.sources.iter().find(|(s, _)| *s == Source::Outline);
        outline.map(|(_, id)| format!("row {id}"))
    }

    fn ids(&self) -> impl Iterator<Item = String> + '_ {
        self.sources.iter().map(|(s, id)| format!("{s:?}/{id}"))
    }
}

/// A sentence with nothing to ask about something, as its site says the same.
pub struct Agreed {
    pub course: String,
    pub key: String,
    pub id: String,
}

/// What a check finds of these. `moved` says whether a site has moved something
/// since a day. That answers what only said that it would change.
pub fn agreed(all: &[Entry], moved: impl Fn(&Entry, NaiveDate) -> bool) -> Vec<Agreed> {
    let mut found = vec![];
    for e in all.iter().filter(|e| !e.gone && e.when.is_some()) {
        for w in e.words.iter().filter(|w| !w.key.is_empty()) {
            let mut open = e.told.iter().filter(|t| {
                t.keys
                    .iter()
                    .any(|k| *k == w.key || k.starts_with(&format!("{}\n", w.key)))
            });
            let changed = |t: &Told| t.days.is_empty() && !t.cancelled && w.posted.is_some_and(|day| moved(e, day));
            if open.all(changed) {
                found.extend(e.ids().map(|id| Agreed {
                    course: e.course.clone(),
                    key: w.key.clone(),
                    id,
                }));
            }
        }
    }
    found
}

/// Every different date that the sites give, the most trusted first. A day
/// without a time is the same date as that day with one.
fn different(dates: &[SourceDate]) -> Vec<SourceDate> {
    let mut found: Vec<SourceDate> = vec![];
    for d in dates {
        match found.iter_mut().find(|f| same_date(f, d)) {
            Some(f) if f.all_day && !d.all_day => *f = d.clone(),
            Some(_) => {}
            None => found.push(d.clone()),
        }
    }
    found
}

/// The dates you have not seen that are not yours either. Each site is compared
/// with what it said itself: if the only one that said "Friday" now says
/// "Monday", that is news, even if another said "Monday" all along.
fn unseen(dates: &[SourceDate], seen: &[SourceDate], yours: &At) -> Vec<SourceDate> {
    // "Friday" was not yet the whole story if it now says "Friday at 5".
    let known = |s: &SourceDate, d: &SourceDate| {
        same_date(s, d) && !(s.all_day && !d.all_day && day_of(d.due_at) == yours.day())
    };
    let new = |d: &&SourceDate| match seen.iter().find(|s| s.source == d.source) {
        Some(before) => !known(before, d),
        None => !seen.iter().any(|s| known(s, d)),
    };
    let new: Vec<_> = dates.iter().filter(new).filter(|d| !yours.agrees(d)).cloned().collect();
    different(&new)
}

/// A site's date as you see it, with the end if it is a test that ends that
/// day.
fn at_of(m: Option<&Merged>, d: &SourceDate) -> At {
    let ends_at = m.and_then(|m| m.deadline.sitting.as_ref()?.ends_at);
    let ends_at = ends_at.filter(|e| !d.all_day && *e > d.due_at && day_of(*e) == day_of(d.due_at));
    At {
        due_at: d.due_at,
        all_day: d.all_day,
        ends_at,
    }
    .seen(m.is_some_and(is_test))
}

/// What a site says, as it is shown and picked: only when it begins.
fn shown(m: Option<&Merged>, d: &SourceDate) -> When {
    When {
        until: None,
        ..at_of(m, d).show()
    }
}

/// How the dates of one thing stand.
struct Dates {
    /// Every different one the sites give.
    sites: Vec<SourceDate>,
    /// What the sites say on their own: the earliest, so that you never find
    /// out too late.
    published: Option<At>,
    /// Without the extension.
    base: Option<At>,
    now: Option<At>,
    clash: Vec<SourceDate>,
    ask: Option<At>,
    /// The sites disagree and you have not decided.
    open: bool,
}

fn dates(m: Option<&Merged>, mine: Option<&Mine>) -> Dates {
    let said: &[SourceDate] = m.map_or(&[], |m| &m.dates);
    let test = m.map_or_else(|| mine.is_some_and(|r| r.facts.test), is_test);
    let at = |d: &SourceDate| at_of(m, d);
    let sites = different(said);
    let published = sites.iter().min_by_key(|d| d.due_at).map(at);
    // A day you knew no time for takes the time once a site gives one, the
    // earliest if there are several.
    let complete = |yours: At, seen: &[SourceDate]| {
        let new = |d: &&SourceDate| !d.all_day && yours.agrees(d) && !seen.contains(d);
        if yours.all_day {
            said.iter()
                .filter(new)
                .min_by_key(|d| d.due_at)
                .map(at)
                .unwrap_or(yours)
        } else {
            yours
        }
    };

    let own = mine.filter(|r| !r.is_item()).and_then(|r| r.facts.at);
    let own = own.map(|a| a.seen(test));
    let date = mine.and_then(|r| r.date.as_ref());
    let ext = mine.and_then(|r| r.ext.as_ref());
    let base = date.map(|d| complete(d.at.seen(test), &d.seen)).or(own).or(published);
    let now = ext.map(|e| complete(e.at.seen(test), &e.seen)).or(base);
    let clash = match (ext, date) {
        (Some(e), _) => unseen(said, &e.seen, &now.unwrap_or(e.at)),
        (None, Some(d)) => unseen(said, &d.seen, &now.unwrap_or(d.at)),
        (None, None) => vec![],
    };
    // Once it is due no earlier than you asked for, there is nothing to ask.
    let ask = mine
        .and_then(|r| r.ask)
        .filter(|a| now.is_some_and(|n| n.day() < a.day()));
    let open = sites.len() > 1 && date.is_none() && ext.is_none();
    Dates {
        sites,
        published,
        base,
        now,
        clash,
        ask,
        open,
    }
}

fn same_words(a: &Option<String>, b: &Option<String>) -> bool {
    let plain = |t: &Option<String>| {
        t.as_deref()
            .unwrap_or_default()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    plain(a) == plain(b)
}

fn value(published: &Option<String>, edit: Option<&Edit>) -> Option<String> {
    edit.map_or(published.clone(), |e| e.value.clone())
}

/// Whether a site has since given something else than you saw and wrote.
fn differs(published: &Option<String>, edit: Option<&Edit>) -> bool {
    edit.is_some_and(|e| published.is_some() && !same_words(published, &e.seen) && !same_words(published, &e.value))
}

/// Whether something of this name is written in a room.
fn is_test_name(title: &str) -> bool {
    use std::sync::LazyLock;
    static TEST: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"(?i)\b(?:mid-?terms?|exams?|tests?)\b|^\s*finals?\s*$").unwrap());
    static NOT: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(concat!(
            r"(?i)take[- ]?home|\bonline\b|\b(?:review|practice|booking|conflicts?|forms?|surveys?|topics?|proposals?",
            r"|regist\w+|sign-?ups?|remarks?|regrades?|requests?|reflections?|corrections?|wrappers?)\b",
        ))
        .unwrap()
    });
    TEST.is_match(title) && !NOT.is_match(title)
}

/// Written in a room, as far as the outline tells. Odyssey knows for certain.
fn is_test(m: &Merged) -> bool {
    let d = &m.deadline;
    let handed_in = m
        .sources
        .iter()
        .any(|(s, _)| matches!(s, Source::LearnDropbox | Source::LearnQuiz | Source::Crowdmark));
    d.sitting.is_some() || (!handed_in && is_test_name(&d.title))
}

fn facts(m: &Merged) -> Facts {
    let sitting = m.deadline.sitting.clone().unwrap_or_default();
    Facts {
        title: m.deadline.title.clone(),
        at: dates(Some(m), None).published,
        room: sitting.room,
        seat: sitting.seat,
        test: is_test(m),
    }
}

fn need(text: Option<&str>, mut days: Vec<Suggestion>, used: &[NaiveDate], later: bool, line: bool) -> Need {
    days.sort_by_key(|s| s.day);
    days.dedup_by_key(|s| s.day);
    days.retain(|s| !used.contains(&s.day));
    Need {
        says: text.map(Into::into),
        days,
        later,
        old: false,
        line,
        noted: vec![],
        each: false,
        made: 0,
    }
}

/// The days that the words beside something may mean, each with those of its
/// range.
fn offered(words: &str, test: bool, term: Term) -> Vec<Vec<Suggestion>> {
    let one = |line: &str| {
        // What it is given out on is no day to hand it in, but a test is written then.
        if split_old_date(line).is_some() || (!test && is_start(line)) {
            return vec![];
        }
        match suggest::dates(line, term) {
            found if found.is_empty() => suggest::of_another_year(line, term),
            found => found,
        }
    };
    words.lines().flat_map(one).collect()
}

/// Whether the words beside a name give a day for each of several, and not one
/// thing that may be on any of them.
fn is_each(title: &str, words: &str, days: usize, test: bool) -> bool {
    use std::sync::LazyLock;
    static OR: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new(r"(?i)\bor\b").unwrap());
    days > 1 && !OR.is_match(words) && (noted::is_many(title) || (days > 2 && !test))
}

/// The words beside a date, each with where it is from.
fn beside(words: &str) -> Vec<Words> {
    let one = |line: &str| {
        let (from, text) = split_old_date(line).unwrap_or((OUTLINE, line));
        Words {
            from: from.into(),
            text: text.into(),
            key: String::new(),
            posted: None,
        }
    };
    words.lines().map(one).collect()
}

fn entry(m: Option<&Merged>, mine: Option<&Mine>, term: Term) -> Entry {
    let deadline = m.map(|m| &m.deadline);
    let submitted = deadline.is_some_and(|d| d.submitted);
    let published = m
        .map(facts)
        .or_else(|| mine.map(|r| r.facts.clone()))
        .expect("an entry is about something");
    let test = mine.and_then(|r| r.test).unwrap_or(published.test);
    let d = dates(m, mine);
    let item = mine.is_none_or(|r| matches!(r.about, About::Item(_)));
    let edit = |f: fn(&Mine) -> &Option<Edit>| mine.and_then(|r| f(r).as_ref());
    let (title, room, seat) = (edit(|r| &r.title), edit(|r| &r.room), edit(|r| &r.seat));

    let said = |d: &SourceDate| Said {
        from: d.source.site().into(),
        when: shown(m, d),
    };
    let clash: Vec<Said> = d.clash.iter().map(said).collect();
    let two: Vec<Said> = if d.sites.len() > 1 {
        d.sites.iter().map(said).collect()
    } else {
        vec![]
    };
    let her_date = mine.and_then(|r| r.date.as_ref());
    let from_sites = her_date.is_some_and(|h| d.sites.iter().any(|s| h.at.agrees(s)));
    let picked = her_date.is_some() && item && (from_sites && !two.is_empty() || d.sites.is_empty());
    let caught_up = from_sites && two.is_empty();
    let corrected = her_date.is_some() && !picked && !caught_up && !d.sites.is_empty();
    let was = (item && (corrected || title.is_some() || room.is_some() || seat.is_some())).then(|| Was {
        title: published.title.clone(),
        when: if d.sites.is_empty() { d.base } else { d.published }.map(|a| a.show()),
        room: published.room.clone(),
        seat: published.seat.clone(),
    });
    // A room is for the day that its site gives, and for no other.
    let sat = |d: &&SourceDate| d.source == Source::Odyssey;
    let sittings: Vec<NaiveDate> = m.map_or(vec![], |m| {
        m.dates.iter().filter(sat).map(|d| at_of(Some(m), d).day()).collect()
    });
    let there = |day: NaiveDate| sittings.is_empty() || sittings.contains(&day);
    let place = |fact: &Option<String>, day: NaiveDate| fact.clone().filter(|_| there(day));
    let other = if d.open { &d.sites } else { &d.clash };
    let maybe = other.iter().map(|s| {
        let when = at_of(m, s).show();
        Maybe {
            room: place(&published.room, when.day),
            seat: place(&published.seat, when.day),
            when,
        }
    });
    let maybe: Vec<Maybe> = maybe.collect();
    let who = || {
        let odyssey = m.is_some_and(|m| m.sources.iter().any(|(s, _)| *s == Source::Odyssey));
        if odyssey {
            "Odyssey".to_owned()
        } else {
            deadline.map_or("LEARN", |d| d.source.site()).to_owned()
        }
    };
    let news = [(Fact::Room, &published.room, room), (Fact::Seat, &published.seat, seat)];
    let news = news.into_iter().filter(|(_, p, e)| m.is_some() && differs(p, *e));
    let news = news
        .map(|(what, p, _)| Differs {
            what,
            from: who(),
            value: p.clone().unwrap_or_default(),
        })
        .collect();

    let text = deadline.and_then(|d| d.date_text.as_deref());
    let unsure = text == Some(UNSURE) && !mine.is_some_and(|r| r.sure);
    let text = text.filter(|t| *t != UNSURE);
    let shown = d.now.map(|a| a.show());
    let when = shown.clone().filter(|_| !unsure);
    let ext = mine
        .and_then(|r| r.ext.as_ref())
        .map(|e| e.from.seen(published.test).show());
    let ask = d.ask.map(|a| a.show());
    let need = when.is_none().then(|| {
        if let Some(When { day, time, until }) = shown.clone().filter(|_| unsure) {
            let says = format!("{UNSURE}: {}", shown.iter().map(When::text).collect::<String>());
            return need(Some(&says), vec![Suggestion { day, time, until }], &[], false, true);
        }
        let later = mine
            .and_then(|r| r.later.as_deref())
            .is_some_and(|t| t == text.unwrap_or_default());
        let days = text.map(|t| offered(t, test, term)).unwrap_or_default();
        Need {
            each: is_each(&published.title, text.unwrap_or_default(), days.len(), test),
            ..need(text, days.concat(), &[], later, false)
        }
    });
    let id = match (deadline, mine) {
        (Some(d), _) => id_of(d),
        (None, mine) => format!("own/{}", mine.map_or(0, |r| r.id)),
    };
    let words = text.filter(|_| when.is_some());
    let closes = deadline.and_then(|d| d.closes_at);
    let closes = closes.filter(|t| day_of(*t) >= term.first()).map(|t| {
        At {
            due_at: t,
            all_day: false,
            ends_at: None,
        }
        .seen(false)
        .show()
    });
    // A date of yours may be later than for everyone else.
    let yours = mine.is_some_and(|r| r.date.is_some() || r.ext.is_some());
    let closing = closes.as_ref().is_some_and(|c| {
        let first = |w: &When| !yours && !test && c.is_before(w);
        when.as_ref().is_none_or(first)
    });
    let here = when.as_ref().is_none_or(|w| there(w.day));
    let sitting = deadline.and_then(|d| d.sitting.as_ref()).filter(|_| here);
    let whereabouts = |fact: &Option<String>, edit| value(&fact.clone().filter(|_| here), edit);
    Entry {
        mark: mark(&(&when, &two, &clash, &ext, &ask, &need.as_ref().map(|n| &n.says))),
        id,
        course: deadline.map_or_else(
            || mine.map(|r| r.course.clone()).unwrap_or_default(),
            |d| d.course.clone(),
        ),
        title: value(&Some(published.title.clone()), title).unwrap_or(published.title.clone()),
        test,
        when,
        maybe,
        room: whereabouts(&published.room, room),
        seat: whereabouts(&published.seat, seat),
        sequence: sitting.and_then(|s| s.sequence.clone()),
        directions: sitting.map(|s| s.directions.clone()).unwrap_or_default(),
        worth: deadline.and_then(|d| d.weight.clone()),
        weight: mine
            .and_then(|r| r.worth)
            .or_else(|| grades::weight(deadline?.weight.as_deref()?)),
        score: mine.and_then(|r| r.mark),
        weighed: mine.is_some_and(|r| r.worth.is_some()),
        from: m.map(|m| m.dates.first().map_or(m.deadline.source, |d| d.source).site().into()),
        two,
        open: d.open,
        picked,
        was,
        ext,
        ask,
        clash,
        differs: news,
        added: !item,
        gone: false,
        done: !test && mine.map_or(submitted, |r| r.done.unwrap_or(submitted || r.is_marked())),
        submitted,
        unlisted: false,
        closes,
        closing,
        need,
        told: vec![],
        words: words.map(beside).unwrap_or_default(),
        sources: m.map(|m| m.sources.clone()).unwrap_or_default(),
        record: mine.map(|r| r.id),
        line: None,
        made_from: mine.and_then(|r| match &r.about {
            About::Line(line) => Some(line.clone()),
            _ => None,
        }),
    }
}

/// The ID that the entry of a saved item has.
pub fn id_of(d: &Deadline) -> String {
    format!("{:?}/{}/{}", d.source, d.source_id, d.course)
}

fn mark(of: &impl std::fmt::Debug) -> String {
    // FNV-1a. It has to be the same in every version of the app.
    let hash = format!("{of:?}").bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    });
    format!("{hash:016x}")
}

/// Which of your records goes with which item. Each goes with one at most, so
/// that two things you changed never become one without you knowing.
fn pair(saved: &[Merged], mine: &[Mine]) -> Vec<Option<usize>> {
    let mut pairs = vec![None; saved.len()];
    // One you deleted never takes the place of one you changed.
    let mut order: Vec<usize> = (0..mine.len()).collect();
    order.sort_by_key(|&r| (mine[r].gone, mine[r].ext.is_none(), mine[r].id));
    for r in order {
        let About::Item(ids) = &mine[r].about else {
            continue;
        };
        let free = |i: &usize| pairs[*i].is_none() && mine[r].knows(&saved[*i]);
        let main = (0..saved.len())
            .filter(free)
            .find(|&i| ids.first().is_some_and(|id| saved[i].sources.contains(id)));
        if let Some(i) = main.or_else(|| (0..saved.len()).find(free)) {
            pairs[i] = Some(r);
        }
    }
    pairs
}

/// Everything to show, also what you deleted.
pub fn view(saved: &[Merged], mine: &[Mine], lines: &Lines, term: Term) -> Vec<Entry> {
    let pairs = pair(saved, mine);
    let mut all: Vec<Entry> = vec![];
    for (m, r) in saved.iter().zip(&pairs) {
        let kept = r.map(|r| &mine[r]).filter(|r| !r.gone);
        // Something is gone only if you deleted all of it. If it has joined
        // something you kept, or never saw, it stays.
        let all_of_it = |r: &&Mine| matches!(&r.about, About::Item(ids) if m.sources.iter().all(|s| ids.contains(s)));
        let deleted = mine.iter().filter(|r| r.gone && r.knows(m)).find(all_of_it);
        let mut e = entry(Some(m), kept.or(deleted), term);
        e.gone = kept.is_none() && deleted.is_some();
        all.push(e);
    }

    let mut made: Vec<Piece> = vec![];
    for (n, r) in mine.iter().enumerate() {
        // It may have been published under the same name since. A line stays
        // answered then.
        let same = |e: &Entry| {
            let same_name = merge::key_of(&e.course, &e.title) == merge::key_of(&r.course, &r.facts.title);
            let same_day = e.when.as_ref().map(|w| w.day) == r.facts.at.map(|a| a.seen(r.facts.test).day());
            e.record.is_none()
                && !e.sources.is_empty()
                && e.course == r.course
                && same_day
                && (same_name || (e.test && alike(&e.title, &r.facts.title)))
        };
        let published = match r.about {
            About::Line(_) if r.ext.is_none() && r.ask.is_none() && !r.gone => all.iter().find(|e| same(e)),
            _ => None,
        };
        let published = published.map(|e| e.id.clone());
        let shown = match r.about {
            _ if published.is_some() => false,
            About::Item(_) => {
                !pairs.contains(&Some(n))
                    && (r.date.is_some() || r.ext.is_some())
                    && !saved.iter().any(|m| r.gone && r.knows(m))
            }
            _ => r.facts.at.is_some(),
        };
        if shown {
            all.push(Entry {
                gone: r.gone,
                ..entry(None, Some(r), term)
            });
        }
        let id = published.or_else(|| all.last().filter(|_| shown).map(|e| e.id.clone()));
        if let (About::Line(key), Some(id)) = (&r.about, id) {
            let (course, gone) = (&r.course, r.gone);
            made.push(Piece { course, key, id, gone });
        }
    }
    mark_old(&mut all, saved, term);
    noted::mark(&mut all);
    take_out(&mut all, &made);
    for (course, lines) in lines {
        let heard = hear(course, lines, &all, mine, term);
        let asked: Vec<Entry> = lines
            .iter()
            .zip(&heard)
            .filter_map(|(line, h)| ask(course, line, h, mine, term))
            .collect();
        for (line, h) in lines.iter().zip(heard) {
            for (id, told) in h.about {
                if let Some(e) = all.iter_mut().find(|e| e.id == id) {
                    tell(e, line, &h.key, told);
                }
            }
        }
        for e in asked {
            // An announcement may quote the outline.
            if !all.iter().any(|a| a.id == e.id) {
                all.push(e);
            }
        }
    }
    for e in &mut all {
        if !e.told.is_empty() {
            e.mark = mark(&(&e.mark, &e.told));
        }
        e.find_days();
    }
    all
}

/// What you have made of a line or of a row.
struct Piece<'a> {
    course: &'a str,
    key: &'a str,
    id: String,
    gone: bool,
}

/// One of several may have been moved by as many days.
const NEAR: i64 = 3;

/// Of the rows that give a day for each of several, leaves the days on which
/// none of them is on the calendar yet.
fn take_out(all: &mut [Entry], made: &[Piece]) {
    let left = |e: &Entry| -> Option<Need> {
        let mut need = e.need.clone().filter(|n| n.each && !e.gone)?;
        let row = e.row_key()?;
        // Each says which day it is for, wherever it is now.
        let for_day = |p: &Piece| p.key.strip_prefix(&row)?.trim_start().parse().ok();
        let yours = made.iter().filter(|p| p.course == e.course);
        let yours: Vec<(NaiveDate, &Piece)> = yours.filter_map(|p| Some((for_day(p)?, p))).collect();
        need.days.retain(|s| yours.iter().all(|(day, _)| *day != s.day));
        let kept = yours.iter().filter(|(_, p)| !p.gone);
        let mut ids: Vec<String> = kept.map(|(_, p)| p.id.clone()).collect();
        need.made = ids.len();
        for d in all.iter().filter(|d| d.course == e.course && !d.gone) {
            let one = (e.test && d.is_exam()) || noted::is_one_of(&d.title, &e.title);
            let Some(when) = d.by().filter(|_| one && !ids.contains(&d.id)) else {
                continue;
            };
            let far = |s: &Suggestion| (s.day - when.day).num_days().abs();
            let near = (0..need.days.len()).filter(|i| far(&need.days[*i]) <= NEAR);
            if let Some(i) = near.min_by_key(|i| far(&need.days[*i])) {
                need.days.remove(i);
                ids.push(d.id.clone());
            }
        }
        // "No date yet" means that there are no more of them, once you have some.
        let over = need.days.is_empty() || (need.later && need.made > 0);
        need.days.retain(|_| !over);
        need.noted = ids;
        need.noted.retain(|_| over);
        Some(need)
    };
    let found: Vec<Option<Need>> = all.iter().map(left).collect();
    for (e, need) in all.iter_mut().zip(found) {
        let Some(need) = need else { continue };
        // Each day is used once.
        e.mark = mark(&(&e.mark, &need.days));
        e.need = Some(need);
    }
}

/// Marks what is left on its site from another semester, unless it is one of a
/// few that were forgotten. `all` starts with what is `saved`, in its order.
fn mark_old(all: &mut [Entry], saved: &[Merged], term: Term) {
    const FEW: usize = 3;
    // More than these are the topics of its classes.
    const TYPED: usize = 5;
    let is_unsure = |e: &&mut Entry| e.need.as_ref().is_some_and(|n| n.line) && !e.gone;
    let mut unsure: BTreeMap<String, usize> = BTreeMap::new();
    for e in all.iter_mut().take(saved.len()).filter(is_unsure) {
        *unsure.entry(e.course.clone()).or_default() += 1;
    }
    for e in all.iter_mut().take(saved.len()).filter(is_unsure) {
        let many = unsure[&e.course] > TYPED;
        e.need.iter_mut().for_each(|n| n.old = many);
    }
    let is_old = |m: &&Merged| {
        let words = m.deadline.date_text.as_deref();
        m.deadline.due_at.is_none() && words.is_some_and(|w| split_old_date(w).is_some())
    };
    let has_closed = |m: &Merged| m.deadline.closes_at.is_some_and(|t| day_of(t) < term.first());
    for (e, m) in all.iter_mut().zip(saved).filter(|(_, m)| is_old(m)) {
        let course = || saved.iter().filter(|o| o.deadline.course == m.deadline.course);
        let is_new = |o: &Merged| {
            o.dates
                .iter()
                .any(|d| !matches!(d.source.site(), "Outline" | "Odyssey"))
        };
        let left = course()
            .filter(is_old)
            .filter(|o| !has_closed(o) && !o.deadline.submitted);
        if let Some(need) = &mut e.need {
            need.old = has_closed(m) || !course().any(is_new) || left.count() > FEW;
        }
    }
}

/// What a sentence comes to.
struct Heard {
    key: String,
    /// The IDs of what it is about, each with what is new about it.
    about: Vec<(String, Option<Told>)>,
    /// It has to be asked about by itself, with these days.
    asked: Option<Vec<Vec<Suggestion>>>,
    parts: Vec<Part>,
}

/// Finds what the sentences of a course are about.
fn hear(course: &str, lines: &[Line], all: &[Entry], mine: &[Mine], term: Term) -> Vec<Heard> {
    let here = |gone: bool| {
        // What is on the calendar under another name is not a second thing.
        let own = |e: &&Entry| e.need.as_ref().is_none_or(|n| n.noted.is_empty());
        let found = all.iter().filter(|e| e.course == course && e.gone == gone);
        found.filter(own).collect::<Vec<_>>()
    };
    let (kept, gone) = (here(false), here(true));
    let dated: Vec<&Entry> = kept.iter().filter(|e| e.when.is_some()).copied().collect();
    let answered = |key: &str| {
        let yours = mine.iter().filter(|r| r.course == course);
        yours.clone().any(|r| r.heard.iter().any(|h| h == key))
    };
    let has_record = |key: &str| {
        let about = About::Line(key.into());
        mine.iter().any(|r| r.course == course && r.about == about)
    };

    // The newest announcement that says of something what the calendar does.
    let mut agreed: BTreeMap<String, (NaiveDate, bool)> = BTreeMap::new();
    let mut found: Vec<Heard> = vec![];
    for line in lines {
        let key = line.key(term);
        let ids = |found: Vec<&Entry>| found.into_iter().map(|e| (e.id.clone(), None)).collect::<Vec<_>>();
        let agreed_before = |e: &Entry| e.ids().any(|id| line.known.contains(&id));
        if line.from == OUTLINE {
            let mut about = ids(noted::line(&line.text, &dated, term));
            if about.is_empty() {
                about = ids(dated.iter().filter(|e| agreed_before(e)).copied().collect());
            }
            let asked = about.is_empty().then(|| match suggest::dates(&line.text, term) {
                found if found.is_empty() => suggest::of_another_year(&line.text, term),
                found => found,
            });
            let parts = vec![];
            found.push(Heard {
                key,
                about,
                asked,
                parts,
            });
            continue;
        }
        let parts = line.parts(term);
        let changed = parts.iter().any(|p| p.change.is_some());
        let (mut about, mut rest): (Vec<(String, Option<Told>)>, Vec<&Part>) = (vec![], vec![]);
        for part in &parts {
            let told = |e: &Entry, offer: heard::Offer| {
                let part_key = match parts.len() {
                    1 => key.clone(),
                    _ => format!("{key}\n{}", part.names.join(", ")),
                };
                let old = agreed_before(e) || answered(&part_key) || e.gone;
                (!old).then(|| Told {
                    from: line.from.clone(),
                    says: line.text.clone(),
                    days: offer.days,
                    room: offer.room,
                    cancelled: offer.cancelled,
                    keys: vec![part_key],
                })
            };
            let one = |part: &Part| {
                let said = |e: &&Entry| heard::offer(part, e, term).is_none_or(|o| o.cancelled);
                let deleted = || heard::thing(part, &gone, line.posted).filter(said);
                heard::thing(part, &kept, line.posted).or_else(deleted)
            };
            if part.weekly && part.change.is_none() {
                let same = ids(noted::rows(&part.names, &kept));
                if same.is_empty() {
                    rest.push(part);
                }
                about.extend(same);
                continue;
            }
            if part.names.len() > 1 {
                // "Assignments 3 and 4 are due on Friday", which both are.
                let single = |name: &String| Part {
                    names: vec![name.clone()],
                    ..part.clone()
                };
                let each = part
                    .names
                    .iter()
                    .map(|n| one(&single(n)).filter(|e| heard::offer(&single(n), e, term).is_none()));
                match each.collect::<Option<Vec<_>>>() {
                    Some(all) => about.extend(ids(all)),
                    None => rest.push(part),
                }
                continue;
            }
            let Some(e) = one(part) else {
                rest.push(part);
                continue;
            };
            let offer = heard::offer(part, e, term);
            if let (None, false, Some(day)) = (&offer, part.days.is_empty(), line.posted) {
                let newest = agreed.entry(e.id.clone()).or_insert((day, changed));
                *newest = (newest.0.max(day), newest.1 || changed);
            }
            about.push((e.id.clone(), offer.and_then(|o| told(e, o))));
        }
        let mut asked = None;
        if has_record(&key) || parts.is_empty() || !rest.is_empty() {
            let mut same = vec![];
            if !changed && !has_record(&key) {
                same = ids(noted::line(&line.text, &dated, term));
            }
            if same.is_empty() {
                let days = |p: &&Part| p.days.iter().map(|g| g.days.clone()).collect::<Vec<_>>();
                asked = Some(match has_record(&key) {
                    _ if parts.is_empty() => suggest::dates(&line.text, term),
                    true => parts.iter().flat_map(|p| days(&p)).collect(),
                    false => rest.iter().flat_map(days).collect(),
                });
            }
            about.extend(same);
        }
        if has_record(&key) {
            // You have answered it, but its words stay where they belong.
            about.iter_mut().for_each(|(_, told)| *told = None);
            let made = all
                .iter()
                .filter(|e| e.course == course && e.made_from.as_ref() == Some(&key));
            about.extend(ids(made.collect()));
        }
        found.push(Heard {
            key,
            about,
            asked,
            parts,
        });
    }
    // What an older one says has been overtaken.
    for (line, h) in lines.iter().zip(&mut found) {
        for (id, told) in &mut h.about {
            let overtaken = agreed.get(id).is_some_and(|(day, changed)| match line.posted {
                Some(posted) => posted < *day,
                None => *changed,
            });
            if overtaken {
                *told = None;
            }
        }
    }
    found
}

/// Puts a sentence with what it is about.
fn tell(e: &mut Entry, line: &Line, key: &str, told: Option<Told>) {
    if !e.words.iter().any(|w| w.key == key) {
        e.words.push(Words {
            from: line.from.clone(),
            text: line.text.clone(),
            key: key.into(),
            posted: line.posted,
        });
    }
    let Some(told) = told.filter(|_| !e.gone) else {
        return;
    };
    if let Some(need) = &mut e.need {
        let offered = told.days.iter().map(|w| Suggestion {
            day: w.day,
            time: w.time.clone(),
            until: w.until.clone(),
        });
        need.days.extend(offered.collect::<Vec<_>>());
        // A day without its time adds nothing to that day with one.
        let order = |s: &Suggestion| (s.day, s.time.is_none(), s.time.clone());
        need.days.sort_by_key(order);
        need.days
            .dedup_by(|b, a| a.day == b.day && (b.time.is_none() || a.time == b.time));
        need.later = false;
    }
    let same = |t: &&mut Told| (&t.days, &t.room, t.cancelled) == (&told.days, &told.room, told.cancelled);
    match e.told.iter_mut().find(same) {
        Some(t) if !told.days.is_empty() || told.cancelled => t.keys.extend(told.keys),
        _ => e.told.push(told),
    }
}

/// The question that a sentence is if it goes with nothing, or `None` if you
/// have used all of it.
fn ask(course: &str, line: &Line, h: &Heard, mine: &[Mine], term: Term) -> Option<Entry> {
    let about = About::Line(h.key.clone());
    let records = || mine.iter().filter(|r| r.course == course && r.about == about);
    let used = records().filter(|r| !r.gone).filter_map(|r| r.facts.at);
    let used: Vec<NaiveDate> = used.map(|a| a.day()).collect();
    let state = records().find(|r| r.facts.at.is_none());
    let days = h.asked.clone().unwrap_or_default();
    let several = days.len() > 1;
    let later = state.is_some_and(|r| r.later.is_some());
    let mut need = need(Some(&line.text), days.concat(), &used, later, true);
    need.noted = match &h.asked {
        Some(_) => vec![],
        None => h.about.iter().map(|(id, _)| id.clone()).collect(),
    };
    // One date was enough, unless the line gives more.
    if !used.is_empty() && !(several && !need.days.is_empty()) {
        return None;
    }
    let id = format!("line/{course}/{}", h.key);
    let title = name_of(line, h).unwrap_or_default();
    let blank = Mine::new(
        0,
        course,
        about.clone(),
        Facts {
            test: is_test_name(&title),
            title,
            ..Facts::default()
        },
    );
    Some(Entry {
        mark: mark(&(&id, &used)),
        id,
        gone: state.is_some_and(|r| r.gone),
        need: Some(need),
        from: Some(line.from.clone()),
        added: false,
        record: state.map(|r| r.id),
        line: Some(h.key.clone()),
        ..entry(None, Some(&blank), term)
    })
}

/// A name to offer for what a sentence is about.
fn name_of(line: &Line, h: &Heard) -> Option<String> {
    let name = h.parts.iter().flat_map(|p| &p.names).next();
    let Some(name) = name.filter(|_| h.parts.len() == 1) else {
        return suggest::title(&line.text);
    };
    let mut letters = name.chars();
    let first = letters.next()?;
    Some(first.to_uppercase().chain(letters).collect())
}

/// Something you did.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// A name, a room or a seat. Empty to say that there is none.
    Write {
        what: Fact,
        value: String,
    },
    /// Answers a question about the date, or corrects it. Something extended
    /// gets the day as its new extension. `title` only for a line.
    Date {
        when: When,
        #[serde(default)]
        title: Option<String>,
        /// It also answers which of the published dates is right: this one.
        #[serde(default)]
        settle: bool,
    },
    /// Your instructor agreed to this day.
    Extend(NaiveDate),
    /// You asked for this day.
    Ask(NaiveDate),
    Approve,
    Refuse,
    EndExtension,
    /// Your date stays, although a site gives another.
    Keep,
    /// One of the dates that a site gives now.
    Use(When),
    /// The same for a room or seat.
    KeepWritten(Fact),
    UseWritten(Fact),
    /// You don't know the date yet, or take that back.
    Later(bool),
    Delete,
    PutBack,
    /// You have finished it, or not after all.
    Done(bool),
    /// What it counts and its mark, in percent. `None` for what the sites say.
    Worth(Option<f64>),
    Mark(Option<f64>),
    /// It is an exam, or not.
    Test(bool),
    /// Back to what the sites say. An extension stays.
    Restore,
    /// Asks for the date again.
    Unanswer,
}

/// Something you write yourself.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct New {
    pub course: String,
    pub title: String,
    pub when: When,
    #[serde(default)]
    pub test: bool,
    #[serde(default)]
    pub room: Option<String>,
    #[serde(default)]
    pub seat: Option<String>,
}

/// Why a change was not made. Nothing is saved then.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// Not a day of the semester, or not a time that makes sense there.
    BadDate,
    NoName,
    /// It is not as it was when you looked, so your answer may be to another
    /// question.
    Changed,
}

const LONGEST: usize = 200;

fn written(text: &str) -> Option<String> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!text.is_empty()).then(|| text.chars().take(LONGEST).collect())
}

pub fn add(new: &New, id: i64, term: Term) -> Result<Mine, Refused> {
    let title = written(&new.title).ok_or(Refused::NoName)?;
    let at = At::read(&new.when, term).ok_or(Refused::BadDate)?;
    if new.test && at.all_day {
        return Err(Refused::BadDate);
    }
    let place = |text: &Option<String>| text.as_deref().and_then(written).filter(|_| new.test);
    let facts = Facts {
        title,
        at: Some(at),
        room: place(&new.room),
        seat: place(&new.seat),
        test: new.test,
    };
    Ok(Mine::new(id, &new.course, About::Added, facts))
}

/// Makes one change. Gives the record as it should be saved, or `None` with
/// its ID if nothing is left of it.
#[allow(clippy::too_many_arguments)]
pub fn change(
    saved: &[Merged],
    mine: &[Mine],
    lines: &Lines,
    term: Term,
    next_id: i64,
    id: &str,
    seen_mark: &str,
    action: &Action,
) -> Result<(i64, Option<Mine>), Refused> {
    let all = view(saved, mine, lines, term);
    let e = all.iter().find(|e| e.id == id).ok_or(Refused::Changed)?;
    // Whatever is about a date is an answer to what you saw.
    let whenever = matches!(
        action,
        Action::Write { .. }
            | Action::Delete
            | Action::PutBack
            | Action::Done(_)
            | Action::Worth(_)
            | Action::Mark(_)
            | Action::Test(_)
            | Action::KeepWritten(_)
            | Action::UseWritten(_)
    );
    if !whenever && e.mark != seen_mark {
        return Err(Refused::Changed);
    }
    let m = saved
        .iter()
        .find(|m| !e.sources.is_empty() && m.sources == e.sources && m.deadline.course == e.course);
    let known = mine.iter().find(|r| Some(r.id) == e.record);
    let mut r = known.cloned().unwrap_or_else(|| {
        let about = match (&e.line, m) {
            (Some(line), _) => About::Line(line.clone()),
            (None, Some(m)) => About::Item(ids(m)),
            (None, None) => About::Added,
        };
        let free = |id: &i64| mine.iter().all(|r| r.id != *id);
        let id = about.number(&e.course).filter(free).unwrap_or(next_id);
        Mine::new(id, &e.course, about, m.map(facts).unwrap_or_default())
    });
    let item = r.is_item();
    if let Some(key) = &e.line {
        let line = lines
            .get(&e.course)
            .and_then(|l| l.iter().find(|l| l.key(term) == *key));
        return change_line(r, next_id, key, line, term, action);
    }

    let each = e.need.as_ref().filter(|n| n.each);
    if let (Action::Date { when, title, .. }, Some(row), Some(need)) = (action, e.row_key(), each) {
        // Another day right beside one of them is meant for that one.
        let far = |day: &NaiveDate| (*day - when.day).num_days().abs();
        let left = need.days.iter().map(|s| s.day);
        let day = left.filter(|d| far(d) <= NEAR).min_by_key(far).unwrap_or(when.day);
        let words = m.and_then(|m| m.deadline.date_text.as_deref()).unwrap_or_default();
        let days: BTreeSet<_> = offered(words, e.test, term).concat().iter().map(|s| s.day).collect();
        let nth = days.iter().position(|d| *d == day);
        let title = title.as_deref().and_then(written).filter(|t| *t != e.title);
        let title = title.unwrap_or_else(|| noted::one_of(&e.title, nth));
        let new = piece(next_id, &e.course, &format!("{row} {day}"), title, when, None, term)?;
        return Ok((next_id, Some(new)));
    }

    let d = dates(m, known);
    let said = m.map_or(vec![], |m| m.dates.clone());
    let in_term = |day: NaiveDate| Some(day).filter(|d| term.contains(*d)).ok_or(Refused::BadDate);
    // A question that is still open stays open.
    let seen = |before: Option<&Vec<SourceDate>>| match before {
        Some(b) if !d.clash.is_empty() => b.clone(),
        _ => said.clone(),
    };
    match action {
        Action::Write { what, value } => write(&mut r, m, *what, value)?,
        Action::Date { when, settle, title } => {
            let at = At::read(when, term).ok_or(Refused::BadDate)?.seen(e.test);
            r.later = None;
            if e.need.as_ref().is_some_and(|n| n.line) {
                r.sure = true;
                write(&mut r, m, Fact::Title, title.as_ref().unwrap_or(&e.title))?;
            }
            match (&r.ext, d.base) {
                // Back on the day it was due: no longer an extension.
                (Some(_), Some(base)) if at.show() == base.show() => r.ext = None,
                (Some(x), Some(base)) if at.day() > base.day() => {
                    r.ext = Some(Extension {
                        at,
                        from: x.from,
                        seen: seen(Some(&x.seen)),
                    });
                }
                (x, _) => {
                    let before = x
                        .as_ref()
                        .map(|x| &x.seen)
                        .or(r.date.as_ref().map(|d| &d.seen))
                        .cloned();
                    r.ext = None;
                    if !item {
                        r.facts.at = Some(at);
                    } else if d.sites.len() == 1 && d.published.is_some_and(|p| p.show() == at.show()) {
                        r.date = None;
                    } else {
                        r.date = Some(Dated {
                            at,
                            seen: seen(before.as_ref()),
                        });
                    }
                }
            }
            let now = dates(m, Some(&r));
            if now.clash.is_empty() {
                // Nothing is left to ask, so you have seen all that is said now.
                let seen = r
                    .ext
                    .as_mut()
                    .map(|x| &mut x.seen)
                    .or(r.date.as_mut().map(|d| &mut d.seen));
                seen.into_iter().for_each(|s| s.clone_from(&said));
            } else if *settle {
                keep(&mut r, m, &now, said);
            }
            let picked = |t: &Told| t.days.iter().any(|d| d.day == when.day && d.time == when.time);
            if let Some(room) = e.told.iter().find(|t| picked(t)).and_then(|t| t.room.as_ref()) {
                write(&mut r, m, Fact::Room, room)?;
            }
            hear_out(&mut r, e, |t| *settle || t.days.is_empty() || picked(t));
        }
        Action::Extend(day) | Action::Ask(day) => {
            let now = d.now.ok_or(Refused::Changed)?;
            if d.open || !d.clash.is_empty() {
                return Err(Refused::Changed);
            }
            if in_term(*day)? <= now.day() {
                return Err(Refused::BadDate);
            }
            let at = now.on(*day).ok_or(Refused::BadDate)?;
            if matches!(action, Action::Ask(_)) {
                r.ask = Some(at);
            } else {
                extend(&mut r, at, now, said);
                hear_out(&mut r, e, |t| t.days.is_empty());
            }
        }
        Action::Approve => {
            let (now, ask) = (d.now.ok_or(Refused::Changed)?, d.ask.ok_or(Refused::Changed)?);
            if !d.clash.is_empty() {
                return Err(Refused::Changed);
            }
            // The time may have been corrected since you asked.
            let at = now.on(ask.day()).ok_or(Refused::BadDate)?;
            extend(&mut r, at, now, said);
            hear_out(&mut r, e, |t| t.days.is_empty());
        }
        Action::Refuse => r.ask = None,
        Action::EndExtension => {
            r.ext = None;
            r.ask = None;
        }
        Action::Keep => {
            if d.clash.is_empty() && e.told.is_empty() {
                return Err(Refused::Changed);
            }
            if !d.clash.is_empty() {
                keep(&mut r, m, &d, said);
            }
            hear_out(&mut r, e, |_| true);
        }
        Action::Use(when) => {
            let when = When {
                until: None,
                ..when.clone()
            };
            let picked = d.clash.iter().chain(&d.sites).find(|s| shown(m, s) == when);
            let picked = picked.ok_or(Refused::Changed)?;
            let at = at_of(m, picked);
            r.ext = None;
            r.ask = None;
            r.date = (d.sites.len() > 1).then_some(Dated { at, seen: said });
            hear_out(&mut r, e, |_| true);
        }
        Action::KeepWritten(what) => {
            let published = m.map(|m| fact(&facts(m), *what)).ok_or(Refused::Changed)?;
            slot(&mut r, *what).as_mut().ok_or(Refused::Changed)?.seen = published;
        }
        Action::UseWritten(what) => *slot(&mut r, *what) = None,
        Action::Later(yes) => {
            if e.need.is_none() {
                return Err(Refused::Changed);
            }
            let text = m.and_then(|m| m.deadline.date_text.clone()).unwrap_or_default();
            r.later = yes.then_some(text);
            hear_out(&mut r, e, |_| *yes);
        }
        Action::Delete => {
            r.gone = true;
            // All of it, as it is now.
            if let (About::Item(known), Some(m)) = (&mut r.about, m) {
                *known = with(known, m);
                r.facts = facts(m);
            }
            hear_out(&mut r, e, |_| true);
            let words = e.words.iter().filter(|w| w.from != OUTLINE && !w.key.is_empty());
            let words = words.map(|w| w.key.clone());
            for key in words {
                if !r.heard.contains(&key) {
                    r.heard.push(key);
                }
            }
        }
        Action::PutBack => r.gone = false,
        Action::Done(yes) => {
            // Without a date it is a question first.
            if *yes && (e.test || e.by().is_none()) {
                return Err(Refused::Changed);
            }
            // Going back to what LEARN says leaves nothing of yours.
            r.done = (*yes != (e.submitted || r.is_marked())).then_some(*yes);
        }
        Action::Worth(n) | Action::Mark(n) => {
            // A mark may be over 100.
            let (slot, most) = match action {
                Action::Worth(_) => (&mut r.worth, 100.0),
                _ => (&mut r.mark, 200.0),
            };
            if n.is_some_and(|n| !(0.0..=most).contains(&n)) {
                return Err(Refused::Changed);
            }
            *slot = *n;
        }
        Action::Test(yes) => match m {
            Some(m) => r.test = (*yes != is_test(m)).then_some(*yes),
            None => (r.facts.test, r.test) = (*yes, None),
        },
        Action::Restore => {
            if !item {
                return Err(Refused::Changed);
            }
            (r.title, r.room, r.seat) = (None, None, None);
            // A question you answered stays answered.
            if !e.picked {
                r.date = None;
            }
            if let (Some(x), Some(from)) = (&mut r.ext, d.published) {
                x.from = from;
                if x.at.day() <= from.day() {
                    r.ext = None;
                }
            }
        }
        // The question comes back, so nothing is left of the answer.
        Action::Unanswer if matches!(r.about, About::Line(_)) => return Ok((r.id, None)),
        Action::Unanswer => {
            if !item {
                return Err(Refused::Changed);
            }
            (r.date, r.ext, r.ask) = (None, None, None);
            r.heard.clear();
        }
    }
    let r_id = r.id;
    Ok((r_id, (!r.is_void()).then_some(r)))
}

/// Notes what you have answered of what was announced.
fn hear_out(r: &mut Mine, e: &Entry, answered: impl Fn(&Told) -> bool) {
    let keys = e.told.iter().filter(|t| answered(t)).flat_map(|t| &t.keys);
    for key in keys {
        if !r.heard.contains(key) {
            r.heard.push(key.clone());
        }
    }
}

/// What you have stays, although a site now gives another date.
fn keep(r: &mut Mine, m: Option<&Merged>, d: &Dates, said: Vec<SourceDate>) {
    // Your own date below an extension is still to be asked about.
    if let Some(x) = &mut r.ext {
        x.at = d.now.unwrap_or(x.at);
        x.from = at_of(m, &d.clash[0]);
        x.seen = said.clone();
        // It has moved past your extension, which is then only a date of yours.
        if x.at.day() <= x.from.day() {
            r.date = Some(Dated { at: x.at, seen: said });
            r.ext = None;
        }
    } else if let Some(date) = &mut r.date {
        *date = Dated {
            at: d.now.unwrap_or(date.at),
            seen: said,
        };
    }
}

fn extend(r: &mut Mine, at: At, now: At, seen: Vec<SourceDate>) {
    let from = r.ext.as_ref().map_or(now, |x| x.from);
    r.ext = Some(Extension { at, from, seen });
    r.ask = None;
}

/// One thing that a line or a row gives a day for.
fn piece(
    id: i64,
    course: &str,
    key: &str,
    title: String,
    when: &When,
    room: Option<String>,
    term: Term,
) -> Result<Mine, Refused> {
    let facts = Facts {
        at: Some(At::read(when, term).ok_or(Refused::BadDate)?),
        room,
        seat: None,
        test: is_test_name(&title),
        title,
    };
    Ok(Mine::new(id, course, About::Line(key.into()), facts))
}

fn change_line(
    mut r: Mine,
    next_id: i64,
    key: &str,
    line: Option<&Line>,
    term: Term,
    action: &Action,
) -> Result<(i64, Option<Mine>), Refused> {
    match action {
        Action::Date { when, title, .. } => {
            // A line may give several dates, and each is a thing of its own.
            let title = title.as_deref().and_then(written).ok_or(Refused::NoName)?;
            let test = is_test_name(&title);
            let on_it = |p: &&Part| p.days.iter().flat_map(|g| &g.days).any(|s| s.day == when.day);
            let parts = line.filter(|l| test && l.from != OUTLINE).map(|l| l.parts(term));
            let room = parts.and_then(|p| p.iter().find(on_it)?.room.clone());
            let new = piece(next_id, &r.course, key, title, when, room, term)?;
            return Ok((next_id, Some(new)));
        }
        Action::Later(yes) => r.later = yes.then(|| key.into()),
        Action::Delete => r.gone = true,
        Action::PutBack => r.gone = false,
        _ => return Err(Refused::Changed),
    }
    let id = r.id;
    Ok((id, (r.gone || r.later.is_some()).then_some(r)))
}

fn slot(r: &mut Mine, what: Fact) -> &mut Option<Edit> {
    match what {
        Fact::Title => &mut r.title,
        Fact::Room => &mut r.room,
        Fact::Seat => &mut r.seat,
    }
}

fn fact(facts: &Facts, what: Fact) -> Option<String> {
    match what {
        Fact::Title => Some(facts.title.clone()),
        Fact::Room => facts.room.clone(),
        Fact::Seat => facts.seat.clone(),
    }
}

fn write(r: &mut Mine, m: Option<&Merged>, what: Fact, text: &str) -> Result<(), Refused> {
    let value = written(text);
    if what == Fact::Title && value.is_none() {
        return Err(Refused::NoName);
    }
    if !r.is_item() {
        match what {
            Fact::Title => r.facts.title = value.unwrap_or_default(),
            Fact::Room => r.facts.room = value,
            Fact::Seat => r.facts.seat = value,
        }
        return Ok(());
    }
    let seen = fact(&m.map_or_else(|| r.facts.clone(), facts), what);
    *slot(r, what) = (value != seen).then_some(Edit { value, seen });
    Ok(())
}

/// The IDs of an item, the main one first.
fn ids(m: &Merged) -> Vec<(Source, String)> {
    with(&[(m.deadline.source, m.deadline.source_id.clone())], m)
}

fn with(known: &[(Source, String)], m: &Merged) -> Vec<(Source, String)> {
    let new = m.sources.iter().filter(|s| !known.contains(s));
    known.iter().chain(new).cloned().collect()
}

/// After a check: lets your records follow their items. `before` is what was
/// saved before it.
pub fn follow(before: &[Merged], saved: &[Merged], mine: &mut [Mine]) {
    let published = |r: &mut Mine, about: Vec<(Source, String)>, m: &Merged| {
        let mut now = facts(m);
        if r.gone {
            // One that had no date when you deleted it comes back with one.
            r.gone = r.facts.at.is_some() || now.at.is_none();
            now.at = now.at.or(r.facts.at);
        }
        (r.about, r.facts) = (About::Item(about), now);
    };
    let pairs = pair(saved, mine);
    let mut taken: Vec<bool> = pairs.iter().map(Option::is_some).collect();
    for (m, r) in saved.iter().zip(&pairs) {
        let Some(r) = r.map(|r| &mut mine[r]) else {
            continue;
        };
        let About::Item(known) = &r.about else {
            continue;
        };
        let new = m.sources.iter().filter(|s| !known.contains(s));
        let were_in = |s: &(Source, String)| before.iter().filter(|b| b.sources.contains(s)).collect::<Vec<_>>();
        let before: Vec<&Merged> = new.flat_map(were_in).collect();
        let knows = |s: &(Source, String)| known.contains(s);
        // A second one that you never deleted is not deleted with the first.
        if r.gone && before.iter().any(|b| !b.sources.iter().all(knows)) {
            continue;
        }
        // Nor is one that was still to do finished with it, unless they were one
        // already when another device ticked it.
        if r.done == Some(true) && before.iter().any(|b| !b.sources.iter().any(knows)) {
            r.done = None;
        }
        let about = with(known, m);
        published(r, about, m);
    }
    for r in mine.iter_mut() {
        let key = |title: &str| merge::key_of(&r.course, title);
        let (names, added) = match &r.about {
            // The site gave it another ID, as when an outline is rewritten.
            About::Item(known) if !saved.iter().any(|m| m.sources.iter().any(|s| known.contains(s))) => {
                (key(&r.facts.title), false)
            }
            About::Added if !r.gone => (key(&r.facts.title), true),
            _ => continue,
        };
        let same_name = |m: &Merged| merge::key(&m.deadline) == names;
        let mut named = saved.iter().enumerate().filter(|(_, m)| {
            same_name(m)
                || (added
                    && m.deadline.sitting.is_some()
                    && m.deadline.course == r.course
                    && alike(&m.deadline.title, &r.facts.title))
        });
        let (Some((i, m)), None) = (named.next(), named.next()) else {
            continue;
        };
        if taken[i] || (!added && before.iter().any(|b| b.sources.iter().any(|s| m.sources.contains(s)))) {
            continue;
        }
        if added {
            // What you wrote yourself has been published, for the same day. On
            // another day it may be something else, so both stay.
            let Some(at) = r.facts.at.map(|a| a.seen(r.facts.test)) else {
                continue;
            };
            if !m.dates.iter().any(|d| at_of(Some(m), d).day() == at.day()) {
                continue;
            }
            let theirs = facts(m);
            let edit = |yours: &Option<String>, theirs: &Option<String>| {
                (yours.is_some() && !same_words(yours, theirs)).then(|| Edit {
                    value: yours.clone(),
                    seen: None,
                })
            };
            r.room = edit(&r.facts.room, &theirs.room);
            r.seat = edit(&r.facts.seat, &theirs.seat);
            let exact = m.dates.len() == 1
                && (at.all_day || dates(Some(m), None).published.is_some_and(|p| p.due_at == at.due_at));
            r.date = (!exact).then(|| Dated { at, seen: vec![] });
            if let Some(x) = &mut r.ext {
                x.seen = m.dates.iter().filter(|d| at.agrees(d)).cloned().collect();
            }
            r.about = About::Item(ids(m));
            r.test = (r.facts.test != theirs.test).then_some(r.facts.test);
            r.facts = theirs;
        } else {
            published(r, ids(m), m);
        }
        taken[i] = true;
    }
}

/// What a check changed, in the terms of what you see.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct News {
    pub id: String,
    pub kind: Kind,
    /// The date it had, if it moved.
    pub was: Option<When>,
    /// What has changed, if it is no date, room or seat.
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    New,
    /// The date is another one, or it has one now.
    Moved,
    /// It has no date.
    Needs,
    /// The sites have begun to disagree.
    Two,
    /// A site gives another date than yours.
    Clash,
    /// The same for a room or seat.
    Differs,
    /// A room or seat was given out or changed.
    Place,
    /// There is a mark for it.
    Graded,
}

pub fn news(before: &[Entry], after: &[Entry]) -> Vec<News> {
    let found = after.iter().filter(|e| !e.gone).filter_map(|e| {
        let same = |b: &&Entry| {
            b.course == e.course
                && (b.id == e.id
                    || (e.record.is_some() && b.record == e.record)
                    || b.sources.iter().any(|s| e.sources.contains(s)))
        };
        // What was announced since, unless it is told as something else.
        let announced = |was: &[Told]| {
            let new = |t: &&Told| {
                !was.iter()
                    .any(|w| w.days == t.days && w.room == t.room && w.cancelled == t.cancelled)
            };
            let t = e.told.iter().filter(|_| !e.done).find(new)?;
            let (kind, detail) = match () {
                _ if t.cancelled => (Kind::Place, Some("Cancelled?")),
                _ if t.days.is_empty() => (Kind::Place, Some("Changed")),
                _ if e.when.is_none() => (Kind::Needs, None),
                _ => (Kind::Two, None),
            };
            Some(News {
                id: e.id.clone(),
                kind,
                was: None,
                detail: detail.map(Into::into),
            })
        };
        // Its main site may have changed, or it was two things before. What was
        // deleted until now is new.
        let mut known = before.iter().filter(|b| !b.gone).filter(same);
        let was = known.clone().find(|b| b.id == e.id).or_else(|| known.next());
        let news = |kind| {
            Some(News {
                id: e.id.clone(),
                kind,
                was: None,
                detail: None,
            })
        };
        let old = |e: &Entry| e.need.as_ref().is_some_and(|n| n.old);
        let waiting = |e: &Entry| {
            let need = e.need.as_ref().filter(|n| !n.later && !n.old && n.noted.is_empty());
            !e.done && need.is_some()
        };
        // It is on the calendar as something else, which is told on its own.
        if e.need.as_ref().is_some_and(|n| !n.noted.is_empty()) {
            return None;
        }
        let Some(was) = was else {
            return news(if old(e) {
                return None;
            } else if waiting(e) {
                Kind::Needs
            } else if e.open {
                Kind::Two
            } else {
                Kind::New
            });
        };
        let announced = announced(&was.told);
        if !e.clash.is_empty() && e.clash != was.clash {
            return news(Kind::Clash);
        }
        if e.open && was.two != e.two {
            return news(Kind::Two);
        }
        // A date of another semester that was taken for one of this.
        let same = |w: &When| {
            let says = e.need.as_ref().and_then(|n| n.says.as_deref()).unwrap_or_default();
            says.ends_with(&old_date("", w.day))
        };
        let lost = old(e) && !e.done && was.when.is_some();
        if (lost || waiting(e) && !waiting(was) && !old(was)) && !was.when.as_ref().is_some_and(same) {
            return news(Kind::Needs);
        }
        if e.when != was.when && e.when.is_some() {
            return Some(News {
                id: e.id.clone(),
                kind: Kind::Moved,
                was: was.when.clone(),
                detail: None,
            });
        }
        if announced.is_some() {
            return announced;
        }
        if !e.differs.is_empty() && e.differs != was.differs {
            let theirs = e.was.iter().flat_map(|w| {
                let seat = w.seat.as_ref().map(|s| format!("seat {s}"));
                w.room.clone().into_iter().chain(seat)
            });
            let theirs = theirs.collect::<Vec<_>>().join(", ");
            return Some(News {
                id: e.id.clone(),
                kind: Kind::Differs,
                was: None,
                detail: Some(format!("{} {theirs}", e.differs[0].from)),
            });
        }
        let closes = e.closes.as_ref().filter(|_| e.when.is_none() || e.closes_early());
        if let Some(closes) = closes.filter(|c| !e.done && Some(*c) != was.closes.as_ref()) {
            return Some(News {
                id: e.id.clone(),
                kind: Kind::Place,
                was: None,
                detail: Some(format!("Closes {}", closes.text())),
            });
        }
        let place = |e: &Entry| (e.room.clone(), e.seat.clone(), e.directions.clone());
        (place(e) != place(was) && place(e) != Default::default()).then(|| News {
            id: e.id.clone(),
            kind: Kind::Place,
            was: None,
            detail: None,
        })
    });
    found.collect()
}

#[cfg(test)]
mod tests;
