//! Two ways to send a GET with the student's session.
//!
//! `Direct` borrows the cookies. `Window` asks the signed-in page to make the
//! request itself, for when the site only answers its own pages.

use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

use base64::{prelude::BASE64_STANDARD, Engine};
use reqwest::{Client, StatusCode};
use serde::Deserialize;
use tauri::{Url, WebviewWindow};
use tokio::sync::mpsc;

use crate::session::{log, Problem};

pub enum Access {
    Direct(Client),
    Window(Box<WebviewWindow>),
}

pub struct Reply {
    pub status: StatusCode,
    /// Where it ended up after any redirects.
    pub url: Url,
    pub retry_after: Option<u64>,
    pub body: String,
}

/// Kept in step with the direct client.
const TIMEOUT: Duration = Duration::from_secs(30);

impl Access {
    pub async fn get(&self, url: &Url, accept: &str) -> Result<Reply, Problem> {
        let (way, reply) = match self {
            Access::Direct(client) => ("direct", direct(client, url, accept).await),
            Access::Window(window) => ("window", in_window(window, url, accept).await),
        };
        log(|| {
            let asked = format!("{way}: {}{}", url.host_str().unwrap_or_default(), url.path());
            match &reply {
                Ok(r) => format!(
                    "{asked} -> {}, {} bytes, at {}{}",
                    r.status.as_u16(),
                    r.body.len(),
                    r.url.host_str().unwrap_or_default(),
                    r.url.path()
                ),
                Err(p) => format!("{asked} -> {p:?}"),
            }
        });
        reply
    }
}

impl Access {
    /// Downloads a file, but stops as soon as it is bigger than `most`. `None`
    /// means that it is.
    pub async fn get_bytes(&self, url: &Url, most: usize) -> Result<Option<Vec<u8>>, Problem> {
        let (status, bytes) = match self {
            Access::Direct(client) => direct_bytes(client, url, most).await?,
            Access::Window(window) => {
                let reply = ask_window(window, url, "*/*", Some(most)).await?;
                let bytes = match reply.body.as_str() {
                    TOO_BIG => None,
                    text => Some(BASE64_STANDARD.decode(text).map_err(|_| Problem::Unreadable)?),
                };
                (reply.status, bytes)
            }
        };
        log(|| {
            format!(
                "file: {}{} -> {}",
                url.host_str().unwrap_or_default(),
                url.path(),
                status.as_u16()
            )
        });
        match status {
            s if s.is_success() => Ok(bytes),
            StatusCode::UNAUTHORIZED => Err(Problem::SignedOut),
            s if s.is_server_error() || s == StatusCode::TOO_MANY_REQUESTS => Err(Problem::Down),
            _ => Err(Problem::Refused),
        }
    }
}

/// Stands for a file that was not downloaded. Not something base64 can be.
const TOO_BIG: &str = "-";

async fn direct_bytes(client: &Client, url: &Url, most: usize) -> Result<(StatusCode, Option<Vec<u8>>), Problem> {
    let failed = |e: reqwest::Error| {
        if e.is_timeout() {
            Problem::Down
        } else {
            Problem::Offline
        }
    };
    let mut reply = client.get(url.clone()).send().await.map_err(failed)?;
    let status = reply.status();
    if reply.content_length().is_some_and(|n| n > most as u64) {
        return Ok((status, None));
    }
    let mut bytes = vec![];
    while let Some(part) = reply.chunk().await.map_err(failed)? {
        if bytes.len() + part.len() > most {
            return Ok((status, None));
        }
        bytes.extend_from_slice(&part);
    }
    Ok((status, Some(bytes)))
}

async fn direct(client: &Client, url: &Url, accept: &str) -> Result<Reply, Problem> {
    let failed = |e: reqwest::Error| {
        if e.is_timeout() {
            Problem::Down
        } else {
            Problem::Offline
        }
    };
    let reply = client
        .get(url.clone())
        .header("Accept", accept)
        .send()
        .await
        .map_err(failed)?;
    let retry = reply.headers().get("Retry-After");
    Ok(Reply {
        status: reply.status(),
        url: reply.url().clone(),
        retry_after: retry.and_then(|v| v.to_str().ok()?.parse().ok()),
        body: reply.text().await.map_err(failed)?,
    })
}

async fn in_window(window: &WebviewWindow, url: &Url, accept: &str) -> Result<Reply, Problem> {
    ask_window(window, url, accept, None).await
}

/// With `most`, the body is a file of at most that many bytes, in base64.
async fn ask_window(window: &WebviewWindow, url: &Url, accept: &str, most: Option<usize>) -> Result<Reply, Problem> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);

    // Never run anything in a page of another site, such as Waterloo's login.
    let here = window.url().map_err(|_| Problem::SignedOut)?;
    if here.origin() != url.origin() {
        return Err(Problem::SignedOut);
    }
    window
        .eval(start_script(id, url, accept, most))
        .map_err(|_| Problem::SignedOut)?;

    // A script's result can't be waited for, so ask until it is there.
    let started = Instant::now();
    while started.elapsed() < TIMEOUT {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let (send, mut receive) = mpsc::unbounded_channel();
        window
            .eval_with_callback(take_script(id), move |text| {
                let _ = send.send(text);
            })
            .map_err(|_| Problem::SignedOut)?;
        let answer = tokio::time::timeout(Duration::from_secs(5), receive.recv()).await;
        if let Some(done) = read_answer(answer.ok().flatten().as_deref().unwrap_or(""), url) {
            return done;
        }
    }
    Err(Problem::Down)
}

/// Starts one request and leaves its answer on the page.
fn start_script(id: u64, url: &Url, accept: &str, most: Option<usize>) -> String {
    let body = match most {
        None => "await r.text()".to_owned(),
        Some(most) => format!(
            r#"await (async () => {{
                const parts = []; let size = 0;
                const reader = r.body.getReader();
                for (;;) {{
                    const {{ done, value }} = await reader.read();
                    if (done) break;
                    size += value.length;
                    if (size > {most}) {{ reader.cancel(); return "{TOO_BIG}"; }}
                    parts.push(value);
                }}
                const file = new FileReader();
                const read = new Promise((ok) => (file.onload = ok));
                file.readAsDataURL(new Blob(parts));
                await read;
                return file.result.split(",")[1] ?? "";
            }})()"#
        ),
    };
    let text = |s: &str| serde_json::Value::from(s).to_string();
    let origin = text(&url.origin().ascii_serialization());
    let (url, accept) = (text(url.as_str()), text(accept));
    // A redirect is hidden from the page, so it is followed in a second try.
    // That fails if it leaves the site, as when a session has ended.
    format!(
        r#"if (location.origin === {origin}) {{
            const all = (window.__planner ??= {{}});
            const ask = (redirect) => fetch({url}, {{
                method: "GET", credentials: "same-origin", redirect,
                headers: {{ Accept: {accept} }},
            }});
            ask("manual").then(async (r) => {{
                if (r.type === "opaqueredirect") r = await ask("follow").catch(() => null);
                all[{id}] = r === null ? {{ redirect: true }} : {{
                    status: r.status, url: r.url,
                    retry: r.headers.get("Retry-After"), body: {body},
                }};
            }}).catch(() => {{ all[{id}] = {{ failed: true }}; }});
        }}"#
    )
}

/// Takes the answer off the page. Empty until there is one.
fn take_script(id: u64) -> String {
    format!(
        r#"(() => {{
            const all = window.__planner ?? {{}};
            const answer = all[{id}];
            delete all[{id}];
            return answer ? JSON.stringify(answer) : "";
        }})()"#
    )
}

/// `None` while the answer is not there yet.
fn read_answer(text: &str, asked: &Url) -> Option<Result<Reply, Problem>> {
    #[derive(Default, Deserialize)]
    #[serde(default)]
    struct Answer {
        failed: bool,
        redirect: bool,
        status: u16,
        url: String,
        retry: Option<String>,
        body: String,
    }
    let text: String = serde_json::from_str(text).unwrap_or_default();
    if text.is_empty() {
        return None;
    }
    let Ok(answer) = serde_json::from_str::<Answer>(&text) else {
        return Some(Err(Problem::Unreadable));
    };
    if answer.failed {
        return Some(Err(Problem::Offline));
    }
    let status = if answer.redirect { 302 } else { answer.status };
    Some(match StatusCode::from_u16(status) {
        Ok(status) => Ok(Reply {
            status,
            url: answer.url.parse().unwrap_or_else(|_| asked.clone()),
            retry_after: answer.retry.and_then(|r| r.parse().ok()),
            body: answer.body,
        }),
        Err(_) => Err(Problem::Unreadable),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked() -> Url {
        "https://learn.uwaterloo.ca/d2l/api/versions/?a=1".parse().unwrap()
    }

    /// The window sends the script's text back as a JSON string.
    fn read(text: &str) -> Option<Result<Reply, Problem>> {
        read_answer(&serde_json::to_string(text).unwrap(), &asked())
    }

    #[test]
    fn the_script_only_reads_and_only_on_the_right_site() {
        let quote: Url = "https://learn.uwaterloo.ca/a?b=\"');alert(1)//".parse().unwrap();
        let script = start_script(7, &quote, "application/json", None);
        assert!(script.contains(r#"location.origin === "https://learn.uwaterloo.ca""#));
        assert!(script.contains(r#"method: "GET""#));
        assert!(script.contains(&serde_json::to_string(quote.as_str()).unwrap()));
    }

    #[test]
    fn waits_until_there_is_an_answer() {
        assert!(read_answer("", &asked()).is_none());
        assert!(read("").is_none());
    }

    #[test]
    fn answers_are_read() {
        let r = read(r#"{"status":429,"url":"https://learn.uwaterloo.ca/x","retry":"5","body":"é"}"#)
            .unwrap()
            .unwrap();
        assert_eq!((r.status.as_u16(), r.url.path(), r.retry_after), (429, "/x", Some(5)));
        assert_eq!(r.body, "é");
    }

    #[test]
    fn redirects_and_failures_are_told_apart() {
        // The browser hides where a redirect leads. LEARN redirects to sign in.
        let redirect = read(r#"{"redirect":true}"#).unwrap().unwrap();
        assert!(redirect.status.is_redirection());
        assert_eq!(read(r#"{"failed":true}"#).unwrap().err(), Some(Problem::Offline));
        assert_eq!(read("nonsense").unwrap().err(), Some(Problem::Unreadable));
    }
}
