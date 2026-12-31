//! Marks, and what they add up to.

use std::sync::LazyLock;

use chrono::{DateTime, Utc};
use regex::Regex;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Grade {
    pub id: String,
    pub course: String,
    pub title: String,
    /// As LEARN writes it, such as "8 / 10" or "Pass".
    pub shown: String,
    /// `None` if it isn't a number.
    pub percent: Option<f64>,
    /// How much of the course it is worth, in percent.
    pub weight: Option<f64>,
    pub released: Option<DateTime<Utc>>,
    /// The ID of what it is for. Found anew each time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<String>,
}

/// In percent.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Standing {
    pub average: f64,
    /// How much of the course has a mark.
    pub graded: f64,
}

/// `None` if no mark has a weight, or the weights can't be right.
pub fn standing(grades: &[Grade]) -> Option<Standing> {
    let counted = grades
        .iter()
        .filter_map(|g| Some((g.percent?, g.weight.filter(|w| *w > 0.0)?)));
    let (sum, graded) = counted.fold((0.0, 0.0), |(s, g), (percent, weight)| {
        (s + percent * weight, g + weight)
    });
    // A little over is rounding or a bonus.
    (graded > 0.0 && graded <= 101.0).then(|| Standing {
        average: sum / graded,
        graded: graded.min(100.0),
    })
}

/// The average needed on everything that is left. Can be over 100. `None` if
/// nothing is left.
pub fn needed(now: &Standing, target: f64) -> Option<f64> {
    let left = 100.0 - now.graded;
    (left > 0.0).then(|| ((target * 100.0 - now.average * now.graded) / left).max(0.0))
}

/// What one thing counts by these words of an outline, in percent: "20%" or
/// "14%, shared by Assignments 1-2, 7% each". `None` if several share it or if
/// it depends on something.
pub fn weight(text: &str) -> Option<f64> {
    static PERCENT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)(?P<each>\beach )?\b(?P<n>\d{1,3}(?:\.\d+)?)\s*%(?P<also>\s*(?:each|apiece|per)\b)?").unwrap()
    });
    static DEPENDS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?i)\b(?:or|if|best|better|whichever|lowest|highest|up to|at (?:least|most)|bonus|optional)\b",
            r"|\bdrop|\bmin(?:imum)?\b|\bmax(?:imum)?\b|\d\s*%?\s*[-–+]\s*\d[\d.]*\s*%",
        ))
        .unwrap()
    });
    let found = PERCENT.captures_iter(text).filter_map(|c| {
        let each = c.name("each").or(c.name("also")).is_some();
        Some((c["n"].parse::<f64>().ok()?, each))
    });
    let found: Vec<(f64, bool)> = found.collect();
    let one = match (found.iter().find(|(_, each)| *each), found.as_slice()) {
        (Some((each, _)), _) => *each,
        (None, [(one, _)]) if !text.contains("shared by") => *one,
        _ => return None,
    };
    (one <= 100.0 && !DEPENDS.is_match(text)).then_some(one)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grade(title: &str, percent: impl Into<Option<f64>>, weight: impl Into<Option<f64>>) -> Grade {
        Grade {
            id: title.into(),
            course: "STAT 231".into(),
            title: title.into(),
            shown: String::new(),
            percent: percent.into(),
            weight: weight.into(),
            released: None,
            entry: None,
        }
    }

    #[test]
    fn averages_count_by_weight() {
        let g = [grade("Quiz 1", 82.0, 4.0), grade("Quiz 2", 74.0, 4.0)];
        let now = standing(&g).unwrap();
        assert_eq!(
            now,
            Standing {
                average: 78.0,
                graded: 8.0
            }
        );
        assert!((needed(&now, 80.0).unwrap() - 80.17).abs() < 0.01);
        let g = [grade("Quiz", 50.0, 10.0), grade("Midterm", 80.0, 30.0)];
        assert_eq!(standing(&g).unwrap().average, 72.5);
    }

    #[test]
    fn no_weights_no_average() {
        assert_eq!(standing(&[grade("Quiz 1", 82.0, None), grade("Lab", None, 5.0)]), None);
        assert_eq!(standing(&[]), None);
        assert_eq!(standing(&[grade("Participation", 82.0, 0.0)]), None);
    }

    #[test]
    fn weights_over_a_whole_course_are_not_believed() {
        assert_eq!(standing(&[grade("A", 82.0, 70.0), grade("B", 60.0, 70.0)]), None);
    }

    #[test]
    fn over_100_needed_is_returned() {
        assert_eq!(
            needed(
                &Standing {
                    average: 40.0,
                    graded: 60.0
                },
                80.0
            ),
            Some(140.0)
        );
    }

    #[test]
    fn a_target_already_reached_needs_nothing_more() {
        assert_eq!(
            needed(
                &Standing {
                    average: 100.0,
                    graded: 60.0
                },
                50.0
            ),
            Some(0.0)
        );
    }

    #[test]
    fn all_graded_needs_nothing() {
        assert_eq!(
            needed(
                &Standing {
                    average: 40.0,
                    graded: 100.0
                },
                80.0
            ),
            None
        );
    }

    #[test]
    fn weights_are_read_from_the_outline() {
        for (text, one) in [
            ("20%", Some(20.0)),
            ("12.5 %", Some(12.5)),
            ("0%", Some(0.0)),
            ("14%, shared by Assignments 1-2, 7% each", Some(7.0)),
            ("5% each (10% total)", Some(5.0)),
            ("20%, shared by Assignments 1-5", None),
            ("10%, shared by Quizzes (best 5 of 6)", None),
            ("Quizzes: 12.5 % (best 4 of 5)", None),
            ("2% each, best 5 of 6", None),
            ("20% or 30% if better", None),
            ("50% (or 40%)", None),
            ("up to 2% bonus", None),
            ("10% + 5%", None),
            ("20-30%", None),
            ("15 marks", None),
            ("Pass/fail", None),
            ("150%", None),
        ] {
            assert_eq!(weight(text), one, "{text}");
        }
    }
}
