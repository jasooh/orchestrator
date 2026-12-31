//! The app without its window, for the tests of the frontend: they press the
//! real buttons, and everything they save goes through the real code. Only the
//! websites are made up. `npm test` starts it.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};

use serde_json::{json, Value};

use super::*;
use crate::types::{Deadline, Sitting, Source};

/// What the sites would say at the next check.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Sites {
    courses: Vec<String>,
    /// The full names of classes, by course.
    names: BTreeMap<String, String>,
    items: Vec<Item>,
    /// Lines of the outlines, by course.
    lines: BTreeMap<String, Vec<String>>,
    meetings: BTreeMap<String, Vec<Meeting>>,
    /// Courses without an outline, and without dates in theirs.
    no_outline: Vec<String>,
    no_dates: Vec<String>,
    /// The outlines of courses that have several.
    several: BTreeMap<String, Vec<outline_site::Choice>>,
    problems: Vec<Trouble>,
    /// Problems by course.
    failing: BTreeMap<String, Vec<Trouble>>,
    newer: Option<String>,
    grades: Vec<Grade>,
    posts: BTreeMap<String, Vec<Line>>,
    files: BTreeMap<String, Vec<check::PdfRead>>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Item {
    source: String,
    course: String,
    title: String,
    when: Option<own::When>,
    closes: Option<own::When>,
    says: Option<String>,
    worth: Option<String>,
    test: bool,
    room: Option<String>,
    seat: Option<String>,
    submitted: bool,
    /// Which of several outlines it is in.
    outline: Option<String>,
}

impl Item {
    fn deadline(&self) -> Deadline {
        let source: Source = serde_json::from_value(json!(self.source)).expect("a source");
        // It may still have the date of another semester.
        let term = |w: &own::When| Term::at(w.day.and_hms_opt(12, 0, 0).unwrap().and_utc());
        let at = |w: &own::When| own::At::read(w, term(w)).expect("a date");
        let when = self.when.as_ref().map(at);
        let sitting = Sitting {
            ends_at: when.and_then(|a| a.ends_at),
            room: self.room.clone(),
            seat: self.seat.clone(),
            ..Sitting::default()
        };
        let mut d = Deadline {
            source,
            source_id: format!("{} {}", self.course, self.title),
            course: self.course.clone(),
            title: self.title.clone(),
            due_at: when.map(|a| a.due_at),
            all_day: when.is_some_and(|a| a.all_day),
            closes_at: self.closes.as_ref().map(|w| at(w).due_at),
            weight: self.worth.clone(),
            date_text: self.says.clone(),
            sitting: self.test.then_some(sitting),
            submitted: self.submitted,
        };
        if matches!(source.site(), "LEARN" | "Crowdmark") {
            d.take_out_old(Term::from_code("1271").unwrap(), true);
        }
        d
    }
}

struct Bench {
    folder: PathBuf,
    sites: Sites,
    now: DateTime<Utc>,
    lock: Lock,
    syncing: crate::sync::Syncing,
    /// Whether it plays the phone.
    phone: bool,
}

/// Thursday, 2:10 pm in Waterloo.
fn start() -> DateTime<Utc> {
    "2027-02-04T19:10:00Z".parse().unwrap()
}

impl Bench {
    fn list(&self) -> CourseList {
        let listed = |code: &String| outline_site::Listed {
            codes: vec![code.clone()],
            title: self.sites.names.get(code).unwrap_or(code).clone(),
            term: Term::from_code("1271").unwrap(),
            path: None,
            label: String::new(),
        };
        let unit = |(n, code): (usize, &String)| crate::learn::Course {
            org_unit_id: n as u64 + 1,
            code: code.clone(),
            name: format!("{code} - Winter 2027"),
            term: Term::from_code("1271"),
            when: crate::learn::When::Current,
        };
        let mut courses = courses::combine(
            self.sites.courses.iter().enumerate().map(unit).collect(),
            self.sites.courses.iter().map(listed).collect(),
        );
        if let Some(newer) = self.sites.newer.as_deref().and_then(Term::from_code) {
            let next = Course {
                term: Some(newer),
                ..courses[0].clone()
            };
            courses.push(next);
        }
        CourseList {
            courses,
            outline_problem: None,
            crowdmark_problem: None,
            listed_at: self.now,
        }
    }

    fn marks(&self) -> Grades {
        // A course without marks says so.
        let mut all: Grades = self.sites.courses.iter().map(|c| (c.clone(), vec![])).collect();
        for g in &self.sites.grades {
            all.entry(g.course.clone()).or_default().push(g.clone());
        }
        all
    }

    fn check(&self, args: &Value) -> Result<Value, Failure> {
        let db = desk(&self.folder, &Key([0; 32]))?;
        let term = semester(&db)?.ok_or(Failure::NoSemester)?;
        let only = args["only"].as_str();
        let mut result = Check {
            deadlines: vec![],
            outlines: vec![],
            courses: vec![],
            hidden: json_setting(&db, &of(term, HIDDEN))?,
            read: vec![],
            list: self.list(),
            meetings: self.sites.meetings.clone(),
            grades: self.marks(),
            posts: self.sites.posts.clone(),
            files: self.sites.files.clone(),
            problems: self.sites.problems.clone(),
        };
        let reading: Vec<&String> = self
            .sites
            .courses
            .iter()
            .filter(|c| only.is_none_or(|o| o == *c) && !result.hidden.contains(c))
            .collect();
        let yours = known(&db, term, vec![])?.outlines;
        for course in &reading {
            let problems = self.sites.failing.get(*course).cloned().unwrap_or_default();
            let failed = |part: Part| problems.iter().any(|t| t.part == part);
            let several = self.sites.several.get(*course).cloned().unwrap_or_default();
            let yours = yours
                .get(*course)
                .filter(|id| several.iter().any(|o| o.id == **id))
                .cloned();
            let outline = if failed(Part::Outline) {
                OutlineState::Unknown
            } else if self.sites.no_outline.contains(course) {
                OutlineState::Missing
            } else if self.sites.no_dates.contains(course) {
                OutlineState::NoDates
            } else if !several.is_empty() && yours.is_none() {
                OutlineState::Several(several.len())
            } else {
                OutlineState::Read { found: 0, undated: 0 }
            };
            let in_it = |i: &Item| i.outline.is_none() || i.outline == yours;
            let mut found = 0;
            for item in self.sites.items.iter().filter(|i| i.course == **course) {
                let d = item.deadline();
                match d.source {
                    Source::Outline if matches!(outline, OutlineState::Read { .. }) && in_it(item) => {
                        result.outlines.push(d)
                    }
                    Source::Crowdmark if !failed(Part::Crowdmark) => result.deadlines.push(d),
                    Source::LearnDropbox if !failed(Part::Assignments) => {
                        found += 1;
                        result.deadlines.push(d)
                    }
                    Source::Odyssey | Source::LearnCalendar => result.deadlines.push(d),
                    _ => {}
                }
            }
            if problems.is_empty() {
                result.read.push(format!("1271 {course}"));
            }
            result.courses.push(CourseReport {
                course: course.to_string(),
                on_learn: courses::OnLearn::Open,
                found,
                outline,
                outlines: several,
                yours,
                mentions: self.sites.lines.get(*course).cloned().unwrap_or_default(),
                problems,
            });
        }
        let with_crowdmark = store::setting(&db, CROWDMARK)?.as_deref() == Some("yes");
        let mut events = vec![json!(check::Progress::Listed {
            courses: reading.iter().map(|c| c.as_str()).collect(),
            crowdmark: with_crowdmark,
            failed: vec![]
        })];
        events.extend(
            result
                .courses
                .iter()
                .map(|report| json!(check::Progress::Course { report })),
        );
        for part in [Part::Calendar, Part::Content, Part::Odyssey] {
            events.push(json!(check::Progress::Rest {
                part,
                ok: !self.sites.problems.iter().any(|t| t.part == part)
            }));
        }
        let user = User {
            id: "1".into(),
            name: "Made Up".into(),
        };
        let checked = keep(&db, term, &user, result, self.now, only.is_none())?;
        Ok(json!({ "events": events, "checked": checked }))
    }

    fn run(&mut self, name: &str, args: &Value) -> Result<Value, Failure> {
        fn read<T: DeserializeOwned>(v: &Value) -> Result<T, Failure> {
            serde_json::from_value(v.clone()).map_err(|e| Failure::Internal(e.to_string()))
        }
        let db = || desk(&self.folder, &Key([0; 32]));
        Ok(match name {
            "bench_reset" => {
                let _ = std::fs::remove_dir_all(&self.folder);
                std::fs::create_dir_all(&self.folder).map_err(anyhow::Error::from)?;
                self.sites = Sites::default();
                self.now = start();
                self.lock.shut();
                self.syncing = crate::sync::Syncing::default();
                Value::Null
            }
            "bench_damage" => {
                let file = self.folder.join(crate::DATABASE);
                let mut bytes = std::fs::read(&file).map_err(anyhow::Error::from)?;
                bytes[..64].fill(0);
                std::fs::write(file, bytes).map_err(anyhow::Error::from)?;
                Value::Null
            }
            "bench_files" => {
                let files = std::fs::read_dir(&self.folder).map_err(anyhow::Error::from)?;
                let names = files.flatten().map(|f| f.file_name().to_string_lossy().into_owned());
                json!(names.collect::<std::collections::BTreeSet<_>>())
            }
            "bench_phone" => {
                self.phone = true;
                Value::Null
            }
            "bench_sites" => {
                self.sites = read(args)?;
                Value::Null
            }
            "saved" => json!(read_saved(&db()?)?),
            "change" => json!(change_one(
                &db()?,
                &read::<String>(&args["id"])?,
                &read::<String>(&args["mark"])?,
                &read(&args["action"])?
            )?),
            "change_together" => json!(change_all(
                &db()?,
                &read::<String>(&args["id"])?,
                &read::<String>(&args["mark"])?,
                &read::<Vec<_>>(&args["actions"])?
            )?),
            "add" => json!(add_one(&db()?, &read(&args["new"])?)?),
            "undo" => json!(undo_one(&db()?, read(&args["what"])?)?),
            "choose_section" => {
                let db = db()?;
                set_section(
                    &db,
                    &read::<String>(&args["course"])?,
                    &read::<String>(&args["kind"])?,
                    read(&args["section"])?,
                )?;
                json!(read_saved(&db)?)
            }
            "choose_outline" => {
                let db = db()?;
                set_outline(&db, &read::<String>(&args["course"])?, read(&args["outline"])?)?;
                json!(read_saved(&db)?)
            }
            "include_crowdmark" => json!(store::set_setting(
                &db()?,
                CROWDMARK,
                if read(&args["include"])? { "yes" } else { "no" }
            )?),
            "known_semesters" | "semesters" => {
                let db = db()?;
                if name == "semesters" {
                    claim(
                        &db,
                        &User {
                            id: "1".into(),
                            name: "Made Up".into(),
                        },
                        false,
                    )?;
                    save_list(&db, &self.list())?;
                }
                let list: Option<CourseList> = json_setting(&db, COURSES)?;
                let choices = json_setting(&db, CHOICES)?;
                json!(list.map(|l| courses::semesters(&l, &choices, "2027-02-01T12:00:00Z".parse().unwrap())))
            }
            "choose_semester" => {
                let db = db()?;
                let term = Term::from_code(args["term"].as_str().unwrap_or_default()).ok_or(Failure::NoSemester)?;
                let mut courses: Choices = read(&args["courses"])?;
                courses.insert(courses::none(term), args["none"] == true);
                choose(&db, term, courses)?;
                json!(read_saved(&db)?)
            }
            "skip_setup" => {
                let db = db()?;
                skip(&db, args["term"].as_str().and_then(Term::from_code), self.now)?;
                json!(read_saved(&db)?)
            }
            "leave_out_site" => {
                let db = db()?;
                leave_out(&db, &read::<String>(&args["site"])?, read(&args["out"])?)?;
                json!(read_saved(&db)?)
            }
            "bench_now" => {
                self.now = read(args)?;
                Value::Null
            }
            "days" => {
                let (from, to) = (read(&args["from"])?, read(&args["to"])?);
                json!(days_between(&db()?, from, to, day_of(self.now))?)
            }
            "set_event" => {
                let (id, day) = (read(&args["id"])?, read(&args["day"])?);
                json!(write_event(&db()?, id, day, &read::<String>(&args["text"])?, self.now)?)
            }
            "move_event" => {
                let (day, to) = (read(&args["day"])?, read(&args["to"])?);
                json!(moved(&db()?, read(&args["id"])?, day, to, self.now)?)
            }
            "undo_event" => json!(put_back(&db()?, &read(&args["before"])?, self.now)?),
            "skip_event" => {
                let db = db()?;
                events::skip(
                    &db,
                    read(&args["id"])?,
                    read(&args["day"])?,
                    read(&args["skip"])?,
                    self.now,
                )?;
                json!(read_saved(&db)?)
            }
            "dates" => json!(dates_from(&db()?, read(&args["today"])?)?),
            "write_line" => {
                let db = db()?;
                lines::write(
                    &db,
                    read(&args["kind"])?,
                    read(&args["id"])?,
                    &read::<String>(&args["text"])?,
                    read(&args["today"])?,
                    Utc::now(),
                )?;
                json!(read_saved(&db)?)
            }
            "remind" => {
                let db = db()?;
                lines::remind(&db, read(&args["id"])?, read(&args["on"])?, self.now)?;
                json!(read_saved(&db)?)
            }
            "note" => json!(lines::note(&db()?)?),
            "set_note" => json!(lines::set_note(&db()?, &read::<String>(&args["text"])?, self.now)?),
            "money_lock" => json!(self.lock.state(&db()?, self.now)?),
            "set_pin" => json!(self.lock.set(
                &db()?,
                read::<Option<String>>(&args["old"])?.as_deref(),
                &read::<String>(&args["new"])?,
                self.now
            )?),
            "unlock_money" => json!(self.lock.open(&db()?, &read::<String>(&args["pin"])?, self.now)?),
            // Whether the phone sees the finger is up to the test.
            "finger" => json!(crate::lock::finger(&db()?)?),
            "unlock_with_finger" => json!(self.lock.open_with_finger(&db()?, self.now)?),
            "shut_money" => json!(self.lock.shut()),
            "stay_open" => json!(self.lock.pass(self.now)?),
            "quick" => json!(money::quick(&db()?, read(&args["today"])?)?),
            "quick_spend" => {
                let category = read::<String>(&args["category"])?;
                json!(planner_core::money::quick_spend(
                    &db()?,
                    &read::<Option<String>>(&args["name"])?.unwrap_or_default(),
                    read(&args["cents"])?,
                    &category,
                    read(&args["today"])?,
                    self.now
                )?)
            }
            "set_buttons" => json!(planner_core::money::set_buttons(
                &db()?,
                &read::<Vec<planner_core::money::Button>>(&args["buttons"])?
            )?),
            "unspend" => json!(planner_core::money::unspend(&db()?, read(&args["id"])?, self.now)?),
            "none_on" => json!(planner_core::money::none_on(
                &db()?,
                read(&args["day"])?,
                read(&args["on"])?
            )?),
            "forget_money" => json!(money::forget(&db()?, &self.lock)?),
            "money_view" | "money_act" | "money_undo" | "money_sooner" | "read_statement" | "preview_statement"
            | "save_statement" => {
                let db = db()?;
                let desk = money::desk(&db, &self.lock, self.now)?;
                let today = || read(&args["today"]);
                let file = || read::<String>(&args["file"]);
                match name {
                    "money_view" => json!(desk.view(today()?)?),
                    "money_act" => json!(desk.act(read(&args["act"])?, today()?)?),
                    "money_undo" => json!(desk.undo(read(&args["step"])?, today()?)?),
                    "money_sooner" => json!(desk.sooner(read(&args["cents"])?, today()?)?),
                    "read_statement" => json!(desk.read(&file()?)?),
                    _ => {
                        let (n, account) = (read(&args["n"])?, read(&args["account"])?);
                        let (file, decided) = (file()?, read(&args["decided"])?);
                        match name {
                            "preview_statement" => json!(desk.preview(&file, n, account, &decided, today()?)?),
                            _ => json!(desk.save(&file, n, account, &decided, today()?)?),
                        }
                    }
                }
            }
            "target" => {
                let db = db()?;
                set_target(&db, &read::<String>(&args["course"])?, read(&args["percent"])?)?;
                json!(read_saved(&db)?)
            }
            "options" => json!(Options {
                alerts: json_setting(&db()?, notify::PREFS)?,
                open_at_login: false,
                refused: false,
            }),
            "set_alerts" => json!(set_json(&db()?, notify::PREFS, &read::<Prefs>(&args["alerts"])?)?),
            "note_versions" => json!(lines::note_versions(&db()?)?),
            "sync_state" | "sync_start" | "sync_invite" | "sync_join" | "sync_recover" | "sync_now"
            | "sync_devices" | "sync_remove" | "sync_leave" => {
                let text = |key: &str| read::<String>(&args[key]);
                if ["sync_start", "sync_invite", "sync_remove"].contains(&name) {
                    sync::allowed(&db()?, &self.lock, self.now)?;
                }
                let s = sync::Sync {
                    syncing: &self.syncing,
                    open: db,
                    now: || self.now,
                    name: if self.phone { "Phone" } else { "Laptop" },
                };
                tauri::async_runtime::block_on(async {
                    Ok::<_, Failure>(match name {
                        "sync_state" => json!(s.state()?),
                        "sync_start" => json!(s.start(&text("url")?).await?),
                        "sync_invite" => json!(s.invite().await?),
                        "sync_join" => json!(s.join(&text("text")?).await?),
                        "sync_recover" => json!(s.recover(&text("url")?, &text("code")?).await?),
                        "sync_now" => json!(s.go().await?),
                        "sync_devices" => json!(s.devices().await?),
                        "sync_remove" => json!(s.remove_others().await?),
                        _ => json!(s.leave(read(&args["all"])?).await?),
                    })
                })?
            }
            "restore" => {
                let (url, code) = (read::<String>(&args["url"])?, read::<String>(&args["code"])?);
                let (key, now, with) = (Key([0; 32]), || self.now, (url.as_str(), code.as_str()));
                let done = rescue::restore(&self.folder, &key, &self.syncing, now, "Laptop", with);
                json!(tauri::async_runtime::block_on(done)?)
            }
            "start_over" => json!(rescue::start_over(&self.folder, &Key([0; 32]), self.now)?),
            "forget_everything" => json!(store::clear(&db()?)?),
            "check" => self.check(args)?,
            _ => return Err(Failure::Internal(format!("the bench has no {name}"))),
        })
    }
}

fn answer(bench: &mut Bench, stream: &mut TcpStream) -> std::io::Result<()> {
    let mut reader = BufReader::new(&*stream);
    let (mut line, mut length) = (String::new(), 0);
    while reader.read_line(&mut line)? > 2 {
        if let Some(n) = line.to_lowercase().strip_prefix("content-length:") {
            length = n.trim().parse().unwrap_or(0);
        }
        line.clear();
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    let asked: Value = serde_json::from_slice(&body).unwrap_or_default();
    let reply = match bench.run(asked["name"].as_str().unwrap_or_default(), &asked["args"]) {
        Ok(ok) => json!({ "ok": ok }),
        Err(e) => json!({ "error": e }),
    };
    stream.write_all(
        crate::test_server::response("200 OK", "Content-Type: application/json\r\n", &reply.to_string()).as_bytes(),
    )
}

/// Says where it listens, and answers until its input closes.
#[test]
#[ignore = "started by npm test"]
fn bench() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let folder = std::env::temp_dir().join(format!("planner bench {}", std::process::id()));
    println!("\nbench on {}", listener.local_addr().unwrap().port());
    let gone = folder.clone();
    std::thread::spawn(move || {
        let _ = std::io::stdin().read_to_end(&mut vec![]);
        let _ = std::fs::remove_dir_all(gone);
        std::process::exit(0);
    });
    let mut bench = Bench {
        folder,
        sites: Sites::default(),
        now: start(),
        lock: Lock::default(),
        syncing: crate::sync::Syncing::default(),
        phone: false,
    };
    for stream in listener.incoming() {
        let _ = answer(&mut bench, &mut stream.unwrap());
    }
}

/// Random semesters: sites move, drop and disagree about dates, checks fail,
/// and you extend, answer, delete and undo in between. Whatever the order,
/// what you decided stays, and no date a site gives goes by without a word.
mod random {
    use super::*;
    use std::collections::HashMap;

    /// The same numbers every time, so that a failure can be repeated.
    struct Dice(u64);
    impl Dice {
        fn roll(&mut self, sides: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % sides as u64) as usize
        }
        fn one_in(&mut self, n: usize) -> bool {
            self.roll(n) == 0
        }
        fn when(&mut self) -> Value {
            let day = format!("2027-02-{:02}", 10 + self.roll(8));
            match self.roll(4) {
                0 => json!({ "day": day }),
                1 => json!({ "day": day, "time": "17:00" }),
                _ => json!({ "day": day, "time": "23:59" }),
            }
        }
    }

    const TITLES: [&str; 3] = ["Essay", "Lab report", "Reading log"];
    const SITES: [&str; 2] = ["LearnDropbox", "Outline"];
    type Dates = HashMap<(usize, usize), Option<Value>>;

    fn sites(dates: &Dates, fails: Option<&str>) -> Value {
        let items: Vec<Value> = dates.iter().map(|((t, s), when)| json!({ "source": SITES[*s], "course": "CS 136", "title": TITLES[*t], "when": when, "says": when.is_none().then_some("Week 6") })).collect();
        let failing = fails.map_or(
            json!({}),
            |part| json!({ "CS 136": [{ "part": part, "problem": "Down" }] }),
        );
        json!({ "courses": ["CS 136"], "items": items, "failing": failing })
    }
    fn same(a: &Value, b: &Value) -> bool {
        a["day"] == b["day"] && (a["time"] == b["time"] || a["time"].is_null() || b["time"].is_null())
    }
    fn of<'a>(entries: &'a [Value], title: &str) -> Vec<&'a Value> {
        entries.iter().filter(|e| e["title"] == title).collect()
    }

    fn brief(entries: &[&Value]) -> String {
        let facts = [
            "id", "when", "two", "open", "picked", "was", "ext", "ask", "clash", "gone", "done",
        ];
        entries
            .iter()
            .map(|e| facts.map(|f| format!("{f} {}", e[f])).join(", "))
            .collect::<Vec<_>>()
            .join("\n    ")
    }

    fn semester(seed: u64) {
        let folder = std::env::temp_dir().join(format!("planner random {} {seed}", std::process::id()));
        let mut bench = Bench {
            folder: folder.clone(),
            sites: Sites::default(),
            now: start(),
            lock: Lock::default(),
            syncing: crate::sync::Syncing::default(),
            phone: false,
        };
        bench.run("bench_reset", &json!({})).ok().unwrap();
        let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let mut dates = Dates::new();
        for t in 0..3 {
            dates.insert((t, dice.roll(2)), Some(dice.when()));
        }
        let mut log: Vec<String> = vec![];
        let run = |bench: &mut Bench, name: &str, args: Value| bench.run(name, &args).map_err(|e| json!(e));
        let start = |bench: &mut Bench, dates: &Dates| {
            run(bench, "bench_sites", sites(dates, None)).unwrap();
            run(bench, "semesters", json!({ "replace": false })).unwrap();
            run(bench, "choose_semester", json!({ "term": "1271", "courses": {} })).unwrap();
            run(bench, "check", json!({ "missing": false, "only": null })).unwrap();
        };
        start(&mut bench, &dates);
        let entries = |bench: &mut Bench| {
            bench.run("saved", &json!({})).ok().unwrap()["entries"]
                .as_array()
                .unwrap()
                .clone()
        };
        // What you decided, and what the sites had said by then.
        let mut yours: HashMap<&str, Value> = HashMap::new();
        let mut seen: HashMap<&str, Vec<(usize, Value)>> = HashMap::new();
        let said = |dates: &Dates, t: usize| {
            dates
                .iter()
                .filter(|((x, _), w)| *x == t && w.is_some())
                .map(|((_, s), w)| (*s, w.clone().unwrap()))
                .collect::<Vec<_>>()
        };
        // What each site said last. It counts until the site says something else,
        // so that something taken down for a moment is not lost.
        let mut got = dates.clone();

        for _ in 0..25 {
            let before = entries(&mut bench);
            if dice.one_in(3) {
                for _ in 0..=dice.roll(2) {
                    let at = (dice.roll(3), dice.roll(2));
                    match dice.roll(6) {
                        0 => {
                            dates.remove(&at);
                        }
                        1 => {
                            dates.insert(at, None);
                        }
                        _ => {
                            let w = dice.when();
                            dates.insert(at, Some(w));
                        }
                    }
                }
                let fails = [None, None, None, Some("Assignments"), Some("Outline")][dice.roll(5)];
                log.push(format!("check {dates:?} without {fails:?}"));
                run(&mut bench, "bench_sites", sites(&dates, fails)).unwrap();
                let checked = run(&mut bench, "check", json!({ "missing": false, "only": null })).unwrap();
                let told = |e: &Value| {
                    checked["checked"]["news"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|n| n["id"] == e["id"])
                };
                let failed = fails.map(|f| usize::from(f == "Outline"));
                let fresh: Dates = dates
                    .iter()
                    .filter(|((_, s), _)| Some(*s) != failed)
                    .map(|(k, v)| (*k, v.clone()))
                    .collect();
                got.extend(fresh.clone());
                let after = entries(&mut bench);
                for (t, title) in TITLES.iter().enumerate() {
                    let now = of(&after, title);
                    let say = |what: &str| {
                        format!(
                            "seed {seed}, {title}: {what}\n{}\nhad {}\nhas {}",
                            log.join("\n"),
                            brief(&of(&before, title)),
                            brief(&now)
                        )
                    };
                    // Nothing disappears without a word.
                    let was = of(&before, title);
                    assert!(was.is_empty() || !now.is_empty(), "{}", say("it is gone"));
                    let left = |e: &&Value| e["unlisted"] == true && e["done"] == false;
                    if was.iter().any(|e| e["unlisted"] == false) && now.iter().all(left) {
                        let updates = checked["checked"]["saved"]["updates"].as_array().unwrap();
                        let gone = |u: &Value| u["title"] == *title && u["detail"] == "Not listed";
                        assert!(
                            updates.iter().any(gone),
                            "{}",
                            say("its site dropped it, and nothing says so")
                        );
                    }
                    // Whatever is another date than before is told.
                    for e in &now {
                        let was = of(&before, title);
                        let news = !e["when"].is_null() && !was.iter().any(|b| b["when"] == e["when"]);
                        let asks =
                            !e["clash"].as_array().unwrap().is_empty() && !was.iter().any(|b| b["clash"] == e["clash"]);
                        assert!(
                            told(e) || !(news || asks),
                            "{}",
                            say("it changed, and the check doesn't say so")
                        );
                    }
                    // A check never says that something is or isn't done.
                    for e in &now {
                        let was = of(&before, title).into_iter().find(|b| b["id"] == e["id"]);
                        assert!(
                            was.is_none_or(|b| b["done"] == e["done"]),
                            "{}",
                            say("a check changed what is done")
                        );
                    }
                    if let Some(w) = yours.get(title) {
                        assert!(now.iter().any(|e| same(&e["when"], w)), "{}", say("your date is gone"));
                    }
                    for (s, w) in said(&fresh, t) {
                        // Another site saying what you had already seen is no news.
                        let known = seen.get(title).is_some_and(|all| {
                            let spoke = all.iter().any(|(x, _)| *x == s);
                            all.iter().any(|(x, y)| (*x == s || !spoke) && same(y, &w))
                        });
                        let shown = now.iter().any(|e| {
                            let among = |list: &Value| list.as_array().unwrap().iter().any(|x| same(&x["when"], &w));
                            same(&e["when"], &w) || among(&e["clash"]) || (among(&e["two"]) && e["open"] == true)
                        });
                        assert!(
                            known || shown,
                            "{}",
                            say(&format!("{} says {w}, and nothing tells you", SITES[s]))
                        );
                    }
                }
                continue;
            }

            // Every site may have taken everything down.
            if before.is_empty() {
                continue;
            }
            let e = before[dice.roll(before.len())].clone();
            let title = *TITLES.iter().find(|t| e["title"] == **t).expect("a known title");
            let t = TITLES.iter().position(|x| *x == title).unwrap();
            let day = format!("2027-02-{:02}", 10 + dice.roll(12));
            let action = match dice.roll(13) {
                0 | 1 => json!({ "extend": day }),
                2 | 3 => json!({ "ask": day }),
                4 => json!("approve"),
                5 => json!("refuse"),
                6 => json!("end_extension"),
                7 => json!("keep"),
                8 => json!({ "date": { "when": dice.when(), "settle": dice.one_in(2) } }),
                9 => json!("unanswer"),
                10 => json!("restore"),
                11 => json!({ "done": e["done"] == false }),
                _ => {
                    let all: Vec<&Value> = [&e["clash"], &e["two"]]
                        .into_iter()
                        .flat_map(|l| l.as_array().unwrap())
                        .collect();
                    if all.is_empty() {
                        continue;
                    }
                    let w = &all[dice.roll(all.len())]["when"];
                    json!({ "use": { "day": w["day"], "time": w["time"] } })
                }
            };
            // One you saw before a check is never taken, unless it isn't about the date.
            if action["done"].is_null() {
                let old = run(
                    &mut bench,
                    "change",
                    json!({ "id": e["id"], "mark": "old", "action": action }),
                );
                assert!(old.is_err(), "seed {seed}: an old answer was taken: {action}");
            }
            let done = run(
                &mut bench,
                "change",
                json!({ "id": e["id"], "mark": e["mark"], "action": action }),
            );
            let after = entries(&mut bench);
            let done = match done {
                Err(_) => {
                    assert_eq!(before, after, "seed {seed}: refused, but something changed: {action}");
                    continue;
                }
                Ok(done) => done,
            };
            log.push(format!("{title}: {action}"));
            let changed = after
                .iter()
                .find(|x| x["id"] == done["id"])
                .cloned()
                .unwrap_or(Value::Null);
            let say = |what: &str| {
                format!(
                    "seed {seed}, {title}: {what}\n{}\nhad {}\nhas {}",
                    log.join("\n"),
                    brief(&[&e]),
                    brief(&[&changed])
                )
            };
            // Nothing else moves.
            for x in before.iter().filter(|x| x["id"] != e["id"]) {
                assert!(after.contains(x), "{}", say("something else changed"));
            }
            let kind = action.as_object().map_or_else(
                || action.as_str().unwrap().to_owned(),
                |o| o.keys().next().unwrap().clone(),
            );
            match kind.as_str() {
                "extend" => assert_eq!(
                    (&changed["when"]["day"], &changed["when"]["time"]),
                    (&json!(day), &e["when"]["time"]),
                    "{}",
                    say("not extended")
                ),
                "done" => assert_eq!(
                    (&changed["when"], &changed["done"]),
                    (&e["when"], &action["done"]),
                    "{}",
                    say("not ticked, or the date moved")
                ),
                "ask" | "refuse" | "keep" => {
                    assert_eq!(changed["when"], e["when"], "{}", say("the date moved"))
                }
                "approve" => assert_eq!(changed["when"]["day"], e["ask"]["day"], "{}", say("not approved")),
                "date" => assert!(
                    same(&changed["when"], &action["date"]["when"]),
                    "{}",
                    say("not your date")
                ),
                "use" => assert!(
                    same(&changed["when"], &action["use"]),
                    "{}",
                    say("not the one you used")
                ),
                _ => {}
            }
            // Undo gives back everything as it was.
            if dice.one_in(4) {
                run(&mut bench, "undo", json!({ "what": done["undo"] })).unwrap();
                let back = entries(&mut bench);
                for x in &before {
                    assert!(
                        back.contains(x),
                        "{}\nafter undo {back:#?}",
                        say("undo is not what it was")
                    );
                }
                assert_eq!(back.len(), before.len());
                log.push("undone".into());
                continue;
            }
            match kind.as_str() {
                "extend" | "approve" | "keep" | "date" | "use" => {
                    // The date of the only site that gives one is not yours. It
                    // moves along with the site, and the check says so.
                    if changed["was"].is_null() && changed["ext"].is_null() && changed["picked"] == false {
                        yours.remove(title);
                    } else {
                        yours.insert(title, changed["when"].clone());
                    }
                    // With a question still open, nothing was decided about it.
                    if changed["clash"].as_array().unwrap().is_empty() {
                        let shown = e["two"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|x| (usize::from(x["from"] == "Outline"), x["when"].clone()));
                        seen.insert(title, said(&got, t).into_iter().chain(shown).collect());
                    }
                }
                "end_extension" | "unanswer" | "restore" => {
                    yours.remove(title);
                    if changed["was"].is_null() && changed["ext"].is_null() && changed["picked"] == false {
                        seen.remove(title);
                    }
                }
                _ => {}
            }
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// The sentences of announcements and PDFs, each about its own work.
    const LINES: [&str; 4] = [
        "The poster is due February 11 at 5 pm.",
        "Hand in the survey by Feb 12.",
        "The poster is due February 13 at 5 pm.",
        "The reflection is due the week of February 15.",
    ];

    /// What LEARN counts as handed in, marks and sentences, with ticks, answers
    /// and dismissals in between. A sentence never becomes a date by itself, an
    /// answered one stays answered, and what you ticked stays ticked.
    fn extras(seed: u64) {
        let folder = std::env::temp_dir().join(format!("planner extras {} {seed}", std::process::id()));
        let mut bench = Bench {
            folder: folder.clone(),
            sites: Sites::default(),
            now: start(),
            lock: Lock::default(),
            syncing: crate::sync::Syncing::default(),
            phone: false,
        };
        let mut run = |name: &str, args: Value| bench.run(name, &args).map_err(|e| json!(e));
        run("bench_reset", json!({})).unwrap();
        let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let mut log: Vec<String> = vec![];
        let days: Vec<String> = TITLES
            .iter()
            .map(|_| format!("2027-02-{:02}", 16 + dice.roll(8)))
            .collect();
        let mut submitted = [false; 3];
        let mut ticked: [Option<bool>; 3] = [None; 3];
        let mut said = [false; 4];
        // What you made of each sentence: nothing, a date, or no deadline.
        let mut answers: [Option<Option<String>>; 4] = [const { None }; 4];
        let mut set_up = false;

        for _ in 0..20 {
            if !set_up || dice.one_in(3) {
                // What was handed in once stays handed in.
                submitted[dice.roll(3)] |= dice.one_in(2);
                said[dice.roll(4)] ^= true;
                let marks: Vec<Value> = TITLES
                    .iter()
                    .filter(|_| dice.one_in(2))
                    .enumerate()
                    .map(|(n, t)| json!({ "id": n.to_string(), "course": "CS 136", "title": t, "shown": "8 / 10", "percent": 80.0, "weight": 5.0, "released": null }))
                    .collect();
                let items: Vec<Value> = (0..3)
                    .map(|t| json!({ "source": "LearnDropbox", "course": "CS 136", "title": TITLES[t], "when": { "day": days[t], "time": "23:59" }, "submitted": submitted[t] }))
                    .collect();
                let posts: Vec<Value> = (0..4)
                    .filter(|l| said[*l])
                    .map(|l| json!({ "text": LINES[l], "from": "Announcement, Feb 2" }))
                    .collect();
                log.push(format!("check: submitted {submitted:?}, said {said:?}"));
                let state =
                    json!({ "courses": ["CS 136"], "items": items, "posts": { "CS 136": posts }, "grades": marks });
                run("bench_sites", state).unwrap();
                if !set_up {
                    run("semesters", json!({ "replace": false })).unwrap();
                    run("choose_semester", json!({ "term": "1271", "courses": {} })).unwrap();
                    set_up = true;
                }
                run("check", json!({ "missing": false, "only": null })).unwrap();
                let saved = run("saved", json!({})).unwrap();
                assert_eq!(
                    saved["grades"].as_array().unwrap().len(),
                    marks.len(),
                    "seed {seed}: marks"
                );
            } else {
                let saved = run("saved", json!({})).unwrap();
                let entries = saved["entries"].as_array().unwrap();
                let e = entries[dice.roll(entries.len())].clone();
                let line = LINES.iter().position(|l| e["need"]["says"] == *l);
                let (action, undone) = if let Some(l) = line {
                    if dice.one_in(2) {
                        ("delete".into(), (l, None))
                    } else {
                        let day = format!("2027-02-{:02}", 24 + dice.roll(4));
                        let title = format!("Line {l}");
                        (
                            json!({ "date": { "when": { "day": day }, "title": title } }),
                            (l, Some(day)),
                        )
                    }
                } else if let Some(t) = TITLES.iter().position(|t| e["title"] == *t) {
                    let yes = e["done"] == false;
                    let was = ticked[t];
                    ticked[t] = (yes != submitted[t]).then_some(yes);
                    let args = json!({ "id": e["id"], "mark": e["mark"], "action": { "done": yes } });
                    let done = run("change", args).unwrap();
                    log.push(format!("{} done: {yes}", TITLES[t]));
                    if dice.one_in(3) {
                        run("undo", json!({ "what": done["undo"] })).unwrap();
                        ticked[t] = was;
                        log.push("undone".into());
                    }
                    continue;
                } else {
                    continue;
                };
                let args = json!({ "id": e["id"], "mark": e["mark"], "action": action });
                let done = run("change", args).unwrap();
                log.push(format!("{}: {action}", LINES[undone.0]));
                if dice.one_in(3) {
                    run("undo", json!({ "what": done["undo"] })).unwrap();
                    log.push("undone".into());
                } else {
                    answers[undone.0] = Some(undone.1);
                }
            }

            let saved = run("saved", json!({})).unwrap();
            let entries = saved["entries"].as_array().unwrap();
            let say = |what: &str| format!("seed {seed}: {what}\n{}\nhas {entries:#?}", log.join("\n"));
            for (t, title) in TITLES.iter().enumerate() {
                let all = of(entries, title);
                assert_eq!(all.len(), 1, "{}", say(title));
                assert_eq!(all[0]["when"]["day"], days[t], "{}", say("a date moved"));
                let expected = ticked[t].unwrap_or(submitted[t]);
                assert_eq!(
                    all[0]["done"],
                    expected,
                    "{}",
                    say(&format!("{title} is not {expected}"))
                );
            }
            for (l, text) in LINES.iter().enumerate() {
                let asks = entries
                    .iter()
                    .any(|e| e["need"]["says"] == *text && e["when"].is_null() && e["gone"] == false);
                let dated = entries.iter().find(|e| e["title"] == format!("Line {l}"));
                match &answers[l] {
                    None => assert!(
                        asks == said[l] && dated.is_none(),
                        "{}",
                        say(&format!("asks {asks}: {text}"))
                    ),
                    Some(None) => assert!(!asks && dated.is_none(), "{}", say(&format!("asks again: {text}"))),
                    Some(Some(day)) => assert!(
                        !asks && dated.is_some_and(|e| e["when"]["day"] == *day),
                        "{}",
                        say(&format!("your date is gone: {text}"))
                    ),
                }
            }
            // Nothing has a date but what a site or you gave one.
            let known = |e: &&Value| {
                TITLES.iter().any(|t| e["title"] == *t) || (0..4).any(|l| e["title"] == format!("Line {l}"))
            };
            let guessed = entries.iter().filter(|e| !e["when"].is_null()).find(|e| !known(e));
            assert!(guessed.is_none(), "{}", say("a date was guessed"));
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    fn many(one: fn(u64)) {
        // Set PLANNER_SEED to repeat one, or PLANNER_RUNS to try more.
        let runs = std::env::var("PLANNER_RUNS").map_or(40, |n| n.parse().unwrap());
        if let Ok(seed) = std::env::var("PLANNER_SEED") {
            return one(seed.parse().unwrap());
        }
        std::thread::scope(|s| {
            for k in 0..4 {
                s.spawn(move || (0..runs).for_each(|n| one(n * 4 + k + 1)));
            }
        });
    }

    #[test]
    fn her_dates_are_safe_whatever_happens() {
        many(semester);
    }

    #[test]
    fn her_ticks_and_answers_are_safe_whatever_happens() {
        many(extras);
    }
}
