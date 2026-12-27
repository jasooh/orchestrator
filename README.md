# Planner

A private planner for one Waterloo student: school, money and relationship. It runs on a Mac now and on Android later.

- Design: [docs/superpowers/specs](docs/superpowers/specs)
- Build plan: [docs/superpowers/plans](docs/superpowers/plans)
- Mockups: [docs/mockups](docs/mockups)

| Folder | What it holds |
|---|---|
| `crates/core` | Every rule and the database. No window, Mac or website code |
| `src-tauri` | Signing in, reading the sites, checking in the background, the commands |
| `src` | The screens |
| `test` | Presses the real screens with the real Rust code. Only the websites are made up |

## Put it on the Mac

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
4. macOS asks twice. Both are needed:
   - **Notifications**: Allow. Later on under System Settings, Notifications, Planner.
   - **Keychain** ("Planner wants to use your confidential information"): Always Allow. It is the key of the database. After each new build it asks again.
5. Sign in to LEARN, then to the other sites. The windows are the real sites. The app never sees a password.

Closing the window leaves Planner running in the menu bar, where it checks every 4 hours. Quit it from the menu bar.

## Check LEARN first

Some parts of LEARN may be closed to students. This tells which, without telling what is in them:

```bash
npm run tauri dev
```

Sign in and choose the courses. Then right-click, Inspect Element, Console:

```js
await __TAURI_INTERNALS__.invoke("probe")
```

Every part should say `status: 200`. What to write down: [docs/week-check.md](docs/week-check.md).

## Test

```bash
cargo test
```

```bash
npm test
```

| Setting | What it does |
|---|---|
| `PLANNER_RUNS=250` | 1,000 random semesters instead of 160 |
| `PLANNER_SEED=7` | Repeats the seventh |

Pictures of every screen, in `shots`:

```bash
node test/shots.ts
```

The site readers started as a copy of [autoplanner](https://github.com/jasooh/autoplanner).
