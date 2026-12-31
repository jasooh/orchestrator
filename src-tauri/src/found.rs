//! What a check changed, and how each site is doing.

use std::collections::BTreeMap;

use chrono::{DateTime, TimeDelta, Utc};
use planner_core::updates::Happened;
use serde::{Deserialize, Serialize};

use crate::check::{CourseReport, Part, Trouble};
use crate::grades::Grade;
use crate::merge::{key, key_of, Merged};
use crate::own::{id_of, Entry, Kind, News};
use crate::session::Problem;
use crate::types::{Deadline, Source};

pub type Grades = BTreeMap<String, Vec<Grade>>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceState {
    pub site: String,
    /// When it was last read completely.
    pub checked: Option<DateTime<Utc>>,
    /// When it was read completely for the first time.
    #[serde(default)]
    pub first: Option<DateTime<Utc>>,
    pub problem: Option<Problem>,
    /// You never signed in there.
    #[serde(default)]
    pub left_out: bool,
    /// What it doesn't let students see.
    pub missing: Vec<Part>,
}

pub const LEARN: &str = "LEARN";

fn site_of(part: Part) -> &'static str {
    match part {
        Part::Outline => "Outline",
        Part::Crowdmark => "Crowdmark",
        Part::Odyssey => "Odyssey",
        _ => LEARN,
    }
}

/// Each site after a check. `used` is which you use, as far as that is known,
/// and `whole` whether it read every course.
pub fn sources(
    before: &[SourceState],
    reports: &[CourseReport],
    problems: &[Trouble],
    used: &BTreeMap<String, bool>,
    whole: bool,
    now: DateTime<Utc>,
) -> Vec<SourceState> {
    let sites = [LEARN, "Outline", "Odyssey", "Crowdmark"].into_iter();
    let uses = |site: &str| site == LEARN || used.get(site) == Some(&true);
    // Crowdmark is read only once you signed in to it.
    let sites = sites.filter(|s| *s != "Crowdmark" || uses(s));
    let all = || problems.iter().chain(reports.iter().flat_map(|r| &r.problems));
    sites
        .map(|site| {
            let here = || all().filter(|t| site_of(t.part) == site);
            let closed = |t: &Trouble| t.part.is_extra() && t.problem == Problem::Refused;
            let problem = here().find(|t| !closed(t)).map(|t| t.problem);
            let mut missing: Vec<Part> = here().filter(|t| closed(t)).map(|t| t.part).collect();
            missing.dedup();
            let old = before.iter().find(|s| s.site == site);
            let fixed = old.is_none_or(|s| s.problem.is_some());
            let read = (problem.is_none() && (whole || fixed)).then_some(now);
            let (checked, first) = old.map_or((None, None), |s| (s.checked, s.first));
            SourceState {
                site: site.into(),
                checked: read.or(checked),
                first: first.or(read.filter(|_| checked.is_none())),
                problem,
                left_out: problem == Some(Problem::SignedOut) && checked.is_none() && !uses(site),
                missing,
            }
        })
        .filter(|s| !s.left_out || used.get(&s.site) != Some(&false))
        .collect()
}

/// IDs of what is still ahead, but not on its sites any more. `read` holds the
/// courses that were read completely, and `outlines` those whose outline was.
pub fn unlisted(
    before: &[String],
    saved: &[Merged],
    fresh: &[Merged],
    read: &[&str],
    outlines: &[&str],
    problems: &[Trouble],
    now: DateTime<Utc>,
) -> Vec<String> {
    let failed = |s: Source, course: &str| {
        let part = match s {
            Source::Outline => return !outlines.contains(&course),
            Source::Crowdmark => Part::Crowdmark,
            Source::Odyssey => Part::Odyssey,
            _ => return false,
        };
        problems.iter().any(|t| t.part == part)
    };
    let gone = saved.iter().filter(|m| {
        let d = &m.deadline;
        let listed = fresh
            .iter()
            .any(|f| f.deadline.course == d.course && f.sources.iter().any(|s| m.sources.contains(s)));
        let course = d.course.as_str();
        let known = read.contains(&course) && !m.sources.iter().any(|(s, _)| failed(*s, course));
        let ahead = d.due_at.or(d.closes_at).is_none_or(|t| t > now);
        !listed && ahead && (known || before.contains(&id_of(d)))
    });
    gone.map(|m| id_of(&m.deadline)).collect()
}

/// What has just left its sites, unless it is finished or deleted.
pub fn left(before: &[String], entries: &[Entry]) -> Vec<Happened> {
    let new = |e: &&Entry| e.unlisted && !e.done && !e.gone && !before.contains(&e.id);
    let left = entries.iter().filter(new).map(|e| Happened {
        entry: Some(e.id.clone()),
        course: e.course.clone(),
        title: e.title.clone(),
        // Not a kind of its own, which an older app could not read.
        kind: Kind::Place,
        was: None,
        now: e.when.clone(),
        detail: Some("Not listed".into()),
    });
    left.collect()
}

/// The changes to tell of. `known` is whether its course had been read before,
/// since everything about another one is new.
pub fn happened(
    news: &[News],
    entries: &[Entry],
    marks_before: &Grades,
    marks: &[Grade],
    known: impl Fn(&Entry) -> bool,
) -> Vec<Happened> {
    let changes = news.iter().filter_map(|n| {
        let e = entries.iter().find(|e| e.id == n.id).filter(|e| known(e))?;
        // What an announcement says of it that isn't answered.
        let told = e.told.iter().flat_map(|t| t.days.first()).next();
        let (was, now) = match n.kind {
            Kind::Two if !e.open => (e.when.clone(), told.cloned()),
            Kind::Two => (
                e.two.first().map(|s| s.when.clone()),
                e.two.last().map(|s| s.when.clone()),
            ),
            Kind::Clash => (e.when.clone(), e.clash.first().map(|s| s.when.clone())),
            _ => (n.was.clone(), e.when.as_ref().or(e.by()).cloned()),
        };
        let place = [e.room.clone(), e.seat.as_ref().map(|s| format!("Seat {s}"))];
        let place = place.into_iter().flatten().collect::<Vec<_>>().join(", ");
        Some(Happened {
            entry: Some(e.id.clone()),
            course: e.course.clone(),
            title: e.title.clone(),
            kind: n.kind,
            was,
            now,
            detail: match &n.detail {
                Some(changed) => Some(changed.clone()),
                None => (matches!(n.kind, Kind::Place | Kind::Differs) && !place.is_empty()).then_some(place),
            },
        })
    });
    let new_mark = |g: &&Grade| {
        marks_before
            .get(&g.course)
            .is_some_and(|had| !had.iter().any(|b| b.id == g.id && b.shown == g.shown))
    };
    let graded = marks.iter().filter(new_mark).map(|g| Happened {
        entry: same_work(g, entries).map(|e| e.id.clone()),
        course: g.course.clone(),
        title: g.title.clone(),
        kind: Kind::Graded,
        was: None,
        now: None,
        detail: Some(g.shown.clone()),
    });
    changes.chain(graded).collect()
}

/// Whether there is a mark for something that was due, so that it is finished.
/// Before that the mark may be for a part of it, and 0 is given for nothing.
pub fn is_marked<'a>(d: &Deadline, mut marks: impl Iterator<Item = &'a Grade>, now: DateTime<Utc>) -> bool {
    let end = d.due_at.map(|t| t + TimeDelta::days(d.all_day.into()));
    let over = end.is_none_or(|t| t <= now);
    over && marks.any(|g| g.percent != Some(0.0) && key_of(&g.course, &g.title) == key(d))
}

/// Puts your marks and weights into those of a course, and theirs into the
/// entries, where you have written none.
pub fn with_yours(course: &str, marks: &mut Vec<Grade>, entries: &mut [Entry]) {
    for g in marks.iter_mut() {
        let Some(e) = same_work(g, entries) else {
            continue;
        };
        g.weight = g.weight.filter(|_| !e.weighed).or(e.weight);
        if let Some(yours) = e.score {
            (g.percent, g.shown) = (Some(yours), format!("{yours}%"));
        }
        g.entry = (!e.gone).then(|| e.id.clone());
    }
    for e in entries.iter_mut().filter(|e| e.course == course && !e.gone) {
        if let Some(g) = marks.iter().find(|g| g.entry.as_ref() == Some(&e.id)) {
            (e.weight, e.score) = (g.weight, g.percent);
        } else if let Some(yours) = e.score {
            marks.push(Grade {
                id: e.id.clone(),
                course: course.into(),
                title: e.title.clone(),
                shown: format!("{yours}%"),
                percent: Some(yours),
                weight: e.weight,
                released: None,
                entry: Some(e.id.clone()),
            });
        }
    }
}

/// What a mark is for, if it goes by the same name.
pub fn same_work<'a>(mark: &Grade, entries: &'a [Entry]) -> Option<&'a Entry> {
    let key = key_of(&mark.course, &mark.title);
    entries
        .iter()
        .find(|e| e.course == mark.course && key_of(&e.course, &e.title) == key)
}
