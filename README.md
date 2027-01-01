# Planner

A private planner for a University of Waterloo student. It collects school deadlines by itself, keeps a calendar, and holds notes and dates for a relationship. It also plans money by school and work term. An Android app shows the same and stays in sync.

The problem it solves: deadlines are spread over LEARN, Crowdmark, Odyssey and course outlines, and they move. Planner reads all four, puts them in one list, and says when something changed. Where a page is unclear it shows the page's own words and asks. It only ever reads those sites, and never submits or edits anything.

![Today](docs/screens/today-1360.png)

![Money](docs/screens/money-plan-1360.png)

<sub>Every picture and test here uses a made-up semester and made-up money.</sub>

## What works

| Part | What it does | State |
|---|---|---|
| Today | What is left today, the rest of the day in order, next exam, updates | Built |
| School | Every item, those that need a date, grades and targets | Built, not yet tried on a real account |
| Calendar | Month and day, events typed like "Volleyball 7 pm weekly" or "Yoga Tue/Thu 6-7" | Built |
| Relationship | Notes, a watch-out list, dates typed like "Birthday Sep 23" | Built |
| Settings | Alert times for school, money and dates, quiet hours, accounts, class sections | Built |
| Money | Left to spend, budget by term, card payoff, savings, bills, RBC and CIBC statement import, behind a PIN | Built, not yet tried on a real statement |
| Sync | Encrypted changes through a small Cloudflare service of your own | Built, not yet run on Cloudflare |
| Phone | The same screens on Android, one-tap spending, alerts with the app closed, fingerprint | Built, not yet tried on a real phone |

## The stack

| Tool | Its job here | Why this one |
|---|---|---|
| [Tauri 2](https://v2.tauri.app) | Puts a web page in a real app window and lets it call Rust | Uses the Mac's own browser engine, so the app stays small. Can also make an Android app |
| [Rust](https://doc.rust-lang.org/book/) | Rules, database, reading the sites | The compiler catches many mistakes, and the phone can use the same code |
| [React 19](https://react.dev/learn) and [TypeScript](https://www.typescriptlang.org/docs/handbook/intro.html) | The screens | Screens are functions of the data; types catch misspelt fields |
| [Tailwind 4](https://tailwindcss.com/docs) | Styling | Styles sit next to what they style |
| [Radix](https://www.radix-ui.com/primitives) | Dialogs, sliders, switches | Keyboard and screen reader behaviour is done. The look is ours, the way shadcn/ui does it |
| [TipTap](https://tiptap.dev/docs) | The notes editor | Bold and lists without writing an editor |
| [SQLite](https://sqlite.org/lang.html) with [SQLCipher](https://www.zetetic.net/sqlcipher/) | Storage | One file, no server, encrypted |
| [Cloudflare Workers](https://developers.cloudflare.com/durable-objects/) | Passes changes between laptop and phone | Free at this size, and it only ever holds what it cannot read |
| [Kotlin](https://kotlinlang.org/docs/home.html) | The little that only Android can do: the key, alarms, waking up | Android calls apps that way |
| [Vite](https://vite.dev/guide/) | Turns `src` into a page | Reloads at once while you work |
| [Playwright](https://playwright.dev/docs/intro) | Presses the buttons in tests | Tests what a person does, in a real browser |

## How it fits together

```mermaid
flowchart TD
    Sites["LEARN, Crowdmark, Odyssey, outlines"] -->|read only| Shell
    UI["src: the screens (TypeScript)"] -->|"invoke a command"| Shell["src-tauri: windows, sign-in, network (Rust)"]
    Shell -->|"answer, or an event"| UI
    Shell --> Core["crates/core: rules (Rust)"]
    Core --> DB[("Encrypted SQLite file")]
    Keychain["Mac Keychain or Android Keystore"] -->|key| Shell
    Shell <-->|closed changes| Cloud["cloud: Cloudflare service (TypeScript)"]
    Cloud <-->|closed changes| Other["The other device"]
```

| Folder | What it holds |
|---|---|
| `crates/core` | Every rule and the database. Knows nothing of windows, Macs or websites, so the phone can use it as it is |
| `src-tauri` | The app around it: sign-in, reading sites, background checks, alerts, and the commands |
| `src-tauri/gen/android` | The Android app around that: key, alarms, background sync, back button |
| `cloud` | The service that passes changes on |
| `src` | The screens |
| `test` | Presses the real screens with the real Rust code behind them |
| `docs` | [Design](docs/superpowers/specs/2026-12-27-planner-design.md), [build plans](docs/superpowers/plans), [decisions](docs/decisions.md), [mockups](docs/mockups) |

## Follow one click

What happens when you tick off an assignment. Open each file as you read; it shows how every part talks to the next.

1. **The checkbox** in [`src/parts/Tick.tsx`](src/parts/Tick.tsx) calls `change(entry, { done: true }, "A3 done")`.
2. **The shared state** in [`src/state.tsx`](src/state.tsx) sends it on, and shows the message with Undo once it worked.
3. **The bridge** in [`src/api.ts`](src/api.ts) runs `invoke("change", …)`. This is where TypeScript ends. Tauri turns the arguments into JSON and hands them to Rust.
4. **The command** `change` in [`src-tauri/src/lib.rs`](src-tauri/src/lib.rs) opens the database and starts a transaction, so that either everything is saved or nothing.
5. **The rule** `own::change` in [`crates/core/src/own.rs`](crates/core/src/own.rs) works out what your list looks like now. It touches no database and no clock, which makes it easy to test.
6. **The storage** in [`crates/core/src/store.rs`](crates/core/src/store.rs) writes it, and keeps what was there before for Undo.
7. **The way back:** the command answers with everything that is saved. React stores that, and every screen showing the item draws itself again.

Step 7 is a choice worth noticing. The screens never work out the new state themselves, so they can't disagree with the database. It costs a little speed, which doesn't matter at this size.

## Ideas to learn from it

**Keep what you were told apart from what you decided.** The table `deadlines` holds what the sites say, and `mine` holds your edits. The list on screen is both together. A new check replaces the first and can't touch the second. *See `own.rs`.*

**Say "don't know" instead of guessing.** A line like "due the week of February 22" becomes a question under Needs a date, not a wrong deadline. When two sites disagree, you see both. When a site couldn't be read, Today says so instead of looking empty. *See `suggest.rs`, `merge.rs` and `heard.rs`.*

**Keep rules free of the outside world.** Functions get the time as an argument (`now`) instead of asking the clock. A test can then be on any day, such as the one in March when the clocks change. *See `alerts.rs`.*

**Store time in UTC, show it in local time.** "11:59 pm in Waterloo" is a different UTC hour in winter and summer. *See `utc` in `own.rs`.*

**Never use fractions for money.** On a computer `0.1 + 0.2` isn't exactly `0.3`. Amounts are whole cents. *See `statement.rs`.*

**Refuse what you don't understand.** If a bank changes its columns, the whole file is refused with the line number. Half an import is worse than none. *See `statement.rs`.*

**Let someone else handle passwords.** Signing in happens on the site's own page in a window of its own. Planner only borrows the session afterwards, as a browser tab would. *See `sign_in.rs` and `session.rs`.*

**Give every part as little power as possible.** Only the main window may call commands, and only listed ones. The sign-in windows may call none. *See `capabilities/main.json`.*

**Put risky work in a separate process.** A broken PDF can crash its reader. The app starts a short-lived copy of itself to read each one, and stops it after 20 seconds. *See `pdf.rs`.*

**Write down each edit, not only the result.** Every change is recorded with its field, value, time and device. Sync is a matter of exchanging those lines, and the later one wins, field by field. *See `changes.rs` and `sync.rs`.*

**A service that can't read what it holds.** Changes are closed with a key that only your devices have. The laptop shows that key to the phone as a QR code, so it never passes through the service. *See `seal.rs`.*

**One place decides, however it is asked.** On a phone nothing runs while the app is closed. Android wakes it, and the same Rust function that alerts on a laptop says what to show and when to be woken next. *See `look` in `notify.rs`, and `Alerts.kt`.*

## Words you will meet

| Word | Meaning |
|---|---|
| Crate | A Rust package. This project has two |
| Command | A Rust function that the screens may call |
| Event | A message the other way, such as "a check found something" |
| Hook | A React function starting with `use`, which gives a screen its data |
| Transaction | Several database writes that succeed or fail as one |
| CSP | A rule for the window about what it may load. Here: nothing from the internet |
| Migration | Changing the shape of a database that already holds data |

## Try changing something

From easy to harder. Each has a test nearby to copy.

1. **A colour.** Change `--color-alert` in [`src/theme.css`](src/theme.css) with the app running.
2. **A repeating date.** Birthdays repeat every year. Add "graduation" in `lines::read` in [`crates/core/src/lines.rs`](crates/core/src/lines.rs), after adding a line to the test `a_line_is_a_name_and_maybe_a_date` and seeing it fail.
3. **New words for an event.** "Dentist tomorrow 9:15" works. Make "Dentist in 2 weeks 9:15" work in [`crates/core/src/typed.rs`](crates/core/src/typed.rs), starting with a line in the tests of [`events.rs`](crates/core/src/events.rs).
4. **A whole new command.** Add it in `src-tauri/src/lib.rs`, `src-tauri/build.rs`, `capabilities/main.json` and `src/api.ts`. If you forget one of the Rust lists, the test `the_window_may_use_every_command` says so.

Good first files, shortest first: `grades.rs`, `events.rs`, `day.rs`, then `Today.tsx`.

## Run it on a Mac

1. Install [Node](https://nodejs.org) 22 or later, [Rust](https://rustup.rs), and Apple's tools:

   ```bash
   xcode-select --install
   ```

2. In this folder:

   ```bash
   npm install
   ```

   ```bash
   npm run tauri build
   ```

3. Move `target/release/bundle/macos/Planner.app` to Applications and open it. It isn't signed, but as it was built on the same Mac it opens without a warning.
4. Setting up takes four steps: sign-ins, courses, first check, alerts. The sign-in windows are the real sites, and the app never sees a password. Every step can be skipped.
5. macOS asks for two things. Both are needed:
   - **Notifications**, at the end of setting up: Allow. Later on under System Settings, Notifications, Planner.
   - **Keychain** ("Planner wants to use your confidential information"), after each new build: Always Allow. It is the key of the database.
6. Check what LEARN lets a student read. This comes before you rely on any date.

Closing the window leaves Planner running in the menu bar, where it checks every 4 hours. It also opens by itself when you sign in to the Mac, which Settings can switch off. Without it there are no alerts. Quit it from the menu bar.

### Step 6: check LEARN

Some parts of LEARN may be closed to students. This tells which, without telling what is in them:

```bash
npm run tauri dev
```

Sign in and choose the courses. Then right-click, Inspect Element, Console:

```js
await __TAURI_INTERNALS__.invoke("probe")
```

Every part should say `status: 200`. What to write down: [docs/week-check.md](docs/week-check.md).

## School, the first time

About ten minutes, after the first check:

1. **To do on Today.** It asks for what only you know, such as which section is yours or which of two outlines.
2. **Needs a date in School.** Each line shows the site's own words. Press the day if it is right, or "Not a deadline".
3. **Sources in School.** It names courses without an outline, and sites that couldn't be read. Compare one course with LEARN yourself.
4. **What no site has.** "Add" on Today for an assignment or an exam. Everything else is typed into the Calendar: "Group meeting Tue 3 pm".

After that, look at Today in the morning. "Not confirmed", "Two dates" and "Changed?" mean that Planner isn't sure, and one press settles it.

## Money, the first time

About half an hour, with the bank's app or a statement beside you. The plan is only as good as these:

1. **Accounts.** Chequing and savings with today's balance. Each card with what is owed, its interest, minimum payment and due day. OSAP so far as a loan.
2. **This term and the next.** Study: tuition, the day it is due, OSAP grants and loans. Work: take-home pay and the next payday. Switch "confirmed" on only once it is.
3. **Plan.** An amount a month for food, dates and the rest.
4. **Bills.** One line each: "Phone plan $45 14th".
5. **Debt.** "Paid off by" is your last term.
6. **Statements.** Three or four months as CSV from each bank. They show what is really spent, and which subscriptions there are.

After that:

| When | What |
|---|---|
| You buy something | One tap on the phone, or the amount on Today. It counts as paid from chequing until a card's statement has it |
| You buy something big with a card | "Add" in Money, with the card. It is paid back on the next payday |
| You buy what you saved for | "Bought" beside it in Savings. It then isn't spent twice |
| Payday | Overview lists what to pay and what to move. Do it at the bank, then tick it |
| Sunday | Weekly check-in: import the statements or type the balances, choose missing categories, Done |
| 5 weeks before a term | Planner asks what it will be |

Planner never moves money. It only knows what you type and import, so an old balance is shown in red.

## Sync

One service for yourself. It needs a free [Cloudflare](https://dash.cloudflare.com/sign-up) account.

1. In this folder, sign in to Cloudflare and put the service there:

   ```bash
   npx wrangler login
   ```

   ```bash
   npx wrangler deploy --config cloud/wrangler.jsonc
   ```

   `npx` first asks to download `wrangler`: yes. The first deploy asks for a name for your `workers.dev` address: any that is free. It ends with an address like `https://planner.your-name.workers.dev`.
2. On the laptop: Settings, Devices, Set up. Paste the address.
3. Write down the recovery code. It opens everything if both devices are lost.
4. Add phone shows a QR code. On the phone, press Scan laptop.

The first device to set it up owns the service. Nobody else can join without the code.

## Build it for Android

Needs [Android Studio](https://developer.android.com/studio). In it, under More Actions, SDK Manager, SDK Tools: the build tools, command-line tools and NDK. The phone needs Android 9 or later.

1. Tell the build where these are. Put the three lines at the end of `~/.zshrc` and open a new terminal:

   ```bash
   export JAVA_HOME="/Applications/Android Studio.app/Contents/jbr/Contents/Home"
   export ANDROID_HOME="$HOME/Library/Android/sdk"
   export NDK_HOME="$ANDROID_HOME/ndk/$(ls "$ANDROID_HOME/ndk" | tail -1)"
   ```

2. Build it:

   ```bash
   rustup target add aarch64-linux-android
   ```

   ```bash
   npm run tauri -- android build --apk --target aarch64
   ```

3. The app is `src-tauri/gen/android/app/build/outputs/apk/universal/release/app-universal-release.apk`. Copy that file to the phone, by cable or your own cloud storage, and open it there. Android asks to allow apps from that source: allow it for this one.

A phone only replaces an app with one signed by the same computer. Otherwise delete the old one first; sync brings everything back.

Update the laptop and the phone together. An older app drops what it doesn't know yet when it changes the same thing.

What to try on a real phone: [docs/phone-check.md](docs/phone-check.md).

## Test

The rules and the site readers:

```bash
cargo test
```

The screens:

```bash
npm test
```

`npm test` needs Playwright and its browser. They aren't among the project's packages, so install them once:

```bash
npm install --no-save playwright && npx playwright install chromium
```

There are three kinds:

- **Rules** sit at the end of each Rust file.
- **Screens** are in `test`. A browser presses the real buttons, and a small Rust server (`bench.rs`) answers with the real code and a real database. Only Tauri itself and the websites are stand-ins.
- **Random semesters** make up hundreds of dates, edits and answers in any order, and check that nothing you decided is ever lost.

| Setting | What it does |
|---|---|
| `PLANNER_RUNS=250` | 1,000 random semesters instead of 160 |
| `PLANNER_SEED=7` | Repeats the seventh |

Pictures of every screen, in `shots`:

```bash
npx vite build && node test/shots.ts
```

## Privacy

- Everything is on your own devices, each with one encrypted file. Its key is in the Keychain or the Android Keystore.
- Sync is off until you set it up. The service holds changes it cannot read, and only learns when a device asked and how much it sent.
- Sign-ins, your student number and bank files never leave the laptop.
- Planner only contacts the four school sites, the Waterloo sign-in page and your own service. There are no analytics.
- It never sees a password, and never writes cookies or page contents to a log.
- Bank files are read from CSV, without account numbers. There is no bank sign-in.

The site readers started as a copy of [autoplanner](https://github.com/jasooh/autoplanner).
