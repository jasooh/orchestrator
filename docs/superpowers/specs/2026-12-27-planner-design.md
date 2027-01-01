# Planner: design

Status: approved 27 December 2026, with one change: the desktop app is built first (You).

**You** = decided by you. **Proposal** = filled in by Claude; change any of them.

## 1. What it is and why

A private planner for one Waterloo co-op student, on a Mac laptop and an Android phone. It gathers school deadlines by itself, plans money around 4-month work and study terms, and keeps relationship dates and notes. One glance at Today should answer "what do I do now?"

**It works if:**
- a deadline posted on LEARN reaches the phone without anyone typing it
- each work term sets aside the next study term's costs, and the rest pays down the cards
- both devices show the same thing, and both work offline

**It fails if:**
- it shows a guessed date as if it were certain
- a check breaks and nothing says so
- money shows up on a screen someone else can see
- entering things becomes a chore

**Not included:** past terms, AI, iPhone or web versions, other users, moving money, bank logins, submitting anything to a school site, debt counselling suggestions. The co-op auto-applier comes last and gets its own design.

## 2. Build order (You: desktop first)

| Step | What | Done when |
|---|---|---|
| 1 | Desktop: base, Today, School, Calendar, Settings | You use it for a week of term |
| 2 | Desktop: Money | A real statement imports and the plan matches your own numbers |
| 3 | Desktop: Relationship | Dates and notes save and remind |
| 4 | Throwaway phone test | Every line in section 4 passes, or we switch to plan B |
| 5 | Sync and the phone app | Both devices show the same thing, and work offline |
| 6 | Auto-applier | Separate design |

Each step gets its own build plan. Until step 5, alerts appear on the laptop, and only while it is awake.

So that sync can be added without a rebuild, every edit is recorded from step 1 as a change: which item, which field, new value, when, which device. Shared rules stay in a Rust core with no Mac-only code.

## 3. Approaches considered

| | Trade-off |
|---|---|
| **A. Tauri on both (picked by You)** | One app, most Rust. Android is the risk. |
| B. Tauri laptop, Expo phone | Safer phone, but screens built twice. **This is the fallback.** |
| Website-style phone app | Ruled out: weaker alerts and locking. |

## 4. Step 4: phone test

A throwaway app on your real phone, with made-up data. None of its code is kept unless you say so.

| Test | Pass |
|---|---|
| Typing | The keyboard never covers the line being typed, in a list or in notes |
| Scrolling | Today and a money graph scroll without visible stutter |
| Fingerprint | Unlocks; PIN works when fingerprint is off |
| Alerts | 5 scheduled alerts arrive within 1 minute with the app closed, and again after a restart |
| Background updates | A change made elsewhere arrives and schedules an alert with the app closed, within an hour, on battery |
| Encrypted storage | The database opens with a key held by Android |

If typing, alerts or background updates fail and can't be fixed in a few days, the phone app becomes Expo. The laptop app, school code, database layout and sync service stay.

Check at this step: Android's newer rules for apps installed outside the Play Store, and whether they apply to a personal app. The phone's model and Android version are needed here.

## 5. How it fits together

```
LEARN, Crowdmark, Odyssey, outlines        bank CSV files
              |  read only                      |
              v                                 v
        LAPTOP (Tauri) ---- does all collecting and importing
        full database
              |  encrypted changes
              v
        CLOUDFLARE ---- stores data it cannot read
              |
              v
        PHONE (Tauri) ---- full database, schedules its own alerts
```

- **Shared Rust core:** dates, merging, money rules, alert planning, encryption, sync. Used by both apps.
- **Laptop only:** sign-in windows, school checks, PDF reading, CSV import.
- **Phone only:** quick spending buttons, alert scheduling, background updates.
- **Screens:** React, Tailwind and shadcn, matching the mockups "Planner, first version". One set, with laptop and phone layouts.
- **Database:** SQLite on each device, encrypted, with the key in the Mac Keychain or Android Keystore (Proposal).
- **Code:** a new **private** repository. The scrapers are copied from autoplanner, never the other way round. Real course pages stay out of git.
- **Time:** stored in UTC, shown in Toronto time. **Money:** stored in whole cents.

## 6. Sync (You: encrypted, through Cloudflare)

- Every edit is saved locally first, then sent as an encrypted change: which item, which field, new value, when, which device.
- Cloudflare holds only encrypted changes, their order, their size and which device sent them. Keys never leave the devices.
- Changes to different fields both apply. For the same field, the latest wins and the older value stays in history.
- Notes count as one field per note. If both devices edited the same note offline, the older version is kept and can be restored (Proposal).
- Deletes sync like any edit and can be undone for 30 days (Proposal).
- **Adding the phone:** the laptop shows a QR code; the phone scans it.
- **Recovery code:** shown once at setup, to write down. It restores everything on a new device. Losing both devices and the code loses the data.
- **Lost phone:** Remove on the laptop. That phone can no longer connect, a new key is made, and the cloud copy is replaced under it. Data already on that phone stays there, behind its own lock.
- **Never synced:** school sessions, bank files, account numbers.
- The first sync of a device sends everything it holds. What is switched off is off on every device.
- An item has the same number on every device, so edits made apart come together.
- If it stops for 2 days, Today says "Not synced since Thu 4" with the reason, and so does the daily alert.
- Until sync is set up, Settings says "No copy".
- **When:** seconds after an edit, on opening, and in the background on the phone. Android allows about every 15 minutes at best.

## 7. School

This term only, read only (You).

### Reused from autoplanner
Sign-in windows that never see the password; LEARN courses, assignments, quizzes and calendar; Crowdmark; Odyssey exams with rooms and seats; outline dates and weights; class times from outlines; merging with your edits kept separate. Autoplanner already runs on a Mac.

### New (You: all five)
| Gap | Behaviour |
|---|---|
| Announcements | Read new ones; pick up dates and changes |
| Linked PDFs | Open PDFs on course pages; find dates. Scanned ones are listed as unreadable |
| Submissions | Mark LEARN assignments done once submitted |
| Grades | Collect released grades beside each item's weight |
| Background checks | See below |

The LEARN addresses for announcements, submissions and grades must be tried on a real account early, since Waterloo can switch any of them off. If one is off, that part says "Not available" and the rest carries on.

### Rules
- A date the app isn't sure of is asked about, with the site's own words and the day as a button. That covers "tentative", last year's dates, sentences with a date, and entries in LEARN's calendar that may be nothing to do. It stands in **Needs a date**, and as "Not confirmed" on its day, until you answer. The app never guesses.
- When two sources disagree about a date or a room, both show until you pick.
- Your edits win. If a site changes afterwards, you're told, and your value stays.
- An item or a course missing from its source is marked "Not listed", never deleted silently.
- Announcements and PDFs never change a date by themselves. What they say stands on the thing it is about ("Changed?", "Cancelled?" or the new day) until you answer.
- 12:00 am is the end of the day before: "Feb 5, 12:00 am" shows as Feb 4, 11:59 pm.
- What only closes stands on that day as "Closes".
- A weight that several share ("20%, Quizzes 1-5") counts for none of them alone. Worth, mark and "Exam" can be typed for anything.
- Handing in on LEARN or Crowdmark, a completed quiz, or a mark after the due date ticks an item off. Never a test.
- The same work under two names ("HW 4", "Homework 4") is one item if each site has it once. What may be other work stays apart.
- What you deleted can be put back. If it had no date, it comes back once a site gives it one.
- You choose your section once per term, on Today or in Settings. A day whose class times aren't known is never called free.

### Checks (Proposal)
- Every 4 hours while the laptop is awake, on opening, and on a Check now button. The app keeps running in the menu bar.
- Missed checks run when the laptop wakes. With the laptop off, nothing new is collected; alerts already on the phone still fire.
- An expired sign-in pauses that site, shows it in the app and alerts at most once a day. A new sign-in starts a check at once.
- A site that wasn't read for a day is named on Today with the reason and the day of its last check. Before the first check nothing is called done or free.
- Setting up can be skipped. A site can be "Not used", and a term can have no courses.
- The next term's courses are asked for once nothing of this term is ahead.
- Each source shows when it was last read. One failure never blocks the others or empties their data.
- Requests are spaced out and limited to uwaterloo sites and Crowdmark.

## 8. Alerts (You, all editable)

| Alert | When |
|---|---|
| Daily summary | 8:30 am, skipped if empty. Exams are named |
| Assignment | 2 days and 4 hours before |
| Worth 15% or more | Also 7 days before |
| Exam | 7 days before, the evening before, 2 hours before |
| Relationship date | 7 days before and the evening before, if its bell is on |
| Something changed | When the phone learns of it |
| Sign in again, a site not read for a day, sync stopped for 2 days | At most daily, together |
| Card payment | 5 days and 1 day before, on the day, then "late" every day for up to 30 days |
| Tuition | 2 weeks and 3 days before, on the day, then "late" the same way |
| Bill | 5 days and 1 day before |
| Trial | 1 day before |
| Purchase that you put off | On the day |
| Money check-in | Sundays, 6:00 pm |
| Tax return | March 1, a week before, and on the day |

- Quiet from 11 pm to 8 am. An alert that falls inside moves to 8 am, or to 10:55 pm the night before if 8 am would be too late (Proposal).
- Marking something done cancels its alerts.
- Alerts are scheduled on the phone, so they work offline. Exact times need one Android permission; without it they can run late, and Settings says so.
- Several at one time become one, with their times. Two of one name have their course.
- What is found in quiet hours waits for their end, unless it would be too late by then.
- With notifications switched off, the phone says "Notifications off" on Today, and what waited comes once they are on again.
- Money alerts read "Bill due", with no name or amount.
- A day that isn't confirmed has the same alerts. They say "Two dates" or "Not confirmed".

## 9. Screens

The mockups are the reference for layout and wording. Short labels only.

- **Today:** what's left today with progress, the rest of the day in order, next exam ("Exam today" on its day), updates, quick spending. Under To do also what needs you: a sign-in, a section to choose, something announced, "Card payment, Late". Then the next 7 days, what is late, and later by weeks with every exam. No balances.
- **School:** items, Needs a date, grades, updates, sources, done, deleted.
- **Calendar:** School, Relationship, Money and Events filters. The month names the course, and shows an exam first, with a question mark on each day that it may be on. Pressing a day shows classes, deadlines, events and free gaps in order. Events are typed: "Volleyball 7 pm weekly", "Yoga Tue/Thu 6-7", "Trip Feb 19-21". What is typed as due becomes an item. The message says the day and time that were read. An event can be moved, skipped once, or deleted.
- **Money:** Overview, Plan, Savings, Debt, Bills. Locked.
- **Relationship:** notes, watch-out list, dates with reminders.
- **Settings:** alert sliders with Save and Discard, devices, sign-ins, sections.
- Every "Calendar" link opens it on the day of what stands below the link.
- If the saved data can't be read, a page of its own offers "Try again", "Recovery code" and "Start over". The old file is kept.

**Lock:** fingerprint or Touch ID, PIN as backup. Locks again after 1 minute away (Proposal). Touch ID uses a community add-on, so PIN must work without it. Money is hidden from the phone's recent-apps picture (Proposal).

## 10. Money

### Getting data in
- CSV files from RBC and CIBC, imported on the laptop. The layouts are confirmed on your laptop with a real file; that file never leaves it. An unfamiliar layout is refused with a reason.
- You name each account. Account numbers are dropped on import.
- Importing the same file twice adds nothing. Two real purchases that look the same on one day both stay.
- Paying a card is a transfer, not spending.
- A quick entry is matched to the imported one by amount and date (within 3 days). Unclear matches are asked about, and entries that the file doesn't have are listed.
- An import ends with the balance that the bank shows.
- A typed balance counts by its amount, not by its day: what is missing was spent, and a payment that nobody ticked stays on the list.
- Categories come from rules that learn from your corrections. The rest go to "Needs a category".
- Repeating charges are suggested as subscriptions; you confirm.
- You enter card interest rates, minimum payments and due dates, because CSV files don't contain them.

### Terms
Each term is Work, Study or Off, with tuition and the day it is due, OSAP grants, OSAP loans, pay, and rent paid by you or by parents. OSAP and job income count as $0 until confirmed. The app asks about a new term 5 weeks before it starts (first planned as 2, but tuition can be due before the first day). OSAP debt is listed apart from card debt. The last term can be named ("Paid off by"): the plan then says what is owed at that point, and what the cards need a month to be paid off by then.

### Each payday, in this order
Work term:
1. Bills and card minimums, anything overdue first
2. This month's budget
3. The next study term's share: what's still needed, divided by the paydays left
4. Extra on the card with the highest interest rate
5. Emergency fund, once the cards are paid off

Study term: savings cover bills, minimums and the budget. In any term, "From savings" is offered when chequing can't pay what is due before the next pay.

"What's still needed" = tuition after OSAP + card minimums + subscriptions + rent if you pay it + budget for the term, minus what's saved. Study terms in a row are added together. A shortfall shows in red in every earlier term, with the amount.

### Budget and saving goals
- One monthly budget with lines you can add, such as food and dates. Spending counts against its line.
- Goals are typed: "Laptop $900 by Aug 20" becomes an amount per payday. No date means nothing is set aside.
- Goals come out of spending money, never card payments (Proposal). If they don't fit, the app says so. "Bought" takes the price from what was saved for it, not from spending money.
- **Left to spend** = chequing balance, minus bills and minimums due before the next payday, minus money set aside.

### Also
Purchase calculator (left to spend, per day, and days added to the debt), card payment alerts, warning on new card spending, weekly Sunday check-in, yearly tax reminder. The app never moves money; you tick payments off after making them.

## 11. Relationship

Rich text notes, a watch-out list, and dates typed like a list with reminders and yearly repeats. Shown on the Calendar. Not locked (Proposal).

## 12. Testing

- Money, dates, alerts, merging and sync are tested before their code is written.
- Site readers are tested on made-up pages. Tests never contact a real site.
- Sync is tested with two devices offline, edits in both orders, clocks that disagree, a lost phone and recovery.
- A test confirms the cloud copy contains no readable text.
- Screens are pressed through at laptop and phone size. From step 4, every step ends with a check on your real phone.

## 13. Risks

| Risk | Answer |
|---|---|
| Android is not good enough | Step 4, then plan B. Found late, but the laptop app is unaffected |
| Waterloo changes a site | That source shows an error; old data stays |
| Sign-ins expire often | Counted in step 1; checks pause and say so |
| Phone maker kills background work | Tested in step 4 on your phone |
| Latest-wins hides an edit | History keeps it |

## 14. Left to the builder

Library choices for PDF text, the notes editor and graphs; exact table layout; encryption library (well-known and maintained); language of the Cloudflare service (Rust preferred, TypeScript if Rust gets in the way); file structure.
