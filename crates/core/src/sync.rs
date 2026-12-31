//! Lets devices that each work alone end up with the same data.
//!
//! The record of changes is what travels. What a thing is follows from all the
//! changes to it, whatever order they came in: of each field the latest counts,
//! and it is gone if nothing is later than its removal.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Utc};
use rusqlite::types::{Value as Cell, ValueRef};
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Result};
use serde_json::{Map, Value};

use crate::changes::{self, Change};
use crate::own::is_bare;
use crate::{money, store};

#[cfg(test)]
mod tests;

/// Everything that travels, by kind and item.
pub type Tables = BTreeMap<(String, String), Map<String, Value>>;

/// The settings that travel, by the first part of their name. All others stay:
/// the student's number, what was shown, and the texts of course files, which
/// only the laptop reads. The PIN is a slow hash. If it stayed, a device
/// without one would let anyone choose one and open Money.
pub const SHARED: [&str; 23] = [
    "agreed",
    "alerts",
    "announcements",
    "course_choices",
    "courses",
    "crowdmark",
    "grades",
    "hidden",
    "last_checked",
    "meetings",
    "no spending",
    "outlines",
    PIN,
    "problems",
    "quick buttons",
    "read",
    "reports",
    "sections",
    "semester",
    "sources",
    "targets",
    "unclear_lines",
    "unlisted",
];

pub const PIN: &str = "pin";

pub fn shared(setting: &str) -> bool {
    let named = |name: &str| {
        setting
            .strip_prefix(name)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
    };
    SHARED.iter().any(|name| named(name))
}

/// What checks collect. Only how it is now matters, not how it was.
const COLLECTED: [&str; 4] = ["deadline", "update", "setting", "map"];

/// What isn't there and what is empty are the same, but not where empty means
/// that you switched it off.
fn tidy(item: &str, mut fields: Map<String, Value>) -> Map<String, Value> {
    let off = |name: &str| item == "alerts" && ["check_in", "summary", "quiet"].contains(&name);
    fields.retain(|name, v| (!v.is_null() || off(name)) && (name != "gone" || *v != false));
    fields
}

/// A new record with only what is in it.
pub(crate) fn tidied(record: Value) -> Value {
    match record {
        Value::Object(fields) => Value::Object(tidy("", fields)),
        other => other,
    }
}

fn object(item: &str, text: &str) -> Option<Map<String, Value>> {
    match serde_json::from_str(text) {
        Ok(Value::Object(fields)) => Some(tidy(item, fields)),
        _ => None,
    }
}

/// A setting with fields has each of them merged. Any other counts as a whole.
fn setting(name: &str, text: &str) -> (&'static str, Map<String, Value>) {
    match object(name, text) {
        Some(fields) => ("map", fields),
        None => ("setting", Map::from_iter([("value".into(), text.into())])),
    }
}

fn row(r: &rusqlite::Row, names: &[String]) -> Result<Map<String, Value>> {
    let mut fields = Map::new();
    for (i, name) in names.iter().enumerate().filter(|(_, n)| *n != "id") {
        let value = match r.get_ref(i)? {
            ValueRef::Null | ValueRef::Blob(_) => continue,
            ValueRef::Integer(n) => n.into(),
            ValueRef::Real(n) => n.into(),
            ValueRef::Text(t) => String::from_utf8_lossy(t).into(),
        };
        fields.insert(name.clone(), value);
    }
    Ok(fields)
}

/// How everything stands in the tables.
pub fn tables(db: &Connection) -> Result<Tables> {
    let mut all = Tables::new();
    // Each gives the kind, the item and its data.
    for sql in [
        "SELECT 'mine', term || '/' || id, data FROM mine WHERE data IS NOT NULL",
        "SELECT 'event', CAST(id AS TEXT), data FROM events",
        "SELECT 'line', CAST(id AS TEXT), data FROM lines",
        "SELECT 'money ' || kind, CAST(id AS TEXT), data FROM money",
    ] {
        let mut query = db.prepare_cached(sql)?;
        let mut rows = query.query([])?;
        while let Some(r) = rows.next()? {
            let item: String = r.get(1)?;
            let data = object(&item, &r.get::<_, String>(2)?).unwrap_or_default();
            let kind: String = r.get(0)?;
            if kind != "mine" || !is_bare(&data) {
                all.insert((kind, item), data);
            }
        }
    }
    let note: Option<String> = db
        .query_row("SELECT text FROM notes WHERE id = 1", [], |r| r.get(0))
        .optional()?;
    if let Some(text) = note {
        let fields = Map::from_iter([("text".into(), text.into())]);
        all.insert(("note".into(), "1".into()), fields);
    }
    for (kind, table) in [("deadline", "deadlines"), ("update", "updates")] {
        let mut query = db.prepare_cached(&format!("SELECT * FROM {table}"))?;
        let names: Vec<String> = query.column_names().map(str::to_owned).collect();
        let mut rows = query.query([])?;
        while let Some(r) = rows.next()? {
            let id: i64 = r.get("id")?;
            all.insert((kind.into(), id.to_string()), row(r, &names)?);
        }
    }
    let mut query = db.prepare_cached("SELECT key, value FROM settings")?;
    let mut rows = query.query([])?;
    while let Some(r) = rows.next()? {
        let key: String = r.get(0)?;
        if shared(&key) {
            let (kind, fields) = setting(&key, &r.get::<_, String>(1)?);
            all.insert((kind.into(), key), fields);
        }
    }
    Ok(all)
}

/// What a thing is after all that happened to it. `changes` are in order.
fn fold(changes: &[Change]) -> Option<Map<String, Value>> {
    let last = changes.last()?;
    if last.field.is_empty() {
        return None;
    }
    let mut fields = Map::new();
    for c in changes.iter().filter(|c| !c.field.is_empty()) {
        fields.insert(c.field.clone(), c.value.clone());
    }
    let fields = tidy(&last.item, fields);
    (last.kind != "mine" || !is_bare(&fields)).then_some(fields)
}

/// How everything stands in the record.
fn recorded(db: &Connection) -> Result<Tables> {
    let mut by_item: BTreeMap<(String, String), Vec<Change>> = BTreeMap::new();
    for c in changes::since(db, 0)? {
        by_item.entry((c.kind.clone(), c.item.clone())).or_default().push(c);
    }
    let mut all = Tables::new();
    for (key, mut changes) in by_item {
        changes.sort_by(|a, b| (a.at, &a.device).cmp(&(b.at, &b.device)));
        if let Some(fields) = fold(&changes) {
            all.insert(key, fields);
        }
    }
    Ok(all)
}

/// Writes down what is in the tables and not yet in the record: what a check
/// collected, and settings. Edits write themselves down.
pub fn note_down(db: &Connection, now: DateTime<Utc>) -> Result<()> {
    store::atomically(db, || {
        let (is, was) = (tables(db)?, recorded(db)?);
        let keys: BTreeSet<_> = is.keys().chain(was.keys()).collect();
        for key in keys {
            let value = |of: &Tables| of.get(key).cloned().map(Value::Object);
            let (before, after) = (value(&was), value(&is));
            if before != after {
                changes::record(db, &key.0, &key.1, before.as_ref(), after.as_ref(), now)?;
            }
        }
        for kind in COLLECTED {
            db.execute(
                "DELETE FROM changes WHERE kind = ?1 AND EXISTS (SELECT 1 FROM changes later
                 WHERE later.kind = changes.kind AND later.item = changes.item
                 AND later.field IN (changes.field, '') AND (later.at, later.device) > (changes.at, changes.device))",
                [kind],
            )?;
        }
        Ok(())
    })
}

/// What was changed on this device after `seq`, for the others.
pub fn outgoing(db: &Connection, seq: i64) -> Result<Vec<Change>> {
    let me = changes::device(db)?;
    let mut all = changes::since(db, seq)?;
    all.retain(|c| c.device == me);
    Ok(all)
}

/// Takes in what other devices changed. Says whether anything is different.
pub fn take(db: &Connection, theirs: &[Change], now: DateTime<Utc>) -> Result<bool> {
    store::atomically(db, || {
        // First its own, which would otherwise be taken for the others'.
        note_down(db, now)?;
        let mut touched = Vec::new();
        for c in theirs {
            let key = (c.kind.clone(), c.item.clone());
            if changes::receive(db, c)? && !touched.contains(&key) {
                touched.push(key);
            }
        }
        let is = if touched.is_empty() { Tables::new() } else { tables(db)? };
        let (mut different, mut money) = (false, false);
        for key in touched {
            let fields = fold(&changes::of(db, &key.0, &key.1)?);
            if is.get(&key) != fields.as_ref() {
                put(db, &key.0, &key.1, fields)?;
                different = true;
                money |= key.0.starts_with("money ");
            }
        }
        if money {
            money::settle(db, now)?;
        }
        Ok(different)
    })
}

/// Makes one thing in the tables what it is to be.
fn put(db: &Connection, kind: &str, item: &str, fields: Option<Map<String, Value>>) -> Result<()> {
    let data = fields.as_ref().map(|f| Value::Object(f.clone()).to_string());
    let id: i64 = item
        .rsplit('/')
        .next()
        .and_then(|id| id.parse().ok())
        .unwrap_or_default();
    match kind {
        "mine" => {
            let term = item.split('/').next().unwrap_or_default();
            db.execute(
                "INSERT INTO mine (term, id, rev, data) VALUES (?1, ?2, 1, ?3)
                 ON CONFLICT DO UPDATE SET rev = rev + 1, before = data, data = excluded.data",
                params![term, id, data],
            )?;
        }
        "event" | "line" => {
            let table = if kind == "event" { "events" } else { "lines" };
            match data {
                Some(data) => db.execute(
                    &format!(
                        "INSERT INTO {table} (id, data) VALUES (?1, ?2) ON CONFLICT DO UPDATE SET data = excluded.data"
                    ),
                    params![id, data],
                )?,
                None => db.execute(&format!("DELETE FROM {table} WHERE id = ?1"), [id])?,
            };
        }
        "note" => {
            let text = fields
                .as_ref()
                .and_then(|f| f.get("text")?.as_str())
                .unwrap_or_default();
            db.execute("INSERT OR REPLACE INTO notes (id, text) VALUES (1, ?1)", [text])?;
        }
        "deadline" | "update" => {
            let table = if kind == "deadline" { "deadlines" } else { "updates" };
            db.execute(&format!("DELETE FROM {table} WHERE id = ?1"), [id])?;
            if let Some(fields) = fields {
                insert(db, table, id, fields)?;
            }
        }
        "setting" | "map" if shared(item) => match (kind, fields) {
            ("setting", Some(f)) => {
                store::set_setting(db, item, f.get("value").and_then(Value::as_str).unwrap_or_default())?
            }
            (_, Some(_)) => store::set_setting(db, item, &data.unwrap_or_default())?,
            (_, None) => store::forget_setting(db, item)?,
        },
        _ => {
            if let Some(kind) = kind.strip_prefix("money ") {
                // An undo would bring back how it was before this.
                db.execute("DELETE FROM money_undo", [])?;
                match data {
                    Some(data) => db.execute(
                        "INSERT INTO money (kind, id, data) VALUES (?1, ?2, ?3)
                         ON CONFLICT (kind, id) DO UPDATE SET data = excluded.data",
                        params![kind, id, data],
                    )?,
                    None => db.execute("DELETE FROM money WHERE kind = ?1 AND id = ?2", params![kind, id])?,
                };
            }
        }
    }
    Ok(())
}

fn insert(db: &Connection, table: &str, id: i64, fields: Map<String, Value>) -> Result<()> {
    let known: Vec<String> = db
        .prepare(&format!("SELECT * FROM {table} LIMIT 0"))?
        .column_names()
        .map(str::to_owned)
        .collect();
    let (mut names, mut cells) = (vec!["id".to_owned()], vec![Cell::Integer(id)]);
    // Only columns this app has, which also keeps anything else out of the SQL.
    for (name, value) in fields.into_iter().filter(|(n, _)| known.contains(n) && n != "id") {
        names.push(name);
        cells.push(match value {
            Value::String(text) => Cell::Text(text),
            Value::Number(n) => n
                .as_i64()
                .map_or_else(|| Cell::Real(n.as_f64().unwrap_or(0.0)), Cell::Integer),
            Value::Bool(b) => Cell::Integer(b.into()),
            _ => Cell::Null,
        });
    }
    let marks = vec!["?"; names.len()].join(", ");
    let sql = format!("INSERT INTO {table} ({}) VALUES ({marks})", names.join(", "));
    db.execute(&sql, params_from_iter(cells)).map(drop)
}

/// Before a device joins others: what it collected itself goes, since theirs
/// has the same under other numbers. What you wrote stays, and so does the PIN
/// that guards it.
pub fn joining(db: &Connection, now: DateTime<Utc>) -> Result<()> {
    store::atomically(db, || {
        db.execute_batch("DELETE FROM deadlines; DELETE FROM updates;")?;
        let keys: Vec<String> = db
            .prepare("SELECT key FROM settings")?
            .query_map([], |r| r.get(0))?
            .collect::<Result<_>>()?;
        for key in keys.iter().filter(|k| shared(k) && *k != PIN) {
            store::forget_setting(db, key)?;
        }
        COLLECTED.iter().try_for_each(|kind| changes::forget(db, kind))?;
        note_down(db, now)
    })
}
