//! Courses, assignments, quizzes and calendar entries from LEARN. Read only:
//! every request here is a GET.

use std::{
    collections::HashSet,
    sync::{LazyLock, OnceLock},
};

use chrono::{DateTime, Days, NaiveDate, NaiveTime, SecondsFormat, Utc};
use chrono_tz::America::Toronto;
use ego_tree::iter::Edge;
use regex::Regex;
use scraper::{Html, Node};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use tauri::Url;

use crate::access::Access;
use crate::grades::Grade;
use crate::outline::WORK;
use crate::session::{get_json, join, Problem, Versions, JSON};
use crate::term::Term;
use crate::types::{course_code, entry_kind, Deadline, EntryKind, Source, UNSURE};

const MAX_PAGES: usize = 50;
/// The most courses LEARN takes in one request.
const BATCH: usize = 100;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Course {
    pub org_unit_id: u64,
    /// "CS 136", or the full name if there is no code in it.
    pub code: String,
    pub name: String,
    /// `None` if LEARN names no semester for it.
    pub term: Option<Term>,
    pub when: When,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum When {
    Current,
    OpensLater(Option<DateTime<Utc>>),
    /// The student is enrolled but may not open it.
    Closed,
    Older,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Announcement {
    pub id: u64,
    pub title: String,
    /// A line for each paragraph and list item.
    pub text: String,
    pub at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PdfTopic {
    pub id: u64,
    pub title: String,
    pub changed: Option<DateTime<Utc>>,
}

pub struct Learn {
    pub access: Access,
    pub base: Url,
    pub versions: Versions,
}

impl Learn {
    pub async fn list_courses(&self, now: DateTime<Utc>) -> Result<Vec<Course>, Problem> {
        #[derive(Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Page {
            paging_info: Paging,
            items: Vec<Enrolment>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Paging {
            bookmark: Option<String>,
            has_more_items: bool,
        }

        let path = format!(
            "/d2l/api/lp/{}/enrollments/myenrollments/?orgUnitTypeId=3",
            self.versions.lp
        );
        let first = join(&self.base, &path)?;
        let (mut url, mut seen, mut courses) = (first.clone(), HashSet::new(), vec![]);
        loop {
            let page: Page = get_json(&self.access, url, JSON).await?;
            courses.extend(page.items.into_iter().map(|e| e.course(now)));
            if !page.paging_info.has_more_items {
                return Ok(courses);
            }
            let bookmark = page.paging_info.bookmark.ok_or(Problem::Unreadable)?;
            url = first.clone();
            url.query_pairs_mut().append_pair("bookmark", &bookmark);
            if !seen.insert(bookmark) {
                return Err(Problem::Unreadable);
            }
        }
    }

    pub async fn assignments(&self, course: &Course) -> Result<Vec<Deadline>, Problem> {
        #[derive(Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Folder {
            id: u64,
            name: String,
            is_hidden: bool,
            due_date: Option<DateTime<Utc>>,
            availability: Option<Availability>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Availability {
            end_date: Option<DateTime<Utc>>,
        }
        let folders: Vec<Folder> = self.list(&format!("{}/dropbox/folders/", course.org_unit_id)).await?;
        Ok(folders
            .into_iter()
            .filter(|f| !f.is_hidden)
            .map(|f| Deadline {
                due_at: f.due_date,
                closes_at: f.availability.and_then(|a| a.end_date),
                ..undated(Source::LearnDropbox, f.id.to_string(), course, &f.name)
            })
            .collect())
    }

    /// An empty list may also mean the quizzes are hidden from students. LEARN
    /// does not say which.
    pub async fn quizzes(&self, course: &Course) -> Result<Vec<Deadline>, Problem> {
        #[derive(Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Quiz {
            quiz_id: u64,
            name: String,
            is_active: bool,
            due_date: Option<DateTime<Utc>>,
            end_date: Option<DateTime<Utc>>,
        }
        let quizzes: Vec<Quiz> = self.list(&format!("{}/quizzes/", course.org_unit_id)).await?;
        Ok(quizzes
            .into_iter()
            .filter(|q| q.is_active)
            .map(|q| Deadline {
                due_at: q.due_date,
                closes_at: q.end_date,
                ..undated(Source::LearnQuiz, q.quiz_id.to_string(), course, &q.name)
            })
            .collect())
    }

    /// Finds exams and other dates that are only in the calendar.
    pub async fn calendar(&self, courses: &[Course], now: DateTime<Utc>) -> Result<Vec<Deadline>, Problem> {
        let time = |t: DateTime<Utc>| t.to_rfc3339_opts(SecondsFormat::Millis, true);
        let (from, to) = (time(now - Days::new(14)), time(now + Days::new(240)));
        let mut found = vec![];
        for batch in courses.chunks(BATCH) {
            let events: Vec<Event> = self
                .list(&format!(
                    "calendar/events/myEvents/?orgUnitIdsCSV={}&startDateTime={from}&endDateTime={to}",
                    ids(batch)
                ))
                .await?;
            for event in events {
                let course = event.org_unit_id.find(batch)?;
                found.extend(event.deadline(course));
            }
        }
        Ok(found)
    }

    /// Dated items in the course content. LEARN applies the student's own
    /// access rules here, so this can show an extension the lists do not.
    pub async fn content(&self, courses: &[Course]) -> Result<Vec<Deadline>, Problem> {
        #[derive(Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Item {
            org_unit_id: OrgUnit,
            item_id: u64,
            item_name: String,
            due_date: Option<DateTime<Utc>>,
            end_date: Option<DateTime<Utc>>,
            #[serde(default)]
            is_exempt: bool,
            activity_type: Option<i32>,
            date_completed: Option<String>,
        }
        // Something to hand in or a quiz. A file is complete once you open it.
        let is_done = |i: &Item| i.date_completed.is_some() && matches!(i.activity_type, Some(3 | 4));
        let mut found = vec![];
        for batch in courses.chunks(BATCH) {
            let items: Vec<Item> = self
                .list(&format!("content/myItems/?orgUnitIdsCSV={}", ids(batch)))
                .await?;
            for i in items.into_iter().filter(|i| !i.is_exempt) {
                let submitted = is_done(&i);
                if i.due_date.is_none() && !submitted {
                    continue;
                }

                let course = i.org_unit_id.find(batch)?;
                found.push(Deadline {
                    due_at: i.due_date,
                    closes_at: i.end_date,
                    submitted,
                    ..undated(Source::LearnContent, i.item_id.to_string(), course, &i.item_name)
                });
            }
        }
        Ok(found)
    }

    /// Whether the student has handed anything in to this folder.
    pub async fn submitted(&self, course: &Course, folder: &str) -> Result<bool, Problem> {
        #[derive(Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Entity {
            submissions: Vec<serde::de::IgnoredAny>,
        }
        let path = format!(
            "{}/dropbox/folders/{folder}/submissions/mysubmissions/",
            course.org_unit_id
        );
        let found: Vec<Entity> = self.list(&path).await?;
        Ok(found.iter().any(|e| !e.submissions.is_empty()))
    }

    pub async fn grades(&self, course: &Course) -> Result<Vec<Grade>, Problem> {
        #[derive(Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Value {
            grade_object_identifier: String,
            grade_object_name: String,
            #[serde(default)]
            grade_object_type: u8,
            #[serde(default)]
            displayed_grade: Option<String>,
            points_numerator: Option<f64>,
            points_denominator: Option<f64>,
            weighted_denominator: Option<f64>,
            released_date: Option<DateTime<Utc>>,
        }
        /// A category, and three kinds of total.
        const SUMS: [u8; 5] = [5, 6, 7, 8, 9];
        let path = format!("{}/grades/values/myGradeValues/", course.org_unit_id);
        let values: Vec<Value> = self.list(&path).await?;
        let grades = values.into_iter().filter(|v| !SUMS.contains(&v.grade_object_type));
        let grades = grades.filter_map(|v| {
            let shown = v.displayed_grade.filter(|g| !g.trim().is_empty())?;
            let percent = v.points_numerator.zip(v.points_denominator);
            let percent = percent.filter(|(_, of)| *of > 0.0).map(|(got, of)| got / of * 100.0);
            Some(Grade {
                id: v.grade_object_identifier,
                course: course.code.clone(),
                title: v.grade_object_name.trim().to_owned(),
                shown: shown.trim().to_owned(),
                percent,
                weight: v.weighted_denominator.filter(|w| *w > 0.0),
                released: v.released_date,
                entry: None,
            })
        });
        Ok(grades.collect())
    }

    pub async fn announcements(&self, course: &Course) -> Result<Vec<Announcement>, Problem> {
        #[derive(Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Item {
            id: u64,
            title: String,
            #[serde(default)]
            is_hidden: bool,
            #[serde(default)]
            body: Option<Body>,
            start_date: Option<DateTime<Utc>>,
            created_date: Option<DateTime<Utc>>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Body {
            text: Option<String>,
            html: Option<String>,
        }
        let items: Vec<Item> = self.list(&format!("{}/news/", course.org_unit_id)).await?;
        let shown = items.into_iter().filter(|i| !i.is_hidden);
        let shown = shown.filter_map(|i| {
            let body = i.body.unwrap_or(Body { text: None, html: None });
            let html = body.html.filter(|h| !h.trim().is_empty());
            Some(Announcement {
                id: i.id,
                title: i.title.trim().to_owned(),
                text: html.map_or_else(|| body.text.unwrap_or_default(), |h| plain(&h)),
                at: i.start_date.or(i.created_date)?,
            })
        });
        Ok(shown.collect())
    }

    /// Every PDF in the course's content, whatever module it is in.
    pub async fn pdfs(&self, course: &Course) -> Result<Vec<PdfTopic>, Problem> {
        #[derive(Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Module {
            #[serde(default)]
            modules: Vec<Module>,
            #[serde(default)]
            topics: Vec<Topic>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Topic {
            topic_id: u64,
            title: String,
            url: Option<String>,
            #[serde(default)]
            type_identifier: String,
            last_modified_date: Option<DateTime<Utc>>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Contents {
            modules: Vec<Module>,
        }
        let path = format!("/d2l/api/le/{}/{}/content/toc", self.versions.le, course.org_unit_id);
        let contents: Contents = get_json(&self.access, join(&self.base, &path)?, JSON).await?;
        let (mut found, mut left) = (vec![], contents.modules);
        while !left.is_empty() {
            let mut inner = vec![];
            for module in left {
                for t in module.topics {
                    let name = t.url.unwrap_or_default().to_lowercase();
                    let is_pdf = name.split('?').next().is_some_and(|n| n.ends_with(".pdf"));
                    if is_pdf && t.type_identifier == "File" {
                        found.push(PdfTopic {
                            id: t.topic_id,
                            title: t.title.trim().to_owned(),
                            changed: t.last_modified_date,
                        });
                    }
                }
                inner.extend(module.modules);
            }
            left = inner;
        }
        // The newest first.
        found.sort_by_key(|p| std::cmp::Reverse(p.changed));
        Ok(found)
    }

    /// The file itself, or `None` if it is too big.
    pub async fn file(&self, course: &Course, topic: u64, most: usize) -> Result<Option<Vec<u8>>, Problem> {
        let path = format!(
            "/d2l/api/le/{}/{}/content/topics/{topic}/file",
            self.versions.le, course.org_unit_id
        );
        self.access.get_bytes(&join(&self.base, &path)?, most).await
    }

    /// Reads a whole list. LEARN sends either plain lists or pages.
    async fn list<T: DeserializeOwned>(&self, path: &str) -> Result<Vec<T>, Problem> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Reply<T> {
            All(Vec<T>),
            Page {
                #[serde(rename = "Next")]
                next: Option<String>,
                #[serde(rename = "Objects")]
                objects: Vec<T>,
            },
        }
        let mut url = join(&self.base, &format!("/d2l/api/le/{}/{path}", self.versions.le))?;
        let mut found = vec![];
        for _ in 0..MAX_PAGES {
            match get_json(&self.access, url, JSON).await? {
                Reply::All(items) => return Ok(items),
                Reply::Page { next, objects } => {
                    found.extend(objects);
                    match next {
                        Some(next) => url = join(&self.base, &next)?,
                        None => return Ok(found),
                    }
                }
            }
        }
        Err(Problem::Unreadable)
    }
}

/// The text of a page's part, with a line for each block.
fn plain(html: &str) -> String {
    const BLOCKS: [&str; 16] = [
        "p",
        "div",
        "li",
        "ul",
        "ol",
        "br",
        "tr",
        "table",
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "blockquote",
        "section",
    ];
    let page = Html::parse_fragment(html);
    let mut text = String::new();
    for edge in page.root_element().traverse() {
        let (node, opens) = match edge {
            Edge::Open(node) => (node, true),
            Edge::Close(node) => (node, false),
        };
        match node.value() {
            Node::Text(t) if opens => {
                let hidden = |n: ego_tree::NodeRef<Node>| {
                    n.value()
                        .as_element()
                        .is_some_and(|e| matches!(e.name(), "style" | "script"))
                };
                if !node.parent().is_some_and(hidden) {
                    text.push_str(&t.replace(['\n', '\r'], " "));
                }
            }
            Node::Element(e) if BLOCKS.contains(&e.name()) => text.push('\n'),
            // Cells of a row stay on its line.
            Node::Element(e) if !opens && matches!(e.name(), "td" | "th") => text.push(' '),
            _ => {}
        }
    }
    let lines = text.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "));
    lines.filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}

fn undated(source: Source, source_id: String, course: &Course, title: &str) -> Deadline {
    Deadline {
        source,
        source_id,
        course: course.code.clone(),
        title: title.trim().to_owned(),
        due_at: None,
        all_day: false,
        closes_at: None,
        weight: None,
        date_text: None,
        sitting: None,
        submitted: false,
    }
}

fn ids(courses: &[Course]) -> String {
    courses
        .iter()
        .map(|c| c.org_unit_id.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Enrolment {
    org_unit: EnrolledUnit,
    access: Openness,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct EnrolledUnit {
    id: u64,
    name: String,
    #[serde(default)]
    code: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Openness {
    is_active: bool,
    can_access: bool,
    start_date: Option<DateTime<Utc>>,
    end_date: Option<DateTime<Utc>>,
}

impl Enrolment {
    fn course(self, now: DateTime<Utc>) -> Course {
        let Openness {
            is_active,
            can_access,
            start_date,
            end_date,
        } = self.access;
        let when = if start_date.is_some_and(|t| t > now) {
            When::OpensLater(start_date)
        } else if !can_access {
            When::Closed
        } else if !is_active || end_date.is_some_and(|t| t < now) {
            When::Older
        } else {
            When::Current
        };
        let name = self.org_unit.name.trim().to_owned();
        Course {
            org_unit_id: self.org_unit.id,
            code: course_code(&name).unwrap_or_else(|| name.clone()),
            // The name first: it is what the student sees.
            term: Term::find(&name).or_else(|| Term::find(&self.org_unit.code)),
            name,
            when,
        }
    }
}

/// A course ID, which LEARN writes as a number in some places and text in others.
#[derive(Deserialize)]
#[serde(untagged)]
enum OrgUnit {
    Number(u64),
    Text(String),
}

impl OrgUnit {
    fn find<'a>(&self, courses: &'a [Course]) -> Result<&'a Course, Problem> {
        let id = match self {
            OrgUnit::Number(n) => Some(*n),
            OrgUnit::Text(t) => t.parse().ok(),
        };
        courses
            .iter()
            .find(|c| Some(c.org_unit_id) == id)
            .ok_or(Problem::Unreadable)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Event {
    calendar_event_id: u64,
    org_unit_id: OrgUnit,
    title: String,
    event_type: Option<u8>,
    start_date_time: Option<DateTime<Utc>>,
    is_all_day_event: bool,
    start_day: Option<String>,
    #[serde(default)]
    is_recurring: bool,
}

impl Event {
    /// `None` for opening times, and for events that are not course work.
    fn deadline(self, course: &Course) -> Option<Deadline> {
        let (title, by_title) = entry_kind(self.title.trim());
        let kind = match self.event_type {
            Some(6) => EntryKind::Due,
            Some(3 | 5) => EntryKind::Closes,
            Some(2 | 4) => EntryKind::Opens,
            _ => by_title,
        };
        let day = self
            .start_day
            .as_deref()
            .and_then(toronto_day)
            .filter(|_| self.is_all_day_event);
        let at = day.or(self.start_date_time);
        let sure = kind != EntryKind::Other || is_work(title, self.is_recurring)?;
        let (due_at, closes_at) = match kind {
            EntryKind::Opens => return None,
            EntryKind::Closes => (None, at),
            EntryKind::Due | EntryKind::Other => (at, None),
        };
        // Repeats of one event share an ID.
        let id = match at {
            Some(at) if self.is_recurring => {
                format!("{}@{}", self.calendar_event_id, at.timestamp())
            }
            _ => self.calendar_event_id.to_string(),
        };
        Some(Deadline {
            due_at,
            closes_at,
            all_day: day.is_some() && due_at.is_some(),
            date_text: (!sure).then(|| UNSURE.into()),
            ..undated(Source::LearnCalendar, id, course, title)
        })
    }
}

/// Whether an entry that someone typed is work, or may be some. `None` for a
/// class and the like, and for what is given out.
fn is_work(title: &str, repeats: bool) -> Option<bool> {
    let new = |pattern: &str| Regex::new(&format!(r"(?i)\b(?:{pattern})\b")).unwrap();
    static ALL: OnceLock<[Regex; 6]> = OnceLock::new();
    let named = format!(r"{WORK}|assessments?|(?:a|q|hw|ps)\s?\d+");
    let [due, given, in_class, work, class, session] = ALL.get_or_init(|| {
        [
            new(r"due|deadlines?|closes?|submit|submissions?|hand(?:ed)?[ -]?in"),
            new(r"released?|posted|opens?|available"),
            // "Tutorial quiz 3" is a quiz.
            new(&format!(r"(?:tutorial|class|seminar|lecture|week(?:ly)?|module|chapter|unit)(?: \d+)? ({WORK})")),
            new(&named),
            new(
                r"lectures?|lec|tutorials?|tut|class(?:es)?|seminars?|office hours?|holidays?|break|week|day|good friday|easter|thanksgiving|sessions?|reviews?|help|practice|q ?& ?a|workshops?|drop-?in|period|begins?|starts?|ends?|cancell?ed|module|chapter|unit|topic",
            ),
            // One in every week is a class, too.
            new(r"labs?|presentations?|demos?"),
        ]
    });
    if due.is_match(title) {
        return Some(true);
    }
    if given.is_match(title) {
        return None;
    }
    let title = in_class.replace_all(title, "$1");
    let title = if repeats {
        session.replace_all(&title, " ")
    } else {
        title
    };
    let is_named = work.is_match(&title);
    let is_class = class.is_match(&work.replace_all(&title, " "));
    match (is_named, is_class) {
        (true, false) => Some(true),
        (false, true) => None,
        _ => (!repeats).then_some(false),
    }
}

/// Midnight in Toronto at the start of a day such as "2027-02-03T00:00:00.000".
fn toronto_day(text: &str) -> Option<DateTime<Utc>> {
    let day: NaiveDate = text.get(..10)?.parse().ok()?;
    let start = day.and_time(NaiveTime::MIN).and_local_timezone(Toronto).single()?;
    Some(start.with_timezone(&Utc))
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;
    use crate::session::testing::client;
    use crate::test_server::TestServer;

    pub fn learn_at(server: &TestServer) -> Learn {
        let (access, base) = client(server);
        Learn {
            access,
            base,
            versions: Versions {
                lp: "1.50".into(),
                le: "1.80".into(),
            },
        }
    }

    pub fn enrolment(id: u64, name: &str, access: &str) -> String {
        format!(r#"{{"OrgUnit":{{"Id":{id},"Name":"{name}","Code":"x_{id}"}},"Access":{{{access}}}}}"#)
    }

    pub const OPEN: &str = r#""IsActive":true,"CanAccess":true,"StartDate":null,"EndDate":null"#;

    pub fn enrolments(items: &[String]) -> String {
        format!(
            r#"{{"PagingInfo":{{"Bookmark":"9","HasMoreItems":false}},"Items":[{}]}}"#,
            items.join(",")
        )
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::testing::*;
    use super::*;
    use crate::merge::testing::*;
    use crate::session::testing::EXPIRED;
    use crate::test_server::{response, TestServer};
    use crate::types::Source;

    fn now() -> DateTime<Utc> {
        "2027-02-01T12:00:00Z".parse().unwrap()
    }

    pub fn cs136() -> Course {
        Course {
            org_unit_id: 11,
            code: "CS 136".into(),
            name: "CS 136 - Winter 2027".into(),
            term: Term::from_code("1271"),
            when: When::Current,
        }
    }

    fn ok(body: &'static str) -> TestServer {
        TestServer::start(move |_| response("200 OK", "", body))
    }

    #[tokio::test]
    async fn courses_follow_all_pages() {
        let server = TestServer::start(|path| {
            assert!(path.starts_with("/d2l/api/lp/1.50/enrollments/myenrollments/?orgUnitTypeId=3"));
            let first = enrolments(&[enrolment(11, "CS 136 - Winter 2027", OPEN)])
                .replace("\"HasMoreItems\":false", "\"HasMoreItems\":true");
            let second = enrolments(&[enrolment(12, "Co-op Community", OPEN)]);
            response("200 OK", "", if path.contains("bookmark=9") { &second } else { &first })
        });
        let found = learn_at(&server).list_courses(now()).await.unwrap();
        let codes: Vec<_> = found.iter().map(|c| c.code.as_str()).collect();
        assert_eq!(codes, ["CS 136", "Co-op Community"]);
        assert_eq!(found[0], cs136());
    }

    #[tokio::test]
    async fn the_semester_can_come_from_the_course_code() {
        let body = enrolments(&[
            enrolment(11, "CS 136", OPEN).replace("x_11", "CS136_LEC_1271"),
            enrolment(12, "Co-op Community", OPEN),
        ]);
        let server = TestServer::start(move |_| response("200 OK", "", &body));
        let found = learn_at(&server).list_courses(now()).await.unwrap();
        assert_eq!((found[0].term, found[1].term), (Term::from_code("1271"), None));
    }

    #[tokio::test]
    async fn a_page_that_repeats_is_an_error_not_a_loop() {
        let server = TestServer::start(|_| {
            let page =
                enrolments(&[enrolment(11, "CS 136", OPEN)]).replace("\"HasMoreItems\":false", "\"HasMoreItems\":true");
            response("200 OK", "", &page)
        });
        assert_eq!(learn_at(&server).list_courses(now()).await, Err(Problem::Unreadable));
    }

    #[tokio::test]
    async fn courses_are_sorted_into_current_later_and_older() {
        let access = |can: bool, start: &str, end: &str| {
            format!(r#""IsActive":true,"CanAccess":{can},"StartDate":{start},"EndDate":{end}"#)
        };
        let (past, future) = ("\"2026-09-01T04:00:00Z\"", "\"2027-05-01T04:00:00Z\"");
        let opens = future.trim_matches('"').parse().unwrap();
        for (access, expected) in [
            (OPEN.to_owned(), When::Current),
            (access(true, past, future), When::Current),
            // Active flags stay on for years, so the end date decides.
            (access(true, past, past), When::Older),
            (access(false, past, "null"), When::Closed),
            (access(false, future, "null"), When::OpensLater(Some(opens))),
            (access(true, future, "null"), When::OpensLater(Some(opens))),
            (OPEN.replace("\"IsActive\":true", "\"IsActive\":false"), When::Older),
        ] {
            let body = enrolments(&[enrolment(11, "CS 136", &access)]);
            let server = TestServer::start(move |_| response("200 OK", "", &body));
            let found = learn_at(&server).list_courses(now()).await.unwrap();
            assert_eq!(found[0].when, expected, "{access}");
        }
    }

    #[tokio::test]
    async fn dropbox_due_date_is_read() {
        let server = ok(r#"[
            {"Id":1,"Name":"A3","IsHidden":false,"DueDate":"2027-02-04T04:59:00.000Z",
             "Availability":{"StartDate":null,"EndDate":"2027-02-06T04:59:00.000Z"}},
            {"Id":2,"Name":"Secret","IsHidden":true,"DueDate":null,"Availability":null}
        ]"#);
        let found = learn_at(&server).assignments(&cs136()).await.unwrap();
        let expected = Deadline {
            closes_at: at(FEB5_LATE),
            ..learn("1", "A3", FEB3_LATE)
        };
        assert_eq!(found, [expected]);
        assert!(server
            .next_request()
            .contains("get /d2l/api/le/1.80/11/dropbox/folders/ "));
        let shown = found[0].due_at.unwrap().with_timezone(&chrono_tz::America::Toronto);
        assert_eq!(shown.to_string(), "2027-02-03 23:59:00 EST");
    }

    #[tokio::test]
    async fn missing_due_date_is_none() {
        let server = ok(r#"[{"Id":1,"Name":"A3","IsHidden":false,"DueDate":null,
            "Availability":{"StartDate":null,"EndDate":"2027-02-04T04:59:00.000Z"}}]"#);
        let found = learn_at(&server).assignments(&cs136()).await.unwrap();
        assert_eq!((found[0].due_at, found[0].closes_at), (None, at(FEB3_LATE)));
    }

    #[tokio::test]
    async fn submitted_when_any_submission_exists() {
        for (body, expected) in [
            (r#"[{"Entity":{},"Status":1,"Submissions":[{"Id":1}]}]"#, true),
            ("[]", false),
            (r#"[{"Entity":{},"Status":0,"Submissions":[]}]"#, false),
        ] {
            let server = ok(body);
            assert_eq!(learn_at(&server).submitted(&cs136(), "5").await, Ok(expected), "{body}");
            assert!(server
                .next_request()
                .contains("get /d2l/api/le/1.80/11/dropbox/folders/5/submissions/mysubmissions/ "));
        }
    }

    #[tokio::test]
    async fn grades_are_read_as_learn_shows_them() {
        let server = ok(r#"[
            {"GradeObjectIdentifier":"1","GradeObjectName":"Quiz 1","GradeObjectType":1,"DisplayedGrade":"8 / 10",
             "PointsNumerator":8,"PointsDenominator":10,"WeightedNumerator":3.2,"WeightedDenominator":4,
             "ReleasedDate":"2027-02-01T15:00:00.000Z"},
            {"GradeObjectIdentifier":"2","GradeObjectName":"Participation","GradeObjectType":2,"DisplayedGrade":"Pass"},
            {"GradeObjectIdentifier":"3","GradeObjectName":"Bonus","GradeObjectType":1,"DisplayedGrade":"1 / 0",
             "PointsNumerator":1,"PointsDenominator":0},
            {"GradeObjectIdentifier":"4","GradeObjectName":"Quizzes","GradeObjectType":9,"DisplayedGrade":"80 %",
             "PointsNumerator":8,"PointsDenominator":10,"WeightedNumerator":16,"WeightedDenominator":20},
            {"GradeObjectIdentifier":"5","GradeObjectName":"Final Calculated Grade","GradeObjectType":7,"DisplayedGrade":"80 %",
             "PointsNumerator":8,"PointsDenominator":10,"WeightedNumerator":80,"WeightedDenominator":100},
            {"GradeObjectIdentifier":"6","GradeObjectName":"Midterm","GradeObjectType":1,"DisplayedGrade":""}
        ]"#);
        let found = learn_at(&server).grades(&cs136()).await.unwrap();
        let brief: Vec<_> = found
            .iter()
            .map(|g| (g.title.as_str(), g.shown.as_str(), g.percent, g.weight))
            .collect();
        // Totals would be counted twice.
        assert_eq!(
            brief,
            [
                ("Quiz 1", "8 / 10", Some(80.0), Some(4.0)),
                ("Participation", "Pass", None, None),
                ("Bonus", "1 / 0", None, None)
            ]
        );
        assert_eq!(
            (found[0].course.as_str(), found[0].released),
            ("CS 136", at("2027-02-01T15:00:00Z"))
        );
        assert!(server
            .next_request()
            .contains("get /d2l/api/le/1.80/11/grades/values/mygradevalues/ "));
    }

    #[tokio::test]
    async fn announcements_keep_their_lines_apart() {
        let server = ok(r#"[
            {"Id":1,"IsHidden":false,"IsPublished":true,"Title":"Quiz news","CreatedDate":"2027-01-30T15:00:00.000Z",
             "StartDate":"2027-02-02T15:00:00.000Z",
             "Body":{"Text":"","Html":"<p>Hi&nbsp;all.</p><ul><li>Quiz 2 is <b>Feb 9</b></li><li>Bring<br>a pencil</li></ul><style>p{}</style>"}},
            {"Id":2,"IsHidden":true,"Title":"Later","CreatedDate":null,"StartDate":null,"Body":{"Text":"x","Html":""}},
            {"Id":3,"IsHidden":false,"Title":"Plain","CreatedDate":"2027-01-30T15:00:00.000Z","StartDate":null,
             "Body":{"Text":"One\nTwo","Html":null}}
        ]"#);
        let found = learn_at(&server).announcements(&cs136()).await.unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].text, "Hi all.\nQuiz 2 is Feb 9\nBring\na pencil");
        assert_eq!(Some(found[0].at), at("2027-02-02T15:00:00Z"));
        assert_eq!(found[1].text, "One\nTwo");
    }

    #[tokio::test]
    async fn pdfs_are_found_in_every_module() {
        let server = ok(r#"{"Modules":[{"ModuleId":1,"Title":"Week 1","Modules":[
              {"ModuleId":2,"Title":"Extra","Modules":[],"Topics":[
                {"TopicId":7,"Title":"Handout","Url":"/content/x/Handout.PDF?ou=11","TypeIdentifier":"File","LastModifiedDate":"2027-01-12T15:00:00.000Z"}]}],
            "Topics":[
                {"TopicId":5,"Title":"Slides","Url":"/content/x/slides.pptx","TypeIdentifier":"File","LastModifiedDate":null},
                {"TopicId":6,"Title":"Schedule","Url":"/content/x/schedule.pdf","TypeIdentifier":"File","LastModifiedDate":null},
                {"TopicId":8,"Title":"Elsewhere","Url":"https://example.com/a.pdf","TypeIdentifier":"Link"},
                {"TopicId":9,"Title":"Later","Url":null,"TypeIdentifier":"File"}]}]}"#);
        let found = learn_at(&server).pdfs(&cs136()).await.unwrap();
        let brief: Vec<_> = found.iter().map(|p| (p.id, p.title.as_str(), p.changed)).collect();
        assert_eq!(
            brief,
            [(7, "Handout", at("2027-01-12T15:00:00Z")), (6, "Schedule", None)]
        );
    }

    #[tokio::test]
    async fn a_huge_file_is_not_downloaded() {
        let server = ok("0123456789");
        let learn = learn_at(&server);
        assert_eq!(learn.file(&cs136(), 7, 10).await, Ok(Some(b"0123456789".to_vec())));
        assert_eq!(learn.file(&cs136(), 7, 9).await, Ok(None));
        assert!(server
            .next_request()
            .contains("get /d2l/api/le/1.80/11/content/topics/7/file"));
        // Without saying how long it is.
        let server = TestServer::start(|_| format!("HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{}", "x".repeat(100)));
        assert_eq!(learn_at(&server).file(&cs136(), 7, 99).await, Ok(None));
    }

    #[tokio::test]
    async fn quizzes_follow_all_pages() {
        let quiz = |id: u8, next: &str| {
            format!(
                r#"{{"Next":{next},"Objects":[{{"QuizId":{id},"Name":"Quiz {id}","IsActive":true,
                    "StartDate":null,"EndDate":null,"DueDate":"2027-02-04T04:59:00.000Z"}}]}}"#
            )
        };
        let first = quiz(1, "\"/d2l/api/le/1.80/11/quizzes/?bookmark=1\"");
        let second = quiz(2, "null");
        let server = TestServer::start(move |path| {
            response("200 OK", "", if path.contains("bookmark") { &second } else { &first })
        });
        let found = learn_at(&server).quizzes(&cs136()).await.unwrap();
        let ids: Vec<_> = found.iter().map(|d| (d.source, d.source_id.as_str())).collect();
        assert_eq!(ids, [(Source::LearnQuiz, "1"), (Source::LearnQuiz, "2")]);
    }

    #[tokio::test]
    async fn a_next_page_on_another_site_is_refused() {
        let other = TestServer::start(|_| response("200 OK", "", r#"{"Next":null,"Objects":[]}"#));
        let body = format!(r#"{{"Next":"{}/next","Objects":[]}}"#, other.url);
        let server = TestServer::start(move |_| response("200 OK", "", &body));
        assert_eq!(learn_at(&server).quizzes(&cs136()).await, Err(Problem::Unreadable));
    }

    #[tokio::test]
    async fn failures_are_never_empty() {
        for (reply, expected) in [
            (response("403 Forbidden", "", ""), Problem::Refused),
            (response("200 OK", "", EXPIRED), Problem::SignedOut),
            (response("200 OK", "", "{}"), Problem::Unreadable),
        ] {
            let server = TestServer::start(move |_| reply.clone());
            let learn = learn_at(&server);
            assert_eq!(learn.assignments(&cs136()).await, Err(expected));
            assert_eq!(learn.quizzes(&cs136()).await, Err(expected));
            assert_eq!(learn.submitted(&cs136(), "5").await, Err(expected));
            assert_eq!(learn.grades(&cs136()).await, Err(expected));
            assert_eq!(learn.announcements(&cs136()).await, Err(expected));
            assert_eq!(learn.pdfs(&cs136()).await, Err(expected));
            assert_eq!(learn.calendar(&[cs136()], now()).await, Err(expected));
            assert_eq!(learn.content(&[cs136()]).await, Err(expected));
        }
        let empty = ok("[]");
        assert_eq!(learn_at(&empty).assignments(&cs136()).await, Ok(vec![]));
    }

    fn event(id: u8, title: &str, kind: &str) -> String {
        format!(
            r#"{{"CalendarEventId":{id},"OrgUnitId":11,"Title":"{title}","EventType":{kind},
                "StartDateTime":"2027-02-04T04:59:00.000Z","EndDateTime":null,
                "IsAllDayEvent":false,"StartDay":null,"IsRecurring":false}}"#
        )
    }

    async fn calendar(events: &[String]) -> Vec<Deadline> {
        let body = format!(r#"{{"Next":null,"Objects":[{}]}}"#, events.join(","));
        let server = TestServer::start(move |_| response("200 OK", "", &body));
        let found = learn_at(&server).calendar(&[cs136()], now()).await.unwrap();
        let request = server.next_request();
        assert!(request.contains("/d2l/api/le/1.80/calendar/events/myevents/?orgunitidscsv=11&"));
        assert!(request.contains("startdatetime=2027-01-"), "{request}");
        assert!(found.iter().all(|d| d.course == "CS 136"));
        found
    }

    #[tokio::test]
    async fn only_due_entries_are_deadlines() {
        let found = calendar(&[
            event(1, "A3 - Due", "6"),
            event(2, "Quiz 1 - Availability Ends", "3"),
            event(3, "Quiz 1 - Available", "2"),
            // Older versions of LEARN send no type.
            event(4, "A4 - Due", "null"),
        ])
        .await;
        let shown: Vec<_> = found
            .iter()
            .map(|d| (d.title.as_str(), d.due_at, d.closes_at))
            .collect();
        assert_eq!(
            shown,
            [
                ("A3", at(FEB3_LATE), None),
                ("Quiz 1", None, at(FEB3_LATE)),
                ("A4", at(FEB3_LATE), None),
            ]
        );
    }

    #[tokio::test]
    async fn exams_are_kept_and_lectures_are_not() {
        let found = calendar(&[
            event(1, "Midterm 1", "1"),
            event(2, "Final Exam", "null"),
            event(3, "Lecture 5", "1"),
            event(4, "Latest office hours", "1"),
        ])
        .await;
        let titles: Vec<_> = found.iter().map(|d| d.title.as_str()).collect();
        assert_eq!(titles, ["Midterm 1", "Final Exam"]);
    }

    #[tokio::test]
    async fn typed_entries_are_work_or_are_asked_about() {
        let once = |title: &str| event(1, title, "null");
        let weekly = |title: &str| once(title).replace("\"IsRecurring\":false", "\"IsRecurring\":true");
        for (is, titles) in [
            (
                "work",
                &[
                    "Homework 3",
                    "Project Milestone 2",
                    "Project proposal",
                    "Term paper",
                    "Mid-term",
                    "Problem set 4",
                    "HW4",
                    "A4",
                    "WebWork 5",
                    "Deliverable 1",
                    "Submit topic",
                    "Lab report 2",
                    "Lab 4",
                    "Essay 1",
                    "Presentation",
                    "Case study",
                    "Peer review",
                    "Discussion post 3",
                    "Draft hand-in",
                    "Assessment 2",
                    "Tutorial quiz 3",
                    "Week 5 quiz",
                    "Class test",
                    "Lecture notes due",
                ][..],
            ),
            (
                "asked",
                &[
                    "Client meeting",
                    "MATLAB Grader 3",
                    "Lecture 8: Midterm 1",
                    "Midterm review session",
                    "No class (midterm)",
                    "Exam period begins",
                ],
            ),
            (
                "left out",
                &[
                    "Lecture 5",
                    "Tutorial 5",
                    "Latest office hours",
                    "Classes end",
                    "Seminar: Ethics",
                    "Reading week",
                    "Family Day",
                    "Good Friday",
                    "Assignment 4 released",
                    "Q&A session",
                    "Week 6",
                ],
            ),
        ] {
            for title in titles {
                let found = calendar(&[once(title)]).await;
                let was = match found.first() {
                    Some(d) if d.date_text.as_deref() == Some(UNSURE) => "asked",
                    Some(_) => "work",
                    None => "left out",
                };
                assert_eq!(was, is, "{title}");
            }
        }
        for (title, is) in [
            ("Weekly quiz", true),
            ("Reflection due", true),
            ("Lab", false),
            ("Team meeting", false),
            ("Assignment help session", false),
        ] {
            let found = calendar(&[weekly(title)]).await;
            assert_eq!(found.iter().any(|d| d.date_text.is_none()), is, "{title}");
            assert_eq!(found.len(), usize::from(is), "{title}");
        }
    }

    #[tokio::test]
    async fn all_day_exam_is_a_day_not_a_time() {
        let all_day = event(1, "Midterm", "1")
            .replace(
                "\"StartDateTime\":\"2027-02-04T04:59:00.000Z\"",
                "\"StartDateTime\":null",
            )
            .replace("\"IsAllDayEvent\":false", "\"IsAllDayEvent\":true")
            .replace("\"StartDay\":null", "\"StartDay\":\"2027-02-03T00:00:00.000\"");
        let found = calendar(&[all_day]).await;
        assert_eq!((found[0].due_at, found[0].all_day), (at(FEB3_DAY), true));
    }

    #[tokio::test]
    async fn content_items_need_a_due_date() {
        let item = |id: u8, due: &str, exempt: bool| {
            format!(
                r#"{{"OrgUnitId":"11","ItemId":{id},"ItemName":"Reading {id}","DueDate":{due},
                    "EndDate":null,"IsExempt":{exempt}}}"#
            )
        };
        let due = "\"2027-02-04T04:59:00.000Z\"";
        let body = format!(
            r#"{{"Next":null,"Objects":[{},{},{}]}}"#,
            item(1, due, false),
            item(2, "null", false),
            item(3, due, true)
        );
        let server = TestServer::start(move |_| response("200 OK", "", &body));
        let found = learn_at(&server).content(&[cs136()]).await.unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].course.as_str(), found[0].source),
            ("CS 136", Source::LearnContent)
        );
        assert_eq!(found[0].due_at, at(FEB3_LATE));
    }

    #[tokio::test]
    async fn a_quiz_that_was_written_is_finished() {
        // A file is complete once it was opened, which finishes nothing.
        let item = |id: u8, kind: u8, due: &str, at: &str| {
            format!(
                r#"{{"OrgUnitId":"11","ItemId":{id},"ItemName":"Quiz {id}","DueDate":{due},"EndDate":{at},
                    "ActivityType":{kind},"DateCompleted":{at},"IsExempt":false}}"#
            )
        };
        let day = "\"2027-02-04T04:59:00.000Z\"";
        let items = [
            item(1, 4, day, day),
            item(2, 4, day, "null"),
            item(3, 1, day, day),
            item(4, 4, "null", day),
        ];
        let body = format!(r#"{{"Next":null,"Objects":[{}]}}"#, items.join(","));
        let server = TestServer::start(move |_| response("200 OK", "", &body));
        let found = learn_at(&server).content(&[cs136()]).await.unwrap();
        let done: Vec<_> = found.iter().map(|d| (d.title.as_str(), d.submitted)).collect();
        assert_eq!(
            done,
            [("Quiz 1", true), ("Quiz 2", false), ("Quiz 3", false), ("Quiz 4", true)]
        );
    }

    #[tokio::test]
    async fn many_courses_are_asked_for_in_batches() {
        let server = ok(r#"{"Next":null,"Objects":[]}"#);
        let courses: Vec<_> = (0..101)
            .map(|i| Course {
                org_unit_id: 1000 + i,
                ..cs136()
            })
            .collect();
        learn_at(&server).content(&courses).await.unwrap();
        assert!(server.next_request().contains("1099"));
        assert!(server.next_request().contains("1100"));
    }
}
