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

/// "20%" or "20 %, best 4 of 5" as 20.
pub fn weight(text: &str) -> Option<f64> {
    static PERCENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\d{1,3}(?:\.\d+)?)\s*%").unwrap());
    let found: f64 = PERCENT.captures(text)?[1].parse().ok()?;
    Some(found).filter(|w| *w <= 100.0)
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
        assert_eq!(weight("20%"), Some(20.0));
        assert_eq!(weight("Quizzes: 12.5 % (best 4 of 5)"), Some(12.5));
        assert_eq!(weight("Pass/fail"), None);
        assert_eq!(weight("150%"), None);
    }
}
