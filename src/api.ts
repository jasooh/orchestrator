import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { When } from "./dates.ts";
import { troubles, type Trouble } from "./sync.ts";

export type Said = { from: string; when: When };
export type Need = {
  says: string | null;
  days: When[];
  later: boolean;
  /** Its site has the date of another semester, as for most of its course. */
  old: boolean;
  line: boolean;
  noted: string[];
  /** The words give a day for each of several, as beside "Quizzes". */
  each: boolean;
  /** How many of them you have put on the calendar. */
  made: number;
};
/** What was announced about something and the calendar doesn't have. */
export type Told = { from: string; says: string; days: When[]; room: string | null; cancelled: boolean };
export type Entry = {
  id: string;
  mark: string;
  course: string;
  title: string;
  test: boolean;
  when: When | null;
  room: string | null;
  seat: string | null;
  /** In its outline's words. */
  worth: string | null;
  /** What it counts, in percent, if that is known of it alone. */
  weight: number | null;
  /** Its mark in percent. */
  score: number | null;
  from: string | null;
  two: Said[];
  open: boolean;
  picked: boolean;
  was: { title: string; when: When | null; room: string | null; seat: string | null } | null;
  ext: When | null;
  clash: Said[];
  differs: { what: "room" | "seat"; from: string; value: string }[];
  added: boolean;
  gone: boolean;
  done: boolean;
  submitted: boolean;
  unlisted: boolean;
  closes: When | null;
  /** What counts is when it closes: there is no date, or a later one. */
  closing: boolean;
  need: Need | null;
  /** The other days that it may be on, in order, until you have said. */
  maybe: { when: When; room: string | null; seat: string | null }[];
  told: Told[];
  /** Every sentence about it. */
  words: { from: string; text: string }[];
};
export type Problem = "SignedOut" | "Offline" | "Down" | "Refused" | "Unreadable" | "Blocked";
export type Part =
  | "Assignments"
  | "Quizzes"
  | "Calendar"
  | "Content"
  | "Outline"
  | "Crowdmark"
  | "Odyssey"
  | "Submissions"
  | "Grades"
  | "Announcements"
  | "Files";
export type Site = "LEARN" | "Outline" | "Odyssey" | "Crowdmark";
export type Source = {
  site: Site;
  checked: string | null;
  first: string | null;
  problem: Problem | null;
  /** You never signed in there. */
  left_out: boolean;
  missing: Part[];
};
export type Update = {
  id: number;
  at: string;
  entry: string | null;
  course: string;
  title: string;
  kind: "new" | "moved" | "needs" | "two" | "clash" | "differs" | "place" | "graded";
  was: When | null;
  now: When | null;
  detail: string | null;
};
export type Grade = {
  id: string;
  course: string;
  title: string;
  shown: string;
  percent: number | null;
  weight: number | null;
  entry?: string;
};
export type Aim = { now: { average: number; graded: number }; target: number; needed: number | null };
export type Meeting = { section: string; kind: string; days: number[]; from: string; until: string; room: string | null };
export type Sections = { course: string; kind: string; sections: [string, Meeting[]][]; chosen: string | null };
/** A course whose outline gives nothing, or that has several. */
export type Outline = {
  course: string;
  state: "missing" | "several" | "unread" | "empty" | "chosen";
  choices: { id: string; label: string }[];
  chosen: string | null;
};
export type Term = { code: string; name: string };
export type Saved = {
  semester: Term | null;
  span: { first: string; last: string } | null;
  courses: string[];
  /** You said that the term has none. */
  no_courses: boolean;
  /** A later one that a site has courses of. */
  newer: Term | null;
  entries: Entry[];
  /** Your classes, each with the first and last day of every stretch. */
  lessons: { course: string; dates: [string, string][] }[];
  sections: Sections[];
  /** What has no class times yet, such as "CS 136" or "CS 136 LEC/TUT". */
  untimed: string[];
  last_checked: string | null;
  crowdmark: boolean | null;
  unread: string[];
  outlines: Outline[];
  sources: Source[];
  updates: Update[];
  grades: Grade[];
  standings: Record<string, Aim>;
  unreadable: [string, string][];
  events: Event[];
  /** Those you deleted, with the last day they were for. */
  gone_events: { event: Event; last: string | null }[];
  watch: Line[];
  dates: Line[];
};
export type Line = { id: number; text: string };
/** A typed date. `next` is missing if none is in it, or if it is over. */
export type Dated = {
  id: number;
  text: string;
  title: string;
  next: string | null;
  over: boolean;
  again: "never" | "week" | "year";
  remind: boolean;
};
export type DayItem = {
  kind: "class" | "due" | "exam" | "event" | "date" | "money" | "late" | "maybe" | "free";
  start: string | null;
  end: string | null;
  title: string;
  course: string | null;
  place: string | null;
  id: string | null;
  done: boolean;
  closes: boolean;
  /** What isn't confirmed is an exam. */
  exam: boolean;
  /** Such as "Weekly", if it comes again. */
  often: string | null;
};
export type Day = { day: string; items: DayItem[] };
export type Done = { saved: Saved; id: string | null; undo: { id: number; rev: number } };
type Event = { id: number; text: string; day: string; skips: string[] };
/** What became of a line on the calendar. Without `when` it is gone. */
export type Wrote = {
  saved: Saved;
  title: string;
  when: When | null;
  /** Such as "weekly until Apr 2". */
  often: string | null;
  undo: { events: [number, Event | null][]; items: Done["undo"][] };
};
export type Checked = { name: string; first: boolean; saved: Saved };
export type Course = { id: string; code: string; name: string; checked: boolean; gone: boolean };
export type Semesters = { semesters: { term: Term; none: boolean; courses: Course[] }[]; suggested: Term; other: Course[] };
export type Progress =
  { step: "listed"; courses: string[] } | { step: "course"; report: { course: string } } | { step: "rest"; part: Part; ok: boolean };
export type Before = "evening" | { minutes: number };
export type Prefs = {
  assignment: number[];
  heavy: number[];
  exam: Before[];
  dates: Before[];
  bills: Before[];
  cards: Before[];
  tuition: Before[];
  /** On Sundays. */
  check_in: string | null;
  tax: boolean;
  summary: string | null;
  quiet: [string, string] | null;
  changes: boolean;
  signed_out: boolean;
};
export type Fact = "title" | "room" | "seat";
export type Action =
  | { write: { what: Fact; value: string } }
  | { date: { when: When; title?: string; settle?: boolean } }
  | { use: When }
  | "keep"
  | { use_written: Fact }
  | { keep_written: Fact }
  | { worth: number | null }
  | { mark: number | null }
  | { test: boolean }
  | { later: boolean }
  | "delete"
  | "put_back"
  | { done: boolean }
  | "restore"
  | "end_extension";
export type New = { course: string; title: string; when: When; test?: boolean; room?: string };

export const api = {
  saved: () => invoke<Saved>("saved"),
  change: (e: Entry, action: Action) => invoke<Done>("change", { id: e.id, mark: e.mark, action }),
  /** Several at once, which are also undone at once. */
  changeAll: (e: Entry, actions: Action[]) => invoke<Done>("change_together", { id: e.id, mark: e.mark, actions }),
  add: (item: New) => invoke<Done>("add", { new: item }),
  undo: (what: Done["undo"]) => invoke<Saved>("undo", { what }),
  section: (course: string, kind: string, section: string | null) => invoke<Saved>("choose_section", { course, kind, section }),
  outline: (course: string, outline: string | null) => invoke<Saved>("choose_outline", { course, outline }),
  signIn: (site: Site) => invoke<boolean>("sign_in", { site: site.toLowerCase() }),
  showSignIn: () => invoke("show_sign_in"),
  cancelSignIn: () => invoke("cancel_sign_in"),
  crowdmark: (include: boolean) => invoke("include_crowdmark", { include }),
  knownSemesters: () => invoke<Semesters | null>("known_semesters"),
  semesters: (replace: boolean) => invoke<Semesters>("semesters", { replace }),
  choose: (term: string, courses: Record<string, boolean>, none: boolean) => invoke<Saved>("choose_semester", { term, courses, none }),
  /** Chooses a term if there is none yet, without its courses. */
  skipSetup: (term: string | null) => invoke<Saved>("skip_setup", { term }),
  /** Says whether it opens at login now. */
  finishSetup: () => invoke<boolean>("finish_setup"),
  leaveOut: (site: Site, out: boolean) => invoke<Saved>("leave_out_site", { site, out }),
  check: (missing: boolean, only: string | null = null) => invoke<Checked>("check", { missing, only }),
  days: (from: string, to: string) => invoke<Day[]>("days", { from, to }),
  event: (id: number | null, day: string, text: string) => invoke<Wrote>("set_event", { id, day, text }),
  skip: (id: number, day: string, skip: boolean) => invoke<Saved>("skip_event", { id, day, skip }),
  moveEvent: (id: number, day: string, to: string) => invoke<Wrote>("move_event", { id, day, to }),
  undoEvent: (before: Wrote["undo"]) => invoke<Saved>("undo_event", { before }),
  dates: (today: string) => invoke<Dated[]>("dates", { today }),
  line: (kind: "watch" | "date", id: number | null, text: string, today: string) => invoke<Saved>("write_line", { kind, id, text, today }),
  remind: (id: number, on: boolean) => invoke<Saved>("remind", { id, on }),
  note: () => invoke<string>("note"),
  oldNotes: () => invoke<{ at: string; text: string }[]>("note_versions"),
  setNote: (text: string) => invoke("set_note", { text }),
  target: (course: string, percent: number) => invoke<Saved>("target", { course, percent }),
  options: () => invoke<{ alerts: Prefs; open_at_login: boolean; refused: boolean }>("options"),
  setAlerts: (alerts: Prefs) => invoke("set_alerts", { alerts }),
  openAtLogin: (on: boolean) => invoke("open_at_login", { on }),
  forget: () => invoke("forget_everything"),
  /** Both put a file that can't be read aside. */
  restore: (url: string, code: string) => invoke("restore", { url, code }),
  startOver: () => invoke("start_over"),
  onProgress: (f: (p: Progress) => void) => listen<Progress>("progress", (e) => f(e.payload)),
  onChanged: (f: () => void) => listen("changed", f),
};

/** Why a bank file was refused. */
const file = (why: unknown) => {
  if (why === "Empty") return "The file is empty";
  if (typeof why !== "object" || !why) return "Not a CSV from RBC or CIBC";
  const [what, { line }] = Object.entries(why as Record<string, { line: number }>)[0];
  return `Line ${line}: ${{ Date: "date not read", Amount: "amount not read", Dollars: "in US dollars" }[what]}. Nothing saved`;
};

/** Why a command didn't work, in a few words. */
export function why(error: unknown): string {
  const e = error as { reason?: string; detail?: unknown };
  switch (e?.reason) {
    case "Problem":
      return problems[e.detail as Problem];
    case "Busy":
      return "Already checking";
    case "BadDate":
      return "Outside the term";
    case "DifferentStudent":
      return "Another student's sign-in";
    case "NoName":
      return "Name needed";
    case "Changed":
      return "Changed since, try again";
    case "Locked":
      return "Money is locked";
    case "WrongPin":
      return "Wrong PIN";
    case "BadPin":
      return "4 to 12 digits";
    case "Wait":
      return "Too many tries, wait a little";
    case "File":
      return file(e.detail);
    case "Sync":
      return troubles[e.detail as Trouble];
    case "Camera":
      return "Camera not allowed";
    case "NoSemester":
      return "No semester chosen";
    case "Unreadable":
      return "Saved data can't be read";
    default:
      return "Didn't work";
  }
}
export const problems: Record<Problem, string> = {
  SignedOut: "Signed out",
  Offline: "No connection",
  Down: "Site down",
  Refused: "Not available",
  Unreadable: "Couldn't be read",
  Blocked: "Blocked by the site",
};
export const siteNames: Record<Site, string> = { LEARN: "LEARN", Outline: "Course outlines", Odyssey: "Odyssey", Crowdmark: "Crowdmark" };
export const OTHER = "Other";
