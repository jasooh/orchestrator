//! Telling from their names whether two tests are the same one.

use crate::merge::normal_title;

#[derive(PartialEq)]
pub enum Kind {
    Final,
    Midterm,
    Quiz,
    /// Says only "test" or "exam".
    Any,
}

/// What sort of test a name says it is. `None` if it is no test.
pub fn kind(title: &str) -> Option<Kind> {
    let title = title.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| title.contains(w));
    if has(&[
        "project",
        "report",
        "presentation",
        "essay",
        "paper",
        "review",
        "assignment",
        "lab",
        "study",
    ]) {
        return None;
    }
    Some(match () {
        _ if has(&["final"]) => Kind::Final,
        _ if has(&["midterm", "mid-term"]) => Kind::Midterm,
        _ if has(&["quiz"]) => Kind::Quiz,
        _ if has(&["test", "exam"]) => Kind::Any,
        _ => return None,
    })
}

pub fn number(title: &str) -> Option<String> {
    let title = normal_title(title);
    title
        .split(' ')
        .find(|w| w.starts_with(|c: char| c.is_ascii_digit()))
        .map(Into::into)
}

/// Whether two names can be the same test, if they are on the same day.
pub fn alike(a: &str, b: &str) -> bool {
    let (Some(x), Some(y)) = (kind(a), kind(b)) else {
        return false;
    };
    let numbers = number(a).zip(number(b)).is_none_or(|(a, b)| a == b);
    numbers && (x == y || x == Kind::Any || y == Kind::Any)
}
