//! The student's own course outlines on outline.uwaterloo.ca. Read only.
//!
//! The list comes from the request the site's front page makes for "My
//! Enrolled Courses". With a course code, the same request finds every
//! outline of that course at Waterloo. It is not documented and may change.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::Url;

use crate::access::Access;
use crate::outline::{parse_outline_for, Outline, OutlineProblem};
use crate::session::{get_json, get_page, join, log, Problem, JSON};
use crate::term::Term;
use crate::types::course_codes;

pub const OUTLINE: &str = "https://outline.uwaterloo.ca";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Listed {
    /// Cross-listed courses have several.
    pub codes: Vec<String>,
    pub title: String,
    pub term: Term,
    /// `None` if there is no page to read.
    pub path: Option<String>,
    /// Whose it is, as the site names them: "Section 001, Made Up".
    #[serde(default)]
    pub label: String,
}

/// One of several outlines of a course.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    /// Its page.
    pub id: String,
    pub label: String,
}

/// The pages to choose from, each with a name of its own.
pub fn choices(found: &[Listed]) -> Vec<Choice> {
    let name = |l: &Listed| if l.label.is_empty() { &l.title } else { &l.label }.clone();
    let names: Vec<String> = found.iter().map(name).collect();
    let several = |name: &String| names.iter().filter(|n| *n == name).count() > 1;
    let label = |i: usize| match &names[i] {
        n if n.is_empty() || several(n) => format!("{n} {}", i + 1).trim_start().to_owned(),
        n => n.clone(),
    };
    let choice = |(i, l): (usize, &Listed)| {
        Some(Choice {
            id: l.path.clone()?,
            label: label(i),
        })
    };
    found.iter().enumerate().filter_map(choice).collect()
}

#[derive(Deserialize)]
struct Row {
    term: String,
    courses: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    url: Option<String>,
    // One text or a list, so whatever comes.
    #[serde(default)]
    sections: Value,
    #[serde(default)]
    instructors: Value,
}

/// "002, 003", from a text, a number or a list of them.
fn words(value: &Value) -> String {
    match value {
        Value::String(text) => text.trim().to_owned(),
        Value::Number(n) => n.to_string(),
        Value::Array(all) => {
            let all: Vec<String> = all.iter().map(words).filter(|w| !w.is_empty()).collect();
            all.join(", ")
        }
        _ => String::new(),
    }
}

impl Row {
    fn listed(self) -> Result<Listed, Problem> {
        static PATH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^/viewer/view/[A-Za-z0-9-]+/?$").unwrap());
        let codes = course_codes(&self.courses);
        let section = match words(&self.sections) {
            s if s.starts_with(|c: char| c.is_ascii_digit()) => format!("Section {s}"),
            s => s,
        };
        let label = [section, words(&self.instructors)];
        let label: Vec<String> = label.into_iter().filter(|l| !l.is_empty()).collect();
        Ok(Listed {
            codes: if codes.is_empty() {
                vec![self.courses.trim().to_owned()]
            } else {
                codes
            },
            title: self.title.unwrap_or_default().trim().to_owned(),
            term: Term::from_code(&self.term).ok_or(Problem::Unreadable)?,
            path: self.url.filter(|u| PATH.is_match(u)),
            label: label.join(", "),
        })
    }
}

async fn search(access: &Access, base: &Url, words: &str) -> Result<Vec<Row>, Problem> {
    let path = format!("/viewer/api/search/?q={}", words.replace(' ', "%20"));
    get_json(access, join(base, &path)?, JSON).await
}

/// The student's own courses, which the site gives when there is nothing to
/// search for. It can be empty even for a student with courses.
pub async fn list(access: &Access, base: &Url) -> Result<Vec<Listed>, Problem> {
    search(access, base, "").await?.into_iter().map(Row::listed).collect()
}

/// Whether the student is signed in. The site may answer a visitor with an
/// empty list, so then its front page has to offer signing out.
pub async fn signed_in(access: &Access, base: &Url) -> Result<(), Problem> {
    if !list(access, base).await?.is_empty() || page(access, base, "/viewer/").await?.contains("/oidc/logout") {
        return Ok(());
    }
    log(|| "  the outline site's front page doesn't offer signing out".into());
    Err(Problem::SignedOut)
}

/// Looks up one course in one semester, by any of its codes. More than one
/// answer means that its sections have different outlines.
pub async fn find(access: &Access, base: &Url, codes: &[String], term: Term) -> Result<Vec<Listed>, Problem> {
    let is_code = |c: &&String| course_codes(c) == [(*c).clone()];
    for code in codes.iter().filter(is_code) {
        let mut found: Vec<Listed> = vec![];
        // The search is loose, so other courses and semesters come too.
        for l in search(access, base, code)
            .await?
            .into_iter()
            .filter_map(|r| r.listed().ok())
        {
            let same = l.term == term && l.path.is_some() && l.codes.contains(code);
            if same && !found.iter().any(|f| f.path == l.path) {
                found.push(l);
            }
        }
        if !found.is_empty() {
            return Ok(found);
        }
    }
    Ok(vec![])
}

pub async fn page(access: &Access, base: &Url, path: &str) -> Result<String, Problem> {
    get_page(access, join(base, path)?).await
}

/// Reads one outline, with the sections that you are in, by kind. `Ok(None)`
/// means it gives no dates or marks.
pub async fn read(
    access: &Access,
    base: &Url,
    path: &str,
    term: Term,
    sections: &BTreeMap<String, String>,
) -> Result<Option<Outline>, Problem> {
    match parse_outline_for(&page(access, base, path).await?, sections) {
        Ok(outline) if outline.term == term.name() => Ok(Some(outline)),
        Err(OutlineProblem::NoDates) => Ok(None),
        // Another semester's dates would be wrong without looking wrong.
        Ok(_) | Err(OutlineProblem::NotAnOutline) => Err(Problem::Unreadable),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::testing::client;
    use crate::test_server::{response, TestServer};

    fn term(code: &str) -> Term {
        Term::from_code(code).unwrap()
    }

    #[tokio::test]
    async fn lists_the_students_courses() {
        let server = TestServer::start(|path| {
            assert_eq!(path, "/viewer/api/search/?q=");
            response(
                "200 OK",
                "",
                r#"[
                {"term":"1271","courses":"CS 343, SE 343","sections":"001","title":"Concurrency",
                 "url":"/viewer/view/nc7p8w","instructors":["Made Up"]},
                {"term":"1269","courses":"SE 380","title":"Control","url":null},
                {"term":"1269","courses":"SE 390","title":"Design","url":"https://evil.example/viewer/view/a1"},
                {"term":"1269","courses":"SE 464","title":"Software","url":"/viewer/view/../../oidc/logout/"}
            ]"#,
            )
        });
        let (access, base) = client(&server);
        let found = list(&access, &base).await.unwrap();
        assert_eq!(
            found[0],
            Listed {
                codes: vec!["CS 343".into(), "SE 343".into()],
                title: "Concurrency".into(),
                term: term("1271"),
                path: Some("/viewer/view/nc7p8w".into()),
                label: "Section 001, Made Up".into(),
            }
        );
        let paths: Vec<_> = found[1..].iter().map(|l| l.path.as_deref()).collect();
        assert_eq!(paths, [None; 3], "only this site's outline pages are opened");
    }

    #[tokio::test]
    async fn outlines_are_found_by_course_and_semester() {
        let server = TestServer::start(|path| match path {
            "/viewer/api/search/?q=SE%20212" => response("200 OK", "", "[]"),
            "/viewer/api/search/?q=CS%20212" => response(
                "200 OK",
                "",
                r#"[
                {"term":"1269","courses":"CS 212, SE 212","title":"Logic","url":"/viewer/view/a1"},
                {"term":"1271","courses":"CS 212","title":"Logic","url":"/viewer/view/a2"},
                {"term":"1269","courses":"CS 212E","title":"Other","url":"/viewer/view/a3"},
                {"term":"TBD","courses":"CS 212","url":"/viewer/view/a4"},
                {"term":"1269","courses":"CS 212","title":"No page","url":null}
            ]"#,
            ),
            _ => panic!("{path}"),
        });
        let (access, base) = client(&server);
        let codes = ["SE 212".to_owned(), "CS 212".to_owned()];
        let found = find(&access, &base, &codes, term("1269")).await.unwrap();
        assert_eq!(
            found.iter().map(|l| l.path.as_deref()).collect::<Vec<_>>(),
            [Some("/viewer/view/a1")]
        );
    }

    #[test]
    fn several_outlines_are_told_apart() {
        let labels = |rows: &str| {
            let rows: Vec<Row> = serde_json::from_str(rows).unwrap();
            let listed: Vec<_> = rows.into_iter().map(|r| r.listed().unwrap()).collect();
            choices(&listed).into_iter().map(|c| c.label).collect::<Vec<_>>()
        };
        let row = |n: u32, more: &str| {
            format!(r#"{{"term":"1271","courses":"CS 136","title":"Invented","url":"/viewer/view/a{n}"{more}}}"#)
        };
        let two = |a: &str, b: &str| labels(&format!("[{},{}]", row(1, a), row(2, b)));
        assert_eq!(
            two(
                r#","sections":"001","instructors":["Made Up"]"#,
                r#","sections":["002","003"],"instructors":["Some One","Any One"]"#
            ),
            ["Section 001, Made Up", "Section 002, 003, Some One, Any One"]
        );
        assert_eq!(
            two(
                r#","sections":"LEC 001","instructors":"Made Up""#,
                r#","sections":4,"instructors":null"#
            ),
            ["LEC 001, Made Up", "Section 4"]
        );
        // The site doesn't say.
        assert_eq!(two("", ""), ["Invented 1", "Invented 2"]);
        let same = r#","sections":"001","instructors":["Made Up"]"#;
        assert_eq!(two(same, same), ["Section 001, Made Up 1", "Section 001, Made Up 2"]);
    }

    #[tokio::test]
    async fn a_page_that_only_leads_to_the_sign_in_is_signed_out() {
        let shell = r#"<html><title data-redirect-url="/oidc/X/authorize_complete?client_id=X">Redirecting...</title>"#;
        let server = TestServer::start(move |_| response("200 OK", "", shell));
        let (access, base) = client(&server);
        assert_eq!(list(&access, &base).await, Err(Problem::SignedOut));
        assert_eq!(
            read(&access, &base, "/viewer/view/a", term("1269"), &BTreeMap::new()).await,
            Err(Problem::SignedOut)
        );
    }

    #[tokio::test]
    async fn an_empty_list_alone_does_not_prove_a_sign_in() {
        let row = r#"[{"term":"1269","courses":"CS 135","title":"","url":null}]"#;
        let (inside, outside) = (
            r#"<a href="/oidc/logout/">Log Out</a>"#,
            r#"<a href="/oidc/login/">Log In</a>"#,
        );
        for (list, front, expected) in [
            (row, outside, Ok(())),
            ("[]", inside, Ok(())),
            ("[]", outside, Err(Problem::SignedOut)),
        ] {
            let server =
                TestServer::start(move |path| response("200 OK", "", if path == "/viewer/" { front } else { list }));
            let (access, base) = client(&server);
            assert_eq!(signed_in(&access, &base).await, expected, "{list} {front}");
        }
    }

    #[tokio::test]
    async fn failures_are_never_an_empty_list() {
        for (reply, expected) in [
            (
                response("302 Found", "Location: https://sso.example/login\r\n", ""),
                Problem::SignedOut,
            ),
            (response("403 Forbidden", "", ""), Problem::Refused),
            (
                response("200 OK", "", r#"[{"term":"soon","courses":"CS 1","title":""}]"#),
                Problem::Unreadable,
            ),
            (response("200 OK", "", "{}"), Problem::Unreadable),
        ] {
            let server = TestServer::start(move |_| reply.clone());
            let (access, base) = client(&server);
            assert_eq!(list(&access, &base).await, Err(expected));
        }
    }

    #[tokio::test]
    async fn a_signed_out_visit_ends_on_the_sites_own_login_page() {
        let server = TestServer::start(|path| match path {
            "/oidc/login/" => response("200 OK", "", "<html>Sign in</html>"),
            _ => response("302 Found", "Location: /oidc/login/\r\n", ""),
        });
        let (access, base) = client(&server);
        assert_eq!(list(&access, &base).await, Err(Problem::SignedOut));
        assert_eq!(
            read(&access, &base, "/viewer/view/a", term("1269"), &BTreeMap::new()).await,
            Err(Problem::SignedOut)
        );
    }

    #[tokio::test]
    async fn an_outline_page_is_read() {
        let page = include_str!("../../fixtures/outline.html");
        let server = TestServer::start(move |path| match path {
            "/viewer/view/a1" => response("200 OK", "", page),
            "/viewer/view/b2" => response("200 OK", "", page.split("<table").next().unwrap()),
            _ => response("200 OK", "", "<html>Something else</html>"),
        });
        let (access, base) = client(&server);
        let any = BTreeMap::new();
        let read = |path, code| read(&access, &base, path, term(code), &any);
        assert_eq!(read("/viewer/view/a1", "1269").await.unwrap().unwrap().items.len(), 8);
        assert_eq!(read("/viewer/view/b2", "1269").await, Ok(None));
        assert_eq!(read("/viewer/view/c3", "1269").await, Err(Problem::Unreadable));
        assert_eq!(
            read("/viewer/view/a1", "1271").await,
            Err(Problem::Unreadable),
            "dates from another semester are never used"
        );
    }
}
