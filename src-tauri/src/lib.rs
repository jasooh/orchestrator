mod access;
mod background;
mod check;
mod courses;
mod crowdmark;
mod found;
#[cfg(desktop)]
mod key;
#[cfg(desktop)]
mod laptop;
mod learn;
mod lock;
mod money;
mod notify;
mod odyssey;
mod outline_site;
mod pdf;
#[cfg(target_os = "android")]
mod phone;
#[cfg(debug_assertions)]
mod probe;
mod rescue;
mod session;
mod sign_in;
mod sync;
#[cfg(test)]
mod test_server;

pub(crate) use planner_core::{dated, exam, grades, lessons, merge, outline, own, store, term, typed, types};

use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::OnceLock;

use chrono::{DateTime, NaiveDate, NaiveTime, TimeDelta, Utc};
use chrono_tz::America::Toronto;
use planner_core::alerts::Prefs;
use planner_core::budget::{Books, View};
use planner_core::day::{self, Item};
use planner_core::events::{self, Event};
use planner_core::lines::{self, Again};
use planner_core::money::{self as core, Act, Decided, Quick};
use planner_core::store::Key;
use planner_core::updates::{self, Happened, Update};
use rusqlite::Connection;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State, Url};
#[cfg(desktop)]
use tauri_plugin_autostart::ManagerExt;
use tokio::sync::{Mutex, MutexGuard, Notify};

use access::Access;
use check::{Check, CourseReport, OutlineState, Part, Sites, Trouble};
use courses::{Choices, Course, CourseList, Semesters};
use found::{Grades, SourceState};
use grades::{Grade, Standing};
use learn::Learn;
use lessons::{Choice, Lesson, Meeting, Sections};
use lock::{Lock, LockState};
use merge::Merged;
use money::{Changed, Found, Shown};
use own::{Action, Entry, Line, Lines, Mine, New, News, Refused, When};
use session::{Problem, User};
use sign_in::Site;
use term::Term;
use types::OTHER;

/// Why a command did not work, for the main window to put into words.
#[derive(Debug, Serialize)]
#[serde(tag = "reason", content = "detail")]
pub enum Failure {
    Problem(Problem),
    /// No semester has been chosen yet.
    NoSemester,
    /// Something else is still running.
    Busy,
    /// You wanted something else meanwhile.
    Stopped,
    /// The saved deadlines belong to someone else. Holds the new name.
    DifferentStudent(String),
    /// Not a day of the semester, or not a time that makes sense there.
    BadDate,
    NoName,
    /// What you answered has changed since. Nothing was saved.
    Changed,
    /// The Money screen is locked.
    Locked,
    WrongPin,
    /// Not 4 to 12 digits.
    BadPin,
    /// Too many wrong ones. Seconds until the next try.
    Wait(i64),
    /// A bank file that wasn't read.
    File(planner_core::statement::Refused),
    Sync(sync::Trouble),
    /// The saved file or its key is damaged or gone.
    Unreadable,
    /// A fault in the app or on this computer.
    Internal(String),
}

impl From<Refused> for Failure {
    fn from(why: Refused) -> Self {
        match why {
            Refused::BadDate => Failure::BadDate,
            Refused::NoName => Failure::NoName,
            Refused::Changed => Failure::Changed,
        }
    }
}

impl From<Problem> for Failure {
    fn from(p: Problem) -> Self {
        Failure::Problem(p)
    }
}

impl From<anyhow::Error> for Failure {
    fn from(e: anyhow::Error) -> Self {
        Failure::Internal(format!("{e:#}"))
    }
}

impl From<rusqlite::Error> for Failure {
    fn from(e: rusqlite::Error) -> Self {
        use rusqlite::ErrorCode::{DatabaseCorrupt, NotADatabase};
        match e.sqlite_error_code() {
            Some(DatabaseCorrupt | NotADatabase) => Failure::Unreadable,
            _ => Failure::Internal(format!("saved deadlines: {e}")),
        }
    }
}

/// Held while signing in or checking, so two never overlap.
#[derive(Default)]
struct Running {
    lock: Mutex<()>,
    /// Rung to end a check.
    stop: Notify,
}

impl Running {
    fn start(&self) -> Result<MutexGuard<'_, ()>, Failure> {
        self.lock.try_lock().map_err(|_| Failure::Busy)
    }

    /// For what you asked for yourself. A check that is running ends first, with
    /// nothing saved.
    async fn instead(&self) -> MutexGuard<'_, ()> {
        self.stop.notify_waiters();
        self.lock.lock().await
    }

    /// A check, for as long as you want nothing else.
    async fn check<T>(&self, work: impl Future<Output = Result<T, Failure>>) -> Result<T, Failure> {
        tokio::select! {
            done = work => done,
            () = self.stop.notified() => Err(Failure::Stopped),
        }
    }
}

/// The first and last day that anything can be dated.
#[derive(Debug, PartialEq, Serialize)]
struct Span {
    first: NaiveDate,
    last: NaiveDate,
}

#[derive(Debug, PartialEq, Serialize)]
struct Saved {
    semester: Option<Term>,
    span: Option<Span>,
    /// Codes of the courses that are shown.
    courses: Vec<String>,
    entries: Vec<Entry>,
    lessons: Vec<Lesson>,
    /// Courses with more than one section.
    sections: Vec<Choice>,
    /// What has no class times yet, such as "CS 136" or "CS 136 LEC/TUT".
    untimed: Vec<String>,
    last_checked: Option<String>,
    /// Whether to include Crowdmark. `None` until the student has chosen.
    crowdmark: Option<bool>,
    /// You said that this semester has none.
    no_courses: bool,
    /// A later one that a site has courses of.
    newer: Option<Term>,
    /// Codes of ticked courses that have not been read, or not completely.
    unread: Vec<String>,
    /// How the last check of each course went.
    reports: Vec<CourseReport>,
    outlines: Vec<Outlined>,
    /// Problems of the last check that are not about one course.
    problems: Vec<Trouble>,
    sources: Vec<SourceState>,
    /// The newest first.
    updates: Vec<Update>,
    grades: Vec<Grade>,
    /// By course. Only those with marks that count.
    standings: BTreeMap<String, Aim>,
    /// Course and title of each PDF that has no text to read.
    unreadable: Vec<(String, String)>,
    /// What was typed on the calendar, of any semester.
    events: Vec<Event>,
    /// Those you deleted.
    gone_events: Vec<events::Gone>,
    /// What to watch out for.
    watch: Vec<lines::Line>,
    /// Birthdays and other dates, as they were typed.
    dates: Vec<lines::Line>,
}

/// A course whose outline gives nothing, or that has several.
#[derive(Debug, PartialEq, Serialize)]
struct Outlined {
    course: String,
    state: HowRead,
    /// Those of its sections, if they have different ones.
    choices: Vec<outline_site::Choice>,
    chosen: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum HowRead {
    Missing,
    /// Which one is yours isn't known.
    Several,
    /// The one that you chose, not yet.
    Unread,
    /// No dates or marks in it.
    Empty,
    Chosen,
}

fn outlined(reports: &[CourseReport], chosen: &BTreeMap<String, String>) -> Vec<Outlined> {
    let one = |r: &CourseReport| {
        let chosen = chosen.get(&r.course);
        let chosen = chosen.filter(|id| r.outlines.iter().any(|o| o.id == **id)).cloned();
        let several = !r.outlines.is_empty();
        let state = match r.outline {
            // Such as a club, which has none.
            OutlineState::Missing if types::course_codes(&r.course).is_empty() => return None,
            OutlineState::Missing => HowRead::Missing,
            _ if several && chosen.is_none() => HowRead::Several,
            _ if several && chosen != r.yours => HowRead::Unread,
            OutlineState::NoDates => HowRead::Empty,
            _ if several => HowRead::Chosen,
            _ => return None,
        };
        Some(Outlined {
            course: r.course.clone(),
            state,
            choices: r.outlines.clone(),
            chosen,
        })
    };
    reports.iter().filter_map(one).collect()
}

/// A typed date, and when it is next.
#[derive(Debug, PartialEq, Serialize)]
struct Date {
    id: i64,
    text: String,
    title: String,
    /// `None` if none was found in it, or if it is over.
    next: Option<NaiveDate>,
    over: bool,
    again: Again,
    remind: bool,
}

fn dates_from(db: &Connection, today: NaiveDate) -> Result<Vec<Date>, Failure> {
    let show = |l: lines::Line| {
        let read = l.read();
        let next = l.next(today);
        Date {
            id: l.id,
            title: read.title,
            next,
            over: next.is_none() && read.first.is_some(),
            again: read.again,
            remind: l.reminds(),
            text: l.text,
        }
    };
    Ok(lines::all(db, lines::Kind::Date)?.into_iter().map(show).collect())
}

/// Where a course stands, and what it takes to end at `target`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
struct Aim {
    now: Standing,
    target: f64,
    /// `None` if nothing is left.
    needed: Option<f64>,
}

/// One day of the calendar, in order of time.
#[derive(Debug, PartialEq, Serialize)]
struct Day {
    day: NaiveDate,
    items: Vec<Item>,
}

#[derive(Serialize)]
struct Checked {
    name: String,
    news: Vec<News>,
    /// Nothing was saved before, so everything is new.
    first: bool,
    saved: Saved,
    /// Only what this check found.
    #[serde(skip)]
    updates_now: Vec<Happened>,
}

/// What changed, and how to take it back.
#[derive(Debug, PartialEq, Serialize)]
struct Done {
    saved: Saved,
    /// The entry as it is now, if it is still there.
    id: Option<String>,
    undo: Undo,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Undo {
    id: i64,
    rev: i64,
}

/// What became of a line that was typed into the calendar.
#[derive(Debug, Serialize)]
struct Wrote {
    saved: Saved,
    title: String,
    /// `None` if it is gone.
    when: Option<When>,
    /// Such as "weekly until Apr 2".
    often: Option<String>,
    undo: Before,
}

/// How things were before that.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
struct Before {
    events: Vec<events::Was>,
    items: Vec<Undo>,
}

const USER: &str = "user";
const LAST_CHECKED: &str = "last_checked";
const CROWDMARK: &str = "crowdmark";
const CHOICES: &str = "course_choices";
const SEMESTER: &str = "semester";
const HIDDEN: &str = "hidden";
const LINES: &str = "unclear_lines";
const COURSES: &str = "courses";
const MEETINGS: &str = "meetings";
const SECTIONS: &str = "sections";
/// The outline that you chose, by course.
const OUTLINES: &str = "outlines";
const REPORTS: &str = "reports";
const PROBLEMS: &str = "problems";
const SOURCES: &str = "sources";
/// Which sites you use: `true` once one was read, `false` if you said that you
/// don't.
const SITES: &str = "sites";
const GRADES: &str = "grades";
const TARGETS: &str = "targets";
const POSTS: &str = "announcements";
const FILES: &str = "files";
/// What each sentence was right about once, by course.
const AGREED: &str = "agreed";
const UNLISTED: &str = "unlisted";
/// Where every course aims until told otherwise, in percent.
const TARGET: f64 = 80.0;
/// IDs of the courses that are saved completely.
const READ: &str = "read";

fn folder(app: &AppHandle) -> Result<PathBuf, Failure> {
    // Asked once, since Android has to be asked each time and it never changes.
    static KNOWN: OnceLock<PathBuf> = OnceLock::new();
    if let Some(folder) = KNOWN.get() {
        return Ok(folder.clone());
    }
    let folder = app.path().app_data_dir().map_err(anyhow::Error::from)?;
    std::fs::create_dir_all(&folder).map_err(anyhow::Error::from)?;
    Ok(KNOWN.get_or_init(|| folder).clone())
}

fn database(app: &AppHandle) -> Result<Connection, Failure> {
    desk(&folder(app)?, &*app.try_state::<Key>().ok_or(Failure::Unreadable)?)
}

fn desk(folder: &Path, key: &Key) -> Result<Connection, Failure> {
    file(&folder.join(DATABASE), key)
}

fn file(path: &Path, key: &Key) -> Result<Connection, Failure> {
    Ok(store::open(path, key)?)
}

const DATABASE: &str = "planner.db";

/// The key of a setting that each semester has its own of.
fn of(term: Term, key: &str) -> String {
    format!("{key} {}", term.code())
}

fn semester(db: &Connection) -> Result<Option<Term>, Failure> {
    Ok(store::setting(db, SEMESTER)?.and_then(|code| Term::from_code(&code)))
}

/// What is saved of one semester.
struct Shelf {
    term: Term,
    items: Vec<Merged>,
    mine: Vec<Mine>,
    lines: Lines,
    unlisted: Vec<String>,
}

/// The IDs of what each sentence agreed with, by course.
type AgreedWith = BTreeMap<String, BTreeMap<String, Vec<String>>>;

impl Shelf {
    fn read(db: &Connection, term: Term) -> Result<Shelf, Failure> {
        let code = term.code();
        let mut lines: Lines = json_setting(db, &of(term, LINES))?;
        let posts: Lines = json_setting(db, &of(term, POSTS))?;
        for (course, more) in posts {
            lines.entry(course).or_default().extend(more);
        }
        let files: Files = json_setting(db, &of(term, FILES))?;
        for (course, files) in files {
            let more = files
                .iter()
                .flat_map(|f| f.lines.iter().map(|l| Line::new(l, &f.title)));
            lines.entry(course).or_default().extend(more);
        }
        let mut agreed: AgreedWith = json_setting(db, &of(term, AGREED))?;
        for (course, lines) in &mut lines {
            let before = agreed.remove(course).unwrap_or_default();
            for line in lines.iter_mut().filter(|_| !before.is_empty()) {
                line.known = before.get(&line.key(term)).cloned().unwrap_or_default();
            }
        }
        Ok(Shelf {
            term,
            items: store::load(db, &code)?,
            mine: store::mine(db, &code)?,
            lines,
            unlisted: json_setting(db, &of(term, UNLISTED))?,
        })
    }

    fn entries(&self) -> Vec<Entry> {
        let mut all = own::view(&self.items, &self.mine, &self.lines, self.term);
        for e in &mut all {
            e.unlisted = self.unlisted.contains(&e.id);
        }
        all
    }
}

type Files = BTreeMap<String, Vec<check::PdfRead>>;

fn read_saved(db: &Connection) -> Result<Saved, Failure> {
    let semester = semester(db)?;
    let mut saved = Saved {
        semester,
        span: semester.map(|t| Span {
            first: t.first(),
            last: t.last(),
        }),
        courses: vec![],
        entries: vec![],
        lessons: vec![],
        sections: vec![],
        untimed: vec![],
        last_checked: None,
        crowdmark: store::setting(db, CROWDMARK)?.map(|v| v == "yes"),
        no_courses: false,
        newer: None,
        unread: vec![],
        reports: vec![],
        outlines: vec![],
        problems: vec![],
        sources: vec![],
        updates: vec![],
        grades: vec![],
        standings: BTreeMap::new(),
        unreadable: vec![],
        events: events::all(db)?,
        gone_events: events::deleted(db)?,
        watch: lines::all(db, lines::Kind::Watch)?,
        dates: lines::all(db, lines::Kind::Date)?,
    };
    let Some(term) = semester else {
        return Ok(saved);
    };
    let hidden: Vec<String> = json_setting(db, &of(term, HIDDEN))?;
    let shown = |course: &String| !hidden.contains(course);
    saved.entries = Shelf::read(db, term)?.entries();
    saved.entries.retain(|e| shown(&e.course));
    let mut meetings: BTreeMap<String, Vec<Meeting>> = json_setting(db, &of(term, MEETINGS))?;
    meetings.retain(|course, _| shown(course));
    (saved.lessons, saved.sections) = lessons::yours(&meetings, &json_setting(db, &of(term, SECTIONS))?);
    saved.reports = json_setting(db, &of(term, REPORTS))?;
    saved.reports.retain(|r| shown(&r.course));
    saved.outlines = outlined(&saved.reports, &json_setting(db, &of(term, OUTLINES))?);
    saved.problems = json_setting(db, &of(term, PROBLEMS))?;
    saved.last_checked = store::setting(db, &of(term, LAST_CHECKED))?;
    saved.unread = unread(db, term)?;
    saved.sources = json_setting(db, &of(term, SOURCES))?;
    let (list, choices): (Option<CourseList>, Choices) = (json_setting(db, COURSES)?, json_setting(db, CHOICES)?);
    let newest = list.and_then(|l| courses::known(&l.courses, l.listed_at));
    saved.newer = newest.filter(|t| *t > term);
    if courses::is_none(term, &choices) {
        saved.no_courses = true;
        (saved.sources, saved.problems) = (vec![], vec![]);
    }
    saved.updates = updates::list(db, &term.code())?;
    saved.updates.retain(|u| shown(&u.what.course));
    let files: Files = json_setting(db, &of(term, FILES))?;
    for (course, files) in files.into_iter().filter(|(c, _)| shown(c)) {
        let bad = files.into_iter().filter(|f| f.unreadable);
        saved.unreadable.extend(bad.map(|f| (course.clone(), f.title)));
    }
    let targets: BTreeMap<String, f64> = json_setting(db, &of(term, TARGETS))?;
    let mut marks: Grades = json_setting(db, &of(term, GRADES))?;
    // A course may have none but yours.
    for e in saved.entries.iter().filter(|e| !e.gone && e.score.is_some()) {
        marks.entry(e.course.clone()).or_default();
    }
    for (course, mut marks) in marks.into_iter().filter(|(c, _)| shown(c)) {
        found::with_yours(&course, &mut marks, &mut saved.entries);
        if let Some(now) = grades::standing(&marks) {
            let target = targets.get(&course).copied().unwrap_or(TARGET);
            let needed = grades::needed(&now, target);
            saved.standings.insert(course, Aim { now, target, needed });
        }
        saved.grades.append(&mut marks);
    }

    let listed: Vec<String> = ticked(db, term)?.into_iter().map(|c| c.code).collect();
    // Classes that you typed yourself, as something for every week.
    let weekly = saved
        .events
        .iter()
        .filter(|e| typed::read(&e.text, e.day).again.is_some());
    let typed: Vec<String> = weekly
        .flat_map(|e| types::course_codes(&e.text.to_uppercase()))
        .collect();
    let mut open = listed.clone();
    open.retain(|c| shown(c) && !typed.contains(c));
    saved.untimed = lessons::untimed(&open, &meetings, &saved.sections);

    let dated = saved
        .entries
        .iter()
        .filter(|e| !e.gone && e.course != OTHER)
        .map(|e| e.course.clone());
    let all: BTreeSet<String> = listed
        .into_iter()
        .chain(dated)
        .chain(saved.lessons.iter().map(|l| l.course.clone()))
        .filter(shown)
        .collect();
    saved.courses = all.into_iter().collect();
    Ok(saved)
}

/// The courses of a semester that you ticked.
fn ticked(db: &Connection, term: Term) -> Result<Vec<Course>, Failure> {
    let (list, choices): (Option<CourseList>, Choices) = (json_setting(db, COURSES)?, json_setting(db, CHOICES)?);
    if courses::is_none(term, &choices) {
        return Ok(vec![]);
    }
    let courses = list.map(|l| l.courses).unwrap_or_default();
    Ok(courses
        .into_iter()
        .filter(|c| c.term.is_none_or(|t| t == term) && c.picked(&choices))
        .collect())
}

fn json_setting<T: DeserializeOwned + Default>(db: &Connection, key: &str) -> Result<T, Failure> {
    let text = store::setting(db, key)?;
    Ok(text.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default())
}

fn set_json(db: &Connection, key: &str, value: &impl Serialize) -> Result<(), Failure> {
    let text = serde_json::to_string(value).map_err(anyhow::Error::from)?;
    Ok(store::set_setting(db, key, &text)?)
}

fn unread(db: &Connection, term: Term) -> Result<Vec<String>, Failure> {
    let read: Vec<String> = json_setting(db, &of(term, READ))?;
    Ok(ticked(db, term)?
        .into_iter()
        .filter(|c| !read.contains(&c.id()))
        .map(|c| c.code)
        .collect())
}

/// Saves the course list, unless it lacks the outline site's courses and an
/// earlier one has them. A course that is gone stays while it has work. Gives
/// what is saved now.
fn save_list(db: &Connection, list: &CourseList) -> Result<CourseList, Failure> {
    let before: Option<CourseList> = json_setting(db, COURSES)?;
    if let Some(b) = before
        .clone()
        .filter(|b| list.outline_problem.is_some() && b.outline_problem.is_none())
    {
        return Ok(b);
    }
    let mut list = list.clone();
    for mut c in before.map(|b| b.courses).unwrap_or_default() {
        let Some(term) = c.term else { continue };
        let is_listed = |n: &Course| n.term == c.term && n.codes.contains(&c.code);
        let has_work = |m: &Merged| m.deadline.course == c.code;
        if list.courses.iter().any(is_listed) || !store::load(db, &term.code())?.iter().any(has_work) {
            continue;
        }
        if list.outline_problem.is_none() && list.crowdmark_problem.is_none() {
            (c.units, c.outlines, c.crowdmark) = (vec![], vec![], false);
        }
        list.courses.push(c);
    }
    set_json(db, COURSES, &list)?;
    Ok(list)
}

/// Changes what you decided about one entry in the chosen semester.
fn change_one(db: &Connection, id: &str, mark: &str, action: &Action) -> Result<Done, Failure> {
    change_all(db, id, mark, std::slice::from_ref(action))
}

/// Several changes to one entry, saved and undone as one.
fn change_all(db: &Connection, id: &str, mark: &str, actions: &[Action]) -> Result<Done, Failure> {
    let term = semester(db)?.ok_or(Failure::NoSemester)?;
    store::atomically(db, || {
        let mut shelf = Shelf::read(db, term)?;
        let next = store::next_id(db)?;
        let (mut at, mut mark, mut last) = (id.to_owned(), mark.to_owned(), None);
        for action in actions {
            let (record, now) = own::change(&shelf.items, &shelf.mine, &shelf.lines, term, next, &at, &mark, action)?;
            // One of several that a row is about is another thing than the row.
            if last.as_ref().is_some_and(|(before, _)| *before != record) {
                return Err(Failure::Changed);
            }
            // The next one goes by what this one made of it.
            shelf.mine.retain(|r| r.id != record);
            shelf.mine.extend(now.clone());
            let all = own::view(&shelf.items, &shelf.mine, &shelf.lines, term);
            if let Some(e) = all
                .iter()
                .find(|e| e.is_record(record))
                .or(all.iter().find(|e| e.id == at))
            {
                (at, mark) = (e.id.clone(), e.mark.clone());
            }
            last = Some((record, now));
        }
        let (record, now) = last.ok_or(Failure::Changed)?;
        put(db, term, record, now.as_ref(), Some(&at))
    })
}

fn add_one(db: &Connection, new: &New) -> Result<Done, Failure> {
    let term = semester(db)?.ok_or(Failure::NoSemester)?;
    store::atomically(db, || {
        let id = store::next_id(db)?;
        if new.course != OTHER && !read_saved(db)?.courses.contains(&new.course) {
            return Err(Failure::Changed);
        }
        put(db, term, id, Some(&own::add(new, id, term)?), None)
    })
}

fn put(db: &Connection, term: Term, record: i64, now: Option<&Mine>, id: Option<&str>) -> Result<Done, Failure> {
    let rev = store::set_mine(db, &term.code(), record, now)?;
    let saved = read_saved(db)?;
    let id = saved
        .entries
        .iter()
        .find(|e| e.is_record(record))
        .map(|e| e.id.as_str())
        .or(id);
    Ok(Done {
        id: id.map(Into::into),
        undo: Undo { id: record, rev },
        saved,
    })
}

fn undo_one(db: &Connection, what: Undo) -> Result<Saved, Failure> {
    let term = semester(db)?.ok_or(Failure::NoSemester)?;
    if !store::undo_mine(db, &term.code(), what.id, what.rev)? {
        return Err(Failure::Changed);
    }
    read_saved(db)
}

fn clock(time: Option<NaiveTime>) -> Option<String> {
    time.map(|t| t.format("%H:%M").to_string())
}

/// Writes a line on the calendar. What it says is due becomes something of your
/// own, unless that isn't in the term.
fn write_event(
    db: &Connection,
    id: Option<i64>,
    day: NaiveDate,
    text: &str,
    now: DateTime<Utc>,
) -> Result<Wrote, Failure> {
    let today = now.with_timezone(&Toronto).date_naive();
    store::atomically(db, || {
        let was = id.map_or(Ok(None), |id| events::find(db, id))?;
        let due = match semester(db)? {
            Some(term) => typed::due(text, day, today, &read_saved(db)?.courses, term),
            None => None,
        };
        if let Some(due) = due {
            let mut undo = Before::default();
            for when in &due.when {
                let new = New {
                    course: due.course.clone().unwrap_or(OTHER.into()),
                    title: due.title.clone(),
                    when: when.clone(),
                    test: false,
                    room: None,
                    seat: None,
                };
                undo.items.push(add_one(db, &new)?.undo);
            }
            if let Some(id) = id {
                events::set(db, Some(id), day, "", now)?;
                undo.events.push((id, was));
            }
            let title = due.course.map_or(due.title.clone(), |c| format!("{c} {}", due.title));
            return Ok(Wrote {
                saved: read_saved(db)?,
                title,
                when: due.when.into_iter().next(),
                often: due.again.map(|a| a.words()),
                undo,
            });
        }
        let id = events::set(db, id, day, text, now)?.or(id).ok_or(Failure::Changed)?;
        let event = events::find(db, id)?;
        let said = event.as_ref().or(was.as_ref()).ok_or(Failure::Changed)?;
        let read = typed::read(&said.text, said.day);
        let next = day.iter_days().take(400).find(|d| said.on(*d));
        Ok(Wrote {
            title: read.title,
            when: event.as_ref().map(|e| When {
                day: next.unwrap_or(e.day),
                time: clock(read.time),
                until: clock(read.until),
            }),
            often: read.again.map(|a| a.words()),
            undo: Before {
                events: vec![(id, was)],
                items: vec![],
            },
            saved: read_saved(db)?,
        })
    })
}

fn moved(db: &Connection, id: i64, day: NaiveDate, to: NaiveDate, now: DateTime<Utc>) -> Result<Wrote, Failure> {
    let (was, one) = events::move_to(db, id, day, to, now)?.ok_or(Failure::Changed)?;
    let read = typed::read(&one.text, one.day);
    Ok(Wrote {
        saved: read_saved(db)?,
        title: read.title,
        when: Some(When {
            day: to,
            time: clock(read.time),
            until: clock(read.until),
        }),
        often: None,
        undo: Before {
            events: was,
            items: vec![],
        },
    })
}

fn put_back(db: &Connection, before: &Before, now: DateTime<Utc>) -> Result<Saved, Failure> {
    store::atomically(db, || {
        for what in &before.items {
            undo_one(db, *what)?;
        }
        events::put_back(db, &before.events, now)?;
        read_saved(db)
    })
}

/// Keeps the unclear lines of the outlines that were read. Other courses keep
/// what they had.
fn save_lines(db: &Connection, term: Term, courses: &[CourseReport]) -> Result<(), Failure> {
    let mut lines: Lines = json_setting(db, &of(term, LINES))?;
    for c in courses {
        let failed = c.problems.iter().any(|t| t.part == Part::Outline);
        if !failed && matches!(c.outline, OutlineState::Read { .. } | OutlineState::NoDates) {
            let mentions = c.mentions.iter().map(|m| Line::new(m, "Outline")).collect();
            lines.insert(c.course.clone(), mentions);
        }
    }
    let text = serde_json::to_string(&lines).map_err(anyhow::Error::from)?;
    Ok(store::set_setting(db, &of(term, LINES), &text)?)
}

/// Notes which sentences say the same as the sites now. If a site moves
/// something later, they are old.
fn save_agreed(db: &Connection, term: Term) -> Result<(), Failure> {
    let shelf = Shelf::read(db, term)?;
    let updates = updates::list(db, &term.code())?;
    let moved = |e: &Entry, since: NaiveDate| {
        let here = updates.iter().filter(|u| u.what.entry.as_ref() == Some(&e.id));
        let mut moves = here.filter(|u| u.what.kind == own::Kind::Moved);
        // The site is often changed a little before it is announced.
        moves.any(|u| u.at.with_timezone(&Toronto).date_naive() + TimeDelta::days(2) >= since)
    };
    let mut all = AgreedWith::new();
    for (course, lines) in &shelf.lines {
        let here = all.entry(course.clone()).or_default();
        for line in lines.iter().filter(|l| !l.known.is_empty()) {
            here.insert(line.key(term), line.known.clone());
        }
    }
    for a in own::agreed(&shelf.entries(), moved) {
        let ids = all.entry(a.course).or_default().entry(a.key).or_default();
        if !ids.contains(&a.id) {
            ids.push(a.id);
        }
    }
    all.retain(|_, lines| !lines.is_empty());
    set_json(db, &of(term, AGREED), &all)
}

/// What earlier checks found, so that less has to be asked for.
fn known(db: &Connection, term: Term, already: Vec<String>) -> Result<check::Known, Failure> {
    let items = store::load(db, &term.code())?;
    let handed_in = items.iter().filter(|m| m.deadline.submitted).flat_map(|m| {
        let folders = m.sources.iter().filter(|(s, _)| *s == types::Source::LearnDropbox);
        folders.map(|(_, id)| (m.deadline.course.clone(), id.clone()))
    });
    Ok(check::Known {
        already,
        submitted: handed_in.collect(),
        files: json_setting(db, &of(term, FILES))?,
        outlines: json_setting(db, &of(term, OUTLINES))?,
        sections: json_setting(db, &of(term, SECTIONS))?,
    })
}

/// Remembers that a check could not even start.
fn note_failure(db: &Connection, problem: Problem) -> Result<(), Failure> {
    let Some(term) = semester(db)? else {
        return Ok(());
    };
    let mut sources: Vec<SourceState> = json_setting(db, &of(term, SOURCES))?;
    match sources.iter_mut().find(|s| s.site == found::LEARN) {
        Some(learn) => learn.problem = Some(problem),
        None => sources.insert(
            0,
            SourceState {
                site: found::LEARN.into(),
                checked: None,
                first: None,
                problem: Some(problem),
                left_out: false,
                missing: vec![],
            },
        ),
    }
    set_json(db, &of(term, SOURCES), &sources)
}

fn set_target(db: &Connection, course: &str, percent: f64) -> Result<(), Failure> {
    let key = of(semester(db)?.ok_or(Failure::NoSemester)?, TARGETS);
    let mut all: BTreeMap<String, f64> = json_setting(db, &key)?;
    all.insert(course.into(), percent.clamp(0.0, 100.0));
    set_json(db, &key, &all)
}

/// The day that it is then in Waterloo.
fn day_of(now: DateTime<Utc>) -> NaiveDate {
    now.with_timezone(&Toronto).date_naive()
}

/// Every day from one to another, at most half a year.
fn days_between(db: &Connection, from: NaiveDate, to: NaiveDate, today: NaiveDate) -> Result<Vec<Day>, Failure> {
    let saved = read_saved(db)?;
    let missing = !saved.untimed.is_empty() || (saved.courses.is_empty() && !saved.no_courses);
    let days = from.iter_days().take_while(|d| *d <= to).take(184);
    let money = Books::read(db)?.on_calendar(from, to.min(from + chrono::Days::new(184)), today);
    Ok(days
        .map(|day| {
            let mut items = day::items(day, &saved.entries, &saved.lessons, &saved.events, &saved.dates);
            // There may be a class at any time.
            if missing && saved.span.as_ref().is_some_and(|s| s.first <= day && day <= s.last) {
                items.retain(|i| i.kind != day::Kind::Free);
            }
            let here = money.iter().filter(|m| m.0 == day);
            day::add_money(&mut items, here.map(|m| (m.1, m.2)));
            Day { day, items }
        })
        .collect())
}

/// Makes sure the saved deadlines are this student's.
fn claim(db: &Connection, user: &User, replace: bool) -> Result<(), Failure> {
    let owner = store::setting(db, USER)?;
    if owner.is_some_and(|id| id != user.id) {
        if !replace {
            return Err(Failure::DifferentStudent(user.name.clone()));
        }
        // Chosen on the screen just before signing in, so it is theirs.
        let crowdmark = store::setting(db, CROWDMARK)?;
        store::clear(db)?;
        if let Some(value) = crowdmark {
            store::set_setting(db, CROWDMARK, &value)?;
        }
    }
    store::set_setting(db, USER, &user.id)?;
    Ok(())
}

fn choose(db: &Connection, term: Term, changed: Choices) -> Result<(), Failure> {
    let mut all: Choices = json_setting(db, CHOICES)?;
    all.extend(changed);
    set_json(db, CHOICES, &all)?;
    if let Some(list) = json_setting::<Option<CourseList>>(db, COURSES)? {
        set_json(db, &of(term, HIDDEN), &courses::hidden(&list.courses, term, &all))?;
    }
    store::set_setting(db, SEMESTER, &term.code())?;
    Ok(())
}

/// Chooses a semester if there is none yet. Its courses can come later.
fn skip(db: &Connection, term: Option<Term>, now: DateTime<Utc>) -> Result<(), Failure> {
    if semester(db)?.is_some() {
        return Ok(());
    }
    let list: Option<CourseList> = json_setting(db, COURSES)?;
    let courses = list.map(|l| l.courses).unwrap_or_default();
    let term = term.unwrap_or_else(|| courses::suggested(&courses, now));
    choose(db, term, Choices::new())
}

/// Stops asking for a site that you don't use, or takes that back.
fn leave_out(db: &Connection, site: &str, out: bool) -> Result<(), Failure> {
    if site == "Crowdmark" {
        let done = match out {
            true => store::set_setting(db, CROWDMARK, "no"),
            false => store::forget_setting(db, CROWDMARK),
        };
        return Ok(done?);
    }
    let mut used: BTreeMap<String, bool> = json_setting(db, SITES)?;
    match out {
        true => used.insert(site.into(), false),
        false => used.remove(site),
    };
    set_json(db, SITES, &used)?;
    let key = of(semester(db)?.ok_or(Failure::NoSemester)?, SOURCES);
    let mut sources: Vec<SourceState> = json_setting(db, &key)?;
    sources.retain(|s| s.site != site);
    if !out {
        sources.push(SourceState {
            site: site.into(),
            checked: None,
            first: None,
            problem: Some(Problem::SignedOut),
            left_out: true,
            missing: vec![],
        });
    }
    set_json(db, &key, &sources)
}

#[tauri::command]
fn saved(app: AppHandle) -> Result<Saved, Failure> {
    #[cfg(desktop)]
    laptop::find_key(&app)?;
    read_saved(&database(&app)?)
}

/// Does one thing to one entry. `mark` is the entry's, as you saw it.
#[tauri::command]
fn change(app: AppHandle, id: String, mark: String, action: Action) -> Result<Done, Failure> {
    change_one(&database(&app)?, &id, &mark, &action)
}

#[tauri::command]
fn change_together(app: AppHandle, id: String, mark: String, actions: Vec<Action>) -> Result<Done, Failure> {
    change_all(&database(&app)?, &id, &mark, &actions)
}

#[tauri::command]
fn add(app: AppHandle, new: New) -> Result<Done, Failure> {
    add_one(&database(&app)?, &new)
}

#[tauri::command]
fn undo(app: AppHandle, what: Undo) -> Result<Saved, Failure> {
    undo_one(&database(&app)?, what)
}

/// Adds, renames or deletes one of your categories.
#[tauri::command]
fn choose_section(app: AppHandle, course: String, kind: String, section: Option<String>) -> Result<Saved, Failure> {
    let db = database(&app)?;
    set_section(&db, &course, &kind, section)?;
    read_saved(&db)
}

fn set_section(db: &Connection, course: &str, kind: &str, section: Option<String>) -> Result<(), Failure> {
    let key = of(semester(db)?.ok_or(Failure::NoSemester)?, SECTIONS);
    let mut all: Sections = json_setting(db, &key)?;
    let kinds = all.entry(course.into()).or_default();
    match section {
        Some(section) => kinds.insert(kind.into(), section),
        None => kinds.remove(kind),
    };
    set_json(db, &key, &all)
}

/// Says which outline to read, of a course that has several.
#[tauri::command]
fn choose_outline(app: AppHandle, course: String, outline: Option<String>) -> Result<Saved, Failure> {
    let db = database(&app)?;
    set_outline(&db, &course, outline)?;
    read_saved(&db)
}

fn set_outline(db: &Connection, course: &str, outline: Option<String>) -> Result<(), Failure> {
    let term = semester(db)?.ok_or(Failure::NoSemester)?;
    let reports: Vec<CourseReport> = json_setting(db, &of(term, REPORTS))?;
    let mut known = reports.iter().filter(|r| r.course == course).flat_map(|r| &r.outlines);
    if outline.as_ref().is_some_and(|id| !known.any(|o| o.id == *id)) {
        return Err(Failure::Changed);
    }
    let mut all: BTreeMap<String, String> = json_setting(db, &of(term, OUTLINES))?;
    match outline {
        Some(id) => all.insert(course.into(), id),
        None => all.remove(course),
    };
    set_json(db, &of(term, OUTLINES), &all)
}

/// Opens one of the sites in your browser, and nothing else.
#[tauri::command]
fn open_site(site: String) -> Result<(), Failure> {
    let address = site_address(&site).ok_or_else(|| Failure::Internal(format!("{site} is not a site of this app")))?;
    tauri_plugin_opener::open_url(address, None::<&str>).map_err(|e| Failure::Internal(e.to_string()))
}

fn site_address(site: &str) -> Option<&'static str> {
    match site {
        "LEARN" => Some("https://learn.uwaterloo.ca/d2l/home"),
        "Outline" => Some("https://outline.uwaterloo.ca/"),
        "Odyssey" => Some("https://odyssey.uwaterloo.ca/teaching/schedule"),
        "Crowdmark" => Some("https://app.crowdmark.com/student/courses"),
        _ => None,
    }
}

/// Waits for the student. `false` means they closed the window.
#[tauri::command]
async fn sign_in(app: AppHandle, running: State<'_, Running>, site: String) -> Result<bool, Failure> {
    let _running = running.instead().await;
    let site = match site.as_str() {
        "crowdmark" => Site::Crowdmark,
        "outline" => Site::Outline,
        "odyssey" => Site::Odyssey,
        _ => Site::Learn,
    };
    Ok(sign_in::sign_in(&app, site).await??)
}

#[tauri::command]
async fn show_sign_in(app: AppHandle) -> Result<(), Failure> {
    Ok(sign_in::show(&app)?)
}

#[tauri::command]
async fn cancel_sign_in(app: AppHandle) -> Result<(), Failure> {
    Ok(sign_in::cancel(&app)?)
}

/// Confirms who is signed in, and gets LEARN ready to read.
async fn open_learn(app: &AppHandle, replace: bool) -> Result<(Learn, User), Failure> {
    let base = Site::Learn.base();
    let access = sign_in::access(app, Site::Learn)?;
    let user = session::whoami(&access, &base).await?;
    claim(&database(app)?, &user, replace)?;
    let versions = session::versions(&access, &base).await?;
    Ok((Learn { access, base, versions }, user))
}

/// Every site, ready to read.
struct Opened {
    learn: Learn,
    outline: (Access, Url),
    crowdmark: Option<(Access, Url)>,
    odyssey: (Access, Url),
}

impl Opened {
    async fn new(app: &AppHandle, replace: bool) -> Result<(Opened, User), Failure> {
        let (learn, user) = open_learn(app, replace).await?;
        let with_crowdmark = store::setting(&database(app)?, CROWDMARK)?.as_deref() == Some("yes");
        let open = |site: Site| sign_in::access(app, site).map(|a| (a, site.base()));
        let outline = open(Site::Outline)?;
        let odyssey = open(Site::Odyssey)?;
        let crowdmark = with_crowdmark.then(|| open(Site::Crowdmark)).transpose()?;
        Ok((
            Opened {
                learn,
                outline,
                crowdmark,
                odyssey,
            },
            user,
        ))
    }

    fn sites(&self) -> Sites<'_> {
        Sites {
            learn: &self.learn,
            outline: (&self.outline.0, &self.outline.1),
            crowdmark: self.crowdmark.as_ref().map(|(a, b)| (a, b)),
            odyssey: Some((&self.odyssey.0, &self.odyssey.1)),
        }
    }
}

/// What the student can choose from, as last read. `None` if it never was.
#[tauri::command]
fn known_semesters(app: AppHandle) -> Result<Option<Semesters>, Failure> {
    let db = database(&app)?;
    let list: Option<CourseList> = json_setting(&db, COURSES)?;
    let choices = json_setting(&db, CHOICES)?;
    Ok(list.map(|l| courses::semesters(&l, &choices, Utc::now())))
}

/// Reads what the student can choose from. `replace` forgets another student's
/// data.
#[tauri::command]
async fn semesters(app: AppHandle, running: State<'_, Running>, replace: bool) -> Result<Semesters, Failure> {
    let _running = running.instead().await;
    let (opened, _) = Opened::new(&app, replace).await?;
    let now = Utc::now();
    let list = check::list_courses(&opened.sites(), now).await?.list(now);
    let db = database(&app)?;
    let list = save_list(&db, &list)?;
    Ok(courses::semesters(&list, &json_setting(&db, CHOICES)?, now))
}

/// Remembers the semester, and which courses are ticked, by course ID. `none`
/// is that it has no courses.
#[tauri::command]
fn choose_semester(app: AppHandle, term: String, mut courses: Choices, none: bool) -> Result<Saved, Failure> {
    let term = Term::from_code(&term).ok_or(Failure::NoSemester)?;
    let db = database(&app)?;
    courses.insert(courses::none(term), none);
    choose(&db, term, courses)?;
    read_saved(&db)
}

/// Goes on without courses, which can come later.
#[tauri::command]
fn skip_setup(app: AppHandle, term: Option<String>) -> Result<Saved, Failure> {
    let db = database(&app)?;
    skip(&db, term.as_deref().and_then(Term::from_code), Utc::now())?;
    read_saved(&db)
}

#[tauri::command]
fn leave_out_site(app: AppHandle, site: String, out: bool) -> Result<Saved, Failure> {
    let db = database(&app)?;
    leave_out(&db, &site, out)?;
    read_saved(&db)
}

fn chosen(app: &AppHandle) -> Result<(Term, Choices), Failure> {
    let db = database(app)?;
    Ok((semester(&db)?.ok_or(Failure::NoSemester)?, json_setting(&db, CHOICES)?))
}

/// What kind of answers LEARN gives, for the first course of the semester. In
/// development builds only.
#[cfg(debug_assertions)]
#[tauri::command]
async fn probe(app: AppHandle, running: State<'_, Running>) -> Result<Vec<probe::Probed>, Failure> {
    let _running = running.start()?;
    let (opened, _) = Opened::new(&app, false).await?;
    let (term, _) = chosen(&app)?;
    let courses = opened.learn.list_courses(Utc::now()).await?;
    let first = courses.iter().find(|c| c.term == Some(term)).ok_or(Failure::Changed)?;
    let found = probe::probe(&opened.learn, first).await;
    sign_in::close_all(&app)?;
    Ok(found)
}

/// Reads the chosen semester. With `missing`, only the courses that are not
/// saved yet, and with `only`, just that one.
#[tauri::command]
async fn check(
    app: AppHandle,
    running: State<'_, Running>,
    missing: bool,
    only: Option<String>,
) -> Result<Checked, Failure> {
    let _running = running.instead().await;
    let found = running.check(check_now(&app, missing, only)).await;
    // Whoever asked may not be there any more.
    let _ = app.emit_to("main", "changed", ());
    found
}

/// Remembers also why a check could not start.
async fn check_now(app: &AppHandle, missing: bool, only: Option<String>) -> Result<Checked, Failure> {
    let result = read_sites(app, missing, only).await;
    if let Err(Failure::Problem(p)) = &result {
        note_failure(&database(app)?, *p)?;
    }
    result
}

async fn read_sites(app: &AppHandle, missing: bool, only: Option<String>) -> Result<Checked, Failure> {
    let (opened, user) = Opened::new(app, false).await?;
    let (term, choices) = chosen(app)?;
    let now: DateTime<Utc> = Utc::now();
    let skip = {
        let db = database(app)?;
        match &only {
            Some(code) => ticked(&db, term)?
                .iter()
                .filter(|c| c.code != *code)
                .map(Course::id)
                .collect(),
            None if missing => json_setting(&db, &of(term, READ))?,
            None => vec![],
        }
    };
    let whole = skip.is_empty();
    let known = known(&database(app)?, term, skip)?;
    let result = check::check(&opened.sites(), term, &choices, &known, now, |progress| {
        let _ = app.emit_to("main", "progress", progress);
    })
    .await?;
    sign_in::close_all(app)?;
    let db = database(app)?;
    keep(&db, term, &user, result, now, whole)
}

/// Saves a check, all of it or nothing, and says what it changed. `whole` is
/// whether it read every course.
fn keep(
    db: &Connection,
    term: Term,
    user: &User,
    result: Check,
    now: DateTime<Utc>,
    whole: bool,
) -> Result<Checked, Failure> {
    let code = term.code();
    store::atomically(db, || {
        // Someone else may have been chosen, or another semester, meanwhile.
        if store::setting(db, USER)?.is_some_and(|id| id != user.id) {
            return Err(Failure::Changed);
        }
        let before = Shelf::read(db, term)?;
        let mut gone = save_list(db, &result.list)?.courses;
        gone.retain(Course::is_gone);
        let unticked = courses::hidden(&gone, term, &json_setting(db, CHOICES)?);
        set_json(db, &of(term, HIDDEN), &[&result.hidden[..], &unticked].concat())?;
        let mut read: Vec<String> = if whole {
            vec![]
        } else {
            json_setting(db, &of(term, READ))?
        };
        let checked = |id: &String| {
            result
                .list
                .courses
                .iter()
                .any(|c| c.id() == *id && result.courses.iter().any(|r| r.course == c.code))
        };
        let read_before: Vec<String> = json_setting(db, &of(term, READ))?;
        read.retain(|id| !checked(id));
        let complete = |r: &&CourseReport| {
            let mut same = result.list.courses.iter().filter(|c| c.code == r.course);
            same.any(|c| result.read.contains(&c.id()))
        };
        let complete: Vec<&str> = result
            .courses
            .iter()
            .filter(complete)
            .map(|r| r.course.as_str())
            .collect();
        let had = |course: &str| {
            let same = |c: &&Course| c.code == course && read_before.contains(&c.id());
            before.items.iter().any(|m| m.deadline.course == course) || result.list.courses.iter().any(|c| same(&c))
        };
        let mut meetings: BTreeMap<String, Vec<Meeting>> = json_setting(db, &of(term, MEETINGS))?;
        let mut reports: Vec<CourseReport> = json_setting(db, &of(term, REPORTS))?;
        let problems: Vec<Trouble> = json_setting(db, &of(term, PROBLEMS))?;
        // What LEARN has is news also if nobody signed in to the outline site.
        let fine = |t: &Trouble| match t.part {
            Part::Outline => t.problem == Problem::SignedOut,
            Part::Crowdmark | Part::Odyssey => true,
            part => part.is_extra(),
        };
        let of_learn: BTreeSet<String> = reports
            .iter()
            .filter(|r| problems.iter().chain(&r.problems).all(fine))
            .map(|r| r.course.clone())
            .collect();
        // Everything in an outline is new when it is read for the first time.
        let outlined: BTreeSet<String> = reports
            .iter()
            .filter(|r| r.outline != OutlineState::Unknown)
            .map(|r| r.course.clone())
            .chain(meetings.keys().cloned())
            .collect();
        let known = |e: &Entry| {
            (had(&e.course) || of_learn.contains(&e.course))
                && (e.from.as_deref() != Some("Outline") || outlined.contains(&e.course))
        };
        read.extend(result.read.iter().cloned());
        set_json(db, &of(term, READ), &read)?;

        let fresh = merge::merge(result.deadlines, result.outlines);
        store::save(db, &code, &fresh)?;
        let mut marked = store::load(db, &code)?;
        marked.retain(|Merged { deadline: d, .. }| {
            let marks = result.grades.get(&d.course).into_iter().flatten();
            !d.submitted && found::is_marked(d, marks, now)
        });
        marked.iter_mut().for_each(|m| m.deadline.submitted = true);
        store::save(db, &code, &marked)?;
        let reports_before: Vec<CourseReport> = json_setting(db, &of(term, REPORTS))?;
        let with_outline = || {
            result.courses.iter().filter(|c| {
                matches!(c.outline, OutlineState::Read { .. } | OutlineState::NoDates)
                    && !c.problems.iter().any(|t| t.part == Part::Outline)
            })
        };
        let other = with_outline().filter(|c| {
            let was = reports_before.iter().find(|b| b.course == c.course);
            was.is_some_and(|b| b.yours.is_some() && b.yours != c.yours)
        });
        let other: Vec<&str> = other.map(|c| c.course.as_str()).collect();
        store::forget_gone(db, &code, &other, &fresh)?;
        store::follow(db, &code, &before.items, &store::load(db, &code)?)?;
        save_lines(db, term, &result.courses)?;
        let items = store::load(db, &code)?;
        let with_outline: Vec<&str> = with_outline().map(|c| c.course.as_str()).collect();
        let gone = found::unlisted(
            &before.unlisted,
            &items,
            &fresh,
            &complete,
            &with_outline,
            &result.problems,
            now,
        );
        set_json(db, &of(term, UNLISTED), &gone)?;
        let mut posts: Lines = json_setting(db, &of(term, POSTS))?;
        posts.extend(result.posts);
        set_json(db, &of(term, POSTS), &posts)?;
        let mut files: Files = json_setting(db, &of(term, FILES))?;
        files.extend(result.files);
        set_json(db, &of(term, FILES), &files)?;
        let marks_before: Grades = json_setting(db, &of(term, GRADES))?;
        let mut marks = marks_before.clone();
        marks.extend(result.grades);
        set_json(db, &of(term, GRADES), &marks)?;

        meetings.extend(result.meetings);
        set_json(db, &of(term, MEETINGS), &meetings)?;
        if whole {
            reports.clear();
        }
        reports.retain(|r| !result.courses.iter().any(|c| c.course == r.course));
        reports.extend(result.courses.iter().cloned());
        // What is known of an outline lasts while its site can't be read.
        for r in reports.iter_mut().filter(|r| r.outline == OutlineState::Unknown) {
            if let Some(was) = reports_before.iter().find(|b| b.course == r.course) {
                r.outline = was.outline;
                r.outlines = was.outlines.clone();
                r.yours = was.yours.clone();
            }
        }
        reports.sort_by(|a, b| a.course.cmp(&b.course));
        set_json(db, &of(term, REPORTS), &reports)?;
        set_json(db, &of(term, PROBLEMS), &result.problems)?;
        let states: Vec<SourceState> = json_setting(db, &of(term, SOURCES))?;
        let mut used: BTreeMap<String, bool> = json_setting(db, SITES)?;
        used.insert(
            "Crowdmark".into(),
            store::setting(db, CROWDMARK)?.as_deref() == Some("yes"),
        );
        let states = found::sources(&states, &reports, &result.problems, &used, whole, now);
        set_json(db, &of(term, SOURCES), &states)?;
        used.remove("Crowdmark");
        used.extend(
            states
                .iter()
                .filter(|s| s.checked.is_some())
                .map(|s| (s.site.clone(), true)),
        );
        set_json(db, SITES, &used)?;
        if whole {
            store::set_setting(db, &of(term, LAST_CHECKED), &now.to_rfc3339())?;
        }

        let saved = read_saved(db)?;
        let mut news = own::news(&before.entries(), &Shelf::read(db, term)?.entries());
        news.retain(|n| saved.entries.iter().any(|e| e.id == n.id));
        let mut told = found::happened(&news, &saved.entries, &marks_before, &saved.grades, known);
        told.extend(found::left(&before.unlisted, &saved.entries));
        updates::add(db, &code, now, &told)?;
        save_agreed(db, term)?;
        let saved = read_saved(db)?;
        Ok(Checked {
            name: user.name.clone(),
            news,
            first: before.items.is_empty(),
            saved,
            updates_now: told,
        })
    })
}

/// Everything on each day from one to another.
#[tauri::command]
fn days(app: AppHandle, from: NaiveDate, to: NaiveDate) -> Result<Vec<Day>, Failure> {
    days_between(&database(&app)?, from, to, day_of(Utc::now()))
}

#[tauri::command]
fn set_event(app: AppHandle, id: Option<i64>, day: NaiveDate, text: String) -> Result<Wrote, Failure> {
    write_event(&database(&app)?, id, day, &text, Utc::now())
}

#[tauri::command]
fn move_event(app: AppHandle, id: i64, day: NaiveDate, to: NaiveDate) -> Result<Wrote, Failure> {
    moved(&database(&app)?, id, day, to, Utc::now())
}

#[tauri::command]
fn undo_event(app: AppHandle, before: Before) -> Result<Saved, Failure> {
    put_back(&database(&app)?, &before, Utc::now())
}

#[tauri::command]
fn skip_event(app: AppHandle, id: i64, day: NaiveDate, skip: bool) -> Result<Saved, Failure> {
    let db = database(&app)?;
    events::skip(&db, id, day, skip, Utc::now())?;
    read_saved(&db)
}

#[tauri::command]
fn dates(app: AppHandle, today: NaiveDate) -> Result<Vec<Date>, Failure> {
    dates_from(&database(&app)?, today)
}

#[tauri::command]
fn write_line(
    app: AppHandle,
    kind: lines::Kind,
    id: Option<i64>,
    text: String,
    today: NaiveDate,
) -> Result<Saved, Failure> {
    let db = database(&app)?;
    lines::write(&db, kind, id, &text, today, Utc::now())?;
    read_saved(&db)
}

#[tauri::command]
fn remind(app: AppHandle, id: i64, on: bool) -> Result<Saved, Failure> {
    let db = database(&app)?;
    lines::remind(&db, id, on, Utc::now())?;
    read_saved(&db)
}

#[tauri::command]
fn note(app: AppHandle) -> Result<String, Failure> {
    Ok(lines::note(&database(&app)?)?)
}

/// What the notes said before.
#[tauri::command]
fn note_versions(app: AppHandle) -> Result<Vec<lines::Version>, Failure> {
    Ok(lines::note_versions(&database(&app)?)?)
}

#[tauri::command]
fn set_note(app: AppHandle, text: String) -> Result<(), Failure> {
    Ok(lines::set_note(&database(&app)?, &text, Utc::now())?)
}

#[tauri::command]
fn money_lock(app: AppHandle, lock: State<'_, Lock>) -> Result<LockState, Failure> {
    lock.state(&database(&app)?, Utc::now())
}

// Hashing takes a moment, so these aren't run where the window is drawn.
#[tauri::command(async)]
fn set_pin(app: AppHandle, lock: State<'_, Lock>, old: Option<String>, new: String) -> Result<(), Failure> {
    lock.set(&database(&app)?, old.as_deref(), &new, Utc::now())
}

#[tauri::command(async)]
fn unlock_money(app: AppHandle, lock: State<'_, Lock>, pin: String) -> Result<(), Failure> {
    lock.open(&database(&app)?, &pin, Utc::now())
}

/// Whether a finger opens Money here. It has to be opened with the PIN once.
#[tauri::command(async)]
fn finger(app: AppHandle) -> Result<bool, Failure> {
    Ok(lock::finger(&database(&app)?)? && can_ask_finger(&app))
}

#[tauri::command(async)]
fn unlock_with_finger(app: AppHandle, lock: State<'_, Lock>) -> Result<(), Failure> {
    let db = database(&app)?;
    if !lock::finger(&db)? || !can_ask_finger(&app) || !ask_finger(&app) {
        return Err(Failure::Locked);
    }
    lock.open_with_finger(&db, Utc::now())
}

#[cfg(target_os = "android")]
use phone::{ask_finger, can_ask_finger};
#[cfg(not(target_os = "android"))]
fn can_ask_finger(_: &AppHandle) -> bool {
    false
}
#[cfg(not(target_os = "android"))]
fn ask_finger(_: &AppHandle) -> bool {
    false
}

#[tauri::command]
fn shut_money(lock: State<'_, Lock>) {
    lock.shut();
}

/// Said now and then while the Money screen is looked at.
#[tauri::command]
fn stay_open(lock: State<'_, Lock>) -> Result<(), Failure> {
    lock.pass(Utc::now())
}

#[tauri::command]
fn money_view(app: AppHandle, lock: State<'_, Lock>, today: NaiveDate) -> Result<View, Failure> {
    money::desk(&database(&app)?, &lock, Utc::now())?.view(today)
}

#[tauri::command]
fn money_act(app: AppHandle, lock: State<'_, Lock>, act: Act, today: NaiveDate) -> Result<Changed, Failure> {
    money::desk(&database(&app)?, &lock, Utc::now())?.act(act, today)
}

#[tauri::command]
fn money_undo(app: AppHandle, lock: State<'_, Lock>, step: i64, today: NaiveDate) -> Result<View, Failure> {
    money::desk(&database(&app)?, &lock, Utc::now())?.undo(step, today)
}

#[tauri::command]
fn money_sooner(app: AppHandle, lock: State<'_, Lock>, cents: i64, today: NaiveDate) -> Result<Option<i64>, Failure> {
    money::desk(&database(&app)?, &lock, Utc::now())?.sooner(cents, today)
}

#[tauri::command]
fn read_statement(app: AppHandle, lock: State<'_, Lock>, file: String) -> Result<Vec<Found>, Failure> {
    money::desk(&database(&app)?, &lock, Utc::now())?.read(&file)
}

#[tauri::command]
fn preview_statement(
    app: AppHandle,
    lock: State<'_, Lock>,
    file: String,
    n: usize,
    account: i64,
    decided: Decided,
    today: NaiveDate,
) -> Result<Shown, Failure> {
    money::desk(&database(&app)?, &lock, Utc::now())?.preview(&file, n, account, &decided, today)
}

#[tauri::command]
fn save_statement(
    app: AppHandle,
    lock: State<'_, Lock>,
    file: String,
    n: usize,
    account: i64,
    decided: Decided,
    today: NaiveDate,
) -> Result<Changed, Failure> {
    money::desk(&database(&app)?, &lock, Utc::now())?.save(&file, n, account, &decided, today)
}

// Spending is added on Today without the PIN. These tell no amounts.
#[tauri::command]
fn quick(app: AppHandle, today: NaiveDate) -> Result<Quick, Failure> {
    money::quick(&database(&app)?, today)
}

#[tauri::command]
fn quick_spend(app: AppHandle, name: String, cents: i64, category: String, today: NaiveDate) -> Result<i64, Failure> {
    Ok(core::quick_spend(
        &database(&app)?,
        &name,
        cents,
        &category,
        today,
        Utc::now(),
    )?)
}

#[tauri::command]
fn set_buttons(app: AppHandle, buttons: Vec<core::Button>) -> Result<(), Failure> {
    Ok(core::set_buttons(&database(&app)?, &buttons)?)
}

#[tauri::command]
fn unspend(app: AppHandle, id: i64) -> Result<(), Failure> {
    Ok(core::unspend(&database(&app)?, id, Utc::now())?)
}

#[tauri::command]
fn none_on(app: AppHandle, day: NaiveDate, on: bool) -> Result<(), Failure> {
    Ok(core::none_on(&database(&app)?, day, on)?)
}

#[tauri::command]
fn forget_money(app: AppHandle, lock: State<'_, Lock>) -> Result<(), Failure> {
    let db = database(&app)?;
    money::forget(&db, &lock)?;
    Ok(db.execute_batch("VACUUM")?)
}

#[tauri::command]
fn target(app: AppHandle, course: String, percent: f64) -> Result<Saved, Failure> {
    let db = database(&app)?;
    set_target(&db, &course, percent)?;
    read_saved(&db)
}

#[derive(Serialize)]
struct Options {
    alerts: Prefs,
    open_at_login: bool,
    /// The system doesn't show them.
    refused: bool,
}

#[tauri::command]
fn options(app: AppHandle) -> Result<Options, Failure> {
    Ok(Options {
        alerts: json_setting(&database(&app)?, notify::PREFS)?,
        // Also when the system can't say.
        #[cfg(desktop)]
        open_at_login: app.autolaunch().is_enabled().unwrap_or(false),
        #[cfg(mobile)]
        open_at_login: false,
        refused: !notify::ALLOWED.load(Ordering::Relaxed),
    })
}

#[tauri::command]
fn set_alerts(app: AppHandle, alerts: Prefs) -> Result<(), Failure> {
    set_json(&database(&app)?, notify::PREFS, &alerts)
}

#[cfg(desktop)]
#[tauri::command]
fn open_at_login(app: AppHandle, on: bool) -> Result<(), Failure> {
    let launch = app.autolaunch();
    let done = if on { launch.enable() } else { launch.disable() };
    done.map_err(|e| Failure::Internal(e.to_string()))
}

/// At the end of set-up: starts with the computer from now on, if it can, and
/// shows an alert, so that the system asks about them now.
#[cfg(desktop)]
#[tauri::command]
fn finish_setup(app: AppHandle) -> bool {
    notify::show(&app, "Alerts on".into(), String::new());
    app.autolaunch().enable().is_ok()
}

/// Brings everything back with the recovery code when the saved file can't be
/// read.
#[tauri::command]
async fn restore(app: AppHandle, url: String, code: String) -> Result<(), Failure> {
    let key = new_key(&app)?;
    let with = (url.as_str(), code.as_str());
    rescue::restore(&folder(&app)?, &key, &sync::SYNCING, Utc::now, sync::NAME, with).await?;
    app.manage(key);
    Ok(())
}

/// The same without a recovery code: with nothing.
#[tauri::command]
fn start_over(app: AppHandle) -> Result<(), Failure> {
    let key = new_key(&app)?;
    rescue::start_over(&folder(&app)?, &key, Utc::now())?;
    app.manage(key);
    Ok(())
}

fn new_key(app: &AppHandle) -> Result<Key, Failure> {
    if let Some(key) = app.try_state::<Key>() {
        return Ok(Key(key.0));
    }
    #[cfg(desktop)]
    return Ok(key::for_new_file()?);
    #[cfg(mobile)]
    Err(Failure::Unreadable)
}

/// Deletes everything that is saved, and the sign-ins.
#[tauri::command]
async fn forget_everything(app: AppHandle, running: State<'_, Running>) -> Result<(), Failure> {
    let _running = running.instead().await;
    sign_in::close_all(&app)?;
    if let Some(window) = app.get_webview_window("main") {
        window.clear_all_browsing_data().map_err(anyhow::Error::from)?;
    }
    // The other devices keep theirs. It is not asked for twice if it fails.
    let _ = syncer(&app).leave(false).await;
    let db = database(&app)?;
    store::clear(&db)?;
    Ok(db.execute_batch("VACUUM")?)
}

#[tauri::command]
fn include_crowdmark(app: AppHandle, include: bool) -> Result<(), Failure> {
    Ok(store::set_setting(
        &database(&app)?,
        CROWDMARK,
        if include { "yes" } else { "no" },
    )?)
}

/// Forgets the sign-ins. Saved deadlines stay.
#[tauri::command]
async fn disconnect(app: AppHandle, running: State<'_, Running>) -> Result<(), Failure> {
    let _running = running.instead().await;
    sign_in::close_all(&app)?;
    if let Some(window) = app.get_webview_window("main") {
        window.clear_all_browsing_data().map_err(anyhow::Error::from)?;
    }
    Ok(())
}

type Open = Box<dyn Fn() -> Result<Connection, Failure> + Send + Sync>;

/// What talks to the cloud service for a command.
fn syncer(app: &AppHandle) -> sync::Sync<'_, Open, fn() -> DateTime<Utc>> {
    let opener = app.clone();
    sync::Sync {
        syncing: &sync::SYNCING,
        open: Box::new(move || database(&opener)),
        now: Utc::now,
        name: sync::NAME,
    }
}

#[tauri::command]
fn sync_state(app: AppHandle) -> Result<sync::State, Failure> {
    syncer(&app).state()
}

/// Gives the recovery code.
#[tauri::command]
async fn sync_start(app: AppHandle, lock: State<'_, Lock>, url: String) -> Result<String, Failure> {
    sync::allowed(&database(&app)?, &lock, Utc::now())?;
    syncer(&app).start(&url).await
}

#[tauri::command]
async fn sync_invite(app: AppHandle, lock: State<'_, Lock>) -> Result<String, Failure> {
    sync::allowed(&database(&app)?, &lock, Utc::now())?;
    syncer(&app).invite().await
}

#[tauri::command]
async fn sync_join(app: AppHandle, text: String) -> Result<(), Failure> {
    syncer(&app).join(&text).await
}

#[tauri::command]
async fn sync_recover(app: AppHandle, url: String, code: String) -> Result<(), Failure> {
    syncer(&app).recover(&url, &code).await
}

#[tauri::command]
async fn sync_now(app: AppHandle) -> Result<bool, Failure> {
    syncer(&app).go().await
}

#[tauri::command]
async fn sync_devices(app: AppHandle) -> Result<Vec<sync::Device>, Failure> {
    syncer(&app).devices().await
}

/// Gives a new recovery code.
#[tauri::command]
async fn sync_remove(app: AppHandle, lock: State<'_, Lock>) -> Result<String, Failure> {
    sync::allowed(&database(&app)?, &lock, Utc::now())?;
    syncer(&app).remove_others().await
}

#[tauri::command]
async fn sync_leave(app: AppHandle, all: bool) -> Result<(), Failure> {
    syncer(&app).leave(all).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(desktop)]
    // This is a copy that only reads a PDF.
    if std::env::args().nth(1).as_deref() == Some(pdf::READER) {
        return pdf::read_input();
    }
    let app = tauri::Builder::default()
        .manage(Running::default())
        .manage(Lock::default());
    #[cfg(desktop)]
    let app = laptop::add(app);
    #[cfg(target_os = "android")]
    let app = phone::add(app);
    app.invoke_handler(tauri::generate_handler![
        saved,
        change,
        change_together,
        #[cfg(debug_assertions)]
        probe,
        add,
        undo,
        choose_section,
        choose_outline,
        open_site,
        sign_in,
        show_sign_in,
        cancel_sign_in,
        known_semesters,
        semesters,
        choose_semester,
        skip_setup,
        #[cfg(desktop)]
        finish_setup,
        leave_out_site,
        check,
        include_crowdmark,
        disconnect,
        days,
        set_event,
        skip_event,
        move_event,
        undo_event,
        dates,
        write_line,
        remind,
        note,
        set_note,
        money_lock,
        set_pin,
        unlock_money,
        finger,
        unlock_with_finger,
        shut_money,
        stay_open,
        money_view,
        money_act,
        money_undo,
        money_sooner,
        read_statement,
        preview_statement,
        save_statement,
        forget_money,
        quick,
        quick_spend,
        set_buttons,
        unspend,
        none_on,
        target,
        options,
        set_alerts,
        #[cfg(desktop)]
        open_at_login,
        note_versions,
        sync_state,
        sync_start,
        sync_invite,
        sync_join,
        sync_recover,
        sync_now,
        sync_devices,
        sync_remove,
        sync_leave,
        restore,
        start_over,
        forget_everything
    ])
    .build(tauri::generate_context!())
    .expect("error while starting Planner")
    .run(|_app, _event| {
        // Its icon in the Dock was pressed.
        #[cfg(target_os = "macos")]
        if let tauri::RunEvent::Reopen { .. } = _event {
            laptop::open_window(_app);
        }
    });
}

#[cfg(test)]
mod bench;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grades::Grade;
    use crate::merge::testing::*;
    use crate::own::Line;

    fn db() -> Connection {
        store::open(std::path::Path::new(":memory:"), &Key([0; 32])).unwrap()
    }

    fn term(code: &str) -> Term {
        Term::from_code(code).unwrap()
    }

    fn user(id: &str) -> User {
        User {
            id: id.into(),
            name: "Made".into(),
        }
    }

    /// Tauri refuses a command that is missing from either list, and the tests of
    /// the screens can't see that: they go around Tauri.
    #[test]
    fn the_window_may_use_every_command() {
        let between = |text: &'static str, from: &str, to: &str| {
            let rest = text.split_once(from).unwrap().1;
            rest.split_once(to).unwrap().0
        };
        let quoted = |text: &str| -> Vec<String> { text.split('"').skip(1).step_by(2).map(Into::into).collect() };
        let handled = between(include_str!("lib.rs"), "generate_handler![", "])");
        let mut handled: Vec<String> = handled
            .lines()
            .map(|l| l.trim().trim_end_matches(',').to_owned())
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .collect();
        let mut built = quoted(between(include_str!("../build.rs"), "commands(&[", "]"));
        let allowed = quoted(between(
            include_str!("../capabilities/main.json"),
            "\"permissions\": [",
            "]",
        ));
        let allowed = allowed.iter().filter_map(|p| p.strip_prefix("allow-"));
        let mut allowed: Vec<String> = allowed.map(|p| p.replace('-', "_")).collect();
        for list in [&mut handled, &mut built, &mut allowed] {
            list.sort();
        }
        assert_eq!(built, handled);
        assert_eq!(allowed, handled);
    }

    /// A new setting has to be thought about: it either travels or stays.
    #[test]
    fn it_is_decided_for_every_setting_whether_it_travels() {
        let code = [
            include_str!("lib.rs"),
            include_str!("notify.rs"),
            include_str!("lock.rs"),
            include_str!("sync.rs"),
        ];
        let stays = [
            "user",
            "files",
            "pin_wrong",
            "alerts_sent",
            "updates_told",
            "updates_waiting",
            "finger",
            "sync",
            "sites",
        ];
        let mut seen = 0;
        for name in [
            USER,
            LAST_CHECKED,
            CROWDMARK,
            CHOICES,
            SEMESTER,
            HIDDEN,
            LINES,
            COURSES,
            MEETINGS,
            SECTIONS,
            OUTLINES,
            REPORTS,
            PROBLEMS,
            SOURCES,
            GRADES,
            TARGETS,
            POSTS,
            FILES,
            AGREED,
            UNLISTED,
            READ,
            SITES,
            notify::PREFS,
            lock::PIN,
            lock::WRONG,
            lock::FINGER,
            notify::TOLD,
            notify::WAITING,
        ] {
            assert_ne!(planner_core::sync::shared(name), stays.contains(&name), "{name}");
            seen += 1;
        }
        // Those above, and two that only their own file knows.
        let consts = code.iter().flat_map(|c| c.lines()).filter(|l| {
            let l = l.trim_start_matches("pub ");
            l.starts_with("const ")
                && l.contains(": &str = \"")
                && !["--hidden", "planner.db", "planner:1:", "Other"]
                    .iter()
                    .any(|x| l.contains(&format!("\"{x}\"")))
        });
        assert_eq!(consts.count() + 1, seen + 2, "a setting is missing above");
    }

    /// A database with the winter chosen.
    pub fn winter() -> Connection {
        let db = db();
        claim(&db, &user("1"), false).unwrap();
        choose(&db, term("1271"), Choices::new()).unwrap();
        db
    }

    fn list(codes: &[&str], outline_problem: Option<session::Problem>) -> CourseList {
        CourseList {
            courses: courses::combine(
                vec![],
                codes
                    .iter()
                    .map(|c| outline_site::Listed {
                        codes: vec![c.to_string()],
                        title: "Made up".into(),
                        term: term("1271"),
                        path: None,
                        label: String::new(),
                    })
                    .collect(),
            ),
            outline_problem,
            crowdmark_problem: None,
            listed_at: Utc::now(),
        }
    }

    fn report(course: &str, outline: OutlineState, mentions: &[&str]) -> CourseReport {
        let mentions = mentions.iter().map(|m| m.to_string()).collect();
        CourseReport {
            course: course.into(),
            on_learn: courses::OnLearn::Open,
            found: 0,
            outline,
            outlines: vec![],
            yours: None,
            mentions,
            problems: vec![],
        }
    }

    fn read_outline() -> OutlineState {
        OutlineState::Read { found: 0, undated: 0 }
    }

    /// A check of CS 136 that found this in LEARN.
    pub fn result(deadlines: Vec<types::Deadline>) -> Check {
        Check {
            deadlines,
            outlines: vec![],
            courses: vec![report("CS 136", read_outline(), &[])],
            hidden: vec![],
            read: vec!["1271 CS 136".into()],
            list: list(&["CS 136", "STAT 230"], None),
            meetings: BTreeMap::new(),
            grades: BTreeMap::new(),
            posts: BTreeMap::new(),
            files: BTreeMap::new(),
            problems: vec![],
        }
    }

    pub fn check_all(db: &Connection, due: &str) -> Checked {
        let now = "2027-02-01T12:00:00Z".parse().unwrap();
        keep(
            db,
            term("1271"),
            &user("1"),
            result(vec![learn("1", "A3", due)]),
            now,
            true,
        )
        .unwrap()
    }

    #[test]
    fn a_thing_that_is_not_for_a_class_can_be_added() {
        let db = winter();
        check_all(&db, FEB3_LATE);
        let new = |course: &str| -> New {
            serde_json::from_str(&format!(
                r#"{{"course":"{course}","title":"Buy shoes","when":{{"day":"2027-02-05"}}}}"#
            ))
            .unwrap()
        };
        assert!(matches!(add_one(&db, &new("Gym")), Err(Failure::Changed)));
        let added = add_one(&db, &new(OTHER)).unwrap().saved;
        assert!(added
            .entries
            .iter()
            .any(|e| e.title == "Buy shoes" && e.course == OTHER));
        assert_eq!(added.courses, ["CS 136", "STAT 230"], "it is not a class");
    }

    fn act(db: &Connection, action: Action) -> Result<Done, Failure> {
        let e = read_saved(db).unwrap().entries.remove(0);
        change_one(db, &e.id, &e.mark, &action)
    }

    fn day(db: &Connection) -> String {
        read_saved(db).unwrap().entries[0]
            .when
            .as_ref()
            .unwrap()
            .day
            .format("%b %-d")
            .to_string()
    }

    #[test]
    fn an_extension_lasts_through_checks_restarts_and_semesters() {
        let file = std::env::temp_dir().join(format!("planner-app-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let open = || store::open(&file, &Key([0; 32])).unwrap();
        claim(&open(), &user("1"), false).unwrap();
        choose(&open(), term("1271"), Choices::new()).unwrap();
        assert!(check_all(&open(), FEB3_LATE).first);
        let done = act(&open(), Action::Extend("2027-02-08".parse().unwrap())).unwrap();
        assert_eq!(done.id.as_deref(), Some(done.saved.entries[0].id.as_str()));
        assert_eq!(day(&open()), "Feb 8");
        assert_eq!(check_all(&open(), FEB3_LATE).news, []);
        assert_eq!(day(&open()), "Feb 8");
        let news = check_all(&open(), FEB5_LATE).news;
        assert_eq!(news.iter().map(|n| n.kind).collect::<Vec<_>>(), [own::Kind::Clash]);
        assert_eq!(day(&open()), "Feb 8", "yours until you say otherwise");

        choose(&open(), term("1269"), Choices::new()).unwrap();
        assert_eq!(read_saved(&open()).unwrap().entries, []);
        choose(&open(), term("1271"), Choices::new()).unwrap();
        assert_eq!(day(&open()), "Feb 8");
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn every_change_can_be_undone_once() {
        let db = winter();
        check_all(&db, FEB3_LATE);
        let done = act(&db, Action::Delete).unwrap();
        assert!(done.saved.entries[0].gone);
        // A check in between changes nothing about that.
        check_all(&db, FEB3_LATE);
        assert!(!undo_one(&db, done.undo).unwrap().entries[0].gone);
        assert!(matches!(undo_one(&db, done.undo), Err(Failure::Changed)));
        let first = act(&db, Action::Extend("2027-02-08".parse().unwrap())).unwrap();
        let second = act(&db, Action::Extend("2027-02-10".parse().unwrap())).unwrap();
        assert!(
            matches!(undo_one(&db, first.undo), Err(Failure::Changed)),
            "only the last one"
        );
        undo_one(&db, second.undo).unwrap();
        assert_eq!(day(&db), "Feb 8");

        let new: New =
            serde_json::from_str(r#"{"course":"CS 136","title":"Read","when":{"day":"2027-02-02"}}"#).unwrap();
        let added = add_one(&db, &new).unwrap();
        assert_eq!((added.saved.entries.len(), added.id.is_some()), (2, true));
        assert_eq!(undo_one(&db, added.undo).unwrap().entries.len(), 1);
    }

    #[test]
    fn a_refused_change_saves_nothing() {
        let db = winter();
        assert!(matches!(
            change_one(&db, "x", "", &Action::Delete),
            Err(Failure::Changed)
        ));
        check_all(&db, FEB3_LATE);
        let before = read_saved(&db).unwrap();
        assert!(matches!(
            act(&db, Action::Extend("2027-05-08".parse().unwrap())),
            Err(Failure::BadDate)
        ));
        assert!(matches!(act(&db, Action::Keep), Err(Failure::Changed)));
        let e = &before.entries[0];
        assert!(matches!(
            change_one(&db, &e.id, "old", &Action::Ask("2027-02-08".parse().unwrap())),
            Err(Failure::Changed)
        ));
        assert_eq!(read_saved(&db).unwrap(), before);
        let nameless: New =
            serde_json::from_str(r#"{"course":"CS 136","title":" ","when":{"day":"2027-02-02"}}"#).unwrap();
        assert!(matches!(add_one(&db, &nameless), Err(Failure::NoName)));
        let db = self::db();
        assert!(matches!(
            change_one(&db, "x", "", &Action::Delete),
            Err(Failure::NoSemester)
        ));
    }

    #[test]
    fn only_the_four_sites_can_be_opened() {
        assert!(["LEARN", "Outline", "Odyssey", "Crowdmark"]
            .iter()
            .all(|s| site_address(s).is_some()));
        assert_eq!(site_address("https://evil.example"), None);
    }

    #[test]
    fn actions_are_read_as_the_window_sends_them() {
        let read = |text: &str| serde_json::from_str::<Action>(text).unwrap();
        let when = own::When {
            day: "2027-02-02".parse().unwrap(),
            time: Some("17:00".into()),
            until: None,
        };
        assert_eq!(
            read(r#"{"date":{"when":{"day":"2027-02-02","time":"17:00","until":null}}}"#),
            Action::Date {
                when: when.clone(),
                title: None,
                settle: false
            }
        );
        assert_eq!(
            read(r#"{"use":{"day":"2027-02-02","time":"17:00"}}"#),
            Action::Use(when)
        );
        assert_eq!(
            read(r#"{"write":{"what":"room","value":""}}"#),
            Action::Write {
                what: own::Fact::Room,
                value: "".into()
            }
        );
        assert_eq!(read(r#""end_extension""#), Action::EndExtension);
        assert_eq!(
            read(r#"{"extend":"2027-02-08"}"#),
            Action::Extend("2027-02-08".parse().unwrap())
        );
        assert_eq!(read(r#"{"later":true}"#), Action::Later(true));
        assert_eq!(read(r#"{"keep_written":"seat"}"#), Action::KeepWritten(own::Fact::Seat));
        assert_eq!(read(r#""put_back""#), Action::PutBack);
        assert_eq!(read(r#"{"done":true}"#), Action::Done(true));
    }

    #[test]
    fn another_students_deadlines_are_not_mixed_in() {
        let db = winter();
        store::set_setting(&db, CROWDMARK, "no").unwrap();
        check_all(&db, FEB3_LATE);
        act(&db, Action::Extend("2027-02-08".parse().unwrap())).unwrap();
        claim(&db, &user("1"), false).unwrap();
        assert!(matches!(
            claim(&db, &user("2"), false),
            Err(Failure::DifferentStudent(_))
        ));
        assert_eq!(day(&db), "Feb 8", "nothing is lost by asking");
        claim(&db, &user("2"), true).unwrap();
        choose(&db, term("1271"), Choices::new()).unwrap();
        let empty = read_saved(&db).unwrap();
        assert_eq!(
            (
                empty.entries.len(),
                empty.last_checked,
                empty.crowdmark,
                empty.reports.len()
            ),
            (0, None, Some(false), 0)
        );
        assert_eq!(store::mine(&db, "1271").unwrap(), []);
        // A check that began as the first student is not saved.
        let late = keep(
            &db,
            term("1271"),
            &user("1"),
            result(vec![learn("1", "A3", FEB3_LATE)]),
            Utc::now(),
            false,
        );
        assert!(matches!(late, Err(Failure::Changed)));
        assert_eq!(read_saved(&db).unwrap().entries, []);
    }

    #[test]
    fn several_changes_are_saved_and_undone_as_one() {
        let db = winter();
        let test = types::Deadline {
            sitting: Some(types::Sitting {
                room: Some("MC 4021".into()),
                ..Default::default()
            }),
            ..learn("1", "Midterm", FEB5_LATE)
        };
        keep(&db, term("1271"), &user("1"), result(vec![test]), Utc::now(), true).unwrap();
        let before = read_saved(&db).unwrap().entries;
        let e = &before[0];
        let write = |what, value: &str| Action::Write {
            what,
            value: value.into(),
        };
        let feb8: own::When = serde_json::from_str(r#"{"day":"2027-02-08","time":"19:00"}"#).unwrap();
        let move_it = Action::Date {
            when: feb8.clone(),
            title: None,
            settle: false,
        };
        let actions = [
            move_it,
            write(own::Fact::Room, "DC 1350"),
            write(own::Fact::Seat, "7"),
            write(own::Fact::Title, "Test 1"),
        ];
        let done = change_all(&db, &e.id, &e.mark, &actions).unwrap();
        let now = &done.saved.entries[0];
        assert_eq!(done.id.as_deref(), Some(now.id.as_str()));
        assert_eq!(
            (
                now.title.as_str(),
                now.when.clone(),
                now.room.as_deref(),
                now.seat.as_deref()
            ),
            ("Test 1", Some(feb8), Some("DC 1350"), Some("7"))
        );
        assert_eq!(undo_one(&db, done.undo).unwrap().entries, before);

        // Back to what the site says and on, with nothing kept in between.
        let back = [
            write(own::Fact::Room, "DC 1350"),
            write(own::Fact::Room, "MC 4021"),
            write(own::Fact::Seat, "7"),
        ];
        let done = change_all(&db, &e.id, &e.mark, &back).unwrap();
        assert_eq!(done.saved.entries[0].room.as_deref(), Some("MC 4021"));
        assert_eq!(done.saved.entries[0].seat.as_deref(), Some("7"));
        assert_eq!(undo_one(&db, done.undo).unwrap().entries, before);
    }

    #[test]
    fn a_row_and_one_of_its_days_are_never_changed_as_one() {
        let db = winter();
        let row = types::Deadline {
            source: types::Source::Outline,
            date_text: Some("Feb 3 and Mar 3".into()),
            due_at: None,
            ..learn("1", "Quizzes", FEB5_LATE)
        };
        keep(&db, term("1271"), &user("1"), result(vec![row]), Utc::now(), true).unwrap();
        let before = read_saved(&db).unwrap().entries;
        let e = &before[0];
        let day = Action::Date {
            when: serde_json::from_str(r#"{"day":"2027-02-03"}"#).unwrap(),
            title: None,
            settle: false,
        };
        // These are two things, and only one of them could be taken back.
        let both = change_all(&db, &e.id, &e.mark, &[Action::Worth(Some(5.0)), day.clone()]);
        assert!(matches!(both, Err(Failure::Changed)));
        assert_eq!(read_saved(&db).unwrap().entries, before);
        let done = change_all(&db, &e.id, &e.mark, &[day]).unwrap();
        let titles: Vec<&str> = done.saved.entries.iter().map(|e| e.title.as_str()).collect();
        assert_eq!(titles, ["Quizzes", "Quiz 1"]);
        assert_eq!(undo_one(&db, done.undo).unwrap().entries, before);
    }

    #[test]
    fn a_check_of_one_course_leaves_the_others_alone() {
        let db = winter();
        let stat = |due| types::Deadline {
            course: "STAT 230".into(),
            ..learn("2", "Quiz", due)
        };
        let both = Check {
            courses: vec![
                report("CS 136", read_outline(), &["Lab 1 is due Feb 3."]),
                report("STAT 230", OutlineState::Unknown, &[]),
            ],
            meetings: BTreeMap::from([("CS 136".into(), vec![])]),
            ..result(vec![learn("1", "A3", FEB3_LATE), stat(FEB3_LATE)])
        };
        keep(&db, term("1271"), &user("1"), both, Utc::now(), true).unwrap();
        let saved = read_saved(&db).unwrap();
        assert_eq!(
            (saved.entries.len(), saved.unread.clone(), saved.reports.len()),
            (3, vec!["STAT 230".to_owned()], 2)
        );
        let one = Check {
            courses: vec![report("STAT 230", OutlineState::NoDates, &[])],
            read: vec!["1271 STAT 230".into()],
            ..result(vec![stat(FEB5_LATE)])
        };
        let checked = keep(&db, term("1271"), &user("1"), one, Utc::now(), false).unwrap();
        assert_eq!(checked.news.len(), 1);
        assert_eq!((checked.saved.entries.len(), checked.saved.unread.len()), (3, 0));
        assert_eq!(
            checked.saved.last_checked, saved.last_checked,
            "not everything was checked"
        );
        assert_eq!(checked.saved.reports[1].outline, OutlineState::NoDates);
    }

    #[test]
    fn unclear_lines_last_until_the_outline_is_read_again() {
        let db = winter();
        let read = |lines: &[&str]| Check {
            courses: vec![report("CS 136", read_outline(), lines)],
            ..result(vec![])
        };
        let failed = || Check {
            courses: vec![report("CS 136", OutlineState::Unknown, &[])],
            ..result(vec![])
        };
        let titles = |c: Check| {
            let saved = keep(&db, term("1271"), &user("1"), c, Utc::now(), false).unwrap().saved;
            saved.entries.into_iter().map(|e| e.title).collect::<Vec<_>>()
        };
        assert_eq!(titles(read(&["Lab 1 is due Feb 3."])), ["Lab 1"]);
        assert_eq!(titles(failed()), ["Lab 1"]);
        assert_eq!(titles(read(&[])), Vec::<String>::new());
    }

    #[test]
    fn an_outline_that_gives_nothing_is_told_and_one_of_several_chosen() {
        let db = winter();
        let page = |n: u32| outline_site::Choice {
            id: format!("/viewer/view/a{n}"),
            label: format!("Section 00{n}, Made Up"),
        };
        let with = |outline, outlines, yours: Option<u32>| CourseReport {
            outlines,
            yours: yours.map(|n| page(n).id),
            ..report("CS 136", outline, &[])
        };
        let checked = |reports: Vec<CourseReport>| {
            let check = Check {
                courses: reports,
                ..result(vec![])
            };
            let saved = keep(&db, term("1271"), &user("1"), check, Utc::now(), true)
                .unwrap()
                .saved;
            let short = |o: Outlined| (o.course, o.state, o.choices.len(), o.chosen);
            saved.outlines.into_iter().map(short).collect::<Vec<_>>()
        };
        assert_eq!(
            checked(vec![
                report("CS 136", OutlineState::Missing, &[]),
                report("Made-up Club", OutlineState::Missing, &[]),
                report("MATH 239", read_outline(), &[]),
                report("PHYS 121", OutlineState::NoDates, &[]),
                report("STAT 230", OutlineState::Unknown, &[]),
            ]),
            [
                ("CS 136".to_owned(), HowRead::Missing, 0, None),
                ("PHYS 121".to_owned(), HowRead::Empty, 0, None),
            ]
        );
        let two = || vec![page(1), page(2)];
        let is = |state, chosen: Option<&str>| vec![("CS 136".to_owned(), state, 2, chosen.map(str::to_owned))];
        assert_eq!(
            checked(vec![with(OutlineState::Several(2), two(), None)]),
            is(HowRead::Several, None)
        );
        assert!(set_outline(&db, "CS 136", Some("/viewer/view/a9".into())).is_err());
        let state = |n: Option<u32>| {
            set_outline(&db, "CS 136", n.map(|n| page(n).id)).unwrap();
            read_saved(&db).unwrap().outlines[0].state
        };
        assert_eq!(state(Some(2)), HowRead::Unread);
        let yours = known(&db, term("1271"), vec![]).unwrap().outlines;
        assert_eq!(yours["CS 136"], page(2).id);
        let second = Some("/viewer/view/a2");
        assert_eq!(
            checked(vec![with(read_outline(), two(), Some(2))]),
            is(HowRead::Chosen, second)
        );
        // Changed, and taken back.
        assert_eq!(state(Some(1)), HowRead::Unread);
        assert_eq!(state(None), HowRead::Several);
        assert_eq!(state(Some(2)), HowRead::Chosen);
        // The question lasts while the site can't be read.
        state(None);
        let down = || vec![report("CS 136", OutlineState::Unknown, &[])];
        assert_eq!(checked(down()), is(HowRead::Several, None));
        assert_eq!(state(Some(2)), HowRead::Chosen);
        // Another one took its place.
        assert_eq!(
            checked(vec![with(OutlineState::Several(2), vec![page(1), page(3)], None)]),
            is(HowRead::Several, None)
        );
        state(None);
        assert!(known(&db, term("1271"), vec![]).unwrap().outlines.is_empty());
    }

    #[test]
    fn classes_need_a_section_if_there_are_several() {
        let db = winter();
        let meeting = |section: &str| Meeting {
            section: section.into(),
            kind: "LEC".into(),
            days: vec![1],
            dates: vec![("2027-01-06".parse().unwrap(), "2027-04-06".parse().unwrap())],
            from: "09:30".into(),
            until: "10:20".into(),
            room: None,
        };
        let meetings = BTreeMap::from([("CS 136".to_owned(), vec![meeting("001"), meeting("002")])]);
        let saved = keep(
            &db,
            term("1271"),
            &user("1"),
            Check {
                meetings,
                ..result(vec![])
            },
            Utc::now(),
            false,
        )
        .unwrap()
        .saved;
        assert_eq!((saved.lessons.len(), saved.sections.len()), (0, 1));
        set_section(&db, "CS 136", "LEC", Some("002".into())).unwrap();
        // A check that couldn't read the outline keeps the classes.
        let saved = keep(&db, term("1271"), &user("1"), result(vec![]), Utc::now(), false)
            .unwrap()
            .saved;
        assert_eq!(saved.lessons[0].meeting.section, "002");
        set_section(&db, "CS 136", "LEC", None).unwrap();
        assert_eq!(read_saved(&db).unwrap().lessons.len(), 0);
    }

    #[test]
    fn missing_class_times_are_named_and_leave_no_day_free() {
        let db = winter();
        let class = |section: &str, kind: &str, from: &str, until: &str| Meeting {
            section: section.into(),
            kind: kind.into(),
            days: vec![4],
            dates: vec![("2027-01-06".parse().unwrap(), "2027-04-06".parse().unwrap())],
            from: from.into(),
            until: until.into(),
            room: None,
        };
        let check = |meetings: &[(&str, Vec<Meeting>)]| Check {
            meetings: meetings.iter().map(|(c, m)| (c.to_string(), m.clone())).collect(),
            ..result(vec![])
        };
        let free = |day: &str| {
            let day = day.parse().unwrap();
            let items = days_between(&db, day, day, day).unwrap().remove(0).items;
            items.iter().filter(|i| i.title == "Free").count()
        };
        let mut two = vec![
            class("001", "LEC", "09:30", "10:20"),
            class("101", "TUT", "14:30", "15:20"),
        ];
        assert_eq!(read_saved(&db).unwrap().untimed, Vec::<String>::new(), "no courses yet");
        // One outline is out, the other isn't.
        let saved = check_at(&db, "01", check(&[("CS 136", two.clone())])).saved;
        assert_eq!((saved.untimed, free("2027-02-04")), (vec!["STAT 230".into()], 0));
        // Its outline has none, as with a course that is only online.
        let saved = check_at(&db, "02", check(&[("STAT 230", vec![])])).saved;
        assert_eq!((saved.untimed, free("2027-02-04")), (vec![], 1));
        // One of two tutorials.
        two.push(class("102", "TUT", "16:30", "17:20"));
        let saved = check_at(&db, "03", check(&[("CS 136", two.clone())])).saved;
        assert_eq!(saved.untimed, ["CS 136 TUT"]);
        two.push(class("002", "LEC", "11:30", "12:20"));
        let saved = check_at(&db, "04", check(&[("CS 136", two)])).saved;
        assert_eq!(saved.untimed, ["CS 136 LEC/TUT"]);
        // What is typed by hand is as good as an outline.
        let set = |text: &str| events::set(&db, None, "2027-01-07".parse().unwrap(), text, Utc::now()).unwrap();
        set("Study for CS 136 on Friday");
        assert_eq!(read_saved(&db).unwrap().untimed, ["CS 136 LEC/TUT"]);
        set("cs136 tutorial 4:30-5:20 pm weekly");
        assert_eq!(read_saved(&db).unwrap().untimed, Vec::<String>::new());
    }

    fn mark(title: &str, percent: f64, weight: Option<f64>) -> Grade {
        Grade {
            id: title.into(),
            course: "CS 136".into(),
            title: title.into(),
            shown: format!("{percent} %"),
            percent: Some(percent),
            weight,
            released: None,
            entry: None,
        }
    }

    fn with_marks(marks: Vec<Grade>) -> Check {
        Check {
            grades: BTreeMap::from([("CS 136".into(), marks)]),
            ..result(vec![learn("1", "A3", FEB3_LATE)])
        }
    }

    pub fn check_at(db: &Connection, day: &str, found: Check) -> Checked {
        let now = format!("2027-02-{day}T12:00:00Z").parse().unwrap();
        keep(db, term("1271"), &user("1"), found, now, true).unwrap()
    }

    #[test]
    fn new_marks_are_news_once() {
        let db = winter();
        assert!(check_at(&db, "01", with_marks(vec![mark("Quiz 1", 80.0, Some(4.0))])).first);
        assert_eq!(read_saved(&db).unwrap().updates, [], "at first everything is new");
        let both = || with_marks(vec![mark("Quiz 1", 80.0, Some(4.0)), mark("Quiz 2", 60.0, Some(4.0))]);
        check_at(&db, "02", both());
        check_at(&db, "03", both());
        let saved = read_saved(&db).unwrap();
        let told: Vec<_> = saved
            .updates
            .iter()
            .map(|u| (u.what.kind, u.what.title.as_str(), u.what.detail.as_deref()))
            .collect();
        assert_eq!(told, [(own::Kind::Graded, "Quiz 2", Some("60 %"))]);
        let s = saved.standings["CS 136"];
        assert_eq!((s.now.average, s.now.graded, s.target), (70.0, 8.0, 80.0));
        // A course whose marks could not be read keeps them.
        check_at(&db, "04", result(vec![]));
        assert_eq!(read_saved(&db).unwrap().grades.len(), 2);
    }

    #[test]
    fn what_is_typed_as_due_is_something_of_your_own() {
        let db = winter();
        let now = "2027-02-04T19:10:00Z".parse().unwrap();
        let day = |d: &str| format!("2027-{d}").parse::<NaiveDate>().unwrap();
        let write = |text: &str| write_event(&db, None, day("02-04"), text, now).unwrap();
        let own = || {
            let saved = read_saved(&db).unwrap();
            let mine = saved.entries.iter().filter(|e| !e.gone);
            let mine = mine.map(|e| format!("{} {}", e.title, e.when.as_ref().unwrap().day.format("%b %-d")));
            (mine.collect::<Vec<_>>().join(", "), saved.events.len())
        };
        let several = write("Reflection due every Friday until Feb 20");
        assert_eq!(
            own(),
            ("Reflection Feb 5, Reflection Feb 12, Reflection Feb 19".into(), 0)
        );
        assert_eq!(several.often.as_deref(), Some("weekly until Feb 20"));
        put_back(&db, &several.undo, now).unwrap();
        assert_eq!(own(), (String::new(), 0));
        // Nothing can be handed in outside the term, so it is written down.
        let later = write("Passport renewal due Jun 3");
        assert_eq!(
            (later.title.as_str(), own()),
            ("Passport renewal due", (String::new(), 1))
        );
        assert_eq!(later.when.unwrap().day, day("06-03"));
        // Without a term too.
        let empty = super::tests::db();
        let done = write_event(&empty, None, day("02-04"), "Essay due Friday 5 pm", now).unwrap();
        assert_eq!((done.saved.events.len(), done.when.unwrap().day), (1, day("02-05")));
    }

    #[test]
    fn the_outline_says_what_a_mark_is_worth_if_learn_does_not() {
        let db = winter();
        let worth = types::Deadline {
            weight: Some("20%".into()),
            ..learn("1", "Quiz 01", FEB3_LATE)
        };
        let found = Check {
            grades: BTreeMap::from([(
                "CS 136".into(),
                vec![mark("quiz 1", 80.0, None), mark("Lab", 50.0, None)],
            )]),
            ..result(vec![worth])
        };
        let saved = check_at(&db, "01", found).saved;
        assert_eq!(
            saved.grades.iter().map(|g| g.weight).collect::<Vec<_>>(),
            [Some(20.0), None]
        );
        set_target(&db, "CS 136", 90.0).unwrap();
        let s = read_saved(&db).unwrap().standings["CS 136"];
        assert_eq!(
            (s.now.average, s.now.graded, s.target, s.needed),
            (80.0, 20.0, 90.0, Some(92.5))
        );
    }

    #[test]
    fn a_mark_finishes_what_was_due() {
        let db = winter();
        let found = || Check {
            grades: BTreeMap::from([(
                "CS 136".into(),
                vec![
                    mark("Quiz 1", 80.0, None),
                    mark("Quiz 2", 0.0, None),
                    mark("Project", 70.0, None),
                ],
            )]),
            ..result(vec![
                learn("1", "Quiz 1", FEB3_LATE),
                learn("2", "Quiz 2", FEB3_LATE),
                // The mark may be for its proposal.
                learn("3", "Project", FEB5_LATE),
                outline("4", "Midterm", Some(FEB3_LATE)),
            ])
        };
        let done = |db: &Connection| -> Vec<String> {
            let entries = read_saved(db).unwrap().entries.into_iter();
            entries.filter(|e| e.done).map(|e| e.title).collect()
        };
        check_at(&db, "02", found());
        assert_eq!(done(&db), Vec::<String>::new());
        check_at(&db, "05", found());
        assert_eq!(done(&db), ["Quiz 1"], "nothing was handed in for a mark of 0");
        // You know better.
        act(&db, Action::Done(false)).unwrap();
        check_at(&db, "05", found());
        assert_eq!(done(&db), Vec::<String>::new());
    }

    #[test]
    fn your_marks_and_what_they_count_come_first() {
        let db = winter();
        let quiz = |n: u8| types::Deadline {
            weight: Some("10%, shared by Quizzes 1-5".into()),
            ..learn(&n.to_string(), &format!("Quiz {n}"), FEB3_LATE)
        };
        let found = Check {
            grades: BTreeMap::from([("CS 136".into(), vec![mark("Quiz 1", 80.0, None)])]),
            ..result(vec![quiz(1), quiz(2)])
        };
        let saved = check_at(&db, "01", found).saved;
        assert!(saved.standings.is_empty(), "nobody knows what one quiz is worth");
        let write = |title: &str, action: Action| {
            let e = read_saved(&db).unwrap().entries.into_iter().find(|e| e.title == title);
            let e = e.unwrap();
            change_one(&db, &e.id, &e.mark, &action).unwrap();
        };
        for title in ["Quiz 1", "Quiz 2"] {
            write(title, Action::Worth(Some(2.0)));
        }
        write("Quiz 2", Action::Mark(Some(60.0)));
        let list = || {
            let grades = read_saved(&db).unwrap().grades;
            let one = |g: Grade| (g.title, g.shown, g.percent, g.weight, g.entry.is_some());
            grades.into_iter().map(one).collect::<Vec<_>>()
        };
        let quiz_2 = ("Quiz 2".to_owned(), "60%".to_owned(), Some(60.0), Some(2.0), true);
        assert_eq!(
            list(),
            [
                ("Quiz 1".to_owned(), "80 %".to_owned(), Some(80.0), Some(2.0), true),
                quiz_2.clone()
            ]
        );
        let s = read_saved(&db).unwrap().standings["CS 136"];
        assert_eq!((s.now.average, s.now.graded), (70.0, 4.0));
        // The site's mark is wrong, and it doesn't count.
        write("Quiz 1", Action::Mark(Some(90.0)));
        write("Quiz 1", Action::Worth(Some(0.0)));
        assert_eq!(
            list(),
            [
                ("Quiz 1".to_owned(), "90%".to_owned(), Some(90.0), Some(0.0), true),
                quiz_2
            ]
        );
        assert_eq!(read_saved(&db).unwrap().standings["CS 136"].now.average, 60.0);
    }

    #[test]
    fn updates_say_what_changed() {
        let db = winter();
        check_all(&db, FEB3_LATE);
        check_all(&db, FEB5_LATE);
        let u = read_saved(&db).unwrap().updates.remove(0).what;
        let day = |w: Option<own::When>| w.unwrap().day.format("%b %-d").to_string();
        assert_eq!(
            (u.kind, u.title.as_str(), day(u.was), day(u.now)),
            (own::Kind::Moved, "A3", "Feb 3".into(), "Feb 5".into())
        );
    }

    #[test]
    fn signed_out_midway_keeps_everything() {
        let db = winter();
        let stat = types::Deadline {
            course: "STAT 230".into(),
            ..learn("2", "Quiz", FEB5_LATE)
        };
        let both = Check {
            courses: vec![
                report("CS 136", read_outline(), &[]),
                report("STAT 230", read_outline(), &[]),
            ],
            ..result(vec![learn("1", "A3", FEB5_LATE), stat])
        };
        check_at(&db, "01", both);
        let trouble = |part| Trouble {
            part,
            problem: session::Problem::SignedOut,
        };
        let half = Check {
            courses: vec![
                report("CS 136", read_outline(), &[]),
                CourseReport {
                    problems: vec![trouble(Part::Assignments)],
                    ..report("STAT 230", OutlineState::Unknown, &[])
                },
            ],
            read: vec![],
            problems: vec![trouble(Part::Calendar)],
            ..result(vec![learn("1", "A3", FEB5_LATE), learn("3", "A4", FEB5_LATE)])
        };
        let saved = check_at(&db, "02", half).saved;
        assert_eq!(saved.entries.len(), 3);
        assert!(saved.entries.iter().all(|e| !e.unlisted));
        let of = |saved: &Saved, site: &str| {
            let s = saved.sources.iter().find(|s| s.site == site).unwrap().clone();
            (s.checked.map(|t| t.format("%b %-d").to_string()), s.problem)
        };
        assert_eq!(
            of(&saved, "LEARN"),
            (Some("Feb 1".into()), Some(session::Problem::SignedOut))
        );
        assert_eq!(of(&saved, "Outline"), (Some("Feb 2".into()), None));
        // When not even the course list can be read.
        note_failure(&db, session::Problem::Offline).unwrap();
        assert_eq!(
            of(&read_saved(&db).unwrap(), "LEARN"),
            (Some("Feb 1".into()), Some(session::Problem::Offline))
        );
    }

    #[test]
    fn when_a_site_was_first_read_is_kept() {
        let db = winter();
        let down = Trouble {
            part: Part::Odyssey,
            problem: session::Problem::Down,
        };
        let first = |day, problems: &[Trouble]| {
            let found = Check {
                problems: problems.to_vec(),
                ..result(vec![])
            };
            let sources = check_at(&db, day, found).saved.sources;
            let day = |s: &SourceState| s.first.map(|t| t.format("%b %-d").to_string());
            (day(&sources[0]), day(&sources[2]))
        };
        let feb = |day: u8| Some(format!("Feb {day}"));
        assert_eq!(first("01", std::slice::from_ref(&down)), (feb(1), None));
        assert_eq!(first("02", &[]), (feb(1), feb(2)));
        assert_eq!(first("03", &[]), (feb(1), feb(2)));
        // An earlier version of the app didn't write it down.
        let mut old: Vec<serde_json::Value> = json_setting(&db, "sources 1271").unwrap();
        old.iter_mut()
            .for_each(|s| drop(s.as_object_mut().unwrap().remove("first")));
        set_json(&db, "sources 1271", &old).unwrap();
        assert_eq!(first("04", &[]), (None, None));
    }

    fn trouble(part: Part, problem: session::Problem) -> Trouble {
        Trouble { part, problem }
    }

    const OUT: session::Problem = session::Problem::SignedOut;

    #[test]
    fn a_site_that_was_never_used_can_be_left_out() {
        let db = winter();
        store::set_setting(&db, CROWDMARK, "yes").unwrap();
        let check = |day, out: &[Part]| {
            let found = Check {
                problems: out.iter().map(|p| trouble(*p, OUT)).collect(),
                ..result(vec![])
            };
            check_at(&db, day, found).saved.sources
        };
        let left_out = |sources: &[SourceState]| {
            let of = sources.iter().filter(|s| s.left_out);
            of.map(|s| s.site.clone()).collect::<Vec<_>>().join(", ")
        };
        let all = [Part::Outline, Part::Odyssey, Part::Crowdmark];
        let sources = check("01", &all);
        // Crowdmark is only read once you signed in to it.
        assert_eq!((sources.len(), left_out(&sources).as_str()), (4, "Outline, Odyssey"));
        assert_eq!(
            background::signed_out(&sources),
            ["Crowdmark"],
            "no alert for the others"
        );
        leave_out(&db, "Odyssey", true).unwrap();
        assert_eq!(left_out(&read_saved(&db).unwrap().sources), "Outline");
        assert_eq!(check("02", &all).len(), 3);
        leave_out(&db, "Odyssey", false).unwrap();
        assert_eq!(left_out(&read_saved(&db).unwrap().sources), "Outline, Odyssey");
        leave_out(&db, "Odyssey", true).unwrap();
        // You signed in after all, and a sign-in ends some day.
        assert_eq!(left_out(&check("03", &[])), "");
        let sources = check("04", &all);
        assert_eq!((sources.len(), left_out(&sources).as_str()), (4, ""));
        assert_eq!(background::signed_out(&sources).len(), 3);
        // Also in the next semester, when nothing was read yet.
        choose(&db, term("1275"), Choices::new()).unwrap();
        let found = Check {
            problems: all.iter().map(|p| trouble(*p, OUT)).collect(),
            ..result(vec![])
        };
        let now = "2027-05-03T12:00:00Z".parse().unwrap();
        let spring = keep(&db, term("1275"), &user("1"), found, now, true).unwrap().saved;
        assert_eq!(background::signed_out(&spring.sources).len(), 3);

        leave_out(&db, "Crowdmark", true).unwrap();
        assert_eq!(read_saved(&db).unwrap().crowdmark, Some(false));
        leave_out(&db, "Crowdmark", false).unwrap();
        assert_eq!(read_saved(&db).unwrap().crowdmark, None);
    }

    #[test]
    fn first_news_do_not_wait_for_the_outline_site() {
        let check = |db: &Connection, day, outline: Option<session::Problem>, learned: &[&str], outlined: &[&str]| {
            let state = if outline.is_some() {
                OutlineState::Unknown
            } else {
                read_outline()
            };
            let of = |n: &str, source| types::Deadline {
                source,
                ..learn(n, n, FEB5_LATE)
            };
            let found = Check {
                courses: vec![report("CS 136", state, &[])],
                outlines: outlined.iter().map(|n| of(n, types::Source::Outline)).collect(),
                meetings: outline
                    .is_none()
                    .then(|| ("CS 136".into(), vec![]))
                    .into_iter()
                    .collect(),
                read: if outline.is_some() {
                    vec![]
                } else {
                    vec!["1271 CS 136".into()]
                },
                problems: outline.map(|p| trouble(Part::Outline, p)).into_iter().collect(),
                ..result(learned.iter().map(|n| of(n, types::Source::LearnDropbox)).collect())
            };
            let told = check_at(db, day, found).updates_now;
            told.into_iter().map(|h| h.title).collect::<Vec<_>>()
        };
        let db = winter();
        let none: [&str; 0] = [];
        // Nobody signed in to it, and LEARN had nothing yet.
        assert_eq!(check(&db, "01", Some(OUT), &[], &[]), none);
        assert_eq!(check(&db, "02", Some(OUT), &["Quiz 1"], &[]), ["Quiz 1"]);
        // All that it has is new when it is read for the first time, but no news.
        assert_eq!(check(&db, "03", None, &["Quiz 1"], &["Essay", "Report"]), none);
        assert_eq!(
            check(&db, "04", None, &["Quiz 1"], &["Essay", "Report", "Talk"]),
            ["Talk"]
        );
        // What came while the site was down is news as well.
        assert_eq!(check(&db, "05", Some(session::Problem::Down), &["Quiz 1"], &[]), none);
        assert_eq!(
            check(&db, "06", None, &["Quiz 1"], &["Essay", "Report", "Talk", "Lab"]),
            ["Lab"]
        );
        // If nothing can be said yet, it waits.
        let db = winter();
        assert_eq!(check(&db, "01", Some(session::Problem::Down), &[], &[]), none);
        assert_eq!(check(&db, "02", None, &["Quiz 1"], &[]), none);
    }

    /// Whether there is time between two things on that day.
    fn is_free(db: &Connection, day: &str) -> bool {
        let day = day.parse().unwrap();
        for text in ["Dentist 9-10 am", "Gym 2-3 pm"] {
            events::set(db, None, day, text, Utc::now()).unwrap();
        }
        let items = &days_between(db, day, day, day).unwrap()[0].items;
        items.iter().any(|i| i.kind == day::Kind::Free)
    }

    #[test]
    fn a_semester_without_courses_is_quiet() {
        let db = winter();
        let two = [
            trouble(Part::Calendar, OUT),
            trouble(Part::Odyssey, session::Problem::Down),
        ];
        let found = Check {
            problems: two.into(),
            ..result(vec![])
        };
        check_at(&db, "01", found);
        let now = "2027-02-04T18:00:00Z".parse().unwrap();
        let saved = read_saved(&db).unwrap();
        assert!(!saved.no_courses && saved.courses.len() == 2);
        assert!(background::not_read(&saved, false, now).is_some() && background::ready(&db));
        choose(&db, term("1271"), Choices::from([(courses::none(term("1271")), true)])).unwrap();
        let saved = read_saved(&db).unwrap();
        assert!(saved.no_courses && is_free(&db, "2027-02-09"));
        assert_eq!(
            (saved.courses.len(), saved.untimed.len(), saved.sources.len()),
            (0, 0, 0)
        );
        assert_eq!(background::not_read(&saved, false, now), None);
        assert!(!background::ready(&db), "nothing to check");
        choose(&db, term("1271"), Choices::from([(courses::none(term("1271")), false)])).unwrap();
        assert_eq!(read_saved(&db).unwrap().courses.len(), 2);
    }

    #[test]
    fn a_newer_semester_is_still_known_after_a_restart() {
        let db = winter();
        check_at(&db, "01", result(vec![]));
        assert_eq!(read_saved(&db).unwrap().newer, None);
        let mut next = result(vec![]);
        next.list.courses.extend(list(&["CS 246"], None).courses);
        next.list.courses.last_mut().unwrap().term = term("1275").into();
        check_at(&db, "02", next);
        assert_eq!(read_saved(&db).unwrap().newer, Some(term("1275")));
    }

    #[test]
    fn set_up_can_be_skipped() {
        let db = db();
        let now = "2026-12-30T18:00:00Z".parse().unwrap();
        skip(&db, None, now).unwrap();
        let saved = read_saved(&db).unwrap();
        assert_eq!((saved.semester, saved.courses.len()), (Some(term("1271")), 0));
        assert!(!saved.no_courses, "it still has to be asked");
        assert!(!is_free(&db, "2027-01-06"));
        // An item of your own can be written already.
        let new = r#"{"course":"Other","title":"Buy books","when":{"day":"2027-01-05","time":null,"until":null}}"#;
        let new: New = serde_json::from_str(new).unwrap();
        assert_eq!(add_one(&db, &new).unwrap().saved.entries.len(), 1);
        // What was chosen stays.
        choose(&db, term("1275"), Choices::new()).unwrap();
        skip(&db, Some(term("1271")), now).unwrap();
        assert_eq!(semester(&db).unwrap(), Some(term("1275")));
    }

    #[test]
    fn a_refused_extra_is_not_a_problem_of_the_site() {
        let db = winter();
        let found = Check {
            courses: vec![CourseReport {
                problems: vec![Trouble {
                    part: Part::Grades,
                    problem: session::Problem::Refused,
                }],
                ..report("CS 136", read_outline(), &[])
            }],
            ..result(vec![])
        };
        let saved = check_at(&db, "01", found).saved;
        assert_eq!(
            (saved.sources[0].problem, saved.sources[0].missing.as_slice()),
            (None, &[Part::Grades][..])
        );
    }

    #[test]
    fn gone_from_its_site_is_marked() {
        let db = winter();
        check_at(
            &db,
            "01",
            result(vec![
                learn("1", "A3", FEB5_LATE),
                learn("2", "A2", "2027-01-20T12:00:00Z"),
                types::Deadline {
                    due_at: None,
                    closes_at: at("2027-01-20T12:00:00Z"),
                    ..learn("3", "A1", FEB5_LATE)
                },
            ]),
        );
        let unlisted = |db: &Connection| -> Vec<String> {
            read_saved(db)
                .unwrap()
                .entries
                .into_iter()
                .filter(|e| e.unlisted)
                .map(|e| e.title)
                .collect()
        };
        // Not read completely.
        check_at(
            &db,
            "02",
            Check {
                read: vec![],
                ..result(vec![])
            },
        );
        assert_eq!(unlisted(&db), Vec::<String>::new());
        check_at(&db, "02", result(vec![]));
        assert_eq!(unlisted(&db), ["A3"], "what is over leaves by itself");
        check_at(&db, "03", result(vec![learn("1", "A3", FEB5_LATE)]));
        assert_eq!(unlisted(&db), Vec::<String>::new());
    }

    /// A check of CS 136 whose outline has these, with a day of February each.
    fn outlined_at(db: &Connection, day: &str, state: OutlineState, items: &[(&str, &str)]) -> Saved {
        let items = items.iter().map(|(title, day)| {
            let at = format!("2027-02-{day}T05:00:00Z");
            merge::testing::outline(&format!("1271/{title}"), title, Some(&at))
        });
        let found = Check {
            outlines: items.collect(),
            courses: vec![report("CS 136", state, &[])],
            ..result(vec![learn("1", "A3", FEB5_LATE)])
        };
        check_at(db, day, found).saved
    }

    #[test]
    fn what_an_outline_stops_listing_stays_and_is_told_once() {
        let db = winter();
        let read = |day, items: &[(&str, &str)]| outlined_at(&db, day, read_outline(), items);
        let all = |saved: &Saved| {
            let mut all: Vec<_> = saved.entries.iter().map(|e| (e.title.clone(), e.unlisted)).collect();
            all.sort();
            all
        };
        let gone = |saved: &Saved| {
            let told = saved
                .updates
                .iter()
                .filter(|u| u.what.detail.as_deref() == Some("Not listed"));
            told.map(|u| u.what.title.clone()).collect::<Vec<_>>()
        };
        let is = |list: &[(&str, bool)]| list.iter().map(|(t, u)| (t.to_string(), *u)).collect::<Vec<_>>();
        read("01", &[("Essay", "20"), ("Poster", "22"), ("Assignment 4", "24")]);

        // Nobody looked, so nothing is known.
        for state in [OutlineState::Unknown, OutlineState::Missing, OutlineState::Several(2)] {
            let saved = outlined_at(&db, "02", state, &[]);
            assert_eq!(
                all(&saved).iter().filter(|(_, unlisted)| *unlisted).count(),
                0,
                "{state:?}"
            );
        }
        // One left it, and one is written in another way.
        let saved = read("03", &[("Poster", "22"), ("Assignment #4", "24")]);
        let left = [
            ("A3", false),
            ("Assignment #4", false),
            ("Essay", true),
            ("Poster", false),
        ];
        assert_eq!((all(&saved), gone(&saved)), (is(&left), vec!["Essay".to_owned()]));
        let essay = saved.entries.iter().find(|e| e.title == "Essay").unwrap();
        assert!(essay.when.is_some());
        let saved = read("04", &[("Poster", "22"), ("Assignment #4", "24")]);
        assert_eq!((all(&saved), gone(&saved).len()), (is(&left), 1), "told once");
        let saved = read("05", &[("Essay", "20"), ("Poster", "22"), ("Assignment #4", "24")]);
        assert!(all(&saved).iter().all(|(_, unlisted)| !unlisted));

        // What is done or deleted needs no word.
        let act = |title: &str, action| {
            let entries = read_saved(&db).unwrap().entries;
            let e = entries.iter().find(|e| e.title == title).unwrap();
            change_one(&db, &e.id, &e.mark, &action).unwrap();
        };
        act("Essay", Action::Done(true));
        act("Poster", Action::Delete);
        assert_eq!(gone(&read("06", &[("Assignment #4", "24")])).len(), 1);
    }

    #[test]
    fn what_only_the_other_outline_had_goes_with_it() {
        let db = winter();
        let page = |n: u32| outline_site::Choice {
            id: format!("/viewer/view/a{n}"),
            label: format!("Section 00{n}, Made Up"),
        };
        let read = |yours: u32, title: &str| {
            let course = CourseReport {
                outlines: vec![page(1), page(2)],
                yours: Some(page(yours).id),
                ..report("CS 136", read_outline(), &[])
            };
            let found = Check {
                outlines: vec![
                    merge::testing::outline("1271/Essay", "Essay", Some(FEB5_DAY)),
                    merge::testing::outline(&format!("1271/{title}"), title, Some(FEB5_DAY)),
                ],
                courses: vec![course],
                ..result(vec![])
            };
            let saved = keep(
                &db,
                term("1271"),
                &user("1"),
                found,
                "2027-02-01T12:00:00Z".parse().unwrap(),
                false,
            );
            let mut titles: Vec<_> = saved
                .unwrap()
                .saved
                .entries
                .into_iter()
                .map(|e| (e.title, e.unlisted))
                .collect();
            titles.sort();
            titles
        };
        let is = |list: &[(&str, bool)]| list.iter().map(|(t, u)| (t.to_string(), *u)).collect::<Vec<_>>();
        assert_eq!(read(1, "Poster"), is(&[("Essay", false), ("Poster", false)]));
        // Another section's, so it was never yours.
        assert_eq!(read(2, "Speech"), is(&[("Essay", false), ("Speech", false)]));
        // The same outline without it is another matter.
        assert_eq!(
            read(2, "Debate"),
            is(&[("Debate", false), ("Essay", false), ("Speech", true)])
        );
    }

    #[test]
    fn announcements_and_pdfs_ask_too() {
        let db = winter();
        let pdf = |id, lines: &[&str], unreadable| check::PdfRead {
            id,
            title: format!("Week {id}"),
            changed: None,
            lines: lines.iter().map(|l| l.to_string()).collect(),
            unreadable,
            reader: check::READER,
        };
        let found = || Check {
            posts: BTreeMap::from([(
                "CS 136".into(),
                vec![Line::new("Quiz 2 is on February 9.", "Announcement, Feb 1")],
            )]),
            files: BTreeMap::from([(
                "CS 136".into(),
                vec![pdf(1, &["Lab 3 is due February 10"], false), pdf(2, &[], true)],
            )]),
            ..result(vec![])
        };
        let saved = check_at(&db, "01", found()).saved;
        let mut asked: Vec<_> = saved.entries.iter().map(|e| e.from.clone().unwrap()).collect();
        asked.sort();
        assert_eq!(asked, ["Announcement, Feb 1", "Week 1"]);
        assert_eq!(saved.unreadable, [("CS 136".to_owned(), "Week 2".to_owned())]);
        // Neither could be read this time.
        assert_eq!(check_at(&db, "02", result(vec![])).saved.entries.len(), 2);
        let known = known(&db, term("1271"), vec![]).unwrap();
        assert_eq!(known.files["CS 136"].len(), 2);
    }

    /// A check in which this was announced on February 1.
    fn announced(due: &str, says: &str) -> Check {
        let line = Line {
            posted: Some("2027-02-01".parse().unwrap()),
            ..Line::new(says, "Announcement, Feb 1")
        };
        Check {
            posts: BTreeMap::from([("CS 136".into(), vec![line])]),
            ..result(vec![learn("1", "A3", due)])
        }
    }

    #[test]
    fn what_was_announced_is_told_and_answered() {
        let db = winter();
        check_all(&db, FEB3_LATE);
        let says = "A3 is extended to February 5.";
        let saved = check_at(&db, "02", announced(FEB3_LATE, says)).saved;
        let asked = |saved: &Saved| {
            let mut needs = saved.entries.iter().filter_map(|e| e.need.as_ref());
            needs.any(|n| n.noted.is_empty())
        };
        assert_eq!((saved.entries[0].told[0].says.as_str(), asked(&saved)), (says, false));
        let u = &saved.updates[0].what;
        let day = |w: &Option<own::When>| w.as_ref().unwrap().day.format("%b %-d").to_string();
        assert_eq!(
            (u.kind, day(&u.was), day(&u.now)),
            (own::Kind::Two, "Feb 3".into(), "Feb 5".into())
        );
        // It is told once, and the site may give the new day later.
        assert_eq!(check_at(&db, "03", announced(FEB3_LATE, says)).updates_now, []);
        let saved = check_at(&db, "03", announced(FEB5_LATE, says)).saved;
        assert_eq!(saved.entries[0].told, []);
        // If it moves again, the announcement is old.
        let saved = check_at(&db, "04", announced("2027-02-09T04:59:00Z", says)).saved;
        assert_eq!((&saved.entries[0].told, asked(&saved)), (&vec![], false));
    }

    #[test]
    fn a_change_that_the_site_has_made_is_not_asked_about() {
        let db = winter();
        check_all(&db, FEB3_LATE);
        let says = "The deadline of A3 has changed. See LEARN.";
        let c = check_at(&db, "02", announced(FEB5_LATE, says));
        assert_eq!(
            c.updates_now.iter().map(|u| u.kind).collect::<Vec<_>>(),
            [own::Kind::Moved]
        );
        assert_eq!(c.saved.entries[0].told, []);
        let db = winter();
        check_all(&db, FEB3_LATE);
        let c = check_at(&db, "02", announced(FEB3_LATE, says));
        let told = (c.updates_now[0].kind, c.updates_now[0].detail.as_deref());
        assert_eq!(
            (told, c.saved.entries[0].told.len()),
            ((own::Kind::Place, Some("Changed")), 1)
        );
        assert_eq!(
            check_at(&db, "04", announced(FEB5_LATE, says)).saved.entries[0].told,
            []
        );
    }

    #[test]
    fn hidden_courses_are_kept_but_not_shown() {
        let db = winter();
        check_all(&db, FEB3_LATE);
        store::set_setting(&db, &of(term("1271"), HIDDEN), r#"["CS 136"]"#).unwrap();
        let saved = read_saved(&db).unwrap();
        assert_eq!(
            (saved.entries.len(), saved.courses, saved.reports.len()),
            (0, vec!["STAT 230".to_owned()], 0)
        );
        assert_eq!(store::load(&db, "1271").unwrap().len(), 1);
    }

    #[test]
    fn a_course_that_is_gone_stays_listed_while_it_has_work() {
        let db = winter();
        let stat = types::Deadline {
            course: "STAT 230".into(),
            ..learn("2", "Quiz 1", FEB5_LATE)
        };
        let found = |here: &[&str]| Check {
            list: list(here, None),
            ..result(vec![learn("1", "A3", FEB3_LATE)])
        };
        let mut first = found(&["CS 136", "MATH 138", "STAT 230"]);
        first.deadlines.push(stat);
        check_at(&db, "01", first);
        let listed = |db: &Connection| -> Vec<(String, bool, bool)> {
            let list = json_setting::<Option<CourseList>>(db, COURSES).unwrap().unwrap();
            let all = courses::semesters(&list, &json_setting(db, CHOICES).unwrap(), Utc::now());
            let winter = all.semesters.into_iter().find(|s| s.term == term("1271")).unwrap();
            winter
                .courses
                .into_iter()
                .map(|c| (c.code, c.gone, c.checked))
                .collect()
        };
        let all = |gone, checked| {
            vec![
                ("CS 136".to_owned(), false, true),
                ("STAT 230".to_owned(), gone, checked),
            ]
        };
        check_at(&db, "02", found(&["CS 136"]));
        assert_eq!(listed(&db), all(true, true), "MATH 138 had nothing");
        assert_eq!(read_saved(&db).unwrap().entries.len(), 2);

        choose(&db, term("1271"), Choices::from([("1271 STAT 230".into(), false)])).unwrap();
        for day in ["03", "04"] {
            assert_eq!(read_saved(&db).unwrap().entries.len(), 1);
            check_at(&db, day, found(&["CS 136"]));
        }
        assert_eq!(listed(&db), all(true, false));
        check_at(&db, "05", found(&["CS 136", "STAT 230"]));
        assert_eq!(listed(&db), all(false, false));
    }

    #[test]
    fn choosing_other_courses_needs_only_what_is_missing() {
        let db = db();
        let winter = term("1271");
        save_list(&db, &list(&["CS 136", "STAT 230"], None)).unwrap();
        // A worse list doesn't replace it.
        save_list(&db, &list(&["CS 136"], Some(session::Problem::Down))).unwrap();
        store::save(&db, "1271", &merge::merge(vec![learn("1", "A3", FEB3_LATE)], vec![])).unwrap();
        set_json(&db, &of(winter, READ), &["1271 CS 136"]).unwrap();

        let tick = |cs, stat| {
            choose(
                &db,
                winter,
                Choices::from([("1271 CS 136".into(), cs), ("1271 STAT 230".into(), stat)]),
            )
            .unwrap();
            let saved = read_saved(&db).unwrap();
            (saved.entries.len(), saved.unread)
        };
        assert_eq!(tick(true, true), (1, vec!["STAT 230".to_owned()]));
        assert_eq!(tick(true, false), (1, vec![]));
        assert_eq!(tick(false, false), (0, vec![]), "hidden at once");
        assert_eq!(tick(true, false), (1, vec![]), "and back without reading it again");
    }
}
