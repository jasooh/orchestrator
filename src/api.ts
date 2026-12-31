import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { When } from "./dates.ts";
import { troubles, type Trouble } from "./sync.ts";

export type Said = { from: string; when: When };
/** `old`: its site has the date of another semester, as for most of its course. */
export type Need = { says: string | null; days: When[]; later: boolean; old: boolean; line: boolean; noted: string[] };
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
export type Source = { site: Site; checked: string | null; problem: Problem | null; missing: Part[] };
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
  entries: Entry[];
  sections: Sections[];
  last_checked: string | null;
  crowdmark: boolean | null;
  unread: string[];
  outlines: Outline[];
  sources: Source[];
  updates: Update[];
  grades: Grade[];
  standings: Record<string, Aim>;
  unreadable: [string, string][];
  events: { id: number; text: string; day: string; skips: string[] }[];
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
  kind: "class" | "due" | "exam" | "event" | "date" | "money" | "free";
  start: string | null;
  end: string | null;
  title: string;
  course: string | null;
  place: string | null;
  id: string | null;
  done: boolean;
  closes: boolean;
  weekly: boolean;
};
export type Day = { day: string; items: DayItem[] };
export type Done = { saved: Saved; id: string | null; undo: { id: number; rev: number } };
export type Checked = { name: string; first: boolean; newer: Term | null; saved: Saved };
export type Course = { id: string; code: string; name: string; checked: boolean; gone: boolean };
export type Semesters = { semesters: { term: Term; courses: Course[] }[]; suggested: Term; other: Course[] };
export type Progress =
  { step: "listed"; courses: string[] } | { step: "course"; report: { course: string } } | { step: "rest"; part: Part; ok: boolean };
export type Before = "evening" | { minutes: number };
export type Prefs = {
  assignment: number[];
  heavy: number[];
  exam: Before[];
  dates: Before[];
  bills: Before[];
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
  choose: (term: string, courses: Record<string, boolean>) => invoke<Saved>("choose_semester", { term, courses }),
  check: (missing: boolean, only: string | null = null) => invoke<Checked>("check", { missing, only }),
  days: (from: string, to: string) => invoke<Day[]>("days", { from, to }),
  event: (id: number | null, day: string, text: string) => invoke<Saved>("set_event", { id, day, text }),
  skip: (id: number, day: string, skip: boolean) => invoke<Saved>("skip_event", { id, day, skip }),
  dates: (today: string) => invoke<Dated[]>("dates", { today }),
  line: (kind: "watch" | "date", id: number | null, text: string, today: string) => invoke<Saved>("write_line", { kind, id, text, today }),
  remind: (id: number, on: boolean) => invoke<Saved>("remind", { id, on }),
  note: () => invoke<string>("note"),
  oldNotes: () => invoke<{ at: string; text: string }[]>("note_versions"),
  setNote: (text: string) => invoke("set_note", { text }),
  target: (course: string, percent: number) => invoke<Saved>("target", { course, percent }),
  options: () => invoke<{ alerts: Prefs; open_at_login: boolean }>("options"),
  setAlerts: (alerts: Prefs) => invoke("set_alerts", { alerts }),
  openAtLogin: (on: boolean) => invoke("open_at_login", { on }),
  forget: () => invoke("forget_everything"),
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
    default:
      return "Couldn't be saved";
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
