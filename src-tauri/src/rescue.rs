//! A way back when the saved file can't be read. It is put aside, and never
//! deleted.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use planner_core::store::Key;

use crate::sync::{Sync, Syncing};
use crate::{desk, file, read_saved, Failure, DATABASE};

/// SQLite's notes about a file, which must not be taken for another one's.
fn notes(file: &Path) -> PathBuf {
    file.with_extension("db-journal")
}

fn aside(folder: &Path, now: DateTime<Utc>) -> anyhow::Result<()> {
    let old = folder.join(DATABASE);
    let day = now.format("%Y-%m-%d");
    let names = (1..).map(|n| match n {
        1 => format!("planner {day}.db"),
        n => format!("planner {day} {n}.db"),
    });
    let mut free = names.map(|n| folder.join(n)).filter(|p| !p.exists());
    let new = free.next().expect("there is always another name");
    if notes(&old).exists() {
        std::fs::rename(notes(&old), notes(&new))?;
    }
    if old.exists() {
        std::fs::rename(old, new)?;
    }
    Ok(())
}

/// Whether there is really something to rescue.
fn check(folder: &Path, key: &Key) -> Result<(), Failure> {
    let read = || read_saved(&desk(folder, key)?);
    match folder.join(DATABASE).exists() && read().is_ok() {
        true => Err(Failure::Changed),
        false => Ok(()),
    }
}

/// Fills a new file from the cloud. It takes the place of the old one once all
/// of it is there.
pub async fn restore(
    folder: &Path,
    key: &Key,
    syncing: &Syncing,
    now: impl Fn() -> DateTime<Utc>,
    name: &'static str,
    (url, code): (&str, &str),
) -> Result<(), Failure> {
    check(folder, key)?;
    let new = folder.join("new.db");
    for left in [&new, &notes(&new)] {
        let _ = std::fs::remove_file(left);
    }
    let with = Sync {
        syncing,
        open: || file(&new, key),
        now,
        name,
    };
    let done = async {
        with.recover(url, code).await?;
        with.go().await
    };
    if let Err(e) = done.await {
        let _ = std::fs::remove_file(&new);
        return Err(e);
    }
    aside(folder, (with.now)())?;
    Ok(std::fs::rename(&new, folder.join(DATABASE)).map_err(anyhow::Error::from)?)
}

/// Begins with an empty file.
pub fn start_over(folder: &Path, key: &Key, now: DateTime<Utc>) -> Result<(), Failure> {
    check(folder, key)?;
    aside(folder, now)?;
    desk(folder, key).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_put_aside_stays_as_it_is() {
        let folder = std::env::temp_dir().join(format!("planner-rescue-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (key, now) = (Key([7; 32]), "2027-02-04T19:10:00Z".parse().unwrap());
        for text in ["first", "second"] {
            std::fs::write(folder.join(DATABASE), text).unwrap();
            std::fs::write(folder.join("planner.db-journal"), text).unwrap();
            aside(&folder, now).unwrap();
        }
        let read = |name: &str| std::fs::read_to_string(folder.join(name)).unwrap();
        assert_eq!(read("planner 2027-02-04.db"), "first");
        assert_eq!(read("planner 2027-02-04.db-journal"), "first");
        assert_eq!(read("planner 2027-02-04 2.db"), "second");
        assert!(!folder.join("planner.db-journal").exists());
        start_over(&folder, &key, now).unwrap();
        assert!(matches!(start_over(&folder, &key, now), Err(Failure::Changed)));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
