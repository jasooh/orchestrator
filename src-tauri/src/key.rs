//! The key of the database, kept in the Mac's Keychain.

use anyhow::{bail, Context};
use planner_core::store::Key;

const SERVICE: &str = "app.planner.desktop";
const ACCOUNT: &str = "database";

fn entry() -> anyhow::Result<keyring::Entry> {
    keyring::Entry::new(SERVICE, ACCOUNT).context("the Keychain can't be used")
}

fn stored() -> anyhow::Result<Option<Vec<u8>>> {
    match entry()?.get_secret() {
        Ok(secret) => Ok(Some(secret)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(e).context("the Keychain didn't give the key"),
    }
}

fn create() -> anyhow::Result<Key> {
    let mut new = [0; 32];
    getrandom::fill(&mut new).map_err(|e| anyhow::anyhow!("no random numbers: {e}"))?;
    entry()?.set_secret(&new).context("the Keychain didn't save the key")?;
    Ok(Key(new))
}

/// Reads the key, or makes one for a new database.
pub fn load_or_create(existing_database: bool) -> anyhow::Result<Key> {
    decide(stored()?, existing_database)?.map_or_else(create, Ok)
}

/// For a new file in place of one that can't be read. A new key only if the
/// old one is gone or damaged.
pub fn for_new_file() -> anyhow::Result<Key> {
    let old = stored()?.and_then(|bytes| bytes.try_into().ok());
    old.map_or_else(create, |key| Ok(Key(key)))
}

/// The key to use, or `None` to make one. Never a new one for old data, which
/// it could not open. A key without data means that the data was lost.
fn decide(stored: Option<Vec<u8>>, existing_database: bool) -> anyhow::Result<Option<Key>> {
    match stored {
        Some(bytes) => match bytes.try_into() {
            Ok(_) if !existing_database => bail!("the saved data is gone"),
            Ok(key) => Ok(Some(Key(key))),
            Err(_) => bail!("the key in the Keychain is damaged"),
        },
        None if existing_database => bail!("the Keychain has no key for the saved data"),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_key_is_only_made_for_a_new_database() {
        let same = |k: Option<Key>| k.map(|k| k.0);
        assert_eq!(same(decide(Some(vec![7; 32]), true).unwrap()), Some([7; 32]));
        assert!(decide(Some(vec![7; 32]), false).is_err(), "the file was there once");
        assert_eq!(same(decide(None, false).unwrap()), None);
        assert!(decide(None, true).is_err(), "the old data would be lost");
        assert!(decide(Some(vec![7; 5]), true).is_err());
    }
}
