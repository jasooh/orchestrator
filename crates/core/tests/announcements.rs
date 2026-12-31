//! Made-up announcements and PDFs, and what the app should make of each: which
//! ones it asks about, about what, and with which days.

use chrono::NaiveDate;
use planner_core::dated;
use planner_core::merge::merge;
use planner_core::own::{self, At, Line, Lines, When};
use planner_core::term::Term;
use planner_core::types::{Deadline, Sitting, Source};

const COURSE: &str = "CS 136";

fn winter() -> Term {
    Term::from_code("1271").unwrap()
}

fn day(text: &str) -> NaiveDate {
    format!("2027-{text}").parse().unwrap()
}

/// "02-10 19:00-20:50"
fn when(text: &str) -> When {
    let (date, times) = text.split_once(' ').unwrap_or((text, ""));
    let (time, until) = times.split_once('-').unwrap_or((times, ""));
    let clock = |t: &str| (!t.is_empty()).then(|| t.to_owned());
    When {
        day: day(date),
        time: clock(time),
        until: clock(until),
    }
}

/// What is on the calendar already.
fn known() -> Vec<Deadline> {
    let item = |source, title: &str, date: &str, room: Option<&str>| {
        let at = At::read(&when(date), winter()).unwrap();
        let sitting = Sitting {
            ends_at: at.ends_at,
            room: room.map(Into::into),
            ..Sitting::default()
        };
        Deadline {
            source,
            source_id: title.into(),
            course: COURSE.into(),
            title: title.into(),
            due_at: Some(at.due_at),
            all_day: at.all_day,
            closes_at: None,
            weight: None,
            date_text: None,
            sitting: (source == Source::Odyssey).then_some(sitting),
            submitted: false,
        }
    };
    vec![
        item(Source::LearnQuiz, "Quiz 1", "01-26 23:59", None),
        item(Source::LearnDropbox, "A2", "01-29 23:59", None),
        item(Source::LearnDropbox, "A3", "02-05 23:59", None),
        item(Source::LearnQuiz, "Quiz 2", "02-09 23:59", None),
        item(Source::Odyssey, "Midterm", "02-10 19:00-20:50", Some("MC 4021")),
        item(Source::Outline, "Project", "04-02", None),
        item(Source::Odyssey, "Final exam", "04-16 09:00-11:30", Some("PAC")),
    ]
}

/// Tuesday, February 2, unless the title starts with "@02-09 ".
fn posted(title: &str) -> (NaiveDate, &str) {
    match title.strip_prefix('@').and_then(|t| t.split_once(' ')) {
        Some((date, title)) => (day(date), title),
        None => (day("02-02"), title),
    }
}

// Each is what is asked, the title and the text. "-" is nothing, "?" is a
// question of its own, and a name is a question about that thing. Then the days,
// with "|" between them.
#[rustfmt::skip]
const POSTS: &[(&str, &str, &str)] = &[
    // The reviewers' list of changes to what is known.
    ("Midterm 02-17", "News", "The midterm is moved from Feb 10 to Feb 17."),
    ("Midterm 02-17", "News", "The midterm has been moved from February 10 to February 17."),
    ("Midterm 02-17 19:00", "News", "The midterm has been rescheduled from Wednesday, February 10 to Wednesday, February 17 at 7 pm."),
    ("Midterm 02-17 19:00", "News", "Midterm moved from Feb 10 at 7 pm to Feb 17 at 7 pm."),
    ("A3 02-08", "News", "A3 deadline extended from Feb 5 to Feb 8."),
    ("A3 02-08", "News", "The A3 due date has been extended from Friday, February 5 to Monday, February 8."),
    ("A3 02-08", "News", "Assignment 3 is extended to February 8."),
    ("Quiz 2 02-11", "News", "Quiz 2 was moved from Feb 9 to Feb 11."),
    ("Quiz 2 02-11", "News", "Quiz 2 is moved from Tuesday Feb 9 to Thursday Feb 11 because of the snow day."),
    ("Midterm 02-17", "News", "The midterm on Feb 10 is moved to Feb 17."),
    ("Midterm 02-17", "News", "The midterm is on Feb 17 instead of Feb 10."),
    ("Midterm 02-17", "News", "The midterm is not on Feb 10 but on Feb 17."),
    ("Midterm changed", "News", "The midterm planned for Feb 10 is postponed."),
    ("Midterm cancelled", "News", "The midterm on February 10 is cancelled."),
    ("Quiz 2 cancelled", "News", "Quiz 2 on Feb 9 is cancelled."),
    ("Midterm 02-17", "News", "Because of the late start, the midterm on Feb 10 is moved to Feb 17."),
    ("Midterm 02-17", "News", "The midterm on Feb 17 replaces the one of Feb 10, as the room is only available then."),
    ("-", "News", "A3 is due Feb 5; solutions will be posted Feb 3."),
    ("Midterm 02-10 17:00", "News", "The midterm on Feb 10 is now from 5:00 to 6:50 pm."),
    ("Midterm 02-10 19:00 MC 4059", "News", "The midterm on Feb 10 is now in MC 4059."),
    ("Midterm 02-10 17:00", "News", "The midterm on Feb 10 starts at 5 pm."),
    // Their list of what was dropped.
    ("Midterm 03-02 19:00 MC 4059", "Midterm date", "Tuesday, March 2, 7:00-8:50 pm in MC 4059."),
    ("Midterm 03-02 19:00", "Midterm", "It will be held on Tuesday, March 2 at 7 pm. Seating will be posted later."),
    ("A3 02-12 17:00", "Assignment 3 extended", "The new date is Friday, February 12 at 5 pm."),
    ("A3 02-12 17:00", "Assignment 3", "You now have until Friday, February 12 at 5 pm."),
    ("A3 changed", "Extension", "Everyone gets 48 more hours for Assignment 3."),
    ("A3 02-05 17:00", "A3", "A3 is now due this Friday at 5pm."),
    ("A3 02-05 17:00", "A3", "A3 is now due Friday, February 5 at 5pm."),
    ("-", "Quiz 2", "Quiz 2 is moved to next Tuesday."),
    ("Quiz 2 changed", "Quiz 2", "Quiz 2 will be next week instead of this week."),
    ("? 03-23 | 03-25", "Project", "Project presentations are on March 23 and March 25."),
    ("? 02-09", "Labs", "Lab 3 is on Feb 9 in the usual room."),
    ("? 02-09", "Lab report", "Hand in your lab 3 report on Feb 9."),
    ("? 03-05", "Assignment 4 posted", "Assignment 4 is up. You have until March 5."),
    ("? 03-05 23:59", "Assignment 4 posted", "Assignment 4 is up. Deadline: March 5, 11:59 pm."),
    ("? 03-05", "Assignment 4 posted", "Assignment 4 is up, due 5/3."),
    ("? 03-05", "Assignment 4 posted", "Assignment 4 is up, due 03/05."),
    ("? 03-05", "Assignment 4 posted", "Assignment 4 is up, due 2027-03-05."),
    ("? 02-11", "Snow day", "Because of the closure, the test planned for today is on Thursday, February 11."),
    ("? 02-04", "Snow day", "Because of the closure, today's test is now on Thursday."),
    ("Midterm 03-09", "Midterm", "The midterm is not on March 2 any more. It is on March 9."),
    ("? 02-08", "Essay topic", "Please send me your topic by February 8."),
    ("-", "Reading", "Read chapter 4 before February 8."),
    ("-", "Office hours", "I will be away on February 8."),
    ("? 02-10", "Homework 5", "Homework 5 is to be handed in on Wednesday February 10 before class."),
    ("? 04-05", "Evaluations", "Peer evaluations close on April 5."),
    ("? 02-08 23:59", "WebWork", "WebWork 4 closes Monday, February 8 at 11:59 pm."),
    ("-", "Final", "The final exam is on April 16, 9:00-11:30 in PAC."),
    ("? 02-11", "Quiz 3", "Quiz 3 opens Feb 9 and closes Feb 11."),
    ("? 03-05 + ? 03-19", "Due dates", "Due dates for the rest of the term:\nA4: March 5\nA5: March 19\nProject: April 2"),
    // The other reviewer's.
    ("Midterm 02-09 19:00 RCH 101", "Midterm", "The midterm has moved to Tuesday, February 9 at 7pm in RCH 101."),
    ("A3 02-03 | 02-10", "Assignment 3", "Assignment 3 is now due Wednesday."),
    ("? 02-25 16:30", "Bonus test", "The bonus tutorial test is moved to Thursday, February 25 at 4:30pm."),
    ("? 02-22 | 02-23 | 02-24 | 02-25 | 02-26", "Reading log", "Reading log is due the week of February 22"),
    // More changes.
    ("Quiz 2 02-11", "Quiz 2 postponed", "Quiz 2 is postponed to Thursday, February 11."),
    ("Midterm cancelled", "Midterm", "The midterm is cancelled."),
    ("Midterm cancelled", "Midterm", "There will be no midterm this term. Its weight goes to the final exam."),
    ("Quiz 2 cancelled", "Quiz 2", "Quiz 2 on Tuesday is cancelled."),
    ("A3 changed", "Assignment 3", "I am giving everyone an extra day on Assignment 3."),
    ("A3 02-07 23:59", "Assignment 3", "You may hand in Assignment 3 until Sunday at 11:59 pm without penalty."),
    ("A3 02-08 23:59", "A3", "A3: new deadline Monday, February 8, 11:59 pm"),
    ("A3 changed", "Deadline change", "The deadline for Assignment 3 has changed. See LEARN."),
    ("Midterm 02-10 19:00 STC 1012", "Midterm room", "The midterm will be written in STC 1012 instead of MC 4021."),
    ("Midterm 02-10 18:30", "Midterm time", "The midterm on February 10 now starts at 6:30 pm."),
    ("Quiz 2 02-04 | 02-11", "Quiz 2", "Quiz 2 will be held on Thursday instead of Tuesday."),
    ("Quiz 2 02-12 23:59", "Snow day", "The university is closed today. Quiz 2 is moved to Friday, February 12, same time."),
    ("Project changed", "Project", "The project deadline is extended by one week."),
    ("Project 04-05 17:00", "Project", "The project is now due April 5 at 5 pm."),
    ("Final exam 04-19 16:00", "Final exam", "The final exam has been rescheduled to April 19 at 4:00 pm in PAC."),
    ("A3 02-06 17:00", "Assignment 3", "Due to the LEARN outage, Assignment 3 can be submitted until February 6, 5:00 pm."),
    ("Quiz 2 changed", "Quiz 2", "Quiz 2 is no longer in person. It is on LEARN now."),
    ("? 02-26 23:59", "Assignment 4", "Assignment 4 has been posted. It is due February 26 at 11:59 pm."),
    ("Midterm 02-03 19:00", "Midterm", "Reminder: the midterm is tomorrow at 7 pm!"),
    ("-", "@02-09 Midterm", "Reminder: the midterm is tomorrow at 7 pm in MC 4021."),
    ("Midterm changed", "@02-09 Midterm", "Because of the storm, tomorrow's midterm is postponed. A new date will be announced."),
    ("Midterm cancelled", "@02-09 Midterm", "Tomorrow's midterm is cancelled."),
    ("A3 02-07", "Assignment 3", "The due date of Assignment 3 was a typo. It is Sunday, February 7."),
    ("A3 02-08", "Assignment 3", "Assignment 3 will be accepted without penalty until Monday morning."),
    ("A3 changed", "Extra time", "You have two more days for Assignment 3."),
    ("Midterm 02-08", "Midterm moved", "The midterm is moved up to Monday, February 8."),
    ("Quiz 2 changed", "Quiz 2", "Quiz 2 has been pushed back a week."),
    ("Quiz 2 changed", "Quiz 2", "Quiz 2 is delayed until further notice."),
    ("? 02-08 14:30", "Lab 3", "Lab 3 is rescheduled to Monday, February 8, 2:30 - 5:20 pm."),
    ("A3 02-08 + Quiz 2 02-11", "This week", "Assignment 3 is now due February 8 and Quiz 2 is moved to February 11."),
    ("Midterm 02-17", "Midterm", "The midterm date is not February 10 but February 17."),
    ("Midterm 02-17", "Midterm", "Correction: the midterm is on February 17."),
    ("A3 02-06", "A3", "Please note the correct due date for A3: Feb 6."),
    ("A3 02-08", "Deadlines", "Assignment 3: February 8 (was February 5)"),
    ("Quiz 2 02-10", "Quiz 2", "We will write Quiz 2 one day later, on February 10."),
    ("Midterm 02-24 19:00", "Midterm", "The midterm will take place on February 24, same time and place."),
    ("-", "Assignment 3", "The deadline of Assignment 3 is now Friday, February 5 at 11:59 pm."),
    ("? 02-05", "Midterm conflict", "If you have a conflict with the midterm, fill in the form by February 5."),
    ("A3 cancelled", "Assignment 3", "You no longer need to hand in Assignment 3."),
    ("? 02-16 | 02-18", "Tests", "The tests of the tutorials are moved to February 16 and February 18."),
    // New work.
    ("? 02-12", "Survey", "Please fill in the course survey by February 12."),
    ("? 02-12", "Group contract", "Your group contract must be signed and uploaded by February 12."),
    ("? 02-05", "iClicker", "Please register your iClicker by February 5."),
    ("? 02-08", "Quiz", "There will be a quiz next Monday in class."),
    ("? 02-04", "Pop quiz", "We will have a pop quiz on Thursday."),
    ("? 03-09 14:30", "Presentation", "Your presentation is on March 9 at 2:30 pm."),
    ("? 03-26", "Term paper", "The term paper is due March 26."),
    ("? 02-09", "Tutorial 5", "Hand in the tutorial 5 worksheet at the end of the tutorial on February 9."),
    ("? 02-10", "Case study", "Case study 1: Feb 10"),
    ("? 02-08 17:00", "Crowdmark", "Submit your solutions to Crowdmark by 5 pm on February 8."),
    ("? 04-05", "Course evaluation", "Course evaluations are open until April 5."),
    ("? 03-12", "Dropping", "The drop deadline is March 12."),
    ("? 02-05 | 02-12", "Assignment 4", "Assignment 4 is due next Friday."),
    ("? 02-12", "Assignment 4", "Assignment 4 is due Friday next week."),
    // Nothing to ask about.
    ("-", "Office hours", "Office hours are on Thursday, February 4 from 2 to 4 pm."),
    ("-", "Office hours moved", "My office hours are moved to Thursday, February 4 at 2 pm."),
    ("-", "Lecture", "Thursday's lecture is cancelled."),
    ("-", "Class cancelled", "Class is cancelled on Thursday, February 4."),
    ("-", "Tutorial", "The tutorial on February 9 is cancelled because of the midterm."),
    ("-", "Tutorial", "Thursday's tutorial is cancelled, so use the time for Assignment 3."),
    ("-", "Room", "Thursday's lecture is moved to RCH 101."),
    ("-", "Welcome", "Welcome back! Classes start on January 5."),
    ("-", "Midterm", "The midterm covers chapters 1 to 4."),
    ("-", "Midterm", "The midterm covers everything up to February 3."),
    ("-", "Midterm", "The midterm covers the lectures from January 5 to February 3."),
    ("-", "Midterm review", "There is a review session for the midterm on February 8 at 5 pm in MC 4059."),
    ("-", "Midterm", "A practice midterm will be posted on February 3."),
    ("-", "Midterm", "Room assignments for the midterm will be posted on February 8."),
    ("-", "Midterm", "I will be away on February 8, so ask the TAs about the midterm."),
    ("-", "Midterm", "The midterm average was 72%."),
    ("-", "Midterm", "Good luck on the midterm next week!"),
    ("-", "Midterm", "We will take up the midterm on February 22 in class."),
    ("-", "Midterm", "Bring your student card to the midterm."),
    ("-", "Midterm", "The midterm will be 110 minutes long."),
    ("-", "Assignment 2 solutions", "The solutions for Assignment 2 are posted."),
    ("-", "Assignment 2", "Marks for Assignment 2 will be released on February 8."),
    ("-", "Assignment 2", "Assignment 2 will be marked by February 19."),
    ("-", "Assignment 4", "Assignment 4 will be posted on February 8."),
    ("-", "Quiz 1", "Quiz 1 will be returned in class on February 4."),
    ("-", "Quiz 1", "Everyone did well on Quiz 1 last Tuesday."),
    ("-", "Quiz 2", "Quiz 2 covers lectures 5 to 8."),
    ("-", "Assignment 3", "Question 3 of Assignment 3 has been changed. Please download the new version."),
    ("-", "Assignment 3", "Use Crowdmark instead of LEARN to submit Assignment 3."),
    ("-", "Assignment 3", "Assignment 3 is now available on LEARN."),
    ("-", "Assignment 3", "We discussed Assignment 3 in class on January 28."),
    ("-", "Assignment 3", "Assignment 3 has 5 questions and is worth 8%."),
    ("-", "Assignment 3", "In question 2 of Assignment 3, use 3/4 and not 4/3."),
    ("-", "Assignment 3", "A hint for Assignment 3 was added on February 2."),
    ("-", "Assignment 3", "The TA for Assignment 3 is away from February 3 to February 5."),
    ("-", "Grades", "Grades for Quiz 1 are now on LEARN."),
    ("-", "Extension policy", "No extensions will be given for assignments."),
    ("-", "Extensions", "If you need an extension for Assignment 3, please email me."),
    ("-", "Help", "The tutoring centre has extended hours before the midterm."),
    ("-", "Reading week", "There are no classes from February 15 to February 19."),
    ("-", "Guest lecture", "On February 9 we have a guest speaker."),
    ("-", "Slides", "The slides of February 2 are on LEARN now."),
    ("-", "Lecture notes", "The lecture notes for February 4 have been updated."),
    ("-", "Textbook", "The textbook is at the library until February 12."),
    ("-", "Building", "The water in MC is off until February 5."),
    ("-", "Project", "Start working on your project over reading week."),
    ("-", "Project groups", "The project groups were announced on January 29."),
    ("-", "Labs", "Labs start on January 18."),
    ("-", "Final exam", "The final exam is scheduled by the Registrar."),
    ("-", "Reading", "Please read section 3.2 before Thursday's class."),
    ("-", "Project", "The project marks will be posted on February 12 instead of February 8."),
    ("-", "Survey", "Here are the results of the survey from January 28."),
    ("-", "Grading", "The lowest quiz is dropped, so don't worry about Quiz 1."),
];

/// Written before the reader was, and only counted at first.
#[rustfmt::skip]
const MORE: &[(&str, &str, &str)] = &[
    ("Midterm 02-11 19:00", "Midterm update", "Hi everyone, the midterm has been moved to Thursday, February 11 at 7:00 PM. The room stays the same."),
    ("A3 changed", "Assignment 3", "Due to popular demand, I've extended Assignment 3 by two days."),
    ("Quiz 2 02-16", "Important: Quiz 2", "Quiz 2 won't happen on February 9. We'll do it on February 16 instead."),
    ("A3 02-07 23:59", "A3 due date", "LEARN shows the wrong date for A3. The correct deadline is Sunday, February 7 at 11:59 pm."),
    ("Midterm 02-10 18:30", "Midterm", "The midterm starts at 6:30 PM, not 7:00 PM."),
    ("-", "No class Thursday", "There is no class on Thursday, February 4. Use the time to study for the midterm."),
    ("? 02-26", "Assignment 4", "Assignment 4 is now on LEARN and is due Friday, February 26."),
    ("? 02-12", "Project proposals", "Project proposals are due February 12 by email."),
    ("?", "Lab 4", "Lab 4 has been cancelled due to the storm."),
    ("-", "Final exam", "The final exam will be in the PAC on April 16 at 9 am."),
    ("-", "Quiz 2", "Reminder: Quiz 2 is next Tuesday!"),
    ("Quiz 2 02-08", "Quiz 2", "Don't forget about Quiz 2 on Monday."),
    ("-", "Welcome to week 5", "This week we cover recursion. Assignment 3 is due on Friday at 11:59 pm."),
    ("? 02-05", "Tutorial quiz", "There is a tutorial quiz on Friday, February 5."),
    ("? 02-12", "A2 regrade", "Regrade requests for Assignment 2 are due February 12."),
    ("-", "Midterm viewing", "You can view your midterm in my office on February 18 or 19."),
    ("-", "Late policy", "Assignments handed in after the deadline lose 10% per day."),
    ("-", "Assignment 3 posted", "Assignment 3 has been posted on LEARN."),
    ("-", "Assignment 3 clarification", "In Question 2, the array is sorted. The deadline has not changed."),
    ("A3 02-06 12:00", "Extension for A3", "Since LEARN was down last night, you can submit A3 up to Saturday at noon."),
    ("? 02-04 | 02-11", "Snow closure", "The university is closed tomorrow. The quiz will be written next Thursday instead."),
    ("? 02-11", "Essay 1", "Essay 1 is due at the beginning of class on Thursday, February 11."),
    ("? 02-05", "Quiz", "Quiz this Friday on chapters 3 and 4."),
    ("? 02-05", "Group project", "Please submit your group members to me before February 5."),
    ("-", "Midterm seating", "Seating for the midterm is now on Odyssey."),
    ("-", "Midterm info", "When: Wednesday, February 10, 7:00 - 8:50 pm\nWhere: MC 4021\nWhat: chapters 1 to 5"),
    ("Midterm 02-10 18:30", "Midterm info", "When: Wednesday, February 10, 6:30 - 8:20 pm\nWhere: MC 4021 and MC 4040\nWhat: chapters 1 to 5"),
    ("? 03-05", "Final exam conflict", "If you have two exams at the same time, contact the Registrar by March 5."),
    ("? 03-19 17:00", "Assignment 5", "Assignment 5 will be released on March 5 and is due on March 19 at 5:00 PM."),
    ("-", "Midterm grades", "Midterm grades have been released. The average was 68%."),
    ("-", "Quiz 2 solutions", "I will post the solutions to Quiz 2 on February 10."),
    ("Midterm 04-02", "Change to the schedule", "The midterm and the project have switched places: the midterm is now on April 2."),
    ("-", "Reading week", "Reading week is February 15 to 19. Enjoy the break!"),
    ("?", "Participation", "Your participation log is due every Friday."),
    ("? 02-04", "Lab room", "All Thursday labs this week move to room MC 3006."),
    ("-", "Office hours before the midterm", "Extra office hours: Monday, February 8, 3-5 pm in DC 2121."),
    ("A3 02-12 23:59", "A3", "A3 is extended until next Friday, 11:59 pm."),
    ("Midterm 02-16", "Midterm", "The midterm is two weeks from today."),
    ("? 03-09", "Quiz 3 date", "Quiz 3 will be on Tuesday, March 9 during the tutorial."),
    ("? 03-18 17:30", "Term test", "Term test 2: Thursday March 18, 5:30-7:00 pm, STC 0020"),
    ("-", "Assignment 3, question 4", "Question 4 of Assignment 3 has been removed. You don't need to hand it in."),
    ("-", "Lecture recordings", "The recording of the lecture on February 1 is posted."),
    ("-", "Exam schedule", "The final exam schedule is out. Our exam is on April 16 at 9:00 am."),
    ("? 04-17 09:00", "Exam schedule", "The final exam schedule is out. Our exam is on April 17 at 9:00 am."),
    ("Project 04-05 23:59", "Deadline extended!", "The deadline for the project has been extended to April 5, 11:59 PM."),
    ("-", "Dropped question", "Question 5 of the midterm will not be counted."),
    ("-", "Assignment 3", "A few people asked: yes, Assignment 3 is still due on Friday."),
    ("Midterm changed", "Strike", "If there is a strike, the midterm may be moved."),
    ("? 02-08 12:00", "Project teams", "Teams for the project have to be registered on LEARN by Monday, February 8 at noon."),
    ("? 02-03 23:59 | 02-04 23:59", "Peer review", "Your peer reviews of Assignment 2 are due Thursday at midnight."),
    ("? 02-12", "Survey for bonus marks", "Fill out the mid-term survey before February 12 to get 1% bonus."),
    ("-", "Assignment 3 hint", "Start early! Last year many students ran out of time before the Friday deadline."),
    ("Midterm 02-12 17:00", "Midterm", "The midterm will now be a take-home exam, due February 12 at 5 pm."),
    ("Midterm 02-10 19:00 STC 1012", "Change of room", "Change of room for the midterm: STC 1012."),
    ("-", "A3 autograder", "The autograder for A3 will run every night until Friday."),
    ("-", "Guest", "On Thursday we have a guest lecture about testing."),
    ("-", "Midterm review", "The review class is on Monday, February 8 from 4 to 6 pm."),
    ("? 03-29 | 03-30 | 03-31 | 04-01 | 04-02", "Final project demo", "Final project demos take place the week of March 29."),
    ("-", "Participation", "iClicker marks start counting on February 8."),
    ("?", "Assignment 3 and 4", "Assignments 3 and 4 are both moved back by one week."),
    ("Quiz 2 02-09 23:00", "Timing", "Quiz 2 will open at 6 pm and close at 11 pm on February 9."),
    ("Quiz 2 02-09 22:00", "Quiz 2", "Quiz 2 is on February 9. It closes at 10 pm."),
    ("-", "Midterm rooms", "Last names A to M write the midterm in MC 4021, N to Z in MC 4045."),
    ("A3 02-08 09:00", "Assignment 3", "I have pushed the deadline to Monday at 9 am."),
    ("A3 02-07", "Assignment 3", "You get until Sunday night."),
    ("Quiz 2 cancelled", "Cancelled", "Quiz 2: cancelled."),
    ("Midterm 02-11 16:30 RCH 101", "Important", "Both sections write the midterm together on Thursday, February 11, 4:30-6:20 pm, in RCH 101."),
    ("-", "Lecture cancelled, quiz stays", "Thursday's lecture is cancelled, but the quiz is still on Tuesday."),
    ("-", "Drop-in", "Drop-in help for Assignment 3 on Thursday from 3 to 5 pm in MC 3001."),
    ("-", "Midterm", "Check your midterm seat on Odyssey before February 10."),
    ("? 02-05", "Assignment 1 remark", "Assignment 1 remark requests close on February 5."),
    ("? 04-05", "End of term", "The last day to submit any late work is April 5."),
    ("-", "Thank you", "Thanks for a great term! Good luck on all your finals."),
    ("? 02-27", "Assignment 4", "Please ignore the date on the PDF. A4 is due February 27."),
    ("?", "Quizzes", "Starting next week, quizzes are on Thursdays instead of Tuesdays."),
    ("? 03-04", "Class test", "Test #2 will take place in class on March 4th."),
    ("A3 02-04", "A3", "A3 is due the day after tomorrow."),
    ("-", "@02-05 Assignment 3", "Assignment 3 is due tonight."),
    ("A3 02-06 23:59", "@02-05 A3", "A3 is now due tomorrow night at 11:59 pm."),
    ("A3 02-08 17:00", "@02-05 A3", "I extended A3 to Monday 5pm because of the outage."),
    ("Midterm 02-17 19:00", "@02-10 Midterm", "The fire alarm went off, so the midterm will be rewritten on Wednesday, February 17 at 7 pm."),
    ("A3 02-07 12:00", "@02-06 A3", "The dropbox for A3 is open again until tomorrow at noon."),
    ("-", "@02-20 Final", "The final is on April 16. Bring your student card."),
    ("? 03-12", "@02-20 Assignment 5", "Assignment 5 is due on the 12th."),
];

// The title of the file is where the sentence is from.
#[rustfmt::skip]
const PDFS: &[(&str, &str, &str)] = &[
    ("-", "Assignment 3", "Due: Friday, February 5, 11:59 pm"),
    ("A3 02-08 23:59", "Assignment 3", "Due: Monday, February 8, 11:59 pm"),
    ("? 02-26 23:59", "Assignment 4", "Due: Friday, February 26, 11:59 pm"),
    ("-", "Course information", "Midterm: Wednesday, February 10, 7:00 pm"),
    ("Midterm 02-17 19:00", "Course information", "Midterm: Wednesday, February 17, 7:00 pm"),
    ("? 03-26", "Course information", "Term paper due March 26"),
    ("-", "Course information", "Assignments are due on Fridays at 11:59 pm."),
    ("-", "Course information", "Extensions are only given with a note from a doctor."),
    ("-", "Lecture 8", "Last time, on February 2, we looked at trees."),
    ("-", "Lecture 8", "Assignment 3 due Friday"),
    ("A3 02-06 17:00", "Assignment 3", "Due Date: Saturday, February 6th, at 5:00 PM"),
    ("-", "Assignment 3", "Submit your files by the due date."),
    ("-", "Assignment 3", "Available: Jan 29. Due: Feb 5."),
    ("? 03-19 23:59", "Assignment 5", "Assignment 5 Due: Friday, March 19, 2027 11:59 PM Language level: Beginner"),
    ("-", "Midterm information", "The midterm will take place on Wednesday, Feb 10 from 7:00 PM to 8:50 PM."),
    ("Midterm 02-10 18:30", "Midterm information", "The midterm will take place on Wednesday, Feb 10 from 6:30 PM to 8:20 PM."),
    ("-", "Course information", "Week 5 Feb 1-5 Trees, Assignment 3 due"),
    ("? 03-08 | 03-09 | 03-10 | 03-11 | 03-12", "Course information", "Week 9 Mar 8-12 Graphs, Quiz 3"),
];

/// Longer ones, as they are really written. Also written before they were tried.
#[rustfmt::skip]
const LONG: &[(&str, &str, &str)] = &[
    ("Midterm 02-12 19:00", "Midterm details", "Dear students,\nBecause of a room conflict we had to change the midterm. It will now take place on Friday, February 12 at 7:00 p.m.\nPlease bring your WatCard.\nBest,\nThe course team"),
    ("A3 02-09 23:59", "Assignment 3 update", "Hello everyone! A bug was found in the starter code of Assignment 3. A fixed version is on LEARN.\nTo make up for this, the deadline is extended to Tuesday, February 9, 11:59pm."),
    ("? 02-19 23:59", "Assignment 4 released", "Assignment 4 is out!\n- Topic: linked lists\n- Weight: 6%\n- Due: Friday, February 19 at 11:59 PM\n- Submit on Crowdmark"),
    ("-", "Week 5 summary", "This week we finished recursion and started trees.\nNext week: more trees.\nReminder: Quiz 2 is on Tuesday, February 9."),
    ("Quiz 2 02-11 23:59", "Quiz 2 window", "Many of you had trouble logging in, so Quiz 2 will stay open until Thursday, February 11 at 11:59 pm."),
    ("Midterm 02-10 19:00 RCH 101", "Midterm location change", "Please note that the midterm will no longer be held in MC 4021.\nThe new room is RCH 101. The date and time have not changed."),
    ("-", "Practice problems", "I posted extra practice problems for the midterm. Solutions will follow on Monday, February 8."),
    ("Midterm cancelled", "Sad news", "Due to the illness of the instructor, the midterm on Wednesday has been cancelled. We will let you know how the marks will be redistributed."),
    ("? 02-17 14:30", "Guest talk", "Please write a one-page reflection on the guest talk. The reflection is due on February 17 at 2:30 pm."),
    ("-", "Tutorial this week", "Tutorials this week will go over A2 and prepare you for Quiz 2."),
    ("? 02-05", "Project groups", "Groups of four! Please sign up for a project group on LEARN by this Friday."),
    ("Project 04-06", "Project deadline", "After talking with the class rep, we moved the project deadline from April 2 to April 6."),
    ("-", "Assignment 3 FAQ", "Q: Can we use the standard library? A: Yes.\nQ: When is it due? A: Friday, February 5 at 11:59 pm, as stated on LEARN."),
    ("A3 02-06 23:59", "24h extension on A3", "Hi all,\nsince Crowdmark is down tonight, A3 is due 24 hours later than planned, on Saturday, February 6 at 11:59pm."),
    ("? 03-01", "Paper topic", "Choose a topic for your research paper and email it to me no later than March 1."),
    ("-", "Lab safety", "Before your first lab, read the safety notes. Labs run every week in ESC 149."),
    ("Final exam 04-20 12:30", "Final exam date", "The Registrar has changed the date of our final exam: it is now on Tuesday, April 20 at 12:30 pm."),
    ("-", "Final exam format", "The final exam is closed book. It has 40 multiple choice questions and 4 long answer questions."),
    ("? 02-08", "Class test on Monday", "As discussed in class, there will be a short in-class test on Monday, February 8. It covers chapters 3 and 4."),
    ("-", "Solutions to Quiz 1", "Quiz 1 has been marked. You can pick it up in my office hours, Thursday 1-2 pm."),
    ("A3 changed", "A3", "There was a mistake in question 4, so I will give you a few more days to finish A3. I will post the new deadline tomorrow."),
    ("Quiz 2 changed", "Quiz 2 on hold", "Quiz 2 is postponed. More details to come."),
    ("? 03-10 | 03-11", "Presentations", "Group presentations will take place on March 10 and 11. The order is posted on LEARN."),
    ("-", "Classes online on Friday", "Because of the snowstorm, Friday's class will be online. The link is on LEARN."),
    ("? 02-26 17:00", "Extra credit", "For extra credit you can hand in a summary of one of the papers. Deadline: February 26, 5 pm."),
    ("-", "Lecture moved online", "The lecture on February 4 is moved online. Assignment 3 is still due on February 5."),
    ("Midterm 02-10 19:30", "Midterm starts later", "Because of the bus strike the midterm on February 10 will start half an hour later, at 7:30 pm."),
    ("? 02-12 12:00", "Conflict form", "Students with a conflict on the final exam have to fill in the conflict form by Friday, February 12, 12:00 pm."),
    ("-", "New TA", "Please welcome our new TA, who will run the tutorials from February 8."),
    ("Quiz 2 02-16", "Changes to the schedule", "Quiz 2: moved to February 16\nLecture 9: moved to RCH 301\nReading week: no change"),
    ("-", "Assignment 3 submission", "To submit Assignment 3, upload one PDF per question to Crowdmark. You can resubmit as often as you like until the deadline on Friday."),
    ("? 03-22 23:59", "HW 6", "HW 6 has been posted and will be due Monday, 22 March at 11:59 pm."),
    ("-", "Seminar", "The department seminar on February 11 at 4 pm is open to undergraduates."),
    ("-", "Marks", "The marks for A2 will be up by Friday. If you have questions about your mark, come to office hours before February 12."),
    ("? 02-10", "A2 regrade requests", "If you think your A2 was marked wrongly, send me a regrade request by February 10."),
    ("? 02-24", "Reading week homework", "Over reading week, please do the reading quiz for chapter 6. It closes on February 24."),
    ("A3 02-05 12:00", "Correction", "Sorry for the confusion! Assignment 3 is due at noon on Friday, February 5, not at midnight."),
    ("-", "Midterm coverage", "The midterm on February 10 covers lectures 1 to 9. The formula sheet is on LEARN."),
    ("-", "Study session", "The student society runs a study session for the midterm on Sunday, February 7 at 2 pm in MC 2034."),
    ("? 02-15", "Bonus question", "The bonus assignment is optional and due February 15."),
];

/// The sentences that are kept of one.
fn lines(posts: bool, title: &str, text: &str) -> Vec<Line> {
    let (on, title) = posted(title);
    if posts {
        let from = format!("Announcement, {}", on.format("%b %-d"));
        let line = |text: String| Line {
            posted: Some(on),
            ..Line::new(text, from.clone())
        };
        dated::post(title, text, on, winter()).into_iter().map(line).collect()
    } else {
        let kept = dated::lines(title, text, winter());
        kept.into_iter().map(|l| Line::new(l, title)).collect()
    }
}

/// What the app asks about it, in the words of the lists above.
fn asked(posts: bool, title: &str, text: &str) -> String {
    let lines = Lines::from([(COURSE.to_owned(), lines(posts, title, text))]);
    let all = own::view(&merge(known(), vec![]), &[], &lines, winter());
    let day = |day: &NaiveDate, time: &Option<String>| {
        let time = time.as_ref().map(|t| format!(" {t}")).unwrap_or_default();
        format!("{}{time}", day.format("%m-%d"))
    };
    let mut found = vec![];
    for e in &all {
        for t in &e.told {
            let days: Vec<String> = t.days.iter().map(|w| day(&w.day, &w.time)).collect();
            let what = match () {
                _ if t.cancelled => "cancelled".to_owned(),
                _ if days.is_empty() => "changed".into(),
                _ => days.join(" | "),
            };
            let room = t.room.as_ref().map(|r| format!(" {r}")).unwrap_or_default();
            found.push(format!("{} {what}{room}", e.title));
        }
        if let Some(need) = e.need.as_ref().filter(|n| n.noted.is_empty()) {
            let days: Vec<String> = need.days.iter().map(|s| day(&s.day, &s.time)).collect();
            found.push(format!("? {}", days.join(" | ")).trim().to_owned());
        }
    }
    if found.is_empty() {
        "-".into()
    } else {
        found.join(" + ")
    }
}

/// Every one is asked about as it should be, and nothing else is.
#[test]
fn what_is_asked() {
    let mut wrong = vec![];
    for (what, posts, list) in [
        ("Announcements", true, POSTS),
        ("More", true, MORE),
        ("Long", true, LONG),
        ("PDFs", false, PDFS),
    ] {
        let (mut right, mut dropped, mut needless, mut other) = (0, 0, 0, 0);
        for (expected, title, text) in list {
            let is = asked(posts, title, text);
            match (is == *expected, *expected == "-", is == "-") {
                (true, _, _) => right += 1,
                (_, true, _) => needless += 1,
                (_, _, true) => dropped += 1,
                _ => other += 1,
            }
            if is != *expected {
                wrong.push(format!(
                    "{expected:26} is {is:26} {title}: {}",
                    text.replace('\n', " / ")
                ));
            }
        }
        println!(
            "{what}: {right} of {} right, {dropped} dropped, {needless} needless, {other} other",
            list.len()
        );
    }
    assert!(wrong.is_empty(), "{} are wrong:\n{}", wrong.len(), wrong.join("\n"));
}
