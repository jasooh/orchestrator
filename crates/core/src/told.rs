//! What a sentence of an announcement or a PDF says: the work it is about, the
//! days it gives and the ones it takes back. It is only ever asked about:
//! nothing here moves a date.

use std::ops::Range;
use std::sync::LazyLock;

use chrono::{Datelike, Days, NaiveDate, NaiveTime, Weekday};
use regex::Regex;

use crate::exam::kind;
use crate::merge::normal_title;
use crate::outline::{clock, WORK};
use crate::suggest::{named, slashed, Suggestion};
use crate::term::Term;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Change {
    /// Something about it is not as it was.
    Moved,
    /// It doesn't take place, or needn't be handed in.
    Off,
}

/// When something starts and ends, such as "19:00" and "20:50".
pub type Clocks = (String, Option<String>);

/// What a sentence says about one piece of work, or about several at once.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Part {
    /// What the sentence calls it. Empty if it doesn't say.
    pub names: Vec<String>,
    pub days: Vec<Given>,
    /// The days that it says no longer count.
    pub old: Vec<NaiveDate>,
    /// A time without a day.
    pub time: Option<Clocks>,
    /// It keeps the time it had.
    pub same_time: bool,
    pub room: Option<String>,
    pub change: Option<Change>,
    /// Whatever the new day is, it is later than the old one.
    pub later: bool,
    /// It is due on the same weekday each week.
    pub weekly: bool,
    /// It asks for something that goes with the work, such as the names of a
    /// group, and not for the work itself.
    pub beside: bool,
}

/// A day that it gives.
#[derive(Debug, Clone, PartialEq)]
pub struct Given {
    /// One, or the few that it may mean.
    pub days: Vec<Suggestion>,
    /// Only "Friday". For something that has moved, it may be a later one.
    pub weekday: bool,
    /// The day it opens, which doesn't count beside the one it closes.
    opens: bool,
}

/// Everything that a sentence says, for each piece of work. Empty if there is
/// nothing to ask about. "Tomorrow" is read from the day it was `posted`.
pub fn read(text: &str, posted: Option<NaiveDate>, term: Term) -> Vec<Part> {
    Sentence::new(text, posted, term).parts()
}

/// Whether it means another day if it was posted on another, as "tomorrow" does.
pub fn is_relative(text: &str, term: Term) -> bool {
    let days = |posted| Sentence::new(text, posted, term).days.len();
    days(Some(term.first() + Days::new(14))) > days(None)
}

/// Whether the sentence itself says which work it is about.
pub fn names_work(text: &str, term: Term) -> bool {
    let s = Sentence::new(text, None, term);
    s.nouns.iter().any(|n| !matches!(n.kind, Kind::Other))
}

/// Whether it says that something has to be handed in by a day.
pub fn is_due(text: &str, term: Term) -> bool {
    Sentence::new(text, None, term).is_due()
}

/// Whether a sentence that names no work can be about what was named before
/// it: "It is due on Friday", "The new date is Friday", "Friday, 5 pm".
pub fn goes_on(text: &str, posted: Option<NaiveDate>, term: Term) -> bool {
    static BACK: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"\b(?:it|this|they)(?:'s|'ll| is| are| will| was| has| closes| opens| starts| begins| ends)\b",
            r"|\b(?:do|write|hold|have|run|move|moved) it\b",
            r"|\b(?:date|deadline|day|time|room|location) (?:is|will be|was)\b",
            r"|^(?:when|date|day|time|where|room|location)\b",
        ))
    });
    let s = Sentence::new(text, posted, term);
    if s.nouns.iter().any(|n| matches!(n.kind, Kind::Other)) && !s.is_due() {
        return false;
    }
    let changed = !s.changes().is_empty() || (!s.days.is_empty() && CHANGED.is_match(&s.lower));
    s.is_due() || changed || BACK.is_match(&s.lower) || s.is_bare()
}

fn re(text: &str) -> Regex {
    Regex::new(&format!("(?i){text}")).expect("a pattern that is tested")
}

const WEEKDAY: &str = r"(?:mon|tues?|wed(?:nes)?|thu(?:rs?)?|fri|sat(?:ur)?|sun)(?:day)?";

/// Something the sentence names, which a day or a change can belong to.
struct Noun {
    at: Range<usize>,
    kind: Kind,
}

enum Kind {
    /// What it is called. Several if the sentence is about all of them.
    Work(Vec<String>),
    /// What something else is for. That is "teams for the project", if it can
    /// be called that.
    For(Option<String>, String),
    /// Nothing that is handed in or written, such as a lecture or its slides.
    Other,
}

struct Day {
    at: Range<usize>,
    /// Several if it is a range, or if it can mean either.
    days: Vec<NaiveDate>,
    /// "Tuesday's quiz"
    whose: bool,
    /// Only the weekday, without which week.
    weekday: bool,
}

struct Time {
    at: Range<usize>,
    /// `None` if it could be two different times.
    clocks: Option<Clocks>,
    midnight: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Role {
    New,
    Opens,
    /// It was on that day.
    Old,
    /// It says when something else happens.
    Aside,
}

/// What governs a day, as in "due on" or "posted on".
#[derive(Clone, Copy, PartialEq)]
enum Verb {
    /// Has to be handed in, whatever it is.
    Due,
    /// Ends then, if it is work.
    Ends,
    Opens,
    Out,
    Is,
}

struct Sentence {
    plain: String,
    /// The same in lower case, letter by letter.
    lower: String,
    /// The same without what it names, so that a "case study" is no verb.
    masked: String,
    clauses: Vec<Range<usize>>,
    days: Vec<Day>,
    nouns: Vec<Noun>,
    posted: Option<NaiveDate>,
    term: Term,
}

fn mask(text: &mut String, at: &Range<usize>) {
    text.replace_range(at.clone(), &"#".repeat(at.len()));
}

impl Sentence {
    fn new(text: &str, posted: Option<NaiveDate>, term: Term) -> Sentence {
        static HALF: LazyLock<Regex> = LazyLock::new(|| re(r"\b([ap])\.m\."));
        let plain = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let plain = plain.replace(['–', '—'], "-").replace(['’', '‘'], "'");
        let plain = HALF.replace_all(&plain, "${1}m").into_owned();
        // "Due to" says why, not when.
        let lower = plain
            .to_ascii_lowercase()
            .replace("due to ", "since  ")
            .replace("since  be ", "due to be ");
        let days = days(&lower, posted, term);
        let clauses = clauses(&lower, &days);
        let nouns = nouns(&plain, &lower, &days);
        let mut masked = lower.clone();
        nouns.iter().for_each(|n| mask(&mut masked, &n.at));
        Sentence {
            plain,
            lower,
            masked,
            clauses,
            days,
            nouns,
            posted,
            term,
        }
    }

    fn clause(&self, at: usize) -> Range<usize> {
        let found = self.clauses.iter().rfind(|c| c.start <= at);
        found.cloned().unwrap_or(0..self.lower.len())
    }

    /// What a word at this place is about: what was named last before it, or
    /// else what follows. "It" goes back to the sentence before.
    fn owner(&self, at: usize) -> Option<usize> {
        let earlier = || {
            let work = |n: &Noun| n.at.end <= at && !matches!(n.kind, Kind::Other);
            self.nouns.iter().rposition(work)
        };
        self.owner_here(at).or_else(earlier)
    }

    fn owner_here(&self, at: usize) -> Option<usize> {
        let clause = self.clause(at);
        let inside = |n: &Noun| clause.start <= n.at.start && n.at.end <= clause.end;
        let before = self.nouns.iter().rposition(|n| inside(n) && n.at.end <= at);
        before.or_else(|| self.nouns.iter().position(|n| inside(n) && n.at.start >= at))
    }

    /// The part of the clause before a day, back to the day before it. In
    /// "on March 10, 11 and 12" that is the same for all three.
    fn before(&self, mut at: usize) -> &str {
        static LIST: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:st|nd|rd|th)?\s*(?:,|and|or|&|/)*\s*(?:and|or)?\s*$"));
        let earlier = |at: usize| self.days.iter().rfind(|d| d.at.end <= at).map(|d| d.at.clone());
        while let Some(day) = earlier(at).filter(|d| d.end < at && LIST.is_match(&self.lower[d.end..at])) {
            at = day.start;
        }
        let start = self.clause(at).start.max(earlier(at).map_or(0, |d| d.end));
        &self.masked[start.min(at)..at]
    }

    fn after(&self, at: usize) -> &str {
        let starts = self.days.iter().map(|d| d.at.start).filter(|s| *s >= at);
        let end = self.clause(at).end.min(starts.min().unwrap_or(self.lower.len()));
        &self.masked[at..end.max(at)]
    }

    /// What happens on the day: "posted" in "Lab 4, which was posted on".
    fn verb(&self, at: usize) -> Option<Verb> {
        let before = self.before(at);
        if is_duty(before) {
            return Some(Verb::Due);
        }
        let after_name = before.rfind('#').map_or("", |i| &before[i + 1..]);
        verb(after_name).or_else(|| verb(before).filter(|v| *v != Verb::Is))
    }

    /// Whether a day is the last one to hand something in.
    fn is_due(&self) -> bool {
        let last = |at: usize| {
            matches!(self.verb(at), Some(Verb::Due | Verb::Ends))
                || is_last(self.before(at))
                || DUE.is_match(self.before(at))
        };
        self.days.iter().any(|d| last(d.at.start)) || WEEKLY.find_iter(&self.lower).any(|m| last(m.start()))
    }

    /// Only a day, with nothing about it but a time or a place.
    fn is_bare(&self) -> bool {
        static SMALL: LazyLock<Regex> = LazyLock::new(|| {
            re(
                r"\b(?:on|at|in|from|to|and|the|room|rooms|when|where|date|time|am|pm|noon|midnight|sharp|class|during)\b|[^a-z]",
            )
        });
        let mut rest = self.lower.clone();
        self.days.iter().for_each(|d| mask(&mut rest, &d.at));
        ROOM.find_iter(&self.plain).for_each(|r| mask(&mut rest, &r.range()));
        !self.days.is_empty() && SMALL.replace_all(&rest, "").is_empty()
    }

    /// Where the words of change are, and whether it is off.
    fn changes(&self) -> Vec<(Range<usize>, Change)> {
        let same = NOT_CHANGED.replace_all(&self.lower, |c: &regex::Captures| "#".repeat(c[0].len()));
        let found = CHANGED.captures_iter(&same).filter_map(|c| {
            let at = c.get(0)?.range();
            // "Instead" and "now" need something that goes with them.
            if c.name("weak").is_some() && !WITH_WEAK.is_match(&same[at.start..]) {
                return None;
            }
            let off = c.name("off").is_some();
            Some((at, if off { Change::Off } else { Change::Moved }))
        });
        found.collect()
    }

    fn role(&self, d: &Day, owner: Option<usize>) -> Role {
        static OLD: LazyLock<Regex> = LazyLock::new(|| {
            re(concat!(
                r"(?:\binstead of|\brather than|\bnot|\bwon't (?:be|happen|take place)|\bwill not (?:be|happen|take place)",
                r"|\bwas|\bwere|\boriginal(?:ly)?(?: \w+)?|\bprevious(?:ly)?(?: \w+)?",
                r"|\breplac\w+ (?:the )?(?:one|date|#+)|\bold (?:date|deadline|day)(?: of| was| is)?|\bno longer)",
                r"(?: (?:be|being|due|held|written|scheduled|planned|supposed to be|set))*",
                r"(?: (?:on|by|at|until|for|in|of|from|the))*[\s:(]*$",
            ))
        });
        static FROM: LazyLock<Regex> = LazyLock::new(|| re(r"\bfrom(?: the)?\s*$"));
        static PLANNED: LazyLock<Regex> =
            LazyLock::new(|| re(r"\b(?:planned|scheduled|supposed to be|meant to be|set)(?: \w+)?(?: for| on)?\s*$"));
        static THEN_MOVED: LazyLock<Regex> = LazyLock::new(|| {
            re(concat!(
                r"^[\s),]*(?:at [\d:apm ]+)?[\w\s'#-]*?\b(?:is|are|was|were|has|have|will|gets?|got)\b",
                r"(?: been| be)?(?: \w+ly)?(?: now)?(?: being)?",
                r" (?:moved|postponed|rescheduled|cancell?ed|extended|delayed|pushed|shifted|changed|switched",
                r"|brought forward|called off|replaced|no longer)\b",
                r"|^[\s),]*(?:moved|postponed|rescheduled|cancell?ed|extended|delayed) ",
            ))
        });
        static NO_MORE: LazyLock<Regex> = LazyLock::new(|| re(r"^\s*(?:any ?more|any longer)\b"));
        static LATE: LazyLock<Regex> =
            LazyLock::new(|| re(r"\blate\b(?: [\w#]+){0,4}? (?:until|till|by|up to)(?: the)?\s*$"));

        let (before, after) = (self.before(d.at.start), self.after(d.at.end));
        let changed = !self.changes().is_empty();
        // "On Feb 10 is moved", but not "Feb 8 and Quiz 2 is moved".
        let then_moved = THEN_MOVED.find(after).is_some_and(|m| {
            let end = d.at.end + m.end();
            let crossed = |(i, n): (usize, &Noun)| n.at.start >= d.at.end && n.at.end <= end && Some(i) != owner;
            !self.nouns.iter().enumerate().any(crossed)
        });
        if OLD.is_match(before)
            || NO_MORE.is_match(after)
            || then_moved
            || (changed && FROM.is_match(before))
            || (PLANNED.is_match(before) && (changed || self.days.len() > 1))
            || (d.whose && changed && CHANGED.is_match(&self.lower[d.at.end..self.clause(d.at.end).end.max(d.at.end)]))
        {
            return Role::Old;
        }
        if LATE.is_match(before) {
            return Role::Aside;
        }
        let kind_is = |f: fn(&Kind) -> bool| owner.is_some_and(|o| f(&self.nouns[o].kind));
        let is_test = kind_is(|k| matches!(k, Kind::Work(names) if names.iter().any(|n| kind(n).is_some())));
        let is_other = kind_is(|k| matches!(k, Kind::Other));
        let over = self.posted.is_some_and(|p| d.days.iter().all(|day| *day < p));
        let named_before = owner.is_some_and(|o| self.nouns[o].at.end <= d.at.start);
        match self.verb(d.at.start) {
            Some(Verb::Due) => Role::New,
            // A quiz that is available on a day is written on it.
            Some(Verb::Out) if is_test && before.contains("available") && !over => Role::New,
            Some(Verb::Out) => Role::Aside,
            _ if is_other || over => Role::Aside,
            Some(Verb::Opens) => Role::Opens,
            // "On Monday we will discuss it"
            None if !named_before && verb(after) == Some(Verb::Out) => Role::Aside,
            _ => Role::New,
        }
    }

    fn times(&self) -> Vec<Time> {
        let mut rest = self.masked.clone();
        self.days.iter().for_each(|d| mask(&mut rest, &d.at));
        let mut found = vec![];
        while let Some(c) = clock(&rest) {
            let show = |t: NaiveTime| t.format("%H:%M").to_string();
            found.push(Time {
                midnight: rest[c.at.clone()].contains("midnight"),
                clocks: c.start.map(|t| (show(t), c.end.map(show))),
                at: c.at.clone(),
            });
            mask(&mut rest, &c.at);
        }
        found
    }

    /// The time that goes with a day: right before it, or the first after it.
    fn time_of<'t>(&self, d: &Day, owner: Option<usize>, times: &'t [Time]) -> Option<&'t Time> {
        static BESIDE: LazyLock<Regex> = LazyLock::new(|| re(r"^[\s,(]*(?:on|this|of|sharp)?[\s,(]*$"));
        let next = self.days.iter().map(|o| o.at.start).filter(|s| *s >= d.at.end).min();
        let before = |t: &&Time| t.at.end <= d.at.start && BESIDE.is_match(&self.lower[t.at.end..d.at.start]);
        let after = |t: &&Time| {
            t.at.start >= d.at.end
                && next.is_none_or(|n| t.at.end <= n)
                && self.owner(t.at.start) == owner
                && !NOT.is_match(&self.lower[..t.at.start])
        };
        times.iter().find(before).or_else(|| times.iter().find(after))
    }

    /// The only room that it names, without the one it isn't in any more.
    fn room(&self, owner: Option<usize>) -> Option<String> {
        static LEFT: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:instead of|not(?: in)?|from)\s*$"));
        let mut rooms: Vec<&str> = ROOM
            .find_iter(&self.plain)
            .filter(|r| self.owner(r.start()) == owner && !LEFT.is_match(&self.plain[..r.start()]))
            .map(|r| r.as_str())
            .collect();
        rooms.dedup();
        (rooms.len() == 1).then(|| rooms[0].to_owned())
    }

    /// What it calls the thing that something at this place is about. `None`
    /// if that is nothing to ask about. `due` is whether it has to be handed in.
    fn names(&self, at: usize, due: bool) -> Option<Vec<String>> {
        static NEAR: LazyLock<Regex> = LazyLock::new(|| re(r"^[\s,:(]*(?:is|will be|on|this|next)?(?: on)?[\s,:(]*$"));
        let Some(noun) = self.owner(at).map(|o| &self.nouns[o]) else {
            return due.then(Vec::new);
        };
        // "If you have two exams, contact the Registrar by Friday"
        if is_duty(self.before(at)) && !DUE.is_match(self.before(at)) && self.owner_here(at).is_none() {
            return Some(vec![]);
        }
        match &noun.kind {
            Kind::Work(names) => Some(names.clone()),
            Kind::For(whole, _) if due => Some(whole.iter().cloned().collect()),
            // "Good luck on the quiz tomorrow"
            Kind::For(_, name) => {
                let near = noun.at.end <= at && NEAR.is_match(&self.lower[noun.at.end..at]);
                (kind(name).is_some() && near).then(|| vec![name.clone()])
            }
            Kind::Other => due.then(Vec::new),
        }
    }

    /// Whether the day is for something that only goes with the work it names:
    /// "Project: please send me the names of your group by Friday".
    fn is_beside(&self, at: usize) -> bool {
        static OBJECT: LazyLock<Regex> = LazyLock::new(|| {
            re(concat!(
                r"\b(?:submit|send|e?-?mail|upload|hand in|turn in|bring|tell|choose|pick|select|sign|register)\b",
                r"(?: me)?(?P<what> .+?)?\s+(?:to|on|by|before|until|via|through|using|at)\b",
            ))
        });
        static WORK_ITSELF: LazyLock<Regex> = LazyLock::new(|| {
            re(concat!(
                r"^(?:\s*(?:your|the|all|an?|one|of|for|it|them|this|these|solutions?|answers?|work|files?|code",
                r"|submissions?|copy|pdf|write-?up|#+)\b)*[\s#]*$",
            ))
        });
        let before = self.before(at);
        let what = OBJECT.captures(before).and_then(|c| c.name("what"));
        is_duty(before) && what.is_some_and(|w| !WORK_ITSELF.is_match(w.as_str()))
    }

    fn parts(&self) -> Vec<Part> {
        static AGAIN: LazyLock<Regex> = LazyLock::new(|| re(r"\bsame (?:time|place and time)\b"));
        static LATER: LazyLock<Regex> = LazyLock::new(|| {
            re(concat!(
                r"\bexten(?:d|sion)|\bpostpon|\bdelay|\b(?:pushed|moved) back\b|\blater\b",
                r"|\b(?:extra|more|additional) (?:days?|hours?|weeks?|time)\b",
            ))
        });
        let times = self.times();
        let changes = self.changes();
        let mut found: Vec<(Option<usize>, Part)> = vec![];
        let mut about = |owner: Option<usize>, names: Vec<String>, add: &dyn Fn(&mut Part)| {
            let i = found.iter().position(|(_, p)| keys(&p.names) == keys(&names));
            let i = i.unwrap_or_else(|| {
                let part = Part {
                    names,
                    ..Part::default()
                };
                found.push((owner, part));
                found.len() - 1
            });
            add(&mut found[i].1);
        };

        for d in &self.days {
            let owner = self.owner(d.at.start);
            let role = self.role(d, owner);
            let before = self.before(d.at.start);
            let due = is_duty(before) || DUE.is_match(before);
            let last = matches!(self.verb(d.at.start), Some(Verb::Ends)) || is_last(before);
            // "Everything is moved to Friday"
            let all = owner.is_none() && !changes.is_empty();
            let work = owner.is_some_and(|o| !matches!(self.nouns[o].kind, Kind::Other));
            let Some(names) = self.names(d.at.start, due || all || (last && work)) else {
                continue;
            };
            match role {
                Role::Aside => {}
                Role::Old => about(owner, names, &|p| p.old.extend(&d.days)),
                Role::New | Role::Opens => {
                    let given = Given {
                        days: self.offered(d, self.time_of(d, owner, &times)),
                        weekday: d.weekday,
                        opens: role == Role::Opens,
                    };
                    let beside = self.is_beside(d.at.start);
                    about(owner, names, &|p| {
                        p.days.push(given.clone());
                        p.beside |= beside;
                    });
                }
            }
        }
        for (at, change) in &changes {
            let owner = self.owner(at.start);
            let work = owner.is_some_and(|o| !matches!(self.nouns[o].kind, Kind::Other));
            let Some(names) = self.names(at.start, true).filter(|_| work) else {
                continue;
            };
            // "There are no quizzes in reading week"
            if self.lower[at.clone()].ends_with(" no") && names.iter().any(|n| is_many(n)) {
                continue;
            }
            about(owner, names, &|p| p.change = p.change.max(Some(*change)));
        }
        for m in WEEKLY.find_iter(&self.lower) {
            let owner = self.owner(m.start());
            let verb = self.verb(m.start());
            let test = |names: &[String]| names.iter().any(|n| kind(n).is_some());
            if let Some(Kind::Work(names)) = owner.map(|o| &self.nouns[o].kind) {
                if matches!(verb, Some(Verb::Due | Verb::Ends)) || (verb != Some(Verb::Out) && test(names)) {
                    about(owner, names.clone(), &|p| p.weekly = true);
                }
            }
        }
        for t in &times {
            let owner = self.owner(t.at.start);
            let on = matches!(self.verb(t.at.start), Some(Verb::Due | Verb::Ends | Verb::Is));
            let clear = on && !NOT.is_match(self.before(t.at.start));
            if let (Some(Kind::Work(names)), Some(clocks), true) =
                (owner.map(|o| &self.nouns[o].kind), &t.clocks, clear)
            {
                about(owner, names.clone(), &|p| {
                    p.time.get_or_insert_with(|| clocks.clone());
                });
            }
        }

        let same_time = AGAIN.is_match(&self.lower);
        let mut all: Vec<Part> = vec![];
        for (owner, mut p) in found {
            if p.days.iter().any(|d| !d.opens) {
                p.days.retain(|d| !d.opens);
            }
            let dated = !p.days.is_empty();
            // On another day it is not off, and has the time of that day.
            p.change = p.change.map(|c| if dated { Change::Moved } else { c });
            p.time = p.time.filter(|_| !dated && !p.weekly);
            p.room = self.room(owner);
            p.later = p.change.is_some() && LATER.is_match(&self.lower);
            p.same_time = same_time;
            if dated || p.time.is_some() || p.weekly || (p.change.is_some() && !p.names.is_empty()) {
                all.push(p);
            }
        }
        // "The two have switched places: the midterm is on Friday"
        if all.iter().any(|p| !p.days.is_empty()) {
            all.retain(|p| p.names.len() < 2 || !p.days.is_empty());
        }
        all
    }

    fn offered(&self, d: &Day, time: Option<&Time>) -> Vec<Suggestion> {
        let at = |day: NaiveDate, clocks: Option<Clocks>| {
            let (time, until) = clocks.unzip();
            Suggestion {
                day,
                time,
                until: until.flatten(),
            }
        };
        if time.is_some_and(|t| t.midnight) {
            // The night before, or the end of the day?
            let nights = d.days.iter().flat_map(|day| [*day - Days::new(1), *day]);
            let nights = nights.filter(|day| self.term.contains(*day));
            return nights.map(|day| at(day, Some(("23:59".into(), None)))).collect();
        }
        let clocks = time.and_then(|t| t.clocks.clone());
        d.days.iter().map(|day| at(*day, clocks.clone())).collect()
    }
}

/// Names that are the same work have the same key.
fn keys(names: &[String]) -> Vec<String> {
    names.iter().map(|n| normal_title(n)).collect()
}

/// "Quizzes" are several, "Quiz 2" is one.
pub fn is_many(name: &str) -> bool {
    let last = name.split(' ').next_back().unwrap_or_default().to_lowercase();
    last.ends_with('s') && !last.ends_with("ss") && last != "thesis"
}

static NOT: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:not|instead of|rather than|was)(?: at| from)?\s*$"));

/// A room on campus. A course looks the same, so the buildings are listed.
static ROOM: LazyLock<Regex> = LazyLock::new(|| {
    let buildings = "AL|B1|B2|BMH|C2|CPH|DC|DWE|E2|E3|E5|E6|E7|EC[1-5]|EIT|ESC|EV[1-3]|EXP|HH|LHI|MC|M3|ML|NH|OPT\
        |PAS|PHY|QNC|RCH|REN|SCH|SJ[12]|SLC|STC|STJ|STP|TC|UWP";
    let room = format!(r"\b(?:(?:{buildings})[ -]?\d{{3,4}}[A-Z]?|(?:PAC|CIF)(?: \d{{4}})?)\b");
    Regex::new(&room).expect("a pattern that is tested")
});

static NOT_CHANGED: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"\bno (?:extensions?|changes?)\b|\bunchanged\b|\bmoving on\b|\bextended (?:\w+ )?hours\b",
        r"|\b(?:not|never|won't|hasn't|haven't|isn't|cannot|can't)(?: be| been| yet)*(?: \w+ly)?",
        r" (?:moved?|extend(?:ed)?|changed?|postponed?|rescheduled?|cancell?(?:ed)?)\b",
        r"|\b(?:need|want|request|ask(?:ing)? (?:me )?for|apply(?:ing)? for|without|grant(?:ed)?) an extension\b",
        r"|\bextension (?:requests?|polic\w+|forms?)\b",
    ))
});

static CHANGED: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"(?P<off>\bcancell?(?:ed|ing|ation|s)?\b|\bcalled off\b",
        r"|\b(?:will not|won't)(?: \w+ly)? (?:be held|be written|take place|happen)\b",
        r"|\bno longer (?:need|have) to\b|\b(?:don't|do not|not) (?:need|have) to (?:hand|submit|write|do|turn)\b",
        r"|\b(?:there (?:is|will be)|there'll be|we (?:will )?have|we'll have) no\b)",
        r"|(?P<moved>\bmove[ds]?\b|\bmoving\b|\bextend(?:s|ed|ing)?\b|\bextensions?\b|\bpostpon\w+|\breschedul\w+",
        r"|\bdelay(?:s|ed)?\b|\bpush(?:ed|ing)?\b|\bshift(?:s|ed|ing)?\b|\bswitch(?:es|ed|ing)?\b|\bswap\w*",
        r"|\bbrought forward\b|\bchang(?:e|es|ed|ing)\b|\breplac(?:e|es|ed|ing)\b|\bno longer\b",
        r"|\b(?:new|correct|corrected|revised|updated|wrong) (?:due )?(?:dates?|days?|times?|deadlines?|rooms?|locations?)\b",
        r"|\b(?:extra|more|additional|another) (?:days?|hours?|weeks?|time)\b)",
        r"|(?P<weak>\bnow\b|\binstead\b|\blater\b|\bearlier\b|\bsooner\b|\bcorrection\b|\btypo\b|\bany ?more\b)",
    ))
});

/// What makes "now" or "instead" a change without any day.
static WITH_WEAK: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^now (?:due|clos\w+|until|starts?|begins?|ends?|online|in person|in class|optional|a take-?home)\b",
        r"|^now (?:on|in) (?:a )?(?:(?:mon|tues|wednes|thurs|fri|satur|sun)day|[a-z]{2,3} ?\d{3,4}\b)",
        r"|^instead of (?:this week|next week|(?:on )?(?:mon|tues|wednes|thurs|fri|satur|sun)day|[a-z]{2,3} ?\d{3,4}\b)",
        r"|^typo\b",
    ))
});

static WEEKLY: LazyLock<Regex> = LazyLock::new(|| {
    let day = "(?:mon|tues|wednes|thurs|fri|satur|sun)day";
    re(&format!(r"\b(?:every|each) {day}\b|\b{day}s\b|\b(?:every|each) week\b"))
});

const LAST_DAY: &str = concat!(
    r"\bdue\b|\bdeadlines?\b|\bsubmi(?:t|ts|tted|tting|ssions?)\b|\bhand(?:ed|ing|s)?(?: [\w#']+){0,6}? in\b",
    r"|\bturn(?:ed|ing)?(?: [\w#']+){0,5}? in\b|\bno later than\b|\blast (?:day|chance)\b|\bcut-?off\b",
);

static DUE: LazyLock<Regex> = LazyLock::new(|| re(LAST_DAY));

/// The last word before a day that says what happens on it.
fn verb(before: &str) -> Option<Verb> {
    static VERB: LazyLock<Regex> = LazyLock::new(|| {
        let ends = r"\bclos(?:e|es|ing)\b|\baccepted\b|\bexpires?\b|\bends?\b|\bopen (?:again )?(?:until|till)\b";
        let out = concat!(
            r"\bpost(?:ed|ing|s)?\b|\breleas(?:e|ed|ing)\b|\bavailable\b|\breturn(?:ed|ing)?\b|\bmark(?:ed|ing)?\b",
            r"|\bgrad(?:ed|ing)\b|\bupload(?:ed|ing)?\b|\bpublish(?:ed)?\b|\badd(?:ed)?\b|\bupdat(?:ed|ing)\b",
            r"|\bhand(?:ed)? back\b|\bgiv(?:e|en) back\b|\bcover(?:s|ed|ing)?\b|\bdiscuss(?:ed|ing)?\b|\bgo(?:ing)? over\b",
            r"|\bwent over\b|\btak(?:e|en|ing) up\b|\btook up\b|\breview(?:ed|ing)?\b|\baway\b|\bview\b",
            r"|\blook(?:ed|ing)? at\b|\btalk(?:ed|ing)? about\b|\bannounc(?:e|ed)\b|\bprepar(?:e|ing)\b",
            r"|\bstudy(?:ing)?\b|\battend\b|\bstart(?:ed)? (?:working|counting)\b",
        );
        let is = r"\bis\b|\bare\b|\bbe\b|\bheld\b|\btak(?:es?|ing) place\b|\bwrit(?:e|es|ing|ten)\b|\bstarts?\b|\bbegins?\b|\bat\b";
        // "The last day to submit" is about what comes after it, too, and so is
        // "I will post the new deadline tomorrow".
        let will = concat!(
            r"\b(?:post|announc|publish|releas|shar|send|confirm|decid|tell|let|give|get)\w*(?: \w+){0,5}?",
            r" (?:deadlines?|due dates?|dates?|days?|times?|rooms?)\b",
        );
        re(&format!(
            r"(?P<will>{will})|(?P<due>\b(?:deadlines?|last (?:day|chance)|due date) (?:to|for)\b.*|{LAST_DAY})|(?P<ends>{ends})|(?P<opens>\bopens?\b)|(?P<out>{out})|(?P<is>{is})"
        ))
    });
    let mut found = None;
    for c in VERB.captures_iter(before) {
        let has = |name| c.name(name).is_some();
        let this = match () {
            _ if has("due") => Verb::Due,
            _ if has("ends") => Verb::Ends,
            _ if has("opens") => Verb::Opens,
            _ if has("out") || has("will") => Verb::Out,
            _ => Verb::Is,
        };
        // "The deadline is", "posted at"
        if this != Verb::Is || found.is_none() {
            found = Some(this);
        }
    }
    found
}

/// Whether the day after these words is the last one. "Marked by Friday" is no
/// duty of yours.
fn is_last(before: &str) -> bool {
    static LAST: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"\b(?:until|till|up to|by|before|no later than)",
            r"(?: (?:the|this|next|end of|[\d:]+ ?(?:am|pm)?|noon|midnight|on))*[\s,]*$",
        ))
    });
    static THEIRS: LazyLock<Regex> = LazyLock::new(|| {
        re(r"\b(?:marked|graded|returned|posted|released|available|published|announced)(?: \w+){0,3}? by\b")
    });
    LAST.is_match(before) && !THEIRS.is_match(before)
}

/// "Please register by": something you are asked to do until a day.
fn is_duty(before: &str) -> bool {
    static ASKED: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(?:\b(?:please|must|need to|needs to|have to|has to|remember to|don't forget to|make sure to",
            r"|required to|asked to)\b.*\b|(?:^|[,.;:!]\s*|\band |\bthen ))",
            r"(?:upload|sign|regist|send|e?-?mail|contact|fill|complet|book|choos|select|pick|repl|respon|pay|submit",
            r"|hand|bring|enrol)\w*\b",
        ))
    });
    ASKED.is_match(before) && is_last(before)
}

/// Splits it where another thought starts.
fn clauses(lower: &str, days: &[Day]) -> Vec<Range<usize>> {
    static BREAK: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"[;.!?]\s+|,\s+(?:so|but|and|because|while|although|though|since|as|which|if|when|where)\s+",
            r"|\s+(?:so|but|because|while|although|whereas)\s+",
        ))
    });
    const WHY: &str = "(?:if|when|since|because|as|while|although|though|once|after|before)";
    static ENDS_WHY: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"\b{WHY}\s+$")));
    static STARTS_WHY: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?:[\w ]+: )?{WHY}\s")));

    let in_day = |at: usize| days.iter().any(|d| d.at.start < at && at < d.at.end);
    let (mut all, mut start) = (vec![], 0);
    let mut push = |part: Range<usize>| {
        let text = &lower[part.clone()];
        // "If you are away, ..."
        let why = ENDS_WHY.is_match(&lower[..part.start]) || STARTS_WHY.is_match(text);
        let mut commas = text.match_indices(", ").map(|(i, _)| part.start + i);
        match commas.find(|i| !in_day(*i)).filter(|_| why) {
            Some(i) => all.extend([part.start..i, i + 2..part.end]),
            None => all.push(part),
        }
    };
    for stop in BREAK.find_iter(lower).filter(|s| !in_day(s.start())) {
        push(start..stop.start());
        start = stop.end();
    }
    push(start..lower.len());
    all
}

/// Every day in the text: with a date, or counted from the day it was posted.
fn days(lower: &str, posted: Option<NaiveDate>, term: Term) -> Vec<Day> {
    static LEFT: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"\b{WEEKDAY}\b\.?,?\s+(?:the\s+)?$")));
    static RIGHT: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^\s*(?:,\s*|\(\s*){WEEKDAY}\b\)?")));
    static LEAD: LazyLock<Regex> = LazyLock::new(|| {
        let words = "due|on|by|until|till|before|from|to|deadline|date|moved|now|at|and|closes";
        re(&format!(r"\b(?:{words})\b[\s:(,]*(?:{WEEKDAY}\b,?\s*)?$"))
    });
    let mut dated = named(lower, term, !CHANGED.is_match(lower));
    if dated.is_empty() {
        dated = slashed(lower, term);
        // "Use 3/4, not 4/3"
        dated.retain(|(at, _)| LEAD.is_match(&lower[..at.start]));
    }
    let mut all: Vec<Day> = dated
        .into_iter()
        .map(|(at, days)| {
            let left = LEFT.find(&lower[..at.start]).map_or(at.start, |m| m.start());
            let right = RIGHT.find(&lower[at.end..]).map_or(at.end, |m| at.end + m.end());
            Day {
                at: left..right,
                days,
                whose: false,
                weekday: false,
            }
        })
        .collect();
    for d in posted.map(|p| relative(lower, p, term)).unwrap_or_default() {
        if !all.iter().any(|a| a.at.start < d.at.end && d.at.start < a.at.end) {
            all.push(d);
        }
    }
    all.sort_by_key(|d| d.at.start);
    all
}

/// "Tomorrow", "this Friday" or "the 12th", from the day it was posted.
fn relative(lower: &str, posted: NaiveDate, term: Term) -> Vec<Day> {
    static NEAR: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"\b(?:(?P<after>the day after tomorrow)|(?P<tomorrow>tomorrow)|(?P<today>today|tonight)",
            r"|(?P<weeks>a|one|two|three|\d) weeks? from (?:today|now)",
            r"|(?P<pre>next week,? (?:on )?)?(?:(?P<lead>this|next|coming|last|past|previous|every|each) )?(?:coming )?",
            r"(?P<day>mon|tues|wednes|thurs|fri|satur|sun)day(?P<many>s)?)\b(?P<whose>'s)?(?P<post> (?:of )?next week\b)?",
        ))
    });
    static SHORT: LazyLock<Regex> =
        LazyLock::new(|| re(r"\b(?:on|by|until|till|due|to|this|next):? (?P<day>mon|tues?|wed|thur?s?|fri|sat|sun)\b"));
    static NTH: LazyLock<Regex> =
        LazyLock::new(|| re(r"\bthe (?P<n>\d{1,2})(?:st|nd|rd|th)(?:$|[.,;:!)]| (?:at|in|by|instead|and|or|from)\b)"));
    static WEEKDAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

    let week = |day: NaiveDate| day - Days::new(day.weekday().num_days_from_monday().into());
    let weekday = |name: &str| WEEKDAYS.iter().position(|w| name.starts_with(w)).unwrap_or(0) as u64;
    let coming = |to: u64| posted + Days::new((to + 7 - u64::from(posted.weekday().num_days_from_monday())) % 7);
    let either = |day: NaiveDate| vec![day, day + Days::new(7)];
    let day = |at: Range<usize>, days: Vec<NaiveDate>| Day {
        at,
        days,
        whose: false,
        weekday: false,
    };
    let mut all: Vec<Day> = vec![];
    for c in NEAR.captures_iter(lower) {
        let has = |name| c.name(name).is_some();
        let lead = c.name("lead").map_or("", |l| l.as_str());
        if has("many") || ["last", "past", "previous", "every", "each"].contains(&lead) {
            continue;
        }
        let which_week = has("pre") || has("post");
        let days = if has("after") {
            vec![posted + Days::new(2)]
        } else if has("tomorrow") {
            vec![posted + Days::new(1)]
        } else if has("today") {
            vec![posted]
        } else if let Some(n) = c.name("weeks") {
            let n = match n.as_str() {
                "a" | "one" => 1,
                "two" => 2,
                "three" => 3,
                n => n.parse().unwrap_or(1),
            };
            vec![posted + Days::new(7 * n)]
        } else {
            let to = weekday(&c["day"]);
            let next = coming(to);
            match lead {
                // On a Sunday, the next week may be the one that starts tomorrow.
                _ if which_week && posted.weekday() == Weekday::Sun => either(week(posted) + Days::new(7 + to)),
                _ if which_week => vec![week(posted) + Days::new(7 + to)],
                "next" if next == posted => vec![next + Days::new(7)],
                "next" if week(next) == week(posted) || (next - posted).num_days() < 3 => either(next),
                _ if next == posted => either(next),
                _ => vec![next],
            }
        };
        all.push(Day {
            whose: has("whose"),
            weekday: has("day") && lead.is_empty() && !which_week,
            ..day(c.get(0).expect("a match").range(), days)
        });
    }
    for c in SHORT.captures_iter(lower) {
        let found = c.name("day").expect("a match");
        let next = coming(weekday(found.as_str()));
        let days = if next == posted { either(next) } else { vec![next] };
        all.push(day(found.range(), days));
    }
    for c in NTH.captures_iter(lower) {
        let n = c.name("n").expect("a match");
        let number = n.as_str().parse::<u32>().unwrap_or(0);
        let next = posted.iter_days().take(31).find(|d| d.day() == number);
        all.push(day(n.start() - "the ".len()..n.end() + 2, next.into_iter().collect()));
    }
    for d in &mut all {
        d.days.retain(|d| term.contains(*d));
    }
    all.retain(|d| !d.days.is_empty());
    all
}

/// The number that a name ends with, and how far it goes: "3", or "3 and 4".
fn numbers(lower: &str, n: Range<usize>, days: &[Day]) -> Option<(Vec<String>, usize)> {
    // Not its number: "Midterm 7:00", "Quiz 20%", "Lab 2 hours".
    static NOT: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^\s*(?:[:/]\d|%|(?:am|pm|hours?|days?|weeks?|minutes?|mins?|questions?|points?|marks?|pages?|percent",
            r"|(?:jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)\w*)\b)",
        ))
    });
    static MORE: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?P<list>(?:\s*,\s*#?\d{1,2})*)\s*(?:,?\s*(?P<and>and|&)|-|to)\s*#?(?P<last>\d{1,2})\b")
    });

    let in_day = |at: usize| days.iter().any(|d| d.at.contains(&at));
    if NOT.is_match(&lower[n.end..]) || in_day(n.start) {
        return None;
    }
    let number = |t: &str| {
        t.trim_matches(|c: char| !c.is_ascii_digit())
            .parse::<u32>()
            .unwrap_or(0)
    };
    let mut all = vec![lower[n.clone()].to_owned()];
    if let Some(m) = MORE.captures(&lower[n.end..]) {
        let last = m.name("last").expect("a match");
        let end = n.end + last.end();
        if !NOT.is_match(&lower[end..]) && !in_day(n.end + last.start()) {
            let (first, to) = (number(&all[0]), number(last.as_str()));
            if m.name("and").is_some() {
                let list = m["list"].split(',').map(number).filter(|n| *n > 0);
                all.extend(list.chain([to]).map(|n| n.to_string()));
            } else {
                all.extend((first + 1..=to).take(20).map(|n| n.to_string()));
            }
            return Some((all, end));
        }
    }
    Some((all, n.end))
}

/// Everything that the sentence names, in order.
fn nouns(plain: &str, lower: &str, days: &[Day]) -> Vec<Noun> {
    static NAME: LazyLock<Regex> = LazyLock::new(|| {
        let nth = "first|second|third|fourth|fifth|1st|2nd|3rd|[4-9]th";
        let number = r"\s*#?\s*(?P<n>\d{1,2}(?:\.\d{1,2}|[a-d])?)\b";
        let long = format!(r"\b(?:(?P<nth>{nth}) )?(?:mini-?\s?)?(?P<name>{WORK})\b(?:{number})?");
        Regex::new(&format!(r"(?-i:\b(?:A|HW|PS)\s?\d{{1,2}}[a-d]?\b)|(?i:{long})")).expect("a pattern that is tested")
    });
    static OTHER: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"\b(?:office hours?|reading week|lectures?|class(?:es)?|tutorials?|seminars?|sessions?|meetings?|slides?|notes",
            r"|recordings?|videos?|questions?(?: \d+)?|problems?(?: \d+)?|version|rubrics?|templates?|textbook|marks?|grades?",
            r"|solutions?|results?|feedback|averages?|seating|seats?|tas?|help|hints?|workshops?|talks?|speaker|library",
            r"|building|university|campus|chapters?|material|schedule)\b",
        ))
    });
    static OTHER_BEFORE: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"\b(?:practice|sample|mock|past|old|last year's|example|public|private|unit|hidden|secret|release|room",
            r"|seat(?:ing)?|ta)\s+$",
        ))
    });
    static OTHER_AFTER: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^\s+(?:marks?|grades?|solutions?|results?|averages?|feedback|hints?|clarifications?|seat(?:s|ing)?|topics|material",
            r"|coverage|reviews?|practice|questions?|office hours|help|week|period|schedule|cases?|files?|suites?|data|inputs?",
            r"|page|folder|autograder|version|lecture|class|session|year|reminder|chance|score|viewing|booklets?|rules?",
            r"|your|any|whether)\b",
        ))
    });
    static PART_BEFORE: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(?:\b(?:bonus|make-?up|deferred|alternat(?:e|ive)|tutorial|pop|peer|optional|reading|learning|participation",
            r"|course|group|term|oral|late|class)\s+)+$",
        ))
    });
    static PART_AFTER: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^\s+(?:(?:topic|plan|outline|conflict|form|registration|sign-?up|bonus|remark|regrade|request|appeal|booking",
            r"|partner|abstract|bibliography|pitch|part (?:\d|[a-d])|phase \d|stage \d|step \d)s?\b\s*)+",
        ))
    });
    static THROUGH: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"(?P<head>[\w#'-]+)(?P<number> [\d#]+)? (?P<by>for|of|about|on|with|from|to|in|into|regarding) ",
            r"(?:(?:the|your|our|this|that|these|both|all|each|any|my|their|an?|every|upcoming|next|first|second) )*$",
        ))
    });
    // "Due before the midterm"
    static BESIDE: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"\b(?:before|after|since|during|until|following|despite|by|at|near|around)\s+",
            r"(?:(?:the|your|our|this|next) )*$",
        ))
    });
    static AND: LazyLock<Regex> = LazyLock::new(|| re(r"^\s*(?:,|and|&|or|/|, and|as well as)\s*(?:the |your )?$"));
    // "The midterm will be a take-home exam"
    static SAME: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^\s+(?:is|are|will be|will now be|becomes?|has become|was)\s+(?:now\s+)?",
            r"(?:an?|one|the|your|our)\b[\w\s-]*$",
        ))
    });
    // "During the tutorial"
    static AWAY: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"\b(?:in|at|of|during|before|after|for|to|from|because of|since)\s+",
            r"(?:(?:the|your|our|this|my|next|each|every) |[\w#]+'s )*$",
        ))
    });

    let mut found: Vec<Noun> = vec![];
    for c in NAME.captures_iter(plain) {
        let mut at = c.get(0).expect("a match").range();
        let word = c.name("name").map(|n| n.as_str());
        let mut names: Vec<String> = vec![];
        if let (Some(n), Some(name)) = (c.name("n"), c.name("name")) {
            match numbers(lower, n.range(), days) {
                Some((all, end)) => {
                    at.end = end;
                    if all.len() > 1 {
                        let one = name.as_str();
                        let one = one.strip_suffix("zes").or(one.strip_suffix('s')).unwrap_or(one);
                        names = all.iter().map(|n| format!("{one} {n}")).collect();
                    }
                }
                None => at.end = name.end(),
            }
        } else if let (Some(n), Some(word)) = (c.name("nth"), word) {
            let n = n.as_str().to_ascii_lowercase();
            let spelled = ["first", "second", "third", "fourth", "fifth"];
            let n = spelled
                .iter()
                .position(|s| *s == n)
                .map_or(n[..1].to_owned(), |i| (i + 1).to_string());
            names = vec![format!("{word} {n}")];
        }

        let (before, after) = (&lower[..at.start], &lower[at.end..]);
        let other_after = OTHER_AFTER.find(after);
        if BESIDE.is_match(before) || OTHER_BEFORE.is_match(before) || other_after.is_some() {
            at.end += other_after.map_or(0, |m| m.end());
            found.push(Noun { at, kind: Kind::Other });
            continue;
        }
        let whole = at.clone();
        at.start = PART_BEFORE.find(before).map_or(at.start, |m| m.start());
        at.end += PART_AFTER.find(after).map_or(0, |m| m.as_str().trim_end().len());
        let text = |at: &Range<usize>| plain[at.clone()].trim().to_owned();
        if names.is_empty() || at != whole {
            names = vec![text(&at)];
        }
        if let Some(Noun {
            at: last,
            kind: Kind::Work(all),
        }) = found.last_mut()
        {
            let between = &lower[last.end.min(at.start)..at.start];
            // "Lab 3 report" and "project proposal" are one name.
            if last.end >= at.start || (between.trim().is_empty() && all.len() == 1) {
                *last = last.start.min(at.start)..at.end;
                *all = vec![text(last)];
                continue;
            }
            if AND.is_match(between) {
                last.end = at.end;
                all.extend(names);
                continue;
            }
            if SAME.is_match(between) {
                continue;
            }
        }
        let kind = match THROUGH.captures(&lower[..at.start]) {
            None => Kind::Work(names),
            Some(m) => match head(&m["head"], m.name("number").is_some(), &m["by"]) {
                Head::Itself => Kind::Work(names),
                Head::Other => Kind::Other,
                Head::Unknown => {
                    let from = m.get(0).expect("a match").start();
                    Kind::For(whole_name(plain, lower, from, &at), names[0].clone())
                }
            },
        };
        found.push(Noun { at, kind });
    }
    for m in OTHER.find_iter(lower) {
        let free = !found.iter().any(|n| n.at.start < m.end() && m.start() < n.at.end);
        if free && !AWAY.is_match(&lower[..m.start()]) {
            found.push(Noun {
                at: m.range(),
                kind: Kind::Other,
            });
        }
    }
    found.sort_by_key(|n| n.at.start);
    found
}

enum Head {
    /// "The deadline for Assignment 3" is about Assignment 3.
    Itself,
    Unknown,
    Other,
}

/// What stands before "for" or "of" and a name.
fn head(word: &str, numbered: bool, by: &str) -> Head {
    static ITSELF: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:deadlines?|dates?|days?|extensions?|times?|hours|weeks?|rooms?|locations?|submissions?|dropbox|folder",
            r"|changes?|updates?|corrections?|end|start|reminder|due|ready|extend(?:ed)?|moved?)$",
        ))
    });
    static HAND: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:hand|turn)(?:ed|ing|s)?$"));
    static OTHER: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:questions?|problems?|parts?|marks?|grades?|solutions?|results?|feedback|hints?|help|sessions?|hours?",
            r"|lectures?|class|tutorials?|assignments?|slides?|notes|tas?|material|topics?|chapters?|averages?|seats?",
            r"|seating|because|review|autograder|version|average|rubric|template)$",
        ))
    });
    if (ITSELF.is_match(word) && !numbered) || (by == "in" && HAND.is_match(word)) {
        Head::Itself
    } else if OTHER.is_match(word) || word.starts_with(|c: char| c.is_ascii_digit()) {
        Head::Other
    } else {
        Head::Unknown
    }
}

/// "Teams for the project", from the start of the sentence. `None` if that is
/// not a name.
fn whole_name(plain: &str, lower: &str, head: usize, at: &Range<usize>) -> Option<String> {
    static START: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:the|your|our|all|any)\s+"));
    static VERB: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"\b(?:if|please|you|we|i|to|do|don't|there|this|it|is|are|was|will|can|have|has|sign|register|send|use",
            r"|read|bring|check|good|remember|make|take|get|start|see|ask|working|study|also)\b",
        ))
    });
    let from = lower[..head].rfind([',', '.', ';', ':', '!', '?']).map_or(0, |i| i + 1);
    let name = START.replace(plain[from..at.end].trim(), "").into_owned();
    let mut letters = name.chars();
    let first = letters.next()?;
    let is_name = name.split(' ').count() <= 6 && !VERB.is_match(&name);
    is_name.then(|| first.to_uppercase().chain(letters).collect())
}
