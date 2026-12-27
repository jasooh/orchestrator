//! Asks LEARN once for each kind of thing the app reads, and says only what
//! kind of answer came: a status, how many, and the names of the fields. Never
//! what is in them. For development builds.

use std::collections::BTreeSet;

use serde::Serialize;
use serde_json::Value;

use crate::{
    learn::{Course, Learn},
    session::{join, JSON},
};

#[derive(Debug, Serialize, PartialEq)]
pub struct Probed {
    part: &'static str,
    /// 0 without an answer.
    status: u16,
    count: Option<usize>,
    fields: Vec<String>,
}

pub async fn probe(learn: &Learn, course: &Course) -> Vec<Probed> {
    let of = |path: &str| format!("/d2l/api/le/{}/{}/{path}", learn.versions.le, course.org_unit_id);
    let mut all = vec![];
    let (news, _) = ask(learn, "Announcements", &of("news/")).await;
    let (contents, toc) = ask(learn, "Contents", &of("content/toc")).await;
    let (folders, list) = ask(learn, "Folders", &of("dropbox/folders/")).await;
    let (grades, _) = ask(learn, "Grades", &of("grades/values/myGradeValues/")).await;
    all.extend([news, contents]);
    if let Some(topic) = first_pdf(&toc) {
        all.push(file(learn, &of(&format!("content/topics/{topic}/file"))).await);
    }
    all.push(folders);
    if let Some(folder) = list.get(0).and_then(|f| f["Id"].as_u64()) {
        let path = of(&format!("dropbox/folders/{folder}/submissions/mysubmissions/"));
        all.push(ask(learn, "Submissions", &path).await.0);
    }
    all.push(grades);
    all
}

async fn ask(learn: &Learn, part: &'static str, path: &str) -> (Probed, Value) {
    let reply = match join(&learn.base, path) {
        Ok(url) => learn.access.get(&url, JSON).await.ok(),
        Err(_) => None,
    };
    let body: Value = reply
        .as_ref()
        .and_then(|r| serde_json::from_str(&r.body).ok())
        .unwrap_or_default();
    let mut fields = BTreeSet::new();
    names(&body, &mut fields);
    let probed = Probed {
        part,
        status: reply.map_or(0, |r| r.status.as_u16()),
        count: body.as_array().or(body["Objects"].as_array()).map(Vec::len),
        fields: fields.into_iter().collect(),
    };
    (probed, body)
}

async fn file(learn: &Learn, path: &str) -> Probed {
    // The first bytes would do, but the app reads whole files.
    let got = match join(&learn.base, path) {
        Ok(url) => learn.access.get_bytes(&url, 20_000_000).await,
        Err(p) => Err(p),
    };
    let pdf = matches!(&got, Ok(Some(bytes)) if bytes.starts_with(b"%PDF"));
    Probed {
        part: "File",
        status: if got.is_ok() { 200 } else { 0 },
        count: None,
        fields: match got {
            Ok(_) if pdf => vec!["PDF".into()],
            Ok(None) => vec!["TooBig".into()],
            Ok(_) => vec!["NotPdf".into()],
            Err(p) => vec![format!("{p:?}")],
        },
    }
}

/// Names of fields look like "DueDate". Anything else could be something a
/// person wrote, and is left out.
fn names(value: &Value, found: &mut BTreeSet<String>) {
    let plain = |k: &str| {
        k.len() < 40 && k.starts_with(|c: char| c.is_ascii_uppercase()) && k.chars().all(|c| c.is_ascii_alphanumeric())
    };
    match value {
        Value::Array(all) => all.iter().for_each(|v| names(v, found)),
        Value::Object(all) => {
            for (key, v) in all {
                if plain(key) {
                    found.insert(key.clone());
                }
                names(v, found);
            }
        }
        _ => {}
    }
}

fn first_pdf(contents: &Value) -> Option<u64> {
    let here = contents["Topics"].as_array().into_iter().flatten().find(|t| {
        let url = t["Url"].as_str().unwrap_or_default().to_lowercase();
        url.split('?').next().is_some_and(|u| u.ends_with(".pdf"))
    });
    here.and_then(|t| t["TopicId"].as_u64())
        .or_else(|| contents["Modules"].as_array()?.iter().find_map(first_pdf))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        learn::{testing::learn_at, tests::cs136},
        test_server::{response, TestServer},
    };

    #[tokio::test]
    async fn only_the_kind_of_answer_is_told() {
        let server = TestServer::start(|path| {
            let body = if path.contains("/news/") {
                r#"[{"Id":7,"Title":"PRIVATE-TITLE","Body":{"Text":"PRIVATE-TEXT"},"PRIVATE key":1,"Private":{"SomeName":2}}]"#
            } else if path.contains("/toc") {
                r#"{"Modules":[{"Modules":[{"Topics":[{"TopicId":3,"Title":"PRIVATE-FILE","Url":"/a/PRIVATE.pdf"}]}],"Topics":[]}]}"#
            } else if path.contains("/file") {
                return response("200 OK", "Content-Type: application/pdf\r\n", "%PDF-1.7 PRIVATE");
            } else if path.contains("mysubmissions") {
                r#"[{"Submissions":[]}]"#
            } else if path.contains("/dropbox/folders/") {
                r#"[{"Id":5,"Name":"PRIVATE-NAME"}]"#
            } else {
                return response("403 Forbidden", "", "PRIVATE-REASON");
            };
            response("200 OK", "Content-Type: application/json\r\n", body)
        });
        let found = probe(&learn_at(&server), &cs136()).await;
        let say = |p: &Probed| format!("{} {} {:?} {}", p.part, p.status, p.count, p.fields.join(" "));
        assert_eq!(
            found.iter().map(say).collect::<Vec<_>>(),
            [
                "Announcements 200 Some(1) Body Id Private SomeName Text Title",
                "Contents 200 None Modules Title TopicId Topics Url",
                "File 200 None PDF",
                "Folders 200 Some(1) Id Name",
                "Submissions 200 Some(1) Submissions",
                "Grades 403 None ",
            ]
        );
        assert!(!serde_json::to_string(&found).unwrap().contains("PRIVATE"));
    }
}
