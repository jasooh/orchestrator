//! Keeps this device the same as your others, through the cloud service in
//! `cloud/`, which holds closed changes and never the key.

use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::Duration;

use base64::prelude::{Engine, BASE64_STANDARD, BASE64_URL_SAFE_NO_PAD};
use chrono::{DateTime, TimeDelta, Utc};
use planner_core::changes::{self, Change};
use planner_core::seal::{self, Recovery, Secret, Unreadable};
use planner_core::sync::{joining, note_down, outgoing, take};
use reqwest::{redirect, Client, Method, StatusCode, Url};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
#[cfg(desktop)]
use tauri::Manager;
use tauri::{AppHandle, Emitter};

use crate::lock::{Lock, PIN};
use crate::{store, Failure};

/// Where this device stands, saved in its own database.
const LINK: &str = "sync";
pub const NAME: &str = if cfg!(mobile) { "Phone" } else { "Laptop" };
/// Bytes of changes that go into one row. The service takes a little more.
const ROW: usize = 500_000;
const MOST: usize = 1_200_000;
/// After so many rows everything is sent anew, as one short copy.
const LONG: i64 = 3000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Trouble {
    /// No answer.
    Offline,
    /// There is something else at that address.
    Address,
    /// Someone set it up already.
    InUse,
    /// The QR code was used, or is too old.
    Invitation,
    /// Not a recovery code, or not the one of this service.
    Code,
    /// This device was removed.
    Removed,
    /// Something came that can't be read.
    Damaged,
    /// Another device has a newer app.
    Newer,
    /// More in one piece than can be sent.
    TooBig,
}

type Result<T, E = Failure> = std::result::Result<T, E>;

impl Trouble {
    pub fn words(self) -> &'static str {
        match self {
            Trouble::Offline => "No connection",
            Trouble::Address => "No planner at that address",
            Trouble::InUse => "In use already",
            Trouble::Invitation => "Code used or too old",
            Trouble::Code => "Wrong code",
            Trouble::Removed => "Removed on another device",
            Trouble::Damaged => "Couldn't be read",
            Trouble::Newer => "Update needed",
            Trouble::TooBig => "Too large to send",
        }
    }
}

impl From<Trouble> for Failure {
    fn from(t: Trouble) -> Self {
        Failure::Sync(t)
    }
}

/// Has no `Debug`, so that neither the pass nor the key is ever printed.
#[derive(Clone, Serialize, Deserialize)]
struct Link {
    url: String,
    pass: String,
    key: String,
    /// The last row that was read.
    read: i64,
    /// The last own change that was sent.
    sent: i64,
    /// Where the copy in the cloud begins.
    start: i64,
    /// Nothing was sent yet. Then all of it goes, also what another device
    /// wrote when there was sync here before.
    #[serde(default)]
    new: bool,
    /// When it last worked, or was set up.
    #[serde(default)]
    last: Option<DateTime<Utc>>,
}

impl Link {
    fn of(db: &Connection) -> Result<Option<Link>> {
        let text = store::setting(db, LINK)?;
        Ok(text.and_then(|t| serde_json::from_str(&t).ok()))
    }

    fn save(&self, db: &Connection) -> Result<()> {
        crate::set_json(db, LINK, self)
    }

    /// Saves it unless this device has left meanwhile.
    fn update(&self, db: &Connection) -> Result<()> {
        match Link::of(db)? {
            Some(old) if old.pass == self.pass => self.save(db),
            _ => Err(Failure::Changed),
        }
    }

    fn secret(&self) -> Result<Secret> {
        let bytes = BASE64_STANDARD.decode(&self.key).ok();
        let key = bytes.and_then(|b| b.try_into().ok()).ok_or(Trouble::Damaged)?;
        Ok(Secret(key))
    }
}

/// The app and what wakes a phone in the background share it.
pub static SYNCING: LazyLock<Syncing> = LazyLock::new(Syncing::default);
/// Whether someone is looking at the phone's screen.
#[cfg(mobile)]
pub static SEEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// How it went last. One thing at a time talks to the service.
#[derive(Default)]
pub struct Syncing {
    running: tokio::sync::Mutex<()>,
    how: Mutex<How>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize)]
pub struct How {
    /// When everything was the same.
    pub last: Option<DateTime<Utc>>,
    pub trouble: Option<Trouble>,
    /// How often in a row.
    #[serde(skip)]
    pub failed: u32,
}

pub fn how() -> How {
    *SYNCING.how.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Debug, PartialEq, Serialize)]
pub struct State {
    pub on: bool,
    pub url: Option<String>,
    #[serde(flatten)]
    pub how: How,
    pub stopped: Option<DateTime<Utc>>,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub name: String,
    /// In milliseconds.
    pub seen: i64,
    pub me: bool,
}

/// What a QR code holds.
#[derive(Serialize, Deserialize)]
struct Invitation {
    u: String,
    i: String,
    k: String,
}
const QR: &str = "planner:1:";

/// Only https, except for a service on this computer, as in tests.
fn address(text: &str) -> Result<String> {
    let text = text.trim().trim_end_matches('/');
    let full = if text.contains("://") {
        text.to_owned()
    } else {
        format!("https://{text}")
    };
    let url = Url::parse(&full).map_err(|_| Trouble::Address)?;
    let here = cfg!(debug_assertions) && url.host_str() == Some("127.0.0.1");
    if (url.scheme() != "https" && !here) || !url.host_str().is_some_and(|h| here || h.contains('.')) {
        return Err(Trouble::Address.into());
    }
    Ok(url.origin().ascii_serialization())
}

/// Asks the service one thing.
async fn ask(url: &str, pass: Option<&str>, method: Method, path: &str, body: Option<Value>) -> Result<Value> {
    let client = Client::builder()
        .timeout(Duration::from_secs(60))
        .connect_timeout(Duration::from_secs(10))
        .redirect(redirect::Policy::none());
    // Android's own list can only be asked from Java.
    #[cfg(target_os = "android")]
    let client = client.tls_certs_only(
        webpki_root_certs::TLS_SERVER_ROOT_CERTS
            .iter()
            .filter_map(|c| reqwest::Certificate::from_der(c).ok()),
    );
    let client = client.build().map_err(|_| Trouble::Offline)?;
    let mut request = client.request(method, format!("{url}{path}"));
    if let Some(pass) = pass {
        request = request.bearer_auth(pass);
    }
    if let Some(body) = body {
        request = request.json(&body);
    }
    // What went wrong is told without its address.
    let reply = request.send().await.map_err(|_| Trouble::Offline)?;
    let status = reply.status();
    let answer: Option<Value> = reply.json().await.ok();
    match status {
        StatusCode::OK => Ok(answer.ok_or(Trouble::Address)?),
        StatusCode::UNAUTHORIZED => Err(Trouble::Removed.into()),
        StatusCode::CONFLICT => Err(Trouble::InUse.into()),
        StatusCode::PAYLOAD_TOO_LARGE => Err(Trouble::TooBig.into()),
        s if s.is_server_error() || s == StatusCode::TOO_MANY_REQUESTS => Err(Trouble::Offline.into()),
        _ => Err(Trouble::Address.into()),
    }
}

/// Changes as rows for the service.
fn rows(key: &Secret, all: &[Change]) -> Result<Vec<String>> {
    let mut rows = Vec::new();
    let (mut from, mut size) = (0, 0);
    for (i, c) in all.iter().enumerate() {
        let long = serde_json::to_string(c).map_or(0, |t| t.len());
        if long > MOST {
            return Err(Trouble::TooBig.into());
        }
        if size + long > ROW && i > from {
            rows.push(BASE64_STANDARD.encode(key.seal(&all[from..i])));
            (from, size) = (i, 0);
        }
        size += long;
    }
    if from < all.len() {
        rows.push(BASE64_STANDARD.encode(key.seal(&all[from..])));
    }
    Ok(rows)
}

#[derive(Deserialize)]
struct Row {
    n: i64,
    data: String,
}
#[derive(Deserialize)]
struct Part {
    rows: Vec<Row>,
    more: bool,
}
#[derive(Deserialize)]
struct Put {
    n: i64,
}

fn read<T: serde::de::DeserializeOwned>(answer: Value) -> Result<T> {
    Ok(serde_json::from_value(answer).map_err(|_| Trouble::Address)?)
}

/// The database is opened for each step, since none can be held while waiting
/// for the network.
pub struct Sync<'a, D, N> {
    pub syncing: &'a Syncing,
    pub open: D,
    pub now: N,
    pub name: &'static str,
}

impl<D: Fn() -> Result<Connection>, N: Fn() -> DateTime<Utc>> Sync<'_, D, N> {
    fn how(&self) -> MutexGuard<'_, How> {
        self.syncing.how.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn state(&self) -> Result<State> {
        let db = (self.open)()?;
        let (link, stopped) = (Link::of(&db)?, stopped(&db, (self.now)())?);
        let mut how = *self.how();
        how.last = how.last.or(stopped);
        Ok(State {
            on: link.is_some(),
            url: link.map(|l| l.url),
            how,
            stopped,
        })
    }

    fn link(&self) -> Result<Link> {
        Link::of(&(self.open)()?)?.ok_or(Failure::Changed)
    }

    fn me(&self, pass: &str) -> Result<Value> {
        let id = changes::device(&(self.open)()?)?;
        Ok(json!({ "id": id, "name": self.name, "pass": pass }))
    }

    /// Begins with a service that nobody uses yet. Gives the recovery code,
    /// which is shown once and saved nowhere.
    pub async fn start(&self, url: &str) -> Result<String> {
        let _running = self.syncing.running.lock().await;
        self.alone()?;
        let (url, pass) = (address(url)?, seal::pass());
        let (key, code) = (Secret::new(), Recovery::new());
        let mut body = self.me(&pass)?;
        body["code"] = json!(code.pass());
        body["key"] = json!(BASE64_STANDARD.encode(code.wrap(&key)));
        ask(&url, None, Method::POST, "/start", Some(body)).await?;
        self.begin(url, pass, &key, false)?;
        Ok(code.text())
    }

    fn alone(&self) -> Result<()> {
        match Link::of(&(self.open)()?)? {
            Some(_) => Err(Failure::Changed),
            None => Ok(()),
        }
    }

    fn begin(&self, url: String, pass: String, key: &Secret, others: bool) -> Result<()> {
        let db = (self.open)()?;
        let link = Link {
            url,
            pass,
            key: BASE64_STANDARD.encode(key.0),
            read: 0,
            sent: 0,
            start: 0,
            new: true,
            last: Some((self.now)()),
        };
        *self.how() = How::default();
        store::atomically(&db, || {
            if others {
                joining(&db, (self.now)())?;
            }
            link.save(&db)
        })
    }

    /// Text for a QR code that lets one more device in, for 10 minutes.
    pub async fn invite(&self) -> Result<String> {
        let link = self.link()?;
        let invite = seal::pass();
        let body = json!({ "invite": invite });
        ask(&link.url, Some(&link.pass), Method::POST, "/invite", Some(body)).await?;
        let all = Invitation {
            u: link.url,
            i: invite,
            k: link.key,
        };
        let text = serde_json::to_vec(&all).map_err(anyhow::Error::from)?;
        Ok(format!("{QR}{}", BASE64_URL_SAFE_NO_PAD.encode(text)))
    }

    /// Joins with what a QR code held.
    pub async fn join(&self, text: &str) -> Result<()> {
        let _running = self.syncing.running.lock().await;
        self.alone()?;
        let text = text.trim().strip_prefix(QR).ok_or(Trouble::Invitation)?;
        let bytes = BASE64_URL_SAFE_NO_PAD.decode(text).ok();
        let all: Option<Invitation> = bytes.and_then(|b| serde_json::from_slice(&b).ok());
        let Invitation { u, i, k } = all.ok_or(Trouble::Invitation)?;
        let key = BASE64_STANDARD.decode(k).ok().and_then(|b| b.try_into().ok());
        let key = Secret(key.ok_or(Trouble::Invitation)?);
        let (url, pass) = (address(&u)?, seal::pass());
        let mut body = self.me(&pass)?;
        body["invite"] = json!(i);
        let joined = ask(&url, None, Method::POST, "/join", Some(body)).await;
        joined.map_err(|e| instead(e, Trouble::Invitation))?;
        self.begin(url, pass, &key, true)
    }

    /// Joins with the recovery code, when no other device is left.
    pub async fn recover(&self, url: &str, code: &str) -> Result<()> {
        let _running = self.syncing.running.lock().await;
        self.alone()?;
        let code = Recovery::read(code).ok_or(Trouble::Code)?;
        let (url, pass) = (address(url)?, seal::pass());
        let mut body = self.me(&pass)?;
        body["code"] = json!(code.pass());
        let answer = ask(&url, None, Method::POST, "/recover", Some(body)).await;
        let answer = answer.map_err(|e| instead(e, Trouble::Code))?;
        let closed = answer["key"].as_str().and_then(|k| BASE64_STANDARD.decode(k).ok());
        let key = closed.and_then(|c| code.unwrap(&c)).ok_or(Trouble::Code)?;
        self.begin(url, pass, &key, true)
    }

    /// Sends what is new here and takes in what is new there. Says whether
    /// anything is different here.
    pub async fn go(&self) -> Result<bool> {
        let _running = self.syncing.running.lock().await;
        self.run().await
    }

    /// Only while nothing else runs.
    async fn run(&self) -> Result<bool> {
        let Some(mut link) = Link::of(&(self.open)()?)? else {
            return Ok(false);
        };
        if link.last.is_none() {
            // From an app that didn't keep it. It counts from now.
            link.last = Some((self.now)());
            link.update(&(self.open)()?)?;
        }
        let done = self.once().await;
        let mut how = self.how();
        match &done {
            Ok(_) => {
                *how = How {
                    last: Some((self.now)()),
                    ..How::default()
                }
            }
            Err(e) => {
                how.failed += 1;
                if let Failure::Sync(t) = e {
                    how.trouble = Some(*t);
                }
            }
        }
        done
    }

    async fn once(&self) -> Result<bool> {
        let mut link = self.link()?;
        let key = link.secret()?;
        let (new, last) = {
            let db = (self.open)()?;
            note_down(&db, (self.now)())?;
            // Before the changes, so that an edit in between goes the next time.
            let last = last(&db)?;
            let new = match link.new {
                true => changes::since(&db, 0)?,
                false => outgoing(&db, link.sent)?,
            };
            (new, last)
        };
        for row in rows(&key, &new)? {
            let body = json!({ "data": row });
            let answer = ask(&link.url, Some(&link.pass), Method::POST, "/changes", Some(body)).await?;
            let n = read::<Put>(answer)?.n;
            // Nothing came in between, so there is no need to read it back.
            if n == link.read + 1 {
                link.read = n;
            }
        }
        link.sent = last;
        link.new = false;
        link.update(&(self.open)()?)?;

        let mut different = false;
        loop {
            let path = format!("/changes?after={}", link.read);
            let part: Part = read(ask(&link.url, Some(&link.pass), Method::GET, &path, None).await?)?;
            let mut theirs = Vec::new();
            for row in &part.rows {
                let closed = BASE64_STANDARD.decode(&row.data).map_err(|_| Trouble::Damaged)?;
                theirs.extend(key.open(&closed).map_err(|e| match e {
                    Unreadable::Damaged => Trouble::Damaged,
                    Unreadable::Newer => Trouble::Newer,
                })?);
                link.read = row.n;
            }
            if !part.more {
                link.last = Some((self.now)());
            }
            let db = (self.open)()?;
            different |= store::atomically(&db, || {
                link.update(&db)?;
                Ok::<_, Failure>(take(&db, &theirs, (self.now)())?)
            })?;
            if !part.more {
                break;
            }
        }
        if link.read - link.start > LONG {
            self.replace(link, None).await?;
        }
        Ok(different)
    }

    /// Puts a copy of what is here in the place of all that is in the cloud.
    /// With a code, under a new key and for this device alone.
    async fn replace(&self, mut link: Link, code: Option<&Recovery>) -> Result<()> {
        let (all, last) = {
            let db = (self.open)()?;
            note_down(&db, (self.now)())?;
            let last = last(&db)?;
            (changes::since(&db, 0)?, last)
        };
        let mut key = link.secret()?;
        let mut body = json!({ "base": link.read });
        if let Some(code) = code {
            key = Secret::new();
            body["alone"] = json!({ "code": code.pass(), "key": BASE64_STANDARD.encode(code.wrap(&key)) });
        }
        body["rows"] = json!(rows(&key, &all)?);
        let answer = ask(&link.url, Some(&link.pass), Method::PUT, "/changes", Some(body)).await;
        link.start = link.read;
        link.read = read::<Put>(answer.map_err(|e| match e {
            // Something came in just now: it works the next time.
            Failure::Sync(Trouble::InUse) => Failure::Busy,
            e => e,
        })?)?
        .n;
        link.sent = last;
        link.key = BASE64_STANDARD.encode(key.0);
        link.update(&(self.open)()?)
    }

    pub async fn devices(&self) -> Result<Vec<Device>> {
        let link = self.link()?;
        let mut answer = ask(&link.url, Some(&link.pass), Method::GET, "/devices", None).await?;
        read(answer["devices"].take())
    }

    /// Removes all other devices. They keep what they have, and get nothing
    /// new. The old recovery code ends, and this gives a new one.
    pub async fn remove_others(&self) -> Result<String> {
        let _running = self.syncing.running.lock().await;
        // First whatever they sent before.
        self.run().await?;
        let code = Recovery::new();
        self.replace(self.link()?, Some(&code)).await?;
        Ok(code.text())
    }

    /// Stops here. With `all`, the copy in the cloud goes too.
    pub async fn leave(&self, all: bool) -> Result<()> {
        let _running = self.syncing.running.lock().await;
        let link = self.link()?;
        let path = if all { "/all" } else { "/me" };
        let left = ask(&link.url, Some(&link.pass), Method::DELETE, path, None).await;
        match left {
            // It is known that the copy went, or it was removed already.
            Ok(_) | Err(Failure::Sync(Trouble::Removed)) => {}
            // Without a network it can still stop. The others see it as a
            // device that is never there.
            Err(_) if !all => {}
            Err(e) => return Err(e),
        }
        *self.how() = How::default();
        forget(&(self.open)()?)
    }
}

/// When to talk to the service without being asked.
#[derive(Debug, Default, Clone, Copy)]
pub struct Rhythm {
    last: Option<DateTime<Utc>>,
    /// In a row.
    failed: u32,
}

impl Rhythm {
    pub fn tried(&mut self, now: DateTime<Utc>, worked: bool) {
        self.failed = if worked { 0 } else { self.failed + 1 };
        self.last = Some(now);
    }

    /// `edited` is whether something was written here since, and `seen` whether
    /// someone is looking.
    pub fn is_due(&self, now: DateTime<Utc>, edited: bool, seen: bool) -> bool {
        let wait = match (self.failed, edited, seen) {
            (0, true, _) => 2,
            (0, _, true) => 15,
            (0, ..) => 300,
            (1, ..) => 15,
            (2, ..) => 60,
            _ => 300,
        };
        // A last try that is still to come means that the clock was set back.
        self.last
            .is_none_or(|last| last > now || (now - last).num_seconds() >= wait)
    }
}

/// Runs for as long as the app does.
pub async fn run(app: AppHandle) {
    let mut rhythm = Rhythm::default();
    // SQLite counts what other connections write.
    let watch = Mutex::new(crate::database(&app).ok());
    let written = || {
        let mut db = watch.lock().unwrap_or_else(|e| e.into_inner());
        if db.is_none() {
            *db = crate::database(&app).ok();
        }
        let count = |db: &Connection| db.query_row("PRAGMA data_version", [], |r| r.get::<_, i64>(0));
        db.as_ref().and_then(|db| count(db).ok()).unwrap_or_default()
    };
    let mut known = written();
    loop {
        let on = crate::database(&app).is_ok_and(|db| Link::of(&db).is_ok_and(|l| l.is_some()));
        #[cfg(desktop)]
        let seen = app
            .get_webview_window("main")
            .is_some_and(|w| w.is_focused().unwrap_or(false));
        #[cfg(mobile)]
        let seen = SEEN.load(std::sync::atomic::Ordering::Relaxed);
        if on && rhythm.is_due(Utc::now(), written() != known, seen) {
            let done = crate::syncer(&app).go().await;
            // Its own writing counts too. What was written meanwhile goes with
            // the next one, at the latest after the longest wait.
            known = written();
            rhythm.tried(Utc::now(), done.is_ok());
            let _ = app.emit_to("main", if done.is_ok_and(|d| d) { "changed" } else { "synced" }, ());
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

fn instead(e: Failure, trouble: Trouble) -> Failure {
    match e {
        Failure::Sync(Trouble::Removed) => trouble.into(),
        e => e,
    }
}

fn last(db: &Connection) -> Result<i64> {
    Ok(db.query_row("SELECT ifnull(max(seq), 0) FROM changes", [], |r| r.get(0))?)
}

/// When it last worked, if that is more than two days ago.
pub fn stopped(db: &Connection, now: DateTime<Utc>) -> Result<Option<DateTime<Utc>>> {
    let last = Link::of(db)?.and_then(|l| l.last);
    Ok(last.filter(|at| now - *at > TimeDelta::days(2)))
}

/// Stops without telling the service.
pub fn forget(db: &Connection) -> Result<()> {
    Ok(store::forget_setting(db, LINK)?)
}

/// What lets another device in also lets it into Money, so it needs the PIN.
pub fn allowed(db: &Connection, lock: &Lock, now: DateTime<Utc>) -> Result<()> {
    if store::setting(db, PIN)?.is_some() {
        lock.pass(now)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_safe_address_is_used() {
        for (typed, url) in [
            ("planner.made-up.workers.dev", "https://planner.made-up.workers.dev"),
            (" https://planner.example.com/ ", "https://planner.example.com"),
            ("https://planner.example.com/some/page", "https://planner.example.com"),
            ("http://127.0.0.1:8787", "http://127.0.0.1:8787"),
        ] {
            assert_eq!(address(typed).unwrap(), url, "{typed}");
        }
        for bad in [
            "",
            "planner",
            "http://planner.example.com",
            "file:///etc/passwd",
            "a b.com",
        ] {
            assert!(address(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn an_edit_is_sent_at_once_and_a_dead_network_is_left_alone() {
        let now: DateTime<Utc> = "2027-02-04T19:10:00Z".parse().unwrap();
        let after = |r: &Rhythm, s, edited, seen| r.is_due(now + TimeDelta::seconds(s), edited, seen);
        let mut r = Rhythm::default();
        assert!(after(&r, 0, false, false));
        r.tried(now, true);
        assert!(after(&r, 2, true, false) && !after(&r, 14, false, true) && after(&r, 15, false, true));
        assert!(!after(&r, 299, false, false) && after(&r, 300, false, false) && after(&r, -5, false, false));
        for wait in [15, 60, 300, 300] {
            r.tried(now, false);
            assert!(
                !after(&r, wait - 1, true, true) && after(&r, wait, true, true),
                "{wait}"
            );
        }
        r.tried(now, true);
        assert!(after(&r, 2, true, true));
    }

    #[test]
    fn much_is_split_and_nothing_is_left_out() {
        let change = |n: usize, long: usize| Change {
            seq: 0,
            device: "a".into(),
            at: DateTime::UNIX_EPOCH,
            kind: "note".into(),
            item: n.to_string(),
            field: "text".into(),
            value: "x".repeat(long).into(),
        };
        let key = Secret::new();
        let all: Vec<_> = [10, 200_000, 400_000, 900_000, 10]
            .into_iter()
            .enumerate()
            .map(|(n, long)| change(n, long))
            .collect();
        let rows = rows(&key, &all).unwrap();
        assert_eq!(rows.len(), 4);
        assert!(rows.iter().all(|r| r.len() < 1_700_000));
        let back = rows
            .iter()
            .flat_map(|r| key.open(&BASE64_STANDARD.decode(r).unwrap()).unwrap());
        assert_eq!(back.collect::<Vec<_>>(), all);
        assert!(super::rows(&key, &[]).unwrap().is_empty());
        assert!(super::rows(&key, &[change(0, MOST)]).is_err());
    }
}
