//! What checks have found lately.

use chrono::{DateTime, Days, Utc};
use rusqlite::{params, types::Type, Connection, Error, Result};
use serde::{Deserialize, Serialize};

use crate::own::{Kind, When};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Happened {
    /// The entry it is about, unless it is a mark.
    pub entry: Option<String>,
    pub course: String,
    pub title: String,
    pub kind: Kind,
    /// The date it had, and the one it has.
    pub was: Option<When>,
    pub now: Option<When>,
    /// Such as "MC 4021" or "8 / 10".
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Update {
    pub id: i64,
    pub at: DateTime<Utc>,
    #[serde(flatten)]
    pub what: Happened,
}

pub(crate) const TABLE: &str = "
    CREATE TABLE IF NOT EXISTS updates (
        id   INTEGER PRIMARY KEY AUTOINCREMENT,
        term TEXT NOT NULL,
        at   TEXT NOT NULL,
        data TEXT NOT NULL    -- JSON
    );";

const KEPT: Days = Days::new(14);

/// Adds what a check found, and drops what is two weeks old.
pub fn add(db: &Connection, term: &str, now: DateTime<Utc>, all: &[Happened]) -> Result<()> {
    db.execute("DELETE FROM updates WHERE at < ?1", [now - KEPT])?;
    for what in all {
        let data = serde_json::to_string(what).map_err(|e| Error::ToSqlConversionFailure(e.into()))?;
        db.execute(
            "INSERT INTO updates (term, at, data) VALUES (?1, ?2, ?3)",
            params![term, now, data],
        )?;
    }
    Ok(())
}

/// The newest first.
pub fn list(db: &Connection, term: &str) -> Result<Vec<Update>> {
    db.prepare("SELECT id, at, data FROM updates WHERE term = ?1 ORDER BY at DESC, id")?
        .query_map([term], |r| {
            let text: String = r.get(2)?;
            let what =
                serde_json::from_str(&text).map_err(|e| Error::FromSqlConversionFailure(2, Type::Text, e.into()))?;
            Ok(Update {
                id: r.get(0)?,
                at: r.get(1)?,
                what,
            })
        })?
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{open, Key};

    #[test]
    fn updates_are_kept_for_two_weeks_newest_first() {
        let db = open(std::path::Path::new(":memory:"), &Key([0; 32])).unwrap();
        let what = |title: &str| Happened {
            entry: None,
            course: "CS 136".into(),
            title: title.into(),
            kind: Kind::New,
            was: None,
            now: None,
            detail: None,
        };
        let at = |d: &str| format!("2027-02-{d}T12:00:00Z").parse().unwrap();
        add(&db, "1271", at("01"), &[what("A")]).unwrap();
        add(&db, "1271", at("10"), &[what("B"), what("C")]).unwrap();
        let titles = |term| {
            list(&db, term)
                .unwrap()
                .into_iter()
                .map(|u| u.what.title)
                .collect::<Vec<_>>()
        };
        assert_eq!(titles("1271"), ["B", "C", "A"]);
        assert_eq!(titles("1275"), Vec::<String>::new());
        add(&db, "1271", at("16"), &[]).unwrap();
        assert_eq!(titles("1271"), ["B", "C"]);
    }
}
