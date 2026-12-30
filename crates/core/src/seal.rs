//! Closes what leaves the device, so that only your own devices can read it.

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use hkdf::Hkdf;
use sha2::Sha256;

use crate::changes::Change;

/// Goes up when an older app could no longer make sense of the changes.
const VERSION: u8 = 1;
const NONCE: usize = 24;

fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    // Without random numbers nothing could be kept secret.
    getrandom::fill(&mut bytes).expect("the system gives random numbers");
    bytes
}

/// Random text, for the cloud to know a device by.
pub fn pass() -> String {
    hex(&random::<32>())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// What all your devices share and the cloud never gets. Has no `Debug`, so that
/// it is never printed.
pub struct Secret(pub [u8; 32]);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unreadable {
    /// Another key, or not what was sent.
    Damaged,
    /// Made by a newer app.
    Newer,
}

impl Secret {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Secret {
        Secret(random())
    }

    pub fn seal(&self, changes: &[Change]) -> Vec<u8> {
        let text = serde_json::to_vec(changes).expect("changes are plain data");
        let mut closed = vec![VERSION];
        closed.extend(close(&self.0, &text, &[VERSION]));
        closed
    }

    pub fn open(&self, closed: &[u8]) -> Result<Vec<Change>, Unreadable> {
        let (&version, rest) = closed.split_first().ok_or(Unreadable::Damaged)?;
        if version > VERSION {
            return Err(Unreadable::Newer);
        }
        let text = open(&self.0, rest, &[version]).ok_or(Unreadable::Damaged)?;
        serde_json::from_slice(&text).map_err(|_| Unreadable::Damaged)
    }
}

fn close(key: &[u8; 32], text: &[u8], about: &[u8]) -> Vec<u8> {
    let nonce: [u8; NONCE] = random();
    let payload = Payload { msg: text, aad: about };
    let closed = XChaCha20Poly1305::new(&(*key).into()).encrypt(&XNonce::from(nonce), payload);
    [&nonce[..], &closed.expect("it is not too long")].concat()
}

fn open(key: &[u8; 32], closed: &[u8], about: &[u8]) -> Option<Vec<u8>> {
    let (nonce, msg) = closed.split_first_chunk::<NONCE>()?;
    let payload = Payload { msg, aad: about };
    XChaCha20Poly1305::new(&(*key).into())
        .decrypt(&XNonce::from(*nonce), payload)
        .ok()
}

/// To write down: gives everything back when all devices are lost.
pub struct Recovery([u8; 15]);

/// Without I, L, O and U, which are easily misread.
const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

impl Recovery {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Recovery {
        Recovery(random())
    }

    /// Such as "7K2M-…", six groups of four.
    pub fn text(&self) -> String {
        let mut text = String::new();
        // 5 bytes are 8 letters.
        for (i, five) in self.0.chunks(5).enumerate() {
            let bits = five.iter().fold(0u64, |all, b| all << 8 | u64::from(*b));
            for j in 0..8 {
                if j % 4 == 0 && i + j > 0 {
                    text.push('-');
                }
                text.push(LETTERS[(bits >> (35 - 5 * j) & 31) as usize].into());
            }
        }
        text
    }

    pub fn read(text: &str) -> Option<Recovery> {
        let value = |c: char| {
            let c = match c.to_ascii_uppercase() {
                'O' => '0',
                'I' | 'L' => '1',
                c => c,
            };
            LETTERS.iter().position(|l| char::from(*l) == c)
        };
        let letters: Option<Vec<usize>> = text
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '-')
            .map(value)
            .collect();
        let letters = letters.filter(|l| l.len() == 24)?;
        let mut bytes = Vec::new();
        for eight in letters.chunks(8) {
            let bits = eight.iter().fold(0u64, |all, l| all << 5 | *l as u64);
            bytes.extend(&bits.to_be_bytes()[3..]);
        }
        bytes.try_into().ok().map(Recovery)
    }

    /// Each use has its own key, so that one tells nothing of the other.
    fn derive(&self, what: &str) -> [u8; 32] {
        let mut key = [0; 32];
        Hkdf::<Sha256>::new(Some(b"planner recovery"), &self.0)
            .expand(what.as_bytes(), &mut key)
            .expect("32 bytes are not too many");
        key
    }

    /// What the cloud knows the code by.
    pub fn pass(&self) -> String {
        hex(&self.derive("pass"))
    }

    pub fn wrap(&self, key: &Secret) -> Vec<u8> {
        close(&self.derive("key"), &key.0, b"key")
    }

    pub fn unwrap(&self, closed: &[u8]) -> Option<Secret> {
        let key = open(&self.derive("key"), closed, b"key")?;
        key.try_into().ok().map(Secret)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn changes() -> Vec<Change> {
        vec![Change {
            seq: 0,
            device: "a".into(),
            at: "2027-02-04T12:00:00.123456789Z".parse().unwrap(),
            kind: "event".into(),
            item: "1".into(),
            field: "text".into(),
            value: json!("Volleyball"),
        }]
    }

    #[test]
    fn only_the_same_key_opens_it() {
        let key = Secret::new();
        let closed = key.seal(&changes());
        assert_eq!(key.open(&closed).unwrap(), changes());
        assert!(matches!(Secret::new().open(&closed), Err(Unreadable::Damaged)));
        assert!(!String::from_utf8_lossy(&closed).contains("Volleyball"));
    }

    #[test]
    fn a_changed_or_cut_one_is_refused() {
        let key = Secret::new();
        let closed = key.seal(&changes());
        for i in 1..closed.len() {
            let mut bad = closed.clone();
            bad[i] ^= 1;
            assert!(matches!(key.open(&bad), Err(Unreadable::Damaged)), "{i}");
            assert!(key.open(&closed[..i]).is_err());
        }
        assert!(key.open(&[]).is_err());
    }

    #[test]
    fn one_from_a_newer_app_says_so() {
        let key = Secret::new();
        let mut closed = key.seal(&changes());
        closed[0] += 1;
        assert!(matches!(key.open(&closed), Err(Unreadable::Newer)));
    }

    #[test]
    fn the_same_thing_never_looks_the_same_twice() {
        let key = Secret::new();
        assert_ne!(key.seal(&changes()), key.seal(&changes()));
    }

    #[test]
    fn a_recovery_code_gives_the_key_back() {
        let (code, key) = (Recovery::new(), Secret::new());
        let text = code.text();
        assert_eq!(text.len(), 29, "{text}");
        let closed = code.wrap(&key);
        // As someone would type it.
        let typed = Recovery::read(&format!(
            " {} ",
            text.to_lowercase().replace('-', " ").replace('0', "o")
        ))
        .unwrap();
        assert_eq!(typed.unwrap(&closed).unwrap().0, key.0);
        assert_eq!(typed.pass(), code.pass());
        assert!(Recovery::new().unwrap(&closed).is_none());
        for bad in ["", "ABCD", &text[1..], "UUUU-UUUU-UUUU-UUUU-UUUU-UUUU"] {
            assert!(Recovery::read(bad).is_none(), "{bad}");
        }
        // What the cloud is given to know the code by tells nothing of it.
        assert!(!code.pass().contains(&text));
    }
}
