# Decisions made while building

Each with why, and what it costs if it is wrong.

- day::items takes entries, lessons and events instead — cost: none
- build it, leave the run for the user; Tasks 5-7 built against LEARN's published format — cost: readers may need fixes after the probe
- Tasks 5, 6, 8, 9 and 10 (the Rust half) are built before Task 3's screens — the screens then have real data to show, and nothing in them depends on Task 3 — if wrong, only the order of commits is odd.
- PDFs are read with the app's own binary started as a reader, and the test binary does the same — matches the plan's 'separate short-lived process' — cheap to change.
- Entry.from already says where a question is from, so Need.from was not added — nothing is lost.
- totals and categories on LEARN's grade page are left out, and an average is not shown if weights pass 100% — they would count marks twice — if wrong, a course shows no average.
- 'No longer listed' is only said of things still ahead — LEARN's calendar drops old ones by itself — if wrong, a removed past item isn't marked.
- updates about a course begin at its second check — the first time everything in it is new — if wrong, a newly ticked course is silent once.
- Delete everything empties the database and sign-ins but keeps the key in Keychain — the file stays encrypted and the app keeps running — costs nothing if wrong.
- the marks alert says 'graded', not the mark — it shows on a locked screen — one line to change.
- `Update` keeps title, detail and new date itself — the entry can be gone later — cost: a little repeated text.
- `days(from,to)` instead of `day(day)` — the month needs all of them at once — cost: none.
- alerts for several things at one time are put together — fewer pop-ups — cost: one alert names several items.
- typed events also read ranges ("7-9 pm", "7-9") — cost: "chapters 7-9" without its word would be read as a time.
- autoplanner's old database upgrades left out — new app, no old data — cost: autoplanner edits are not carried over.
- undoing an event brings back the whole event with its day, also one that was moved or skipped — cost: none.
- "A3", "HW2" count as names of work — cost: a sentence with such a code can be read as that item.
- sign-ins stand under To do but are not in "left today" — cost: count is 1 lower than the number of rows.
- exams have no checkbox, they are over when their time is — cost: can't be ticked early.
- Money and Relationship nav and calendar filters come with their own plans — as the plan says for nav — cost: Calendar shows 2 filters for now.
- Later is shown by weeks ("Feb 15-21, 2 due, 7%"), with every exam by name — a list of 5 hid a bad week — cost: one press to see a week's items.
- pressing a school item in Calendar opens it in place instead of going to School — keeps the day in view — cost: differs from the plan.
- screens were written before their browser tests, against the mockups, then tested — cost: those tests weren't seen failing first; the one fault they found (undo of several edits) was fixed test-first.
- several fields saved at once are one change (`change_together`) — undo keeps one step — cost: none.
- a submission seen once counts for good, even if the site stops listing it: LEARN, Crowdmark's hand-in time, a quiz that LEARN calls completed, or a mark — cost: something taken back shows as done until unticked.
- the probe runs from the development window's console, not from a button — cost: a line to paste.
- RBC and CIBC columns are from general knowledge, not a real file — anything else is refused — the reader needs a fix if wrong
- typed lines travel in `saved` and the note has its own command — undo and the calendar already follow `saved`, and typing must not be overwritten by a refresh — small rework if wrong
- "Birthday", "Bday", "Anniversary", "Valentine", "Christmas" repeat yearly without saying so, others need "every year" — as in the mockup — one missed or extra repeat if wrong
- reminders for dates are 7 days before and the evening before, changeable in Settings — spec only says "set per item"; the bell is per item — a slider to move if wrong
- alert text has the date's name, as "Birthday tomorrow" — spec hides only money — visible on a locked screen if wrong
- Money opens with a PIN, no Touch ID yet — Touch ID can only be built and tried on a Mac — cost: typing 4 digits.
- a forgotten PIN means deleting Money's data — nothing else could prove who it is — cost: importing and typing again.
- the savings account holds the term savings, goals and emergency fund together; what it can't cover is taken from "Left to spend" — cost: a wrong figure if goals are kept elsewhere.
- a bill due before the chequing balance was last typed counts as paid, and unpaid ones are shown for 30 days — most bills pay themselves — cost: a missed one can look paid after retyping the balance. Card minimums and tuition stay until they are ticked or in a statement.
- a payday is every two weeks from the one typed, none before it, and Friday if it falls on a weekend; without one, every other Friday from the start of the term, and none in the first two weeks of a new job — cost: other pay schedules don't fit.
- terms that aren't planned are guessed as work after study with the last such costs, marked as a guess, and never called short — cost: the graph far ahead can be wrong in both directions.
- the first and last day of a term can't be edited — they are the university's — cost: a co-op that starts late.
- Calendar and alerts say only "Bill due", "Payday" or "Trial ends" — no names or amounts on a locked screen — cost: a look at Money to see which.
- spending can be added on Today without the PIN and taken back for 10 minutes; Today never gets an amount back — cost: someone at the open laptop could add an entry.
- spending added without an account is taken from chequing until a statement shows another account paid — cost: chequing looks lower until then.
- the calculator has a category to choose — the mockup had none, and an entry needs one — one line to remove.
- the "for next term" slider of the mockup is a progress bar — what is set aside follows from the plan — cost: it can't be overridden.
- the Money screens were written before their browser tests, against the mockups — cost: most weren't seen failing first; the faults found after that were fixed test-first.

## Sync and phone

- sync was built before the phone test — it stays whichever way that test goes — cost: none.
- the service is one small program per person, and the first device to set it up owns it — no accounts to run — cost: someone who knows the address before that could take it; deploying again fixes it.
- removing a device removes all others and changes the recovery code — a removed one still knows the old key — cost: the ones that stay are added again.
- the PIN is the same on every device, sent as a closed hash — cost: whoever has the key and much time could guess a short PIN.
- forgetting the PIN on a synced device deletes Money there only, and stops its sync — otherwise it would be a way around the PIN.
- showing the QR code or the recovery code needs the PIN — both let someone into Money.
- file texts and the student number don't travel; what checks collect only keeps its latest state.
- a device that joins drops the school data it collected itself, and takes what is there.
- devices ask every 15 seconds while you look and after 2 seconds of an edit, instead of staying connected — cost: up to 15 seconds behind.
- "Delete everything" leaves the other devices alone.
- quick buttons start without amounts and are the same on every device.
- the phone doesn't collect from school or read bank files.
- the phone keeps one alarm, for the next alert, and works out the rest when woken — cost: none known; Android may hold it back up to 9 minutes in deep sleep if another alert just showed.
- the phone looks at least once a day, and every 15 minutes with a network if Android allows.
- alerts about changes wait until the quiet hours end.
- a finger opens Money only after the PIN was typed on that phone, and again after the PIN changes.
- the phone trusts Mozilla's list of certificates instead of Android's — Android's can't be asked while the app is closed — cost: the list only changes with a new build.
- nothing is taken out of the phone app to make it smaller — libraries look some of their classes up by name. Without them the app closed at its start and the scanner couldn't have worked, and only in the finished build, not in the one for developing — cost: about 14 MB.
- portrait only, Android 9 or later.

Tried on a simulated phone (Android 14): joining, changes both ways, the PIN, the back button, an alert with the app closed, the alarm after a restart, and a change from the laptop while the app is closed. It could make no pictures, so how it looks was checked in a browser of the same size. Not tried: the camera, a finger, the keyboard, a real phone's battery saving, and how fast it is. `docs/phone-check.md` covers those.

The finished builds were started too, not only the ones for developing: on the simulated phone the start, the scanner's camera, an alert with the app closed, and Money after a restart; on a Linux desktop the set-up, Today, and Money with a PIN after a restart. Before a phone app is handed out, its finished build has to be started once.

## Money, after the review

Six reviewers tried the app as its user. In Money the figures were right one by one, but did not add up to a plan. What was decided:

- on every payday all the money in chequing gets a purpose, in the order of the design: bills and minimums, this budget, the next study term, extra on the cards, the emergency fund. The same function does it for today and for every payday ahead, so that the plan and the graph can't disagree — cost: a change to the order changes everything at once.
- "Left to spend" is what is left of that. Ticking something off never changes it; only spending does — tested with thousands of random planners.
- what is bought with a card comes off "Left to spend" as "On cards", and is paid back in full on the next payday, in a study term too, where savings cover it — otherwise a card is a way around the budget — cost: someone who pays the card at once sees it for a moment as both.
- there are two calculations: a sure one, for what is short and for the next payday, and a hoped one that counts unconfirmed OSAP and jobs, for the debt-free date and the graphs. What is only short until something is confirmed is said in black, not red — cost: the graph is too hopeful if a job falls through.
- a minimum is paid on its day, and the extra goes beyond it. A tick on a card asks how much it was — paying more than the minimum is the point.
- in a work term, savings pay what the next pays can't before the budget is cut.
- a typed balance is proof by its amount, never by its day. Card minimums, rent and pay stay until they are ticked, in a statement, or seen in the amount; only bills that go out by themselves are taken by their day. Nothing is asked about the time before the first balance — cost: who never ticks has a list of late payments to go through, which is better than a missed one that disappears.
- typing a balance changes nothing but the difference: what is missing in chequing since the payday was spent. So a balance that is right changes nothing, and tested with thousands of random planners.
- something ticked late, or a purchase written for an earlier day, isn't taken off again if a balance typed in between shows it (nine tenths of it). A quick tap for today always counts.
- a pay counts as come if it is ticked, if at least half of it came in within 5 days, or if a balance typed from its day on has at least a tenth of it beyond what is known. On the 4 days before, the balance must have about as much as the pay (half to one and a half). After more than two weeks without a balance any difference will do. "Pay" can be ticked from 5 days before — cost: if nine tenths of a pay were spent before the balance was typed, it stands as "Late" until it is ticked.
- paydays of the last 30 days on which nothing was done are caught up at once.
- "Left to spend" is never more than chequing has after its bills. If chequing can't pay what is due before the next pay, "From savings" is offered with the amount. It isn't counted on before it is ticked, and never takes what is for goals or the emergency fund — cost: it is red until the pay or the move is ticked.
- who waits for a late pay sees the bills of the next 5 days as due now, since they can't count on that pay.
- what was saved for a goal isn't spent a second time. "Bought" at the goal asks for the price and the account, and finds the purchase if it is there already. The money then comes "From savings", also if it was bought with a card; what it cost beyond that comes off "Left to spend" — cost: a purchase without "Bought" makes "Left to spend" red although the money is there.
- goals and the emergency fund get their part of what goes to savings, whether it is ticked, typed as a transfer, or read from a statement. The next term comes first. If a transfer is deleted, they give it back — cost: a statement only does this for the last payday; for earlier ones the amount is typed.
- a card with a minimum needs its due day. It isn't filled in with the 1st.
- goals are "too much" when they take more than half of what there is to spend.
- a new term is asked about 5 weeks before it starts, not 2 — tuition can be due before the first day. In a planned work term the study term after it is asked for at once, since saving for it has begun.
- tuition is due on a day that is typed, or on the first day of the term. It is paid from savings, not from the pay — cost: without the day, the plan can be some weeks late.
- OSAP grants and loans are typed apart. Loans are a debt of their own, never mixed with the cards.
- "Paid off by" is the last term, and counts as a study term until you say otherwise. No study term is saved for after it, so a wrong one makes the plan too hopeful — cost: two study terms in a row elsewhere are only asked about 5 weeks before.
- a chosen payment on the cards never counts more than there is. Only the slider that was moved is kept; the other stays automatic.
- a balance is dated. It turns red on the 7th day for chequing and cards, so that each weekly check-in names it, and after 5 weeks for savings and loans.
- money that comes in is asked about like any other if nobody knows what it is: a refund belongs to what it was spent on.
- the check-in covers Monday to Sunday and stays from Sunday until it is done; the tax return stands from March 1 until it is filed — cost: one box more on the Overview.
- importing asks about an entry of your own that is within 3 days and nearly the same amount ("Logged as $46": "Same one" or "Not this"). Without an answer it counts as the same — cost: two real purchases become one, until you say so.
- entries of your own that the statement doesn't have are listed, and stay unless you delete them.
- an import ends with the balance that the bank shows. What you type there is the last word.
- the bank's own words, such as "CONTACTLESS INTERAC PURCHASE", don't count when a category is learned from a name.
- a late card payment or tuition alerts every day, for up to 30 days. Late bills don't — cost: a bill that really failed is only red in the app.

## School, after the review

What the reviewers found in School, Today, Calendar and the alerts was of one kind: something was dropped or guessed without a word. What was decided:

### What is read

- a sentence about a thing stands on that thing, and changes nothing by itself. Tried on 40 long made-up posts that were written before: 36 right, 4 with a wrong day, none lost — cost: read the words before pressing the day.
- a sentence counts as known only if the item already has the new date. A cancellation is always asked.
- "Only midterm" means that no other numbered midterm is in that course.
- a term in a title is dropped ("Midterm F26" is "Midterm") — cost: a practice exam with a date shows as "Two dates".
- names are joined in two steps: the exact name first, then without its topic, section or "submission", and that only if each site has it once. Homework 3 and Assignment 3, Test 1 and Midterm 1, or a lab and its report stay apart — cost: some things stand there twice.
- marks are matched by the exact name only. They tick something off once its due date is over, and a mark of 0 never does — cost: a tick comes later than it could.
- a weight: yours first, then LEARN's, then the outline's. "Best 4 of 5" and "20% or 30%" count for none.
- entries typed into LEARN's calendar: names of work are taken, classes and what is given out are left out, the rest is asked. More than five of these in one course are taken for the topics of its classes and stand in Sources — cost: a course whose teacher types much has to be looked at once.
- up to three old dates in a course are asked singly, more become one line ("Old dates: CS 241").
- "Not listed" is said only if the site was really read, and not of what is done.
- if LEARN closes something before the date that another site gives, it stands at the closing time, unless the date is yours or it is a test.
- a question whose days all lay before the site was first read isn't asked.
- a course whose outline gives no class times counts as one without classes.
- a row of an outline with a day for each of several ("Labs 1 to 4: Jan 20, Feb 3, ...") becomes one item per day, each with its name. A day within 3 days of one that a site lists is that one. A day stays used when its item is moved or deleted, and "No more dates" puts the rest away — cost: a row that means something else is pressed away once.
- a count in brackets ("Quizzes (5)") is no number of a quiz.
- an announced time doesn't push out the day of the outline: the two stand beside each other until one is chosen.
- a room from Odyssey belongs to its own day. If the exam is on another day, the room isn't taken along.

### What is shown

- two dates that read the same are no question, even if the exact minute differs.
- what is over a week late stands below and no longer counts in the big number; the head still says "n late" — otherwise one lost lab spoils every day.
- a test without an end counts as an hour, to find two at the same time.
- an exam that may be on another day stands on each of its days: on Today, as the next exam, and in the month with a question mark. Of work, only a day that is sooner does. Any other unconfirmed day has no mark in the month, only a row in the list of that day.
- the topics of classes and what only closes are no second, unconfirmed row on a day.
- one row names a common cause ("School, No connection") instead of one for each site.
- a late card payment or tuition stands under To do on Today, in red, without an amount. "Money" opens the lock.
- an exam of your own needs a time.
- something deleted within a minute of being typed isn't listed under Deleted.

### What is typed into the Calendar

- "7:30" follows the word beside it: morning words mean am, evening words pm. "07:30" and "19:15" are 24-hour times.
- what isn't understood ("every 8 hours", "in 2 weeks", "2/12") stays as words on the day that is open, and the message names that day.
- moving a weekly event moves that one day.

### Alerts and sync

- sign-ins, sites that weren't read and sync that stopped are one alert a day, not in quiet hours, not in the first 6 minutes after waking, and not outside the term.
- something found at night and due within an hour of the end of quiet hours is said at once.
- a day that isn't confirmed has the same alerts as any other, and they say "Two dates" or "Not confirmed" — cost: an alert too many for an exam that didn't move.
- something due in "the week of March 1" alerts on the first of those days, not on each. After the last exam, old dates and sites that weren't read are silent.
- when two rows turn out to be one item, a tick or a deletion on only one of them doesn't count for the other — cost: it has to be ticked again. If they were one item already when a device that was offline ticked it, the tick stays.
- the summary comes at the time you chose, also in quiet hours.
- on the laptop sync counts as stopped after 2 days and three failed tries in a row, on the phone after 2 days.
- two records of one item that exist already are not joined; the first one counts.
- both devices must have the same version. An older one drops what it doesn't know (worth, mark, "Exam") when it changes the same item.

### Setting up, and damaged data

- "Skip" takes the suggested term. "No courses" travels to the other device, "Not used" stays on the laptop.
- "Open at login" is switched on at the end of setting up — alerts need the app to run.
- a damaged file is put aside as "planner 2027-02-04.db", never deleted, and only after "Recovery code" or "Start over" has worked.
- a file without its key counts as damaged, and so does a key without its file — cost: deleting only the app's folder shows that page once.

## Motion

All of it is in `src/motion.tsx`, and the windows and the parts of a screen in `src/theme.css`.

- nothing waits for a motion, except the lock, which opens for 0.2 seconds: what is new is there at once and can be pressed, and only a copy of the old one is covered or slides out.
- most is over in about a third of a second, graphs and counting figures take 0.45 when they are first seen, and the tick on a quick button 0.7.
- graphs, bars and figures play once after the app is opened, and then only when they change.
- figures from Money are forgotten when it locks, so one that changed meanwhile doesn't count.
- a system that asks for less motion gets none at all.
- what is interrupted goes on from where it is: a second press during the sweep, the tabs, the months and the lists never jump back.
- all that a mouse can press answers it, which a test checks on every screen. Buttons fill up behind a diagonal (`wipe`), names get a line (`under`), lines to type in are underlined (`drawn`) and icons move (`moves`). A finger leaves none of it behind.
- what closes keeps what it said and takes nothing more, so Enter pressed twice saves once.

## Small faults left

- choosing a file for longer than a minute locks Money, and the file has to be chosen again
- pressing "Change" for courses in Settings drops unsaved alert settings without asking
- closing the window to the menu bar was not tried on a real desktop
- switching a bell on for a date less than 7 days away shows its alert at once
- a key that Android's key store has lost still ends the phone app at its start; joining again after deleting the app's data brings everything back
- on the Mac the app can't tell that notifications are switched off
- the phone gives no alert if its file can't be read; the app says it when opened
- a file damaged only in Money's part isn't noticed at the start
- a class schedule that can't be read isn't told apart from none
- weekly lines of an outline without "due" ("Online quiz every Monday before 11:59 pm") aren't asked about
- a LEARN quiz that isn't in the course's Content with a date is ticked only by its mark
- only Courses says that a course is gone, Today doesn't
- questions from PDFs stay on the laptop
- both devices show every alert
- typed events have no alerts
- a goal's "saved" typed on both devices while apart keeps only the later one
- a cancelled lab can leave its report standing as due
- a purchase on a card that nobody wrote down or read from a file isn't in "On cards"
- a bill on the same day as "From savings" can go out first, and chequing is short by a few dollars for some hours
- with rent of your own, "Savings at end" is a little too low early in a term
- budget lines say what is left of the budget, although goals come out of the same money
- tuition that is paid straight from savings and also typed by hand counts twice, until the import asks and one is deleted
- a pay that a typed balance already showed on one device and that is ticked on the other before they sync counts twice, until one is deleted
