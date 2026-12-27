# Desktop: Relationship Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans. Steps use checkbox syntax.

**Goal:** Notes, a watch-out list and dates with reminders, as in `docs/mockups/Relationship-laptop.png`.

**Architecture:** `planner_core::lines` reads and keeps typed lines and the note. The calendar and alerts read dates from it. The screen gets them from its own command, not from `saved`.

**Tech Stack:** as the base, and TipTap for the notes.

**Spec:** `docs/superpowers/specs/2026-12-27-planner-design.md`, section 11

## Global Constraints

- Everything of the base plan: short labels, no sentences, undo, one always-empty line at the end of each list
- Every edit is recorded for sync. The note is one field
- Not locked. No content in logs

## Review Focus

1. Feb 29 birthdays in other years: Feb 28 (Task 1)
2. A line without a date is kept, says "No date", and has no bell (Tasks 1, 2)
3. Leaving the screen or closing the window right after typing in the notes keeps the last words (Task 2)
4. Pasted pages lose scripts, styles and pictures (Task 2)
5. A date that has passed isn't "in 364 days" unless it is yearly (Task 1)

### Task 1: Lines, dates, alerts and days

**Files:** Create `crates/core/src/lines.rs`; modify `alerts.rs`, `day.rs`, `store.rs`, `src-tauri/src/{lib,notify,bench}.rs`

**Interfaces:** Produces `lines::{read(text, typed) -> Read, Line::{next(today), on(day), reminds()}, write, remind, all, note, set_note}`; commands `relationship{today}`, `write_line{kind,id,text,today}`, `remind{id,on,today}` -> `Page{note, watch, dates}`, `write_note{html}`; `Prefs.dates: Vec<Before>`, by default 7 days and the evening before; `day::Kind::Date`

- [ ] Failing tests: names, dates, weekdays, years; next one; Feb 29; order kept after an undone delete; alerts only with the bell; on the calendar every year
- [ ] Implement, run, commit

### Task 2: Screen, Calendar filter, Settings row

**Files:** Create `src/screens/Relationship.tsx`, `src/parts/Lines.tsx`, `test/relationship.test.ts`; modify `Shell`, `Calendar`, `Settings`

- [ ] Failing tests: typing, deleting and undoing in both lists; bell; next date; notes saved while typing and when leaving; paste cleaned; calendar shows it with the hollow circle, and the filter hides it; layout at three sizes
- [ ] Build to match the mockup, run, commit
