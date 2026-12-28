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
- typed events also read ranges ("7-9 pm") — cost: "7-9" in a title without am/pm stays text.
- autoplanner's old database upgrades left out — new app, no old data — cost: autoplanner edits are not carried over.
- event undo sets the old text again under the same id — cost: none.
- "A3", "HW2" count as names of work — cost: a sentence with such a code can be read as that item.
- sign-ins stand under To do but are not in "left today" — cost: count is 1 lower than the number of rows.
- exams have no checkbox, they are over when their time is — cost: can't be ticked early.
- Money and Relationship nav and calendar filters come with their own plans — as the plan says for nav — cost: Calendar shows 2 filters for now.
- Later shows 5 and "Show all" — cost: one more press.
- pressing a school item in Calendar opens it in place instead of going to School — keeps the day in view — cost: differs from the plan.
- screens were written before their browser tests, against the mockups, then tested — cost: those tests weren't seen failing first; the one fault they found (undo of several edits) was fixed test-first.
- several fields saved at once are one change (`change_together`) — undo keeps one step — cost: none.
- a submission seen once counts for good, even if LEARN stops listing it — cost: something taken back shows as done until unticked.
- the probe runs from the development window's console, not from a button — cost: a line to paste.
- RBC and CIBC columns are from general knowledge, not a real file — anything else is refused — the reader needs a fix if wrong
- typed lines travel in `saved` and the note has its own command — undo and the calendar already follow `saved`, and typing must not be overwritten by a refresh — small rework if wrong
- "Birthday", "Bday", "Anniversary", "Valentine", "Christmas" repeat yearly without saying so, others need "every year" — as in the mockup — one missed or extra repeat if wrong
- reminders for dates are 7 days before and the evening before, changeable in Settings — spec only says "set per item"; the bell is per item — a slider to move if wrong
- alert text has the date's name, as "Birthday tomorrow" — spec hides only money — visible on a locked screen if wrong
- Money opens with a PIN, no Touch ID yet — Touch ID can only be built and tried on a Mac — cost: typing 4 digits.
- a forgotten PIN means deleting Money's data — nothing else could prove who it is — cost: importing and typing again.
- the savings account holds the term savings, goals and emergency fund together; what it can't cover is taken from "Left to spend" — cost: a wrong figure if goals are kept elsewhere.
- a bill due before the chequing balance was last typed counts as paid, and unpaid ones are shown for 30 days — cost: a missed bill can look paid after retyping the balance.
- a payday is every two weeks from the one typed, none before it, and Friday if it falls on a weekend; without one, every other Friday from the start of the term — cost: other pay schedules don't fit.
- terms that aren't planned are guessed as work after study with the last such costs, and are never called short — a guess counts no job — cost: the graph far ahead looks low.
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
- portrait only, Android 9 or later.

Tried on a simulated phone (Android 14): joining, changes both ways, the PIN, the back button, an alert with the app closed, the alarm after a restart, and a change from the laptop while the app is closed. It could make no pictures, so how it looks was checked in a browser of the same size. Not tried: the camera, a finger, the keyboard, a real phone's battery saving, and how fast it is. `docs/phone-check.md` covers those.

## Small faults left

- choosing a file for longer than a minute locks Money, and the file has to be chosen again
- in a narrow window the spending bars are short
- pressing "Change" for courses in Settings drops unsaved alert settings without asking
- closing the window to the menu bar was not tried on a real desktop
- switching a bell on for a date less than 7 days away shows its alert at once
