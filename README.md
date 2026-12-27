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

The site readers started as a copy of [autoplanner](https://github.com/jasooh/autoplanner).
