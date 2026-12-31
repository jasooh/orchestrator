//! One whole check of a semester: every chosen course, every part, and
//! Crowdmark.

use std::{
    collections::{BTreeMap, BTreeSet},
    future::Future,
    sync::OnceLock,
};

use chrono::{DateTime, Days, Utc};
use chrono_tz::America::Toronto;
use futures_util::{stream, FutureExt, StreamExt};
use serde::{Deserialize, Serialize};
use tauri::Url;

use crate::access::Access;
use crate::courses::{add_crowdmark, combine, hidden, suggested, Choices, Course, CourseList, OnLearn};
use crate::crowdmark::{self, Enrolled};
use crate::grades::Grade;
use crate::learn::{Announcement, Course as Unit, Learn, PdfTopic};
use crate::lessons::{Meeting, Sections};
use crate::odyssey;
use crate::outline_site::{self, Listed};
use crate::own::Line;
use crate::session::{whoami, Problem};
use crate::term::Term;
use crate::types::{Deadline, Source, UNSURE};
use crate::{dated, pdf};

/// Courses asked about at the same time, to go easy on LEARN.
const AT_ONCE: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Part {
    Assignments,
    Quizzes,
    Calendar,
    Content,
    Outline,
    Crowdmark,
    Odyssey,
    Submissions,
    Grades,
    Announcements,
    Files,
}

impl Part {
    /// Not every course has these, and a course counts as read without them.
    pub fn is_extra(self) -> bool {
        matches!(
            self,
            Part::Submissions | Part::Grades | Part::Announcements | Part::Files
        )
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Trouble {
    pub part: Part,
    pub problem: Problem,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum OutlineState {
    /// Read, with this many items. Some may have no date yet.
    Read { found: usize, undated: usize },
    /// It gives no dates or marks.
    NoDates,
    /// Not on the outline site.
    Missing,
    /// Sections of the course have different outlines, this many, and you have
    /// not said yet which is yours. None was read.
    Several(usize),
    /// It could not be checked. The reason is among the problems.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CourseReport {
    pub course: String,
    pub on_learn: OnLearn,
    /// Assignments and quizzes in LEARN. Zero means none are visible, unless
    /// there are problems too.
    pub found: usize,
    pub outline: OutlineState,
    /// All of them, if its sections have different ones.
    #[serde(default)]
    pub outlines: Vec<outline_site::Choice>,
    /// The one of these that you had chosen.
    #[serde(default)]
    pub yours: Option<String>,
    /// Lines of the outline with a date that this app could not place.
    pub mentions: Vec<String>,
    pub problems: Vec<Trouble>,
}

/// How far a check is, for the main window.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "step", rename_all = "lowercase")]
pub enum Progress<'a> {
    /// The courses that are going to be read, and the sites that could not say
    /// which there are.
    Listed {
        courses: Vec<&'a str>,
        crowdmark: bool,
        failed: Vec<Part>,
    },
    Course {
        report: &'a CourseReport,
    },
    /// What is not about one course.
    Rest {
        part: Part,
        ok: bool,
    },
}

/// A PDF that was opened, with the lines that say when something is due.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PdfRead {
    pub id: u64,
    pub title: String,
    pub changed: Option<DateTime<Utc>>,
    pub lines: Vec<String>,
    pub unreadable: bool,
    /// Which reader found the lines.
    #[serde(default)]
    pub reader: u32,
}

/// Goes up when more is found in a PDF, so that each is read once more.
pub const READER: u32 = 1;

/// What earlier checks found, to ask for less.
#[derive(Debug, Default)]
pub struct Known {
    /// IDs of the courses to leave as they are.
    pub already: Vec<String>,
    /// Course and folder of what is handed in.
    pub submitted: BTreeSet<(String, String)>,
    pub files: BTreeMap<String, Vec<PdfRead>>,
    /// The outline that you chose, by course.
    pub outlines: BTreeMap<String, String>,
    pub sections: Sections,
}

/// The sites to read. All but LEARN are extra.
pub struct Sites<'a> {
    pub learn: &'a Learn,
    pub outline: (&'a Access, &'a Url),
    pub crowdmark: Option<(&'a Access, &'a Url)>,
    pub odyssey: Option<(&'a Access, &'a Url)>,
}

#[derive(Debug, PartialEq)]
pub struct Check {
    /// From LEARN and Crowdmark.
    pub deadlines: Vec<Deadline>,
    pub outlines: Vec<Deadline>,
    pub courses: Vec<CourseReport>,
    /// Codes of courses the student has unticked, to hide what is saved or
    /// what Crowdmark has for them.
    pub hidden: Vec<String>,
    /// IDs of the courses that were read without a problem.
    pub read: Vec<String>,
    /// Every course of every semester.
    pub list: CourseList,
    /// The class schedules of the outlines that were read, by course.
    pub meetings: BTreeMap<String, Vec<Meeting>>,
    /// Every mark of the courses whose marks were read.
    pub grades: BTreeMap<String, Vec<Grade>>,
    /// Dated sentences of the announcements that were read.
    pub posts: BTreeMap<String, Vec<Line>>,
    /// Every PDF that has been opened, now or before.
    pub files: BTreeMap<String, Vec<PdfRead>>,
    /// Problems that are not about one course.
    pub problems: Vec<Trouble>,
    /// A later semester the student could switch to.
    pub newer: Option<Term>,
}

/// Every course of every semester, and what could not be read.
pub struct Listing {
    pub courses: Vec<Course>,
    /// What the outline site gives as the student's own courses.
    pub enrolled: Result<Vec<Listed>, Problem>,
    /// `None` if it was not asked.
    pub crowdmark: Option<Result<crowdmark::Found, Problem>>,
}

impl Listing {
    pub fn outline_problem(&self) -> Option<Problem> {
        self.enrolled.as_ref().err().copied()
    }

    pub fn crowdmark_problem(&self) -> Option<Problem> {
        self.crowdmark.as_ref()?.as_ref().err().copied()
    }

    /// To save for later.
    pub fn list(&self, now: DateTime<Utc>) -> CourseList {
        CourseList {
            courses: self.courses.clone(),
            outline_problem: self.outline_problem(),
            crowdmark_problem: self.crowdmark_problem(),
            listed_at: now,
        }
    }

    /// Crowdmark's own list.
    pub fn in_crowdmark(&self) -> &[Enrolled] {
        self.crowdmark
            .as_ref()
            .and_then(|c| c.as_ref().ok())
            .map_or(&[], |c| &c.courses)
    }
}

/// Lists the courses. Fails only if LEARN's list cannot be read.
pub async fn list_courses(sites: &Sites<'_>, now: DateTime<Utc>) -> Result<Listing, Problem> {
    let learn = sites.learn;
    let (outline, base) = sites.outline;
    let (units, enrolled, crowdmark) =
        tokio::join!(learn.list_courses(now), outline_site::list(outline, base), async {
            match sites.crowdmark {
                Some((access, base)) => Some(crowdmark::read(access, base).await),
                None => None,
            }
        });
    let units = match units {
        Err(Problem::Refused) => return Err(why_refused(learn).await.unwrap_or(Problem::Blocked)),
        other => other?,
    };
    let courses = combine(units, enrolled.clone().unwrap_or_default());
    let mut listing = Listing {
        courses,
        enrolled,
        crowdmark,
    };
    let in_crowdmark = listing.in_crowdmark().to_vec();
    add_crowdmark(&mut listing.courses, in_crowdmark);
    Ok(listing)
}

/// The outlines of a course: from the student's own list, or looked up.
pub async fn outlines_of(sites: &Sites<'_>, course: &Course) -> Result<Vec<Listed>, Problem> {
    let own: Vec<Listed> = course.outlines.iter().filter(|l| l.path.is_some()).cloned().collect();
    match course.term {
        Some(term) if own.is_empty() => {
            let (access, base) = sites.outline;
            outline_site::find(access, base, &course.codes, term).await
        }
        _ => Ok(own),
    }
}

/// Reads everything for the chosen courses of one semester. `on` hears
/// about everything as it finishes. Courses in `already`, by ID, are left as
/// they were saved.
///
/// Fails only if the course list itself cannot be read. Everything after that
/// is reported by name, and what did work is kept.
pub async fn check(
    sites: &Sites<'_>,
    term: Term,
    choices: &Choices,
    known: &Known,
    now: DateTime<Utc>,
    on: impl Fn(Progress) + Sync,
) -> Result<Check, Problem> {
    let already = &known.already;
    let learn = sites.learn;
    let listing = list_courses(sites, now).await?;
    let outline_problem = listing.outline_problem();
    let list = listing.list(now);
    let newer = Some(suggested(&list.courses, now)).filter(|t| *t > term);
    let hidden = hidden(&list.courses, term, choices);
    let (courses, others): (Vec<Course>, Vec<Course>) = listing
        .courses
        .into_iter()
        .filter(|c| c.term.is_none_or(|t| t == term))
        .partition(|c| c.picked(choices) && !already.contains(&c.id()));
    let failed = [
        (Part::Outline, outline_problem),
        (Part::Crowdmark, list.crowdmark_problem),
    ];
    on(Progress::Listed {
        courses: courses.iter().map(|c| c.code.as_str()).collect(),
        crowdmark: listing.crowdmark.is_some(),
        failed: failed
            .into_iter()
            .filter(|(_, p)| p.is_some())
            .map(|(part, _)| part)
            .collect(),
    });
    // Saved before, or not wanted.
    let skip =
        |code: &String| hidden.contains(code) || others.iter().any(|c| c.code == *code && already.contains(&c.id()));

    // Set once asking LEARN for more is pointless.
    let stopped = OnceLock::new();

    // Listed before they are run: the compiler cannot follow the borrows when
    // the stream creates them.
    let requests: Vec<_> = courses
        .iter()
        .map(|c| check_course(sites, c, term, known, now, outline_problem.is_some(), &stopped, &on).boxed())
        .collect();
    let done: Vec<_> = stream::iter(requests).buffered(AT_ONCE).collect().await;

    let (mut reports, mut deadlines, mut outlines, mut meetings) = (vec![], vec![], vec![], BTreeMap::new());
    let (mut grades, mut posts, mut listed) = (BTreeMap::new(), BTreeMap::new(), vec![]);
    for r in done {
        let code = &r.report.course;
        if let Some(classes) = r.meetings {
            meetings.insert(code.clone(), classes);
        }
        if let Some(found) = r.extras.grades {
            grades.insert(code.clone(), found);
        }
        if let Some(found) = r.extras.posts {
            posts.insert(code.clone(), found);
        }
        if let Some(found) = r.extras.pdfs {
            listed.push((code.clone(), found));
        }
        reports.push(r.report);
        deadlines.extend(r.found);
        outlines.extend(r.from_outline);
    }
    let files = open_pdfs(learn, listed, term, known, &stopped).await;
    on(Progress::Rest {
        part: Part::Files,
        ok: true,
    });
    let units: Vec<Unit> = courses.iter().flat_map(Course::open_units).cloned().collect();
    let calendar = ask(learn, &stopped, learn.calendar(&units, now)).await;
    let content = ask(learn, &stopped, learn.content(&units)).await;
    let mut problems = vec![];
    for (part, result) in [(Part::Calendar, calendar), (Part::Content, content)] {
        on(Progress::Rest {
            part,
            ok: result.is_ok(),
        });
        match result {
            Ok(found) => deadlines.extend(found),
            Err(problem) => problems.push(Trouble { part, problem }),
        }
    }
    problems.extend(outline_problem.map(|problem| Trouble {
        part: Part::Outline,
        problem,
    }));
    match listing.crowdmark {
        Some(Ok(found)) => deadlines.extend(
            found
                .deadlines
                .into_iter()
                // Crowdmark lists every course ever taken.
                .filter(|(named, d)| match named {
                    Some(named) => *named == term,
                    None => d.due_at.is_none_or(|at| Term::at(at) == term),
                })
                .map(|(_, d)| {
                    // It may name another code of the course first.
                    let course = courses.iter().chain(&others).find(|c| c.codes.contains(&d.course));
                    let course = course.map_or(d.course.clone(), |c| c.code.clone());
                    Deadline { course, ..d }
                })
                .filter(|d| !skip(&d.course)),
        ),
        Some(Err(problem)) => problems.push(Trouble {
            part: Part::Crowdmark,
            problem,
        }),
        None => {}
    }
    let is_ours = |d: &Deadline| d.due_at.is_some_and(|t| Term::at(t) == term);
    deadlines.retain(|d| d.date_text.as_deref() != Some(UNSURE) || is_ours(d));
    for d in &mut deadlines {
        // A site for every semester has the dates of the next one, too.
        let of_term = courses.iter().any(|c| c.code == d.course && c.term.is_some());
        d.take_out_old(term, of_term);
    }
    if let Some((access, base)) = sites.odyssey {
        let exams = odyssey::read(access, base).await;
        on(Progress::Rest {
            part: Part::Odyssey,
            ok: exams.is_ok(),
        });
        match exams {
            Ok(exams) => {
                // An exam without a date is from the newest semester listed.
                let newest = exams.iter().filter_map(|e| e.deadline.due_at).max().unwrap_or(now);
                let exams = exams
                    .into_iter()
                    .filter(|e| Term::at(e.deadline.due_at.unwrap_or(newest)) == term);
                let exams = exams.map(|e| {
                    let course = courses.iter().chain(&others).find(|c| e.codes.contains(&c.code));
                    let course = course.map_or(e.deadline.course.clone(), |c| c.code.clone());
                    Deadline { course, ..e.deadline }
                });
                let exams: Vec<Deadline> = exams.filter(|d| !skip(&d.course)).collect();
                odyssey::share_names(&exams, &mut deadlines);
                odyssey::share_names(&exams, &mut outlines);
                deadlines.extend(exams);
            }
            Err(problem) => problems.push(Trouble {
                part: Part::Odyssey,
                problem,
            }),
        }
    }
    // These cover every course, so without them none was read completely.
    let half = problems
        .iter()
        .any(|t| matches!(t.part, Part::Calendar | Part::Content | Part::Outline));
    let read = courses
        .iter()
        .zip(&reports)
        .filter(|(_, r)| !half && r.problems.iter().all(|t| t.part.is_extra()));
    let read = read.map(|(c, _)| c.id()).collect();
    Ok(Check {
        deadlines,
        outlines,
        courses: reports,
        hidden,
        read,
        list,
        meetings,
        grades,
        posts,
        files,
        problems,
        newer,
    })
}

/// Everything about one course.
struct Reading {
    report: CourseReport,
    found: Vec<Deadline>,
    from_outline: Vec<Deadline>,
    meetings: Option<Vec<Meeting>>,
    extras: Extras,
}

/// `None` for what could not be read, so that what is saved stays.
#[derive(Default)]
struct Extras {
    grades: Option<Vec<Grade>>,
    posts: Option<Vec<Line>>,
    pdfs: Option<Vec<(Unit, PdfTopic)>>,
    problems: Vec<Trouble>,
}

/// Days after which nobody hands anything in any more.
const TOO_LATE: Days = Days::new(14);

async fn extras(
    learn: &Learn,
    course: &Course,
    term: Term,
    known: &Known,
    stopped: &OnceLock<Problem>,
    now: DateTime<Utc>,
    found: &mut [Deadline],
) -> Extras {
    let mut all = Extras::default();
    let trouble = |part, problem| Trouble { part, problem };
    for unit in course.open_units() {
        let submitted = submissions(learn, course, unit, known, stopped, now, found).await;
        all.problems
            .extend(submitted.err().map(|p| trouble(Part::Submissions, p)));
        let (grades, news, pdfs) = tokio::join!(
            ask(learn, stopped, learn.grades(unit)),
            ask(learn, stopped, learn.announcements(unit)),
            ask(learn, stopped, learn.pdfs(unit))
        );
        match grades {
            Ok(found) => all
                .grades
                .get_or_insert_default()
                .extend(found.into_iter().map(|g| Grade {
                    course: course.code.clone(),
                    ..g
                })),
            Err(p) => all.problems.push(trouble(Part::Grades, p)),
        }
        match news {
            Ok(found) => {
                // A page that is used again still has the news of last year.
                let start = term.first() - Days::new(30);
                let day = |a: &Announcement| a.at.with_timezone(&Toronto).date_naive();
                let lines = found.iter().filter(|a| day(a) >= start).flat_map(|a| {
                    let posted = day(a);
                    let from = format!("Announcement, {}", posted.format("%b %-d"));
                    let line = move |text| Line {
                        posted: Some(posted),
                        ..Line::new(text, &from)
                    };
                    dated::post(&a.title, &a.text, posted, term).into_iter().map(line)
                });
                all.posts.get_or_insert_default().extend(lines);
            }
            Err(p) => all.problems.push(trouble(Part::Announcements, p)),
        }
        match pdfs {
            Ok(found) => all
                .pdfs
                .get_or_insert_default()
                .extend(found.into_iter().map(|p| (unit.clone(), p))),
            Err(p) => all.problems.push(trouble(Part::Files, p)),
        }
    }
    // The calendar says so for every course.
    if stopped.get().is_some() {
        all.problems.clear();
    }
    all
}

/// Marks what has been handed in.
async fn submissions(
    learn: &Learn,
    course: &Course,
    unit: &Unit,
    known: &Known,
    stopped: &OnceLock<Problem>,
    now: DateTime<Utc>,
    found: &mut [Deadline],
) -> Result<(), Problem> {
    let mut open = vec![];
    for d in found.iter_mut().filter(|d| d.source == Source::LearnDropbox) {
        if known.submitted.contains(&(course.code.clone(), d.source_id.clone())) {
            d.submitted = true;
        } else if !d.submitted && d.due_at.is_none_or(|due| due > now - TOO_LATE) {
            open.push(d);
        }
    }
    let requests: Vec<_> = open
        .into_iter()
        .map(|d| async move {
            let id = d.source_id.clone();
            let result = ask(learn, stopped, learn.submitted(unit, &id)).await;
            d.submitted = matches!(result, Ok(true));
            result.map(drop)
        })
        .map(FutureExt::boxed)
        .collect();
    let results: Vec<_> = stream::iter(requests).buffered(AT_ONCE).collect().await;
    // A single folder may be closed to students, which says nothing of the rest.
    let all_refused = !results.is_empty() && results.iter().all(|r| *r == Err(Problem::Refused));
    let serious = results.into_iter().filter_map(Result::err);
    let mut serious = serious.filter(|p| all_refused || *p != Problem::Refused);
    serious.next().map_or(Ok(()), Err)
}

/// PDFs to open in one check. A course can have hundreds.
const PDFS: usize = 15;
const BIGGEST: usize = 20 * 1024 * 1024;

/// Opens the newest PDFs that have not been opened yet, and gives all that
/// have been and are still there.
async fn open_pdfs(
    learn: &Learn,
    listed: Vec<(String, Vec<(Unit, PdfTopic)>)>,
    term: Term,
    known: &Known,
    stopped: &OnceLock<Problem>,
) -> BTreeMap<String, Vec<PdfRead>> {
    let mut files: BTreeMap<String, Vec<PdfRead>> = BTreeMap::new();
    let (mut new, mut again) = (vec![], vec![]);
    for (course, pdfs) in listed {
        let before = known.files.get(&course);
        let have = files.entry(course.clone()).or_default();
        for (unit, pdf) in pdfs {
            let same = |f: &&PdfRead| f.id == pdf.id && f.changed == pdf.changed;
            match before.and_then(|b| b.iter().find(same)) {
                Some(read) => {
                    have.push(PdfRead {
                        title: pdf.title.clone(),
                        ..read.clone()
                    });
                    if read.reader < READER && !read.unreadable {
                        again.push((course.clone(), unit, pdf));
                    }
                }
                None => new.push((course.clone(), unit, pdf)),
            }
        }
    }
    for all in [&mut new, &mut again] {
        all.sort_by_key(|(_, _, pdf)| std::cmp::Reverse(pdf.changed));
    }
    new.extend(again);
    new.truncate(PDFS);
    let requests: Vec<_> = new
        .into_iter()
        .map(|(course, unit, pdf)| {
            async move {
                let file = ask(learn, stopped, learn.file(&unit, pdf.id, BIGGEST)).await;
                let text = match file {
                    Ok(Some(bytes)) => pdf::text(bytes).await.ok(),
                    // It is never going to be readable.
                    Ok(None) | Err(Problem::Refused) => None,
                    // Tried again at the next check.
                    Err(_) => return None,
                };
                let lines = text.as_ref().map(|t| dated::lines(&pdf.title, t, term));
                let read = PdfRead {
                    id: pdf.id,
                    title: pdf.title,
                    changed: pdf.changed,
                    unreadable: text.is_none(),
                    lines: lines.unwrap_or_default(),
                    reader: READER,
                };
                Some((course, read))
            }
            .boxed()
        })
        .collect();
    let read: Vec<_> = stream::iter(requests).buffered(AT_ONCE).collect().await;
    for (course, read) in read.into_iter().flatten() {
        let have = files.entry(course).or_default();
        match have.iter_mut().find(|f| f.id == read.id) {
            // What it said once still counts if it can't be opened any more.
            Some(before) if read.unreadable => before.reader = READER,
            Some(before) => *before = read,
            None => have.push(read),
        }
    }
    for all in files.values_mut() {
        all.sort_by_key(|f| std::cmp::Reverse((f.changed, f.id)));
    }
    files
}

#[allow(clippy::too_many_arguments)]
async fn check_course(
    sites: &Sites<'_>,
    course: &Course,
    term: Term,
    known: &Known,
    now: DateTime<Utc>,
    no_outline_site: bool,
    stopped: &OnceLock<Problem>,
    on: &(impl Fn(Progress) + Sync),
) -> Reading {
    let learn = sites.learn;
    let (mut found, mut problems) = (vec![], vec![]);
    for unit in course.open_units() {
        let (assignments, quizzes) = tokio::join!(
            ask(learn, stopped, learn.assignments(unit)),
            ask(learn, stopped, learn.quizzes(unit))
        );
        for (part, result) in [(Part::Assignments, assignments), (Part::Quizzes, quizzes)] {
            match result {
                Ok(items) => found.extend(items),
                Err(problem) => problems.push(Trouble { part, problem }),
            }
        }
    }

    let (mut from_outline, mut mentions): (Vec<Deadline>, Vec<String>) = (vec![], vec![]);
    let mut meetings = None;
    let mut outline = if no_outline_site {
        OutlineState::Unknown
    } else {
        OutlineState::Missing
    };
    let (access, base) = sites.outline;
    let (mut listed, mut choices, mut yours) = (vec![], vec![], None);
    if !no_outline_site {
        match outlines_of(sites, course).await {
            Ok(mut found) if found.len() > 1 && course.outlines.is_empty() => {
                choices = outline_site::choices(&found);
                let chosen = known.outlines.get(&course.code);
                found.retain(|l| l.path.is_some() && l.path.as_ref() == chosen);
                match found.first() {
                    Some(one) => yours = one.path.clone(),
                    None => outline = OutlineState::Several(choices.len()),
                }
                listed = found;
            }
            Ok(found) => listed = found,
            Err(problem) => {
                problems.push(Trouble {
                    part: Part::Outline,
                    problem,
                });
                outline = OutlineState::Unknown;
            }
        }
    }
    let sections = known.sections.get(&course.code).cloned().unwrap_or_default();
    for listed in &listed {
        let Some(path) = &listed.path else { continue };
        match outline_site::read(access, base, path, listed.term, &sections).await {
            Ok(Some(read)) => {
                let items = read.items.into_iter();
                from_outline.extend(items.map(|d| Deadline {
                    course: course.code.clone(),
                    ..d
                }));
                mentions.extend(read.mentions);
                meetings.get_or_insert_with(Vec::new).extend(read.meetings);
                let undated = from_outline.iter().filter(|d| d.due_at.is_none()).count();
                // It may have nothing but the class schedule.
                outline = if from_outline.is_empty() && mentions.is_empty() {
                    OutlineState::NoDates
                } else {
                    OutlineState::Read {
                        found: from_outline.len(),
                        undated,
                    }
                };
            }
            Ok(None) if outline == OutlineState::Missing => outline = OutlineState::NoDates,
            Ok(None) => {}
            Err(problem) => {
                problems.push(Trouble {
                    part: Part::Outline,
                    problem,
                });
                if !matches!(outline, OutlineState::Read { .. }) {
                    outline = OutlineState::Unknown;
                }
            }
        }
    }
    let mut extras = extras(learn, course, term, known, stopped, now, &mut found).await;
    problems.append(&mut extras.problems);
    let report = CourseReport {
        course: course.code.clone(),
        on_learn: course.on_learn(),
        found: found.len(),
        outline,
        outlines: choices,
        yours,
        mentions,
        problems,
    };
    on(Progress::Course { report: &report });
    Reading {
        report,
        found,
        from_outline,
        meetings,
        extras,
    }
}

/// Makes one request, unless an earlier one showed that it cannot work.
async fn ask<T>(
    learn: &Learn,
    stopped: &OnceLock<Problem>,
    request: impl Future<Output = Result<T, Problem>>,
) -> Result<T, Problem> {
    if let Some(&problem) = stopped.get() {
        return Err(problem);
    }
    let result = match request.await {
        // An ended session can look like a refusal.
        Err(Problem::Refused) => Err(why_refused(learn).await.unwrap_or(Problem::Refused)),
        other => other,
    };
    if let Err(p @ (Problem::SignedOut | Problem::Offline)) = result {
        let _ = stopped.set(p);
    }
    result
}

/// Looks for a bigger reason behind a refusal.
async fn why_refused(learn: &Learn) -> Option<Problem> {
    match whoami(&learn.access, &learn.base).await {
        Err(p @ (Problem::SignedOut | Problem::Offline)) => Some(p),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::learn::testing::*;
    use crate::session::testing::{client, EXPIRED, USER, VERSIONS};
    use crate::test_server::{response, TestServer};

    const NO_PAGE: &str = r#"{"Next":null,"Objects":[]}"#;

    /// A LEARN with two current courses and an old one. `special` may answer
    /// a path itself.
    fn server(special: impl Fn(&str) -> Option<String> + Send + 'static) -> TestServer {
        TestServer::start(move |path| {
            if let Some(reply) = special(path) {
                return reply;
            }
            let ended = OPEN.replace("\"EndDate\":null", "\"EndDate\":\"2026-01-01T00:00:00Z\"");
            let courses = enrolments(&[
                enrolment(11, "CS 136 - Winter 2027", OPEN),
                enrolment(12, "STAT 230 - Winter 2027", OPEN),
                enrolment(13, "MATH 135 - Fall 2025", &ended),
            ]);
            let nothing = r#"[{"Submissions":[]}]"#;
            let folder = r#"[{"Id":1,"Name":"A3","IsHidden":false,"DueDate":null,"Availability":null}]"#;
            let body = match path {
                "/d2l/api/versions/" => VERSIONS,
                "/d2l/home" => "<html>Home</html>",
                p if p.ends_with("/whoami") => USER,
                p if p.contains("/myenrollments/") => &courses,
                p if p.contains("/submissions/") => nothing,
                p if p.contains("/dropbox/") => folder,
                p if p.contains("/content/toc") => r#"{"Modules":[]}"#,
                _ => NO_PAGE,
            };
            response("200 OK", "", body)
        })
    }

    /// The outline site, with the invented CS 136 outline for Winter 2027. It
    /// gives five items, because its fall dates don't belong to that semester.
    fn outlines() -> TestServer {
        TestServer::start(|path| match path {
            "/viewer/api/search/?q=" => response(
                "200 OK",
                "",
                r#"[
                {"term":"1271","courses":"CS 136","title":"Invented","url":"/viewer/view/a1"},
                {"term":"1259","courses":"MATH 135","title":"Old","url":"/viewer/view/b2"}
            ]"#,
            ),
            "/viewer/view/a1" => {
                let page = include_str!("../../fixtures/outline.html");
                response(
                    "200 OK",
                    "",
                    &page
                        .replace("Fall 2026", "Winter 2027")
                        .replace("Sep 9 - Dec 8", "Jan 6 - Apr 6"),
                )
            }
            p if p.starts_with("/viewer/api/search/?q=") => response("200 OK", "", "[]"),
            other => panic!("{other} should not be opened"),
        })
    }

    fn winter() -> Term {
        Term::from_code("1271").unwrap()
    }

    async fn run_with(
        server: &TestServer,
        outlines: &TestServer,
        crowdmark: Option<&TestServer>,
        term: Term,
        choices: &[(&str, bool)],
    ) -> Result<Check, Problem> {
        let (outline, outline_base) = client(outlines);
        let crowdmark = crowdmark.map(client);
        let sites = Sites {
            learn: &learn_at(server),
            outline: (&outline, &outline_base),
            crowdmark: crowdmark.as_ref().map(|(a, b)| (a, b)),
            odyssey: None,
        };
        let choices = choices.iter().map(|(id, on)| (id.to_string(), *on)).collect();
        check(&sites, term, &choices, &Known::default(), now(), |_| ()).await
    }

    async fn run(server: &TestServer, choices: &[(&str, bool)]) -> Result<Check, Problem> {
        run_with(server, &outlines(), None, winter(), choices).await
    }

    fn now() -> DateTime<Utc> {
        "2027-02-01T12:00:00Z".parse().unwrap()
    }

    fn trouble(part: Part, problem: Problem) -> Trouble {
        Trouble { part, problem }
    }

    #[tokio::test]
    async fn only_the_chosen_semester_is_checked() {
        let (server, outlines) = (server(|_| None), outlines());
        let (outline, outline_base) = client(&outlines);
        let sites = Sites {
            learn: &learn_at(&server),
            outline: (&outline, &outline_base),
            crowdmark: None,
            odyssey: None,
        };
        let heard = Mutex::new(vec![]);
        let c = check(&sites, winter(), &Choices::new(), &Known::default(), now(), |p| {
            heard.lock().unwrap().push(match p {
                Progress::Listed {
                    courses,
                    crowdmark,
                    failed,
                } => format!("{courses:?} {crowdmark} {failed:?}"),
                Progress::Course { report } => report.course.clone(),
                Progress::Rest { part, ok } => format!("{part:?} {ok}"),
            })
        })
        .await
        .unwrap();
        let shown: Vec<_> = c
            .courses
            .iter()
            .map(|r| (r.course.as_str(), r.found, r.outline))
            .collect();
        assert_eq!(
            shown,
            [
                ("CS 136", 1, OutlineState::Read { found: 5, undated: 5 }),
                ("STAT 230", 1, OutlineState::Missing)
            ]
        );
        let mut heard = heard.into_inner().unwrap();
        heard[1..3].sort();
        assert_eq!(
            heard,
            [
                r#"["CS 136", "STAT 230"] false []"#,
                "CS 136",
                "STAT 230",
                "Files true",
                "Calendar true",
                "Content true"
            ]
        );
        assert_eq!(c.meetings["CS 136"].len(), 1);
        assert_eq!((c.deadlines.len(), c.outlines.len()), (2, 5));
        assert_eq!((c.problems, c.newer), (vec![], None));
    }

    #[tokio::test]
    async fn an_older_semester_can_be_checked() {
        let fall = Term::from_code("1259").unwrap();
        let outlines = TestServer::start(|path| match path {
            "/viewer/api/search/?q=" => response("200 OK", "", "[]"),
            _ => panic!(),
        });
        let c = run_with(&server(|_| None), &outlines, None, fall, &[]).await.unwrap();
        let names: Vec<_> = c.courses.iter().map(|r| r.course.as_str()).collect();
        assert_eq!(names, ["MATH 135"]);
        assert_eq!(c.newer, Some(winter()));
    }

    #[tokio::test]
    async fn a_date_of_another_semester_is_only_words() {
        let server = server(|path| {
            let folders = |due: &[(&str, &str)]| {
                let folder = |(i, (name, due)): (usize, &(&str, &str))| {
                    format!(
                        r#"{{"Id":{i},"Name":"{name}","IsHidden":false,"DueDate":"{due}T04:59:00Z","Availability":null}}"#
                    )
                };
                format!("[{}]", due.iter().enumerate().map(folder).collect::<Vec<_>>().join(","))
            };
            let body = match path {
                p if p.contains("/myenrollments/") => enrolments(&[
                    enrolment(11, "CS 136 - Winter 2027", OPEN),
                    // For every semester.
                    enrolment(12, "WKRPT 100", OPEN),
                ]),
                p if p.contains("/11/dropbox/") && !p.contains("/submissions/") => {
                    folders(&[("A1", "2026-01-20"), ("A2", "2027-02-10"), ("A3", "2027-05-10")])
                }
                p if p.contains("/12/dropbox/") && !p.contains("/submissions/") => {
                    folders(&[("Report 1", "2026-05-10"), ("Report 2", "2027-05-10")])
                }
                _ => return None,
            };
            Some(response("200 OK", "", &body))
        });
        let c = run(&server, &[]).await.unwrap();
        let shown: Vec<_> = c
            .deadlines
            .iter()
            .map(|d| (d.title.as_str(), d.due_at.is_some(), d.date_text.as_deref()))
            .collect();
        assert_eq!(
            shown,
            [
                ("A1", false, Some("LEARN: Jan 19, 2026")),
                ("A2", true, None),
                ("A3", false, Some("LEARN: May 10, 2027")),
                ("Report 1", false, Some("LEARN: May 10, 2026")),
                ("Report 2", true, None),
            ]
        );
    }

    #[tokio::test]
    async fn a_course_that_is_not_open_yet_still_gives_its_outline() {
        let early = server(|path| {
            assert!(!path.contains("/dropbox/") && !path.contains("/quizzes/"), "{path}");
            path.contains("/myenrollments/").then(|| {
                let later = OPEN
                    .replace("\"CanAccess\":true", "\"CanAccess\":false")
                    .replace("\"StartDate\":null", "\"StartDate\":\"2027-03-01T05:00:00Z\"");
                response(
                    "200 OK",
                    "",
                    &enrolments(&[enrolment(11, "CS 136 - Winter 2027", &later)]),
                )
            })
        });
        let c = run(&early, &[]).await.unwrap();
        let opens = "2027-03-01T05:00:00Z".parse().unwrap();
        assert_eq!(c.courses[0].on_learn, OnLearn::OpensLater(Some(opens)));
        assert_eq!(
            (c.courses[0].outline, c.outlines.len()),
            (OutlineState::Read { found: 5, undated: 5 }, 5)
        );
        assert_eq!((c.courses[0].problems.len(), c.problems.len()), (0, 0));
    }

    #[tokio::test]
    async fn the_outline_site_failing_does_not_lose_learn() {
        let down = TestServer::start(|_| response("401 Unauthorized", "", ""));
        let c = run_with(&server(|_| None), &down, None, winter(), &[]).await.unwrap();
        assert_eq!(c.deadlines.len(), 2);
        assert!(c.courses.iter().all(|r| r.outline == OutlineState::Unknown));
        assert_eq!(c.problems, [trouble(Part::Outline, Problem::SignedOut)]);
    }

    #[tokio::test]
    async fn one_unreadable_outline_is_reported_by_name() {
        let outlines = TestServer::start(|path| match path {
            "/viewer/api/search/?q=" => response(
                "200 OK",
                "",
                r#"[
                {"term":"1271","courses":"CS 136","title":"Invented","url":"/viewer/view/a1"}]"#,
            ),
            _ => response("403 Forbidden", "", ""),
        });
        let c = run_with(&server(|_| None), &outlines, None, winter(), &[])
            .await
            .unwrap();
        assert_eq!(c.courses[0].problems, [trouble(Part::Outline, Problem::Refused)]);
        assert_eq!((c.courses[0].outline, c.courses[0].found), (OutlineState::Unknown, 1));
    }

    #[tokio::test]
    async fn only_courses_the_student_unticked_are_left_out() {
        let c = run(&server(|_| None), &[("1271 CS 136", false)]).await.unwrap();
        let names: Vec<_> = c.courses.iter().map(|r| r.course.as_str()).collect();
        assert_eq!(names, ["STAT 230"]);
        assert_eq!((c.hidden, c.outlines.len()), (vec!["CS 136".to_owned()], 0));
    }

    #[tokio::test]
    async fn crowdmark_gives_only_the_chosen_semester() {
        let crowdmark = TestServer::start(|path| {
            let body = if path.starts_with("/api/v2/student/courses") {
                r#"{"data":[{"id":"a","attributes":{"name":"CS 136 - Winter 2027"}},
                    {"id":"b","attributes":{"name":"MATH 135 - Fall 2025"}},
                    {"id":"c","attributes":{"name":"STAT 230"}}]}"#
                    .to_owned()
            } else {
                let work = |id: &str| {
                    format!(
                        r#"{{"id":"{id}","type":"assignments","attributes":{{"due":null,"submitted-at":null,"marks-sent-at":null}},
                        "relationships":{{"exam-master":{{"data":{{"id":"m{id}","type":"exam-masters"}}}}}}}}"#
                    )
                };
                let master = |id: &str, course: &str, due: &str| {
                    format!(
                        r#"{{"id":"m{id}","type":"exam-masters","attributes":{{"title":"T{id}","due":"{due}"}},
                        "relationships":{{"course":{{"data":{{"id":"{course}"}}}}}}}}"#
                    )
                };
                let (now, old) = ("2027-02-04T04:59:00Z", "2025-10-04T04:59:00Z");
                format!(
                    r#"{{"data":[{}],"included":[{}],"links":{{"next":null}}}}"#,
                    ["1", "2", "3", "4"].map(work).join(","),
                    [
                        master("1", "a", now),
                        master("2", "b", old),
                        master("3", "c", now),
                        master("4", "c", old)
                    ]
                    .join(",")
                )
            };
            response("200 OK", "", &body)
        });
        let c = run_with(&server(|_| None), &outlines(), Some(&crowdmark), winter(), &[])
            .await
            .unwrap();
        let titles: Vec<_> = c
            .deadlines
            .iter()
            .map(|d| d.title.as_str())
            .filter(|t| t.starts_with('T'))
            .collect();
        assert_eq!(titles, ["T1", "T3"]);
    }

    #[tokio::test]
    async fn what_the_calendar_has_of_another_semester_is_not_asked_about() {
        let learn = |path: &str| {
            let event = |id: u8, title: &str, at: &str| {
                format!(
                    r#"{{"CalendarEventId":{id},"OrgUnitId":11,"Title":"{title}","EventType":null,"StartDateTime":"{at}",
                        "EndDateTime":null,"IsAllDayEvent":false,"StartDay":null,"IsRecurring":false}}"#
                )
            };
            let all = [
                event(1, "Client meeting", "2027-02-10T19:00:00.000Z"),
                event(2, "Site visit", "2027-05-12T19:00:00.000Z"),
            ];
            path.contains("/calendar/").then(|| {
                response(
                    "200 OK",
                    "",
                    &format!(r#"{{"Next":null,"Objects":[{}]}}"#, all.join(",")),
                )
            })
        };
        let c = run_with(&server(learn), &outlines(), None, winter(), &[])
            .await
            .unwrap();
        let typed = c.deadlines.iter().filter(|d| d.source == Source::LearnCalendar);
        assert_eq!(typed.map(|d| d.title.as_str()).collect::<Vec<_>>(), ["Client meeting"]);
    }

    #[tokio::test]
    async fn crowdmarks_course_of_two_codes_is_the_one_you_take() {
        let crowdmark = || {
            TestServer::start(|path| {
                let body = if path.starts_with("/api/v2/student/courses") {
                    r#"{"data":[{"id":"a","attributes":{"name":"MATH 230/STAT 230 - Winter 2027"}}]}"#
                } else {
                    r#"{"data":[{"id":"1","type":"assignments","attributes":{"due":"2027-02-04T04:59:00Z"},
                            "relationships":{"exam-master":{"data":{"id":"m1"}}}}],
                        "included":[{"id":"m1","attributes":{"title":"Written 3","due":null},
                            "relationships":{"course":{"data":{"id":"a"}}}}]}"#
                };
                response("200 OK", "", body)
            })
        };
        let work = |c: &Check| -> Vec<String> {
            let written = c.deadlines.iter().filter(|d| d.title == "Written 3");
            written.map(|d| d.course.clone()).collect()
        };
        let read = |choices: &'static [(&str, bool)]| async move {
            run_with(&server(|_| None), &outlines(), Some(&crowdmark()), winter(), choices)
                .await
                .unwrap()
        };
        assert_eq!(work(&read(&[]).await), ["STAT 230"]);
        assert_eq!(work(&read(&[("1271 STAT 230", false)]).await), Vec::<String>::new());
    }

    /// Crowdmark with these courses and no work.
    fn crowdmark(names: &[&str]) -> TestServer {
        let courses: Vec<_> = names
            .iter()
            .map(|n| format!(r#"{{"id":"x","attributes":{{"name":"{n}"}}}}"#))
            .collect();
        let courses = format!(r#"{{"data":[{}]}}"#, courses.join(","));
        TestServer::start(move |path| {
            response(
                "200 OK",
                "",
                if path.contains("/courses") {
                    &courses
                } else {
                    r#"{"data":[]}"#
                },
            )
        })
    }

    #[tokio::test]
    async fn outlines_of_unlisted_courses_are_looked_up() {
        // As the owner's was: signed in, with an empty list of enrolled courses.
        let outlines = TestServer::start(|path| {
            let row = |code: &str, url| {
                format!(r#"{{"term":"1271","courses":"{code}","title":"T","url":"/viewer/view/{url}"}}"#)
            };
            let body = match path {
                "/viewer/api/search/?q=" | "/viewer/api/search/?q=PHYS%20121" | "/viewer/api/search/?q=STAT%20230" => {
                    "[]".to_owned()
                }
                "/viewer/api/search/?q=CS%20136" => format!("[{}]", row("CS 136", "a1")),
                "/viewer/api/search/?q=MATH%20138" => {
                    format!("[{},{}]", row("MATH 138", "b1"), row("MATH 138", "b2"))
                }
                "/viewer/view/a1" => include_str!("../../fixtures/outline.html").replace("Fall 2026", "Winter 2027"),
                other => panic!("{other} should not be opened"),
            };
            response("200 OK", "", &body)
        });
        let names = [
            "CS 136 (Winter 2027)",
            "MATH 138 (Winter 2027)",
            "PHYS 121 (Winter 2027)",
        ];
        let c = run_with(&server(|_| None), &outlines, Some(&crowdmark(&names)), winter(), &[])
            .await
            .unwrap();
        let shown: Vec<_> = c.courses.iter().map(|r| (r.course.as_str(), r.outline)).collect();
        assert_eq!(
            shown,
            [
                ("CS 136", OutlineState::Read { found: 5, undated: 5 }),
                ("STAT 230", OutlineState::Missing),
                // Nothing says which one is the student's.
                ("MATH 138", OutlineState::Several(2)),
                ("PHYS 121", OutlineState::Missing),
            ]
        );
        assert_eq!(c.courses[0].found, 1, "LEARN is still read for these courses");
        assert!(c.hidden.is_empty());
    }

    #[tokio::test]
    async fn the_outline_that_you_chose_is_read() {
        let outlines = TestServer::start(|path| {
            let row = |url: &str, section: &str, who: &str| {
                format!(
                    r#"{{"term":"1271","courses":"CS 136","title":"T","url":"/viewer/view/{url}","sections":"{section}","instructors":["{who}"]}}"#
                )
            };
            let body = match path {
                "/viewer/api/search/?q=CS%20136" => {
                    format!("[{},{}]", row("a1", "001", "Made Up"), row("a2", "002", "Some One"))
                }
                p if p.starts_with("/viewer/api/search/") => "[]".to_owned(),
                "/viewer/view/a2" => include_str!("../../fixtures/outline.html").replace("Fall 2026", "Winter 2027"),
                other => panic!("{other} should not be opened"),
            };
            response("200 OK", "", &body)
        });
        let server = server(|_| None);
        let (outline, outline_base) = client(&outlines);
        let sites = Sites {
            learn: &learn_at(&server),
            outline: (&outline, &outline_base),
            crowdmark: None,
            odyssey: None,
        };
        let read = async |chosen: Option<&str>| {
            let known = Known {
                outlines: chosen.map(|id| ("CS 136".into(), id.into())).into_iter().collect(),
                ..Known::default()
            };
            let c = check(&sites, winter(), &Choices::new(), &known, now(), |_| ())
                .await
                .unwrap();
            let report = c.courses.into_iter().next().unwrap();
            let labels: Vec<_> = report.outlines.into_iter().map(|o| o.label).collect();
            assert_eq!(labels, ["Section 001, Made Up", "Section 002, Some One"]);
            (report.outline, c.outlines.len(), report.yours)
        };
        assert_eq!(read(None).await, (OutlineState::Several(2), 0, None));
        let items = OutlineState::Read { found: 5, undated: 5 };
        let second = Some("/viewer/view/a2");
        assert_eq!(read(second).await, (items, 5, second.map(str::to_owned)));
        // The one that was chosen is gone, so it is asked again.
        assert_eq!(read(Some("/viewer/view/a9")).await, (OutlineState::Several(2), 0, None));
    }

    #[tokio::test]
    async fn a_day_for_each_section_is_that_of_yours() {
        let outlines = TestServer::start(|path| {
            let body = match path {
                "/viewer/api/search/?q=" => {
                    r#"[{"term":"1271","courses":"CS 136","title":"Invented","url":"/viewer/view/a1"}]"#
                }
                "/viewer/view/a1" => {
                    r#"<span class="outline-courses">CS 136</span><span class="outline-term">Winter 2027</span>
                    <table><tr><th>Course<th>Meet Days<th>Meet Time</tr>
                    <tr><td>CS 136 001 [LEC]<td>Tue, Thu Jan 6 - Apr 6<td>09:30AM - 10:20AM</tr>
                    <tr><td>CS 136 002 [LEC]<td>Tue, Thu Jan 6 - Apr 6<td>11:30AM - 12:20PM</tr></table>
                    <table><tr><th>Component<th>Section 001 due<th>Section 002 due<th>Weight</tr>
                    <tr><td>Quiz 1<td>Feb 9<td>Feb 11<td>10</tr></table>"#
                }
                _ => "[]",
            };
            response("200 OK", "", body)
        });
        let server = server(|_| None);
        let (outline, outline_base) = client(&outlines);
        let sites = Sites {
            learn: &learn_at(&server),
            outline: (&outline, &outline_base),
            crowdmark: None,
            odyssey: None,
        };
        let read = async |section: Option<&str>| {
            let kinds = section.map(|s| ("LEC".to_owned(), s.to_owned())).into_iter().collect();
            let known = Known {
                sections: [("CS 136".to_owned(), kinds)].into(),
                ..Known::default()
            };
            let c = check(&sites, winter(), &Choices::new(), &known, now(), |_| ())
                .await
                .unwrap();
            let quiz = c.outlines.into_iter().find(|d| d.title == "Quiz 1").unwrap();
            (quiz.due_at.map(|t| t.date_naive().to_string()), quiz.date_text)
        };
        let words = "Section 001 due: Feb 9\nSection 002 due: Feb 11";
        assert_eq!(read(None).await, (None, Some(words.into())));
        assert_eq!(read(Some("002")).await, (Some("2027-02-11".into()), None));
    }

    #[tokio::test]
    async fn half_a_course_can_fail() {
        let server = server(|path| path.contains("/12/quizzes/").then(|| response("403 Forbidden", "", "")));
        let c = run(&server, &[]).await.unwrap();
        assert_eq!(c.courses[0].problems, []);
        assert_eq!(c.courses[1].problems, [trouble(Part::Quizzes, Problem::Refused)]);
        assert_eq!(c.courses[1].found, 1);
    }

    #[tokio::test]
    async fn an_ended_session_is_noticed_even_when_it_looks_like_a_refusal() {
        for ended in [response("200 OK", "", EXPIRED), response("403 Forbidden", "", "")] {
            // Everything after the course list answers as a signed-out visit.
            let server = server(move |path| match path {
                p if p.contains("/myenrollments/") || p == "/d2l/api/versions/" => None,
                "/d2l/home" => Some(response("200 OK", "", EXPIRED)),
                _ => Some(ended.clone()),
            });
            let c = run(&server, &[]).await.unwrap();
            for r in &c.courses {
                assert!(r.problems.iter().all(|t| t.problem == Problem::SignedOut), "{r:?}");
                assert_eq!(r.problems.len(), 2);
            }
            assert_eq!(c.problems.len(), 2, "calendar and content");
        }
    }

    #[tokio::test]
    async fn no_course_list_means_no_check() {
        // Refused with a working session, then without one.
        for (refused, expected) in [("/enrollments/", Problem::Blocked), ("/lp/", Problem::SignedOut)] {
            let server = server(move |path| path.contains(refused).then(|| response("403 Forbidden", "", "")));
            assert_eq!(run(&server, &[]).await, Err(expected));
        }
    }

    #[tokio::test]
    async fn crowdmark_failing_does_not_lose_learn() {
        let other = TestServer::start(|_| response("401 Unauthorized", "", ""));
        let c = run_with(&server(|_| None), &outlines(), Some(&other), winter(), &[])
            .await
            .unwrap();
        assert_eq!(c.deadlines.len(), 2);
        assert_eq!(c.problems, [trouble(Part::Crowdmark, Problem::SignedOut)]);
    }

    async fn with_odyssey(status: &'static str, rows: &str) -> Check {
        let (server, outlines) = (server(|_| None), outlines());
        let body = format!(
            "<h1>Assessment Schedule</h1><table><tr><th>Exam</th><th>When</th><th>Room</th><th>Seat</th></tr>{rows}</table>"
        );
        let odyssey = TestServer::start(move |_| response(status, "", &body));
        let ((outline, outline_base), (odyssey, odyssey_base)) = (client(&outlines), client(&odyssey));
        let sites = Sites {
            learn: &learn_at(&server),
            outline: (&outline, &outline_base),
            crowdmark: None,
            odyssey: Some((&odyssey, &odyssey_base)),
        };
        check(&sites, winter(), &Choices::new(), &Known::default(), now(), |_| ())
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn exams_of_the_chosen_semester_are_added() {
        let c = with_odyssey(
            "200 OK",
            "<tr><td>CS 136 Midterm</td><td>2027-02-03 18:00–19:10</td><td>ABC 123</td><td>K-99</td></tr>\
             <tr><td>CS 136 Final</td><td>TBA</td><td></td><td></td></tr>\
             <tr><td>CS 135 Final</td><td>2026-12-10 09:00–11:30</td><td>ABC 123</td><td>A-1</td></tr>",
        )
        .await;
        let exams: Vec<_> = c
            .deadlines
            .iter()
            .filter(|d| d.sitting.is_some())
            .map(|d| d.title.as_str())
            .collect();
        assert_eq!(exams, ["Midterm", "Final"]);
        assert_eq!(c.problems, []);
    }

    /// Odyssey lists every final of the Registrar's schedule, so a check finds
    /// them once they are posted there. Until then the outline has no date.
    #[tokio::test]
    async fn finals_of_the_registrars_schedule_get_their_date_and_room() {
        let c = with_odyssey(
            "200 OK",
            "<tr><td>CS 136 Final Examination</td><td>2027-04-14 16:00–18:30</td><td>PAC 7</td><td>-</td></tr>\
             <tr><td>STAT 230 Final Examination</td><td>2027-04-21 19:30–22:00</td><td>TBA</td><td></td></tr>",
        )
        .await;
        let all = crate::merge::merge(c.deadlines, c.outlines);
        let finals: Vec<_> = all
            .iter()
            .filter(|m| m.deadline.title.contains("Final"))
            .map(|m| &m.deadline)
            .collect();
        let short = |d: &Deadline| {
            (
                d.course.clone(),
                d.due_at.unwrap().to_rfc3339(),
                d.sitting.as_ref().and_then(|s| s.room.clone()),
                d.weight.clone(),
            )
        };
        assert_eq!(
            finals.into_iter().map(short).collect::<Vec<_>>(),
            [
                (
                    "CS 136".into(),
                    "2027-04-14T20:00:00+00:00".into(),
                    Some("PAC 7".into()),
                    Some("44% (in-person)".into())
                ),
                ("STAT 230".into(), "2027-04-21T23:30:00+00:00".into(), None, None),
            ]
        );
    }

    #[tokio::test]
    async fn a_failed_odyssey_is_reported_and_the_rest_is_kept() {
        let c = with_odyssey("403 Forbidden", "").await;
        assert_eq!(c.problems, [trouble(Part::Odyssey, Problem::Refused)]);
        assert_eq!(c.deadlines.len(), 2);
    }

    #[tokio::test]
    async fn a_course_that_was_read_is_not_read_again() {
        let learn = server(|path| {
            assert!(
                !path.contains("/12/dropbox/") && !path.contains("/12/quizzes/"),
                "{path}"
            );
            None
        });
        let outlines = outlines();
        let (outline, outline_base) = client(&outlines);
        let sites = Sites {
            learn: &learn_at(&learn),
            outline: (&outline, &outline_base),
            crowdmark: None,
            odyssey: None,
        };
        let known = Known {
            already: vec!["1271 STAT 230".into()],
            ..Known::default()
        };
        let c = check(&sites, winter(), &Choices::new(), &known, now(), |_| ())
            .await
            .unwrap();
        assert_eq!(c.read, ["1271 CS 136"]);
        assert!(c.hidden.is_empty());
        assert!(c.deadlines.iter().all(|d| d.course == "CS 136"));
        assert_eq!(c.list.courses.len(), 3, "all semesters");
    }

    async fn run_knowing(server: &TestServer, known: &Known) -> Check {
        let outlines = outlines();
        let (outline, outline_base) = client(&outlines);
        let sites = Sites {
            learn: &learn_at(server),
            outline: (&outline, &outline_base),
            crowdmark: None,
            odyssey: None,
        };
        check(&sites, winter(), &Choices::new(), known, now(), |_| ())
            .await
            .unwrap()
    }

    /// CS 136 with three folders: due soon, due long ago, and without a date.
    fn folders(path: &str) -> Option<String> {
        let folder = |id: u8, due: &str| {
            format!(r#"{{"Id":{id},"Name":"A{id}","IsHidden":false,"DueDate":{due},"Availability":null}}"#)
        };
        path.ends_with("/11/dropbox/folders/").then(|| {
            let all = [
                folder(1, r#""2027-02-05T04:59:00Z""#),
                folder(2, r#""2027-01-10T04:59:00Z""#),
                folder(3, "null"),
            ];
            response("200 OK", "", &format!("[{}]", all.join(",")))
        })
    }

    #[tokio::test]
    async fn only_folders_that_matter_are_asked_about() {
        let (tell, asked) = std::sync::mpsc::channel();
        let server = server(move |path| {
            if let Some(id) = path
                .strip_suffix("/submissions/mysubmissions/")
                .and_then(|p| p.split('/').next_back())
            {
                if path.contains("/11/") {
                    tell.send(id.to_owned()).unwrap();
                    return Some(response("200 OK", "", r#"[{"Submissions":[{"Id":1}]}]"#));
                }
            }
            folders(path)
        });
        let c = run_knowing(&server, &Known::default()).await;
        let mut ids: Vec<String> = asked.try_iter().collect();
        ids.sort();
        assert_eq!(ids, ["1", "3"], "the second was due over two weeks ago");
        let done = c.deadlines.iter().filter(|d| d.submitted).count();
        assert_eq!(done, 2);
        // What is handed in stays handed in.
        let known = Known {
            submitted: [("CS 136".into(), "1".into())].into(),
            ..Known::default()
        };
        run_knowing(&server, &known).await;
        assert_eq!(asked.try_iter().collect::<Vec<_>>(), ["3"]);
    }

    #[tokio::test]
    async fn extras_that_are_refused_are_reported_and_the_course_still_counts() {
        let extra = |p: &str| {
            ["/submissions/", "/grades/", "/news/", "/content/toc"]
                .iter()
                .any(|x| p.contains(x))
        };
        let server = server(move |p| (extra(p) && p.contains("/11/")).then(|| response("403 Forbidden", "", "")));
        let c = run_knowing(&server, &Known::default()).await;
        let parts: Vec<_> = c.courses[0].problems.iter().map(|t| (t.part, t.problem)).collect();
        assert_eq!(
            parts,
            [Part::Submissions, Part::Grades, Part::Announcements, Part::Files].map(|p| (p, Problem::Refused))
        );
        assert_eq!(c.courses[1].problems, []);
        assert_eq!(c.read.len(), 2);
        assert!(!c.grades.contains_key("CS 136") && c.grades.contains_key("STAT 230"));
        assert!(!c.posts.contains_key("CS 136"));
    }

    #[tokio::test]
    async fn dated_sentences_of_announcements_are_kept() {
        let server = server(|p| {
            p.contains("/11/news/").then(|| {
                response(
                    "200 OK",
                    "",
                    r#"[
                    {"Id":1,"Title":"Quiz 2 is on February 9","CreatedDate":"2027-02-01T15:00:00Z","StartDate":null,
                     "Body":{"Text":"","Html":"<p>Bring a pencil.</p><p>A3 is now due February 5 at 5pm.</p>"}},
                    {"Id":2,"Title":"Old","CreatedDate":"2025-02-01T15:00:00Z","StartDate":null,
                     "Body":{"Text":"Quiz 1 is on February 3.","Html":""}},
                    {"Id":3,"Title":"Assignment 3 extended","CreatedDate":"2027-02-03T03:30:00Z","StartDate":null,
                     "Body":{"Text":"The new date is Friday.","Html":""}}]"#,
                )
            })
        });
        let c = run_knowing(&server, &Known::default()).await;
        let line = |text: &str, day: &str| Line {
            posted: Some(format!("2027-02-0{day}").parse().unwrap()),
            ..Line::new(text, format!("Announcement, Feb {day}"))
        };
        assert_eq!(
            c.posts["CS 136"],
            [
                line("Quiz 2 is on February 9", "1"),
                line("A3 is now due February 5 at 5pm.", "1"),
                line("Assignment 3 extended: The new date is Friday.", "2"),
            ]
        );
    }

    /// CS 136 with this many PDFs, and what is asked for.
    fn with_pdfs(
        count: u64,
        file: impl Fn(u64) -> String + Send + 'static,
    ) -> (TestServer, std::sync::mpsc::Receiver<u64>) {
        let (tell, asked) = std::sync::mpsc::channel();
        let server = server(move |p| {
            if p.contains("/11/content/toc") {
                let topic = |n| {
                    format!(
                        r#"{{"TopicId":{n},"Title":"Handout {n}","Url":"/x/{n}.pdf","TypeIdentifier":"File","LastModifiedDate":"2027-01-{:02}T12:00:00Z"}}"#,
                        n + 1
                    )
                };
                let topics: Vec<String> = (1..=count).map(topic).collect();
                return Some(response(
                    "200 OK",
                    "",
                    &format!(r#"{{"Modules":[{{"Modules":[],"Topics":[{}]}}]}}"#, topics.join(",")),
                ));
            }
            let id = p.strip_suffix("/file")?.split('/').next_back()?.parse().ok()?;
            tell.send(id).unwrap();
            Some(response("200 OK", "", &file(id)))
        });
        (server, asked)
    }

    #[tokio::test]
    async fn only_new_pdfs_are_opened_newest_first_and_some_at_a_time() {
        let (server, asked) = with_pdfs(20, |id| {
            String::from_utf8(crate::pdf::testing::pdf(&[
                &format!("Assignment {id} is due February 9"),
                "Another line of text",
            ]))
            .unwrap()
        });
        let c = run_knowing(&server, &Known::default()).await;
        let mut ids: Vec<u64> = asked.try_iter().collect();
        ids.sort();
        assert_eq!(ids, (6..=20).collect::<Vec<_>>());
        let read = &c.files["CS 136"];
        assert_eq!(
            (read.len(), &read[0].title, &read[0].lines),
            (
                15,
                &"Handout 20".into(),
                &vec!["Assignment 20 is due February 9".into()]
            )
        );

        let known = |files| Known {
            files,
            ..Known::default()
        };
        let c = run_knowing(&server, &known(c.files)).await;
        let mut ids: Vec<u64> = asked.try_iter().collect();
        ids.sort();
        assert_eq!((ids, c.files["CS 136"].len()), (vec![1, 2, 3, 4, 5], 20));
        // A changed one is opened again.
        let mut files = c.files;
        files.get_mut("CS 136").unwrap()[3].changed = None;
        let c = run_knowing(&server, &known(files)).await;
        assert_eq!((asked.try_iter().count(), c.files["CS 136"].len()), (1, 20));
        // So are those that an earlier version read, after the new ones.
        let mut files = c.files;
        let all = files.get_mut("CS 136").unwrap();
        all.iter_mut().for_each(|f| f.reader = 0);
        all.retain(|f| f.id != 1);
        let c = run_knowing(&server, &known(files)).await;
        let mut ids: Vec<u64> = asked.try_iter().collect();
        ids.sort();
        let newest: Vec<u64> = std::iter::once(1).chain(7..=20).collect();
        assert_eq!((ids, c.files["CS 136"].len()), (newest, 20));
        let c = run_knowing(&server, &known(c.files)).await;
        assert_eq!((asked.try_iter().count(), c.files["CS 136"].len()), (5, 20));
    }

    #[tokio::test]
    async fn a_broken_pdf_does_not_stop_a_check() {
        let (server, _asked) = with_pdfs(1, |_| "%PDF-1.4 nonsense".into());
        let c = run_knowing(&server, &Known::default()).await;
        assert_eq!((c.files["CS 136"][0].unreadable, c.read.len()), (true, 2));
    }

    #[tokio::test]
    async fn a_course_with_a_problem_does_not_count_as_read() {
        let c = run(
            &server(|p| p.contains("/12/quizzes/").then(|| response("403 Forbidden", "", ""))),
            &[],
        )
        .await;
        assert_eq!(c.unwrap().read, ["1271 CS 136"]);
        let c = run(
            &server(|p| p.contains("/calendar/").then(|| response("403 Forbidden", "", ""))),
            &[],
        )
        .await;
        assert!(c.unwrap().read.is_empty(), "the calendar is for every course");
    }
}
