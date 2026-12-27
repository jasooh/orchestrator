//! The key of the database, kept in the Mac's Keychain.

use anyhow::{bail, Context};
use planner_core::store::Key;

const SERVICE: &str = "app.planner.desktop";
const ACCOUNT: &str = "database";

/// Reads the key, or makes one for a new database.
pub fn load_or_create(existing_database: bool) -> anyhow::Result<Key> {
    let entry = keyring::Entry::new(SERVICE, ACCOUNT).context("the Keychain can't be used")?;
    let stored = match entry.get_secret() {
        Ok(secret) => Some(secret),
        Err(keyring::Error::NoEntry) => None,
        Err(e) => return Err(e).context("the Keychain didn't give the key"),
    };
    if let Some(key) = decide(stored, existing_database)? {
        return Ok(key);
    }
    let mut new = [0; 32];
    getrandom::fill(&mut new).map_err(|e| anyhow::anyhow!("no random numbers: {e}"))?;
    entry.set_secret(&new).context("the Keychain didn't save the key")?;
    Ok(Key(new))
}

/// The key to use, or `None` to make one. Never a new one for old data, which
/// it could not open.
fn decide(stored: Option<Vec<u8>>, existing_database: bool) -> anyhow::Result<Option<Key>> {
    match stored {
        Some(bytes) => match bytes.try_into() {
            Ok(key) => Ok(Some(Key(key))),
            Err(_) => bail!("the key in the Keychain is damaged"),
        },
        None if existing_database => bail!("the Keychain has no key for the saved data"),
        None => Ok(None),
    }
}

/// For deleting everything.
#[allow(dead_code)] // Settings will use it.
pub fn forget() -> anyhow::Result<()> {
    match keyring::Entry::new(SERVICE, ACCOUNT)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_key_is_only_made_for_a_new_database() {
        let same = |k: Option<Key>| k.map(|k| k.0);
        assert_eq!(same(decide(Some(vec![7; 32]), true).unwrap()), Some([7; 32]));
        assert_eq!(same(decide(Some(vec![7; 32]), false).unwrap()), Some([7; 32]));
        assert_eq!(same(decide(None, false).unwrap()), None);
        assert!(decide(None, true).is_err(), "the old data would be lost");
        assert!(decide(Some(vec![7; 5]), true).is_err());
    }
}
