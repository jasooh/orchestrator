//! The text of a PDF. Read by a short-lived copy of the app, so that a broken
//! file can crash or hang that and not the app.

use std::{process::Stdio, time::Duration};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;

/// Why there is no text. A scan has pictures of words and none to read.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Unreadable;

/// Fewer letters than this is a scan.
const LEAST: usize = 20;
/// Written before the text. The reader may print things of its own.
const MARK: &str = "planner-pdf:";
/// Starts the app as the reader.
pub const READER: &str = "--read-pdf";

pub async fn text(bytes: Vec<u8>) -> Result<String, Unreadable> {
    text_within(bytes, Duration::from_secs(20)).await
}

async fn text_within(bytes: Vec<u8>, limit: Duration) -> Result<String, Unreadable> {
    let work = async {
        let mut reader = Command::new(std::env::current_exe().ok()?)
            .args(arguments())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            // Also when it is given up.
            .kill_on_drop(true)
            .spawn()
            .ok()?;
        let (mut input, mut output) = (reader.stdin.take()?, reader.stdout.take()?);
        // It may stop before it has taken everything.
        let _ = input.write_all(&bytes).await;
        drop(input);
        let mut said = vec![];
        output.read_to_end(&mut said).await.ok()?;
        let said = String::from_utf8_lossy(&said).into_owned();
        let text = said.lines().rev().find_map(|l| l.strip_prefix(MARK))?;
        serde_json::from_str::<String>(text).ok()
    };
    let text = tokio::time::timeout(limit, work)
        .await
        .ok()
        .flatten()
        .ok_or(Unreadable)?;
    if text.chars().filter(|c| c.is_alphabetic()).count() < LEAST {
        return Err(Unreadable);
    }
    Ok(text)
}

/// Tests are a program of their own, which has to be told what to run.
fn arguments() -> &'static [&'static str] {
    if cfg!(test) {
        &["pdf::tests::reader", "--exact", "--ignored", "--nocapture"]
    } else {
        &[READER]
    }
}

/// Reads a PDF from the input and writes its text. Runs in the copy.
pub fn read_input() {
    use std::io::Read;
    let mut bytes = vec![];
    if std::io::stdin().read_to_end(&mut bytes).is_ok() {
        if let Ok(text) = pdf_extract::extract_text_from_mem(&bytes) {
            println!("\n{MARK}{}", serde_json::Value::from(text));
        }
    }
}

#[cfg(test)]
pub(crate) mod testing {
    /// A small PDF with one line of text for each given one.
    pub fn pdf(lines: &[&str]) -> Vec<u8> {
        let shown: String = lines.iter().map(|l| format!("({l}) Tj 0 -20 Td ")).collect();
        let content = format!("BT /F1 12 Tf 72 720 Td {shown}ET");
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".into(),
            format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        ];
        let (mut file, mut places) = ("%PDF-1.4\n".to_owned(), vec![]);
        for (n, object) in objects.iter().enumerate() {
            places.push(file.len());
            file += &format!("{} 0 obj\n{object}\nendobj\n", n + 1);
        }
        let start = file.len();
        file += &format!("xref\n0 {}\n0000000000 65535 f \n", places.len() + 1);
        for place in &places {
            file += &format!("{place:010} 00000 n \n");
        }
        file += &format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n",
            places.len() + 1
        );
        file.into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::testing::pdf;
    use super::*;

    /// What `text` starts in a test.
    #[test]
    #[ignore = "started by the other tests"]
    fn reader() {
        read_input();
    }

    #[tokio::test]
    async fn text_comes_out_line_by_line() {
        let text = text(pdf(&["Assignment 4 is due February 9", "Hand it in on paper"]))
            .await
            .unwrap();
        assert!(
            text.lines().any(|l| l.trim() == "Assignment 4 is due February 9"),
            "{text:?}"
        );
    }

    #[tokio::test]
    async fn broken_pdf_is_unreadable() {
        assert_eq!(text(b"%PDF-1.4 and then nonsense".to_vec()).await, Err(Unreadable));
        assert_eq!(text((0..=255).cycle().take(9000).collect()).await, Err(Unreadable));
    }

    #[tokio::test]
    async fn scanned_pdf_is_unreadable() {
        assert_eq!(text(pdf(&["Page 1"])).await, Err(Unreadable));
    }

    #[tokio::test]
    async fn slow_pdf_is_given_up() {
        let bytes = pdf(&["Assignment 4 is due February 9"]);
        assert_eq!(text_within(bytes, Duration::ZERO).await, Err(Unreadable));
    }
}
