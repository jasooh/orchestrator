//! Every edit, field by field and in order. This is what other devices are
//! sent, and theirs stand here too.

use chrono::{DateTime, TimeDelta, Utc};
use rusqlite::{params, Connection, OptionalExtension, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Change {
    /// Its place on this device, which means nothing to another.
    #[serde(skip)]
    pub seq: i64,
    /// Which laptop or phone it was made on.
    pub device: String,
    pub at: DateTime<Utc>,
    /// Such as "mine", "event" or "setting".
    pub kind: String,
    pub item: String,
    /// Empty when the whole item was removed.
    pub field: String,
    pub value: Value,
}

pub(crate) const TABLES: &str = "
    CREATE TABLE IF NOT EXISTS device (id TEXT NOT NULL);
    INSERT INTO device SELECT lower(hex(randomblob(16))) WHERE NOT EXISTS (SELECT 1 FROM device);
    CREATE TABLE IF NOT EXISTS changes (
        seq    INTEGER PRIMARY KEY AUTOINCREMENT,
        device TEXT NOT NULL,
        at     TEXT NOT NULL,    -- UTC, always later than the one before
        kind   TEXT NOT NULL,
        item   TEXT NOT NULL,
        field  TEXT NOT NULL,
        value  TEXT NOT NULL     -- JSON
    );
    CREATE INDEX IF NOT EXISTS changes_at ON changes (at, device);
    CREATE INDEX IF NOT EXISTS changes_item ON changes (kind, item);";

/// When what a device starts out with is said to be made. Any real edit is
/// later, also one that another device made long ago.
pub const BEGINNING: DateTime<Utc> = DateTime::UNIX_EPOCH;

/// Something that isn't an object counts as one with a single field.
fn fields(of: Option<&Value>) -> Map<String, Value> {
    match of {
        None => Map::new(),
        Some(Value::Object(fields)) => fields.clone(),
        Some(other) => Map::from_iter([("value".to_owned(), other.clone())]),
    }
}

/// Records what is different after an edit. `None` means it isn't there.
pub fn record(
    db: &Connection,
    kind: &str,
    item: &str,
    before: Option<&Value>,
    after: Option<&Value>,
    now: DateTime<Utc>,
) -> Result<()> {
    if after.is_none() {
        return match before {
            Some(_) => insert(db, kind, item, "", &Value::Null, now),
            None => Ok(()),
        };
    }
    let (was, is) = (fields(before), fields(after));
    let dropped = was.iter().filter(|(k, v)| !v.is_null() && !is.contains_key(*k));
    let dropped = dropped.map(|(k, _)| (k, &Value::Null));
    for (field, value) in is.iter().filter(|(k, v)| was.get(*k) != Some(v)).chain(dropped) {
        insert(db, kind, item, field, value, now)?;
    }
    Ok(())
}

fn insert(db: &Connection, kind: &str, item: &str, field: &str, value: &Value, now: DateTime<Utc>) -> Result<()> {
    // The clock may have been set back since the last edit, or that of another
    // device may be ahead. What is written after seeing its edit is later.
    let before = (now == BEGINNING).then(|| BEGINNING + TimeDelta::days(1));
    let last: Option<DateTime<Utc>> = db
        .query_row(
            "SELECT at FROM changes WHERE ?1 IS NULL OR at < ?1 ORDER BY at DESC LIMIT 1",
            [before],
            |r| r.get(0),
        )
        .optional()?;
    let at = last.map_or(now, |last| now.max(last + TimeDelta::milliseconds(1)));
    db.execute(
        "INSERT INTO changes (device, at, kind, item, field, value) VALUES ((SELECT id FROM device), ?1, ?2, ?3, ?4, ?5)",
        params![at, kind, item, field, value.to_string()],
    )?;
    Ok(())
}

/// Drops the last change if it was to the same thing and made since then, for
/// text that is saved while it is typed. If it was sent already, the other
/// devices keep it as an older version.
pub fn replace_recent(db: &Connection, kind: &str, item: &str, since: DateTime<Utc>) -> Result<()> {
    db.execute(
        "DELETE FROM changes WHERE seq = (SELECT max(seq) FROM changes) AND device = (SELECT id FROM device) AND kind = ?1 AND item = ?2 AND at > ?3",
        params![kind, item, since],
    )?;
    Ok(())
}

/// Drops every change to kinds that begin like this.
pub fn forget(db: &Connection, kind: &str) -> Result<()> {
    db.execute("DELETE FROM changes WHERE substr(kind, 1, length(?1)) = ?1", [kind])?;
    Ok(())
}

const COLUMNS: &str = "seq, device, at, kind, item, field, value";

fn change(r: &rusqlite::Row) -> Result<Change> {
    Ok(Change {
        seq: r.get(0)?,
        device: r.get(1)?,
        at: r.get(2)?,
        kind: r.get(3)?,
        item: r.get(4)?,
        field: r.get(5)?,
        value: serde_json::from_str(&r.get::<_, String>(6)?).unwrap_or(Value::Null),
    })
}

/// Everything after `seq`, in the order it came to this device.
pub fn since(db: &Connection, seq: i64) -> Result<Vec<Change>> {
    db.prepare(&format!("SELECT {COLUMNS} FROM changes WHERE seq > ?1 ORDER BY seq"))?
        .query_map([seq], change)?
        .collect()
}

/// All that happened to one thing, oldest first.
pub fn of(db: &Connection, kind: &str, item: &str) -> Result<Vec<Change>> {
    db.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM changes WHERE kind = ?1 AND item = ?2 ORDER BY at, device"
    ))?
    .query_map([kind, item], change)?
    .collect()
}

pub fn device(db: &Connection) -> Result<String> {
    db.query_row("SELECT id FROM device", [], |r| r.get(0))
}

/// Writes down a change of another device. `false` if it was here already.
pub fn receive(db: &Connection, c: &Change) -> Result<bool> {
    let new = db.execute(
        "INSERT INTO changes (device, at, kind, item, field, value) SELECT ?1, ?2, ?3, ?4, ?5, ?6
         WHERE NOT EXISTS (SELECT 1 FROM changes WHERE at = ?2 AND device = ?1)",
        params![c.device, c.at, c.kind, c.item, c.field, c.value.to_string()],
    )?;
    Ok(new == 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{self, Key};
    use serde_json::json;

    fn db() -> Connection {
        store::open(std::path::Path::new(":memory:"), &Key([0; 32])).unwrap()
    }

    fn at(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    const NOW: &str = "2027-02-01T12:00:00Z";

    #[test]
    fn only_fields_that_differ_are_recorded() {
        let db = db();
        let (a, b) = (
            json!({"done": false, "room": null}),
            json!({"done": true, "room": null}),
        );
        record(&db, "mine", "7", Some(&a), Some(&b), at(NOW)).unwrap();
        record(&db, "mine", "7", Some(&b), Some(&b), at(NOW)).unwrap();
        let c = since(&db, 0).unwrap();
        assert_eq!(c.len(), 1);
        assert_eq!(
            (c[0].kind.as_str(), c[0].item.as_str(), c[0].field.as_str(), &c[0].value),
            ("mine", "7", "done", &json!(true))
        );
    }

    #[test]
    fn a_new_item_records_every_field_and_a_removed_one_a_single_row() {
        let db = db();
        let a = json!({"text": "Gym", "day": "2027-02-04"});
        record(&db, "event", "1", None, Some(&a), at(NOW)).unwrap();
        assert_eq!(since(&db, 0).unwrap().len(), 2);
        record(&db, "event", "1", Some(&a), None, at(NOW)).unwrap();
        let last = since(&db, 2).unwrap();
        assert_eq!(
            (last.len(), last[0].field.as_str(), &last[0].value),
            (1, "", &json!(null))
        );
    }

    #[test]
    fn a_plain_value_is_one_field() {
        let db = db();
        record(
            &db,
            "setting",
            "target STAT 231",
            Some(&json!(80)),
            Some(&json!(85)),
            at(NOW),
        )
        .unwrap();
        let c = since(&db, 0).unwrap();
        assert_eq!((c.len(), c[0].field.as_str(), &c[0].value), (1, "value", &json!(85)));
    }

    #[test]
    fn a_clock_set_back_does_not_reorder_edits() {
        let db = db();
        let (a, b) = (json!({"x": 1}), json!({"x": 2}));
        record(&db, "k", "1", None, Some(&a), at(NOW)).unwrap();
        record(&db, "k", "1", Some(&a), Some(&b), at("2027-01-01T00:00:00Z")).unwrap();
        let c = since(&db, 0).unwrap();
        assert!(c[1].at > c[0].at && c[1].device == c[0].device && !c[0].device.is_empty());
    }
}
