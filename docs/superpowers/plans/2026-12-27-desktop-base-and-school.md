# Desktop Base and School Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Mac app that collects this term's school work by itself, shows it on Today, School and Calendar, and alerts before things are due.

**Architecture:** A Rust workspace. `crates/core` holds every rule and the database, with no Tauri or Mac code, so the phone can use it later. `src-tauri` holds sign-in, site readers, the background checker and the commands. The screens are React and only call commands.

**Tech Stack:** Tauri 2.13, Rust, rusqlite 0.44 with SQLCipher, React 19, Tailwind 4, shadcn, Vite 8, TypeScript 7, Playwright.

**Spec:** `docs/superpowers/specs/2026-12-27-planner-design.md`

**Reused code:** `https://github.com/jasooh/autoplanner` at commit `02e6bb2` ("AP" below). Copy from it; never write to it.

**Mockups:** `docs/mockups/*-laptop.dc.html` and `.png`. `Main` is Today.

## Global Constraints

- This term only. Read only: every request to a school site is a GET, apart from what the sign-in pages do themselves.
- Only uwaterloo sites and `app.crowdmark.com` are contacted. No AI.
- Never guess a date. An unsure one goes to "Needs a date" with the original wording.
- Announcements and PDFs never change a date by themselves.
- The user's edits always win over a site.
- A failed source shows its failure and keeps its old data.
- Times stored in UTC, shown in `America/Toronto`.
- The app never sees a password. Cookies and page contents are never logged.
- Real course pages, names and seats never enter git. Private samples go in `fixtures/private/`, which git ignores.
- `crates/core` must not depend on `tauri` or any Mac-only crate.
- Labels are short. No sentences that explain the app or address the user.
- Look: white and `#111`; panel `#ecedef` with one diagonal, `polygon(982px 0, 100% 0, 100% 100%, 900px 100%)`; red `#b00d26` only for problems and due today; corner radius 4 or 6. Syncopate for capital headings, League Gothic for the big figure, Host Grotesk for the rest, all bundled.
- Tests never contact a real site.
- Every task ends with `cargo test --workspace` and `npm test` passing.

## Review Focus

1. The laptop sleeps through an alert's time: on waking, it shows if the thing is still ahead, and is dropped if it has passed (Task 9).
2. The sign-in expires halfway through a check: what was read is kept, nothing disappears, and it says signed out (Task 8).
3. A broken or enormous PDF: listed as unreadable, and the check still finishes (Task 7).
4. An instructor edits an announcement already dealt with: the new wording is asked about once, the old answer stays (Task 7).
5. A due time or weekly event across the March clock change stays at the same clock time (Tasks 9 and 10).

## Files

| Path | Holds |
|---|---|
| `crates/core/src/{types,term,merge,own,noted,suggest,outline,lessons}.rs` | From AP, unchanged in behaviour unless a task says so |
| `crates/core/src/store.rs` | Database, from AP, plus encryption |
| `crates/core/src/changes.rs` | Record of every edit, for sync later |
| `crates/core/src/{grades,dated,alerts,events,day}.rs` | Averages; dates in plain text; alert times; typed events; one day in order |
| `src-tauri/src/{access,session,sign_in,learn,crowdmark,odyssey,outline_site,courses,check}.rs` | From AP |
| `src-tauri/src/{probe,pdf,background,notify,key,commands}.rs` | Feature probe; PDF text; repeat checks; showing alerts; database key; commands |
| `src/screens/{Setup,Today,School,Calendar,Settings}.tsx` | One screen each |
| `src/parts/` | Nav, Panel, rows, sliders; shadcn parts in `src/parts/ui/` |
| `src/api.ts` | Typed command calls. Nothing else calls `invoke` |
| `test/` | Playwright tests that drive the real Rust code, from AP's `bench` |

---

### Task 1: Project and shared core

**Files:** Create `Cargo.toml` (workspace), `crates/core/**`, `src-tauri/**`, `package.json`, `.gitignore`, `README.md`

**Interfaces:**
- Consumes: AP source.
- Produces: crate `planner_core` with AP's public items at the same names, such as `own::view(&[Merged], &[Mine], &Lines, Term) -> Vec<Entry>` and `store::open(&Path)`. App identifier `app.planner.desktop`, name `Planner`.

- [ ] **Step 1:** Create the workspace. Copy AP's modules to the places in the Files table. Leave out `category`, `debug`, the practice mode, the tour and the Windows installer, with their tests.
- [ ] **Step 2:** Fix imports only. Make `pub(crate)` items that `src-tauri` needs `pub`.
- [ ] **Step 3:** Add `crates/core/tests/no_tauri.rs`:

```rust
#[test]
fn core_does_not_depend_on_tauri() {
    let manifest = include_str!("../Cargo.toml");
    assert!(!manifest.contains("tauri") && !manifest.contains("objc"));
}
```

- [ ] **Step 4:** Run `cargo test --workspace`. Expected: every copied test passes, plus the one above.
- [ ] **Step 5:** Put `fixtures/private/`, `target/`, `dist/`, `node_modules/` in `.gitignore`. Commit: `start from autoplanner's readers`.

### Task 2: Encrypted database and record of edits

**Files:** Modify `crates/core/src/store.rs`; create `crates/core/src/changes.rs`, `src-tauri/src/key.rs`

**Interfaces:**
- Produces:
  - `store::open(path: &Path, key: &Key) -> Result<Connection>` where `pub struct Key(pub [u8; 32])`. `Key` has no `Debug`.
  - `changes::record(db: &Connection, kind: &str, item: &str, before: Option<&Value>, after: Option<&Value>, now: DateTime<Utc>) -> Result<()>`: one row per top-level field that differs. A removed item is one row with field `""` and value `null`.
  - `changes::since(db: &Connection, seq: i64) -> Result<Vec<Change>>`, with `Change { seq: i64, device: String, at: DateTime<Utc>, kind: String, item: String, field: String, value: Value }`
  - `key::load_or_create(existing_database: bool) -> anyhow::Result<Key>`

- [ ] **Step 1:** Write failing tests:

```rust
#[test] fn file_is_unreadable_without_the_key() {
    // create with key A, save a setting "secret-word", close
    assert!(!std::fs::read(&path).unwrap().windows(11).any(|w| w == b"secret-word"));
    assert!(store::open(&path, &key_b).is_err());
    assert!(store::open(&path, &key_a).is_ok());
}
#[test] fn only_changed_fields_are_recorded() {
    record(&db, "mine", "7", Some(&json!({"done":false,"room":null})), Some(&json!({"done":true,"room":null})), now)?;
    let c = since(&db, 0)?;
    assert_eq!((c.len(), c[0].field.as_str(), &c[0].value), (1, "done", &json!(true)));
}
#[test] fn an_undone_edit_is_recorded_too() { /* change, undo_mine: two rows, the last value false */ }
#[test] fn ids_from_two_databases_do_not_collide() { /* 1,000 ids from each of two databases: 2,000 different */ }
```

- [ ] **Step 2:** Run `cargo test -p planner_core changes store`. Expected: FAIL, missing items.
- [ ] **Step 3:** Implement. Use rusqlite's `bundled-sqlcipher-vendored-openssl` and set the raw key before any other statement. `next_id` returns a random number from 1 to 2^53 − 1, because phone and laptop will both create items. `set_mine` and `undo_mine` call `record` in the same transaction. `device` is a random id made with the database.
- [ ] **Step 4:** Implement `key.rs` with the `keyring` crate: service `app.planner.desktop`, account `database`. If the database exists but the key doesn't, return an error. Never make a new key over old data.
- [ ] **Step 5:** Run the tests. Expected: PASS. Commit: `encrypt the database and record edits`.

### Task 3: Window, navigation and setup

**Files:** Create `src/main.tsx`, `src/api.ts`, `src/theme.css`, `src/parts/{Nav,Panel,Heading,Row}.tsx`, `src/screens/Setup.tsx`; modify `src-tauri/src/commands.rs`, `src-tauri/tauri.conf.json`; test `test/bench.ts`, `test/setup.test.ts`

**Interfaces:**
- Consumes: AP commands `saved`, `sign_in`, `show_sign_in`, `cancel_sign_in`, `semesters`, `choose_semester`, `choose_section`, `check`, `change`, `add`, `undo`.
- Produces: `<Screen title panel>{children}</Screen>` for the main area and diagonal panel; `api.saved(): Promise<Saved>`; bench helpers `open(sites): Promise<Page>` and `on("02-05 23:59")`, with the bench clock fixed at 2027-02-04 14:10 Toronto.

- [ ] **Step 1:** Write failing `test/setup.test.ts`:
  - `first run`: shows "LEARN" with "Sign in". After sign-in, courses are listed ticked for Winter 2027. "Done" opens Today.
  - `sections`: a course with LEC 001 and 002 asks once and offers both. After choosing 002, Calendar data holds only 002.
  - `cancelled sign-in`: closing the window returns to "Sign in" with no error text.
- [ ] **Step 2:** Run `npm test`. Expected: FAIL.
- [ ] **Step 3:** Build the shell with React, Tailwind and shadcn (`button`, `checkbox`, `switch`, `slider`, `popover`, `dialog`). Fonts come from the `@fontsource` packages. Window 1360 × 850, smallest 1120 × 700; the panel keeps its width and the main area shrinks. Nav shows Today, School, Calendar and Settings. Money and Relationship are added with their own plans.
- [ ] **Step 4:** Crowdmark and Odyssey each have their own "Sign in". Skipping one doesn't block setup.
- [ ] **Step 5:** Run tests. Expected: PASS. Compare a 1360 × 850 screenshot with the frame of `docs/mockups/Main-laptop.png`. Commit: `add window, navigation and setup`.

### Task 4: Try the real sites early

**Files:** Create `src-tauri/src/probe.rs`; test in the same file

**Interfaces:**
- Produces: command `probe() -> Vec<Probed>`, in development builds only; `Probed { part: &'static str, status: u16, count: Option<usize>, fields: Vec<String> }`

- [ ] **Step 1:** Write a failing test: given a made-up announcement titled `PRIVATE-TITLE`, the serialised result contains `"Title"` in `fields` and never contains `PRIVATE-TITLE`.
- [ ] **Step 2:** Implement for the first ticked course, one request each:

| Part | Address under `/d2l/api/le/{version}/{course}/` |
|---|---|
| Announcements | `news/` |
| Contents | `content/toc` |
| A file | `content/topics/{topic}/file`, first PDF only |
| Submissions | `dropbox/folders/{folder}/submissions/mysubmissions/` |
| Grades | `grades/values/myGradeValues/` |

- [ ] **Step 3:** Run tests. Expected: PASS. Commit: `add a private probe of LEARN`.
- [ ] **Step 4: Stop. The user runs this on their Mac** with `npm run tauri dev`, signs in to LEARN, Crowdmark and Odyssey, and runs the probe. Record statuses only in `docs/probe.md`. Also record whether quitting and reopening keeps each sign-in, and how many hours each lasts.
- [ ] **Step 5:** A part that answers 403 or 404 becomes "Not available" in Tasks 5 to 7: keep its state and screen text, skip its reader. If LEARN itself refuses the app, stop and rethink with the user.

### Task 5: Submissions

**Files:** Modify `src-tauri/src/learn.rs`, `src-tauri/src/check.rs`, `crates/core/src/{types,merge,own}.rs`

**Interfaces:**
- Produces: `Learn::submitted(&self, course: &Course, folder: u64) -> Result<bool, Problem>`; `Deadline.submitted: bool`; `Mine.done: Option<bool>` replacing `bool`; `Entry.done` = the user's answer if there is one, otherwise `submitted`; `Entry.submitted: bool`; `Part::Submissions`

- [ ] **Step 1:** Write failing tests:

```rust
submitted_when_any_submission_exists()        // [{"Submissions":[{"Id":1}]}] => true; [] => false; [{"Submissions":[]}] => false
submitted_marks_done()                        // submitted, no answer => done
unticking_wins_over_submitted()               // submitted, Some(false) => not done, and still so after another check
known_submissions_are_not_asked_again()       // second check sends no request for that folder
old_folders_are_not_asked()                   // due over 14 days ago => no request; no due date => one request
refused_keeps_the_last_answer()               // 403 => Trouble{Submissions, Refused}, earlier submitted stays true
```

- [ ] **Step 2:** Run them. Expected: FAIL. Implement. At most 3 requests at once, as AP does.
- [ ] **Step 3:** Run tests. Expected: PASS. Commit: `mark submitted assignments done`.

### Task 6: Grades

**Files:** Create `crates/core/src/grades.rs`; modify `src-tauri/src/{learn,check,commands}.rs`

**Interfaces:**
- Produces:
  - `Grade { id: String, course: String, title: String, shown: String, percent: Option<f64>, weight: Option<f64>, released: Option<DateTime<Utc>> }`
  - `grades::standing(&[Grade]) -> Option<Standing>`, with `Standing { average: f64, graded: f64 }` in percent
  - `grades::needed(&Standing, target: f64) -> Option<f64>`
  - `Learn::grades(&self, course: &Course) -> Result<Vec<Grade>, Problem>`; `Saved.grades: Vec<Grade>`; `Kind::Graded`; `Part::Grades`

- [ ] **Step 1:** Write failing tests:

```rust
let g = [grade("Quiz 1", 82.0, 4.0), grade("Quiz 2", 74.0, 4.0)];
assert_eq!(standing(&g), Some(Standing { average: 78.0, graded: 8.0 }));
assert!((needed(&standing(&g).unwrap(), 80.0).unwrap() - 80.17).abs() < 0.01);
no_weights_no_average()            // every weight None => None; the grades are still listed
over_100_needed_is_returned()      // 40 average on 60 graded, target 80 => 140.0
all_graded_needs_nothing()         // graded 100 => None
text_grade_is_listed()             // "Pass" => percent None, shown "Pass"
new_grade_is_news_once()           // Graded on first sight, silent at the next check
```

- [ ] **Step 2:** Run them. Expected: FAIL. Implement. `percent` is `PointsNumerator / PointsDenominator`; `weight` is `WeightedDenominator`. If that is missing, use the outline's weight for the one item with the same `merge::normal_title`. A zero denominator gives `None`.
- [ ] **Step 3:** Run tests. Expected: PASS. Commit: `collect grades`.

### Task 7: Announcements and PDFs

**Files:** Create `crates/core/src/dated.rs`, `src-tauri/src/pdf.rs`; modify `src-tauri/src/{learn,access,check}.rs`, `crates/core/src/{own,store}.rs`

**Interfaces:**
- Produces:
  - `dated::lines(text: &str, term: Term) -> Vec<String>`
  - `Lines = BTreeMap<String, Vec<Line>>` with `Line { text: String, from: String }`; `from` is `"Outline"`, `"Announcement, Feb 2"` or the PDF's title
  - `Need.from: Option<String>`, shown beside the wording
  - `Learn::announcements(&self, &Course) -> Result<Vec<Announcement>, Problem>`; `Announcement { id: u64, title: String, text: String, at: DateTime<Utc> }`
  - `Learn::pdfs(&self, &Course) -> Result<Vec<PdfTopic>, Problem>`; `PdfTopic { id: u64, title: String, changed: Option<DateTime<Utc>> }`
  - `Access::get_bytes(&self, url: &Url, most: usize) -> Result<Vec<u8>, Problem>`
  - `pdf::text(bytes: Vec<u8>) -> Result<String, Unreadable>`
  - `Saved.unreadable: Vec<(String, String)>`: course and PDF title; `Part::{Announcements, Files}`

- [ ] **Step 1:** Write failing tests for `dated::lines` in Winter 2027:

```rust
assert_eq!(lines("Hi all. A3 is now due Friday, February 5 at 5pm. Good luck!", w27), ["A3 is now due Friday, February 5 at 5pm."]);
assert!(lines("I was away February 5.", w27).is_empty());          // a date but no work
assert!(lines("The midterm covers chapters 1 to 4.", w27).is_empty()); // work but no date
assert!(lines("Quiz due October 5.", w27).is_empty());              // outside the term
```

- [ ] **Step 2:** Write failing tests for the rest:

```rust
an_announcement_never_moves_a_date()      // A3 on LEARN Feb 4, announcement says Feb 5 => date Feb 4, one question
already_known_date_is_not_asked()         // announcement repeats the date the app has => no question
edited_announcement_asks_again_once()     // answered; text changes => one new question, first answer kept
deleted_announcement_keeps_the_answer()
only_new_pdfs_are_opened()                // same id and changed time => no second download
at_most_15_pdfs_a_check()                 // 20 new => 15 now, 5 next time, newest first
broken_pdf_is_unreadable()                // random bytes => Unreadable, check finishes
scanned_pdf_is_unreadable()               // under 20 letters of text
slow_pdf_is_given_up()                    // over 20 seconds => Unreadable
huge_pdf_is_not_downloaded()              // over 20 MB => Unreadable, stops reading at the limit
```

- [ ] **Step 3:** Run them. Expected: FAIL.
- [ ] **Step 4:** Implement. A line counts if it has a day inside the term (`suggest::dates`) and one of: due, deadline, submit, quiz, test, midterm, exam, final, moved, extended, postponed, rescheduled, cancelled. Turn announcement HTML into text by blocks, so list items stay separate. Read PDFs with `pdf-extract`, run as a separate short-lived process of the app itself, so a crash or endless loop can't harm the app. Keep only the matching lines, never the whole text. Questions use the existing `About::Line` and `noted` paths.
- [ ] **Step 5:** Run tests. Expected: PASS. Commit: `read announcements and PDFs`.

### Task 8: Background checks and updates

**Files:** Create `src-tauri/src/background.rs`; modify `src-tauri/src/{commands,check,main}.rs`, `crates/core/src/store.rs`

**Interfaces:**
- Produces:
  - `background::should_check(last_try: Option<DateTime<Utc>>, now: DateTime<Utc>) -> bool`, every 4 hours
  - `Saved.updates: Vec<Update>`; `Update { id: i64, at: DateTime<Utc>, entry: Option<String>, course: String, kind: Kind, was: Option<When> }`, newest first, kept 14 days
  - `Saved.sources: Vec<SourceState>`; `SourceState { site: Site, checked: Option<DateTime<Utc>>, problem: Option<Problem> }`
  - event `changed`, sent to the window after each check

- [ ] **Step 1:** Write failing tests:

```rust
assert!(should_check(None, now) && should_check(Some(now - hours(4)), now) && !should_check(Some(now - minutes(239)), now));
clock_set_back_still_checks()          // last try in the future => true
never_two_checks_at_once()             // second start => Failure::Busy, and no error is shown
signed_out_midway_keeps_everything()   // third course answers SignedOut: first two saved, no entry disappears, LEARN shows SignedOut, last good time kept
one_site_down_others_saved()
gone_from_site_is_marked()             // an item its source no longer lists => "No longer listed", still visible
updates_survive_a_restart()
```

- [ ] **Step 2:** Run them. Expected: FAIL.
- [ ] **Step 3:** Implement. Compare the wall clock every 30 seconds rather than sleeping 4 hours, because timers pause while a Mac sleeps. Wait 1 minute after a failed check for lack of network, then 5, then 15. A background check never opens a window.
- [ ] **Step 4:** Closing the window hides it. A menu bar icon offers Open, Check now and Quit. Add `tauri-plugin-single-instance` and `tauri-plugin-autostart`; opening at login is off until switched on in Settings.
- [ ] **Step 5:** Run tests. Expected: PASS. Commit: `check in the background`.

### Task 9: Alerts

**Files:** Create `crates/core/src/alerts.rs`, `src-tauri/src/notify.rs`

**Interfaces:**
- Produces:
  - `Prefs { assignment: Vec<u32>, heavy: Vec<u32>, exam: Vec<Before>, summary: Option<NaiveTime>, quiet: Option<(NaiveTime, NaiveTime)>, changes: bool, signed_out: bool }`; numbers are minutes before; `Before = Minutes(u32) | Evening`
  - `Prefs::default()`: `[2880, 240]`, `[10080]`, `[Minutes(10080), Evening, Minutes(120)]`, 08:30, 23:00 to 08:00, true, true
  - `alerts::plan(&[Entry], &Prefs, now: DateTime<Utc>) -> Vec<Alert>` in time order; `Alert { id: String, at: DateTime<Utc>, until: DateTime<Utc>, title: String, body: String }`
  - `alerts::ready(&[Alert], sent: &BTreeSet<String>, now) -> Vec<Alert>`

- [ ] **Step 1:** Write failing tests. Times are Toronto, 2027:

```rust
// A3 due Fri Feb 5 17:00            => Wed Feb 3 17:00, Fri Feb 5 13:00
// Quiz due Fri Feb 5 23:59          => Thu Feb 4 08:00 (2 days before is quiet), Fri Feb 5 19:59
// Essay due Fri Feb 5 08:30         => Wed Feb 3 08:30, Thu Feb 4 22:55 (8:00 is under 1 hour before)
// Worth "20%", due Fri Feb 12 17:00 => also Fri Feb 5 17:00;  "14%" => not
// Midterm Wed Feb 10 19:00          => Wed Feb 3 19:00, Tue Feb 9 19:00, Wed Feb 10 17:00
// Due Mon Mar 15 17:00 (clocks change Mar 14) => Sat Mar 13 17:00, Mon Mar 15 13:00
done_or_deleted_has_no_alerts()
undated_has_no_alerts()
all_day_counts_as_9_am()
two_dates_use_the_earlier()            // undecided between two sites
moved_date_alerts_again()              // the id holds the due time
summary_lists_today_and_is_skipped_when_empty()
missed_while_asleep_shows_if_still_ahead()   // ready() true until `until`, the due time; after that never
three_alerts_at_once_become_one()            // on waking: "3 due soon"
signed_out_once_a_day()
```

- [ ] **Step 2:** Run them. Expected: FAIL.
- [ ] **Step 3:** Implement `plan` and `ready` as pure functions. "Evening" is 19:00 the day before. A quiet alert moves to the end of quiet hours, or to 5 minutes before they began if that end is under 1 hour before the due time. Days are subtracted in Toronto clock time.
- [ ] **Step 4:** `notify.rs` checks every 30 seconds, sends with `tauri-plugin-notification`, and saves sent ids before sending. Pressing an alert opens the app. Text is like `A3 due tomorrow, 5:00 pm` and `CS 241`.
- [ ] **Step 5:** Run tests. Expected: PASS. Commit: `alert before things are due`.

### Task 10: Typed events and Calendar

**Files:** Create `crates/core/src/{events,day}.rs`, `src/screens/Calendar.tsx`; test `test/calendar.test.ts`

**Interfaces:**
- Produces:
  - `events::read(text: &str, day: NaiveDate) -> Typed`; `Typed { title: String, time: Option<NaiveTime>, weekly: bool }`
  - `Event { id: i64, text: String, day: NaiveDate }`; commands `set_event(id: Option<i64>, day, text) -> Saved`, where empty text deletes, and `skip_event(id, day) -> Saved` for one week of a weekly event
  - `day::items(&Saved, day: NaiveDate) -> Vec<Item>`; `Item { kind: Kind, start: Option<NaiveTime>, end: Option<NaiveTime>, title: String, place: Option<String>, link: Link }`, `Kind = Class | Due | Exam | Event | Free`; command `day(day) -> Vec<Item>`

- [ ] **Step 1:** Write failing Rust tests:

```rust
read("Volleyball 7 pm weekly", d)   // "Volleyball", 19:00, weekly
read("9man tryouts 10 am", d)       // "9man tryouts", 10:00: the 9 is not a time
read("Drop-in 2:30pm", d)           // 14:30
read("Dentist 19:15", d)            // 19:15
read("Reading week", d)             // no time
read("Lunch 12 pm", d)              // 12:00;  "12 am" => 00:00
read("Party 13 pm", d)              // no time, title unchanged
weekly_keeps_its_clock_time_in_march()
day_order()                         // all-day first; class 10:00-11:20, Free 11:20-14:30, class 14:30-15:50, Free, Volleyball 19:00
short_gaps_are_not_free()           // under 30 minutes
cancelled_class_dates_are_respected()   // a break in Meeting.dates => no class
```

- [ ] **Step 2:** Implement. Free gaps show only between two timed items. A deadline is a moment and doesn't end a gap.
- [ ] **Step 3:** Write failing screen tests: type "Volleyball 7 pm weekly" on Thu Feb 11 and see it on Feb 11, 18 and 25; a new empty line appears below; clearing the text removes it; Undo restores it; filters School and Events hide and show; pressing Feb 10 shows "Midterm", "MC 4021"; pressing a school item opens School at it; months outside the term still open.
- [ ] **Step 4:** Build to match `Calendar-laptop.png`. A day with more than 3 items shows "+2". Run all tests. Expected: PASS. Commit: `add calendar and typed events`.

### Task 11: Today

**Files:** Create `src/screens/Today.tsx`, `src/parts/Add.tsx`; test `test/today.test.ts`

**Interfaces:** Consumes `day`, `Saved.entries`, `Saved.updates`, `Saved.sources`, `change`, `add`, `undo`.

- [ ] **Step 1:** Write failing tests with the bench clock at Thu Feb 4, 2:10 pm:
  - heading "Thursday, February 4"; "3 left today" for three due today or overdue
  - ticking Quiz 3 shows "2 left today", moves the bar and offers Undo
  - Rest of day starts with what is on now or next, never what is over
  - an overdue item shows in red under To do, not under Later
  - a signed-out site is a To do row that starts sign-in
  - Next exam shows "6 days", "MATH 239 midterm", "Wed 10, 7:00 pm, MC 4021"; on the day itself, "Today"; with none, that part is absent
  - nothing due shows "0 left today"
  - at midnight the date changes without reopening
  - Add saves a title, course or "Other", and a date
- [ ] **Step 2:** Build to match `Main-laptop.png`, without Spending until the Money plan. No amounts of money appear.
- [ ] **Step 3:** Run tests. Expected: PASS. Commit: `add Today`.

### Task 12: School

**Files:** Create `src/screens/School.tsx`, `src/parts/{Grades,NeedsDate,Item}.tsx`; test `test/school.test.ts`

**Interfaces:** Consumes `Saved.{entries, grades, updates, sources, unreadable}`, `change`, `check`. Produces command `set_target(course, percent)`.

- [ ] **Step 1:** Write failing tests:
  - grades: one bar per course; choosing STAT 231 shows "78%", "8% of course graded", and "Average needed 80%" at target 80; a course without weights lists its grades with no average
  - needing over 100% shows the number in red
  - Needs a date shows the original wording and where it is from, offers the days found, and "Not a deadline"
  - two different dates both show, each with its site; choosing one settles it
  - editing a date, then a site changing it, keeps the edit and shows the site's date beside it
  - Sources show each site's last time; a signed-out one is red with "Sign in"; an unavailable part says "Not available"
  - unreadable PDFs are listed by name
  - Refresh shows progress by course and can't be pressed twice
- [ ] **Step 2:** Build to match `School-laptop.png`. Every item can be opened to change its name, date, room or done state.
- [ ] **Step 3:** Run tests. Expected: PASS. Commit: `add School`.

### Task 13: Settings

**Files:** Create `src/screens/Settings.tsx`, `src/parts/TimeSlider.tsx`; test `test/settings.test.ts`

**Interfaces:** Produces commands `prefs() -> Prefs`, `set_prefs(Prefs)`, `set_open_at_login(bool)`, `forget_everything()`.

- [ ] **Step 1:** Write failing tests:
  - dragging a handle shows "Discard" and "Save"; nothing changes until Save
  - Discard restores; leaving with unsaved changes asks
  - the plus adds a handle, the cross on a chip removes it, and two can't share a time
  - handles move with the arrow keys and announce "2 days before"
  - after Save, planned alerts use the new times
  - sections can be changed; accounts show Connected or Expired with "Sign in"
  - deleting everything needs a second press, and removes the database, its key and the sign-ins
- [ ] **Step 2:** Build to match `Settings-laptop.png`, leaving out rows for Bills, Money, Devices and Sync until they exist. Add "Open at login".
- [ ] **Step 3:** Run tests. Expected: PASS. Commit: `add Settings`.

### Task 14: Put it on the Mac

**Files:** Modify `README.md`, `src-tauri/tauri.conf.json`; create `docs/week-check.md`

- [ ] **Step 1:** Test every screen at 1120 × 700 and 1360 × 850: no clipped text, no sideways scrolling, everything reachable by keyboard, text contrast at least 4.5 to 1.
- [ ] **Step 2:** Run AP's random-semester test with submissions, grades and announcements added to its made-up sites. Expected: no edit lost, no date guessed, over 1,000 semesters.
- [ ] **Step 3:** Write README steps for the Mac: what to install, `npm install`, `npm run tauri build`, moving Planner to Applications, and allowing notifications and Keychain access.
- [ ] **Step 4: Stop. The user installs it** and uses it for a week. `docs/week-check.md` lists what to compare: every deadline on LEARN and in outlines against the app, alerts received, sign-ins needed, updates missed. Keep course details out of that file.
- [ ] **Step 5:** Fix what the week finds, then plan Money.
