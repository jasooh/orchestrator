import {
  OTHER,
  problems,
  siteNames,
  type Action,
  type Entry,
  type Outline,
  type Problem,
  type Saved,
  type Site,
  type Source,
  type Told,
  type Update,
} from "./api.ts";
import { full, inWaterloo, over, overlap, short, since, type When } from "./dates.ts";

export const lower = (s: string) => (/^[A-Z][a-z]/.test(s) ? s[0].toLowerCase() + s.slice(1) : s);

/** "MATH 239 final exam" */
export const examName = (e: { course: string | null; title: string }) =>
  [e.course !== OTHER && e.course, e.title.replace(/\b(Final|Midterm|Term|Exam|Examination|Test|Quiz)\b/g, lower)]
    .filter(Boolean)
    .join(" ");

/** "MC 4021, seat 112" */
export const place = (e: { room: string | null; seat: string | null }) => [e.room, e.seat && `seat ${e.seat}`].filter(Boolean).join(", ");

export const percent = (n: number) => `${Math.round(n)}%`;

/** "12.5%" */
export const exact = (n: number) => `${+n.toFixed(1)}%`;
/** How much of the course, if that is known. */
export const worth = (e: Entry) => (e.weight === null ? "" : exact(e.weight));

export const count = (n: number, one: string, many = `${one}s`) => n > 0 && `${n} ${n === 1 ? one : many}`;
/** "2 exams, 4 due, 45%", the last only if each of them has a weight of its own. */
export const asOne = (entries: Entry[]) => {
  const exams = entries.filter((e) => e.test && !e.closing).length;
  const all = entries.reduce((sum, e) => sum + (e.weight ?? NaN), 0);
  return [count(exams, "exam"), count(entries.length - exams, "due", "due"), all > 0 && percent(all)].filter(Boolean).join(", ");
};

export function updateText(u: Update, today: string): string {
  const day = u.now && short(u.now.day, today);
  switch (u.kind) {
    case "moved":
      return `${u.title} moved to ${day}`;
    case "new":
      return `${u.title} added${day ? `, ${day}` : ""}`;
    case "graded":
      return `${u.title} graded: ${u.detail}`;
    case "differs":
      return `${u.title}: ${u.detail}`;
    case "place":
      return `${u.title}: ${lower(u.detail ?? "new room")}`.replace("Seat", "seat");
    case "two":
      return `${u.title}: two dates`;
    case "clash":
      return `${u.title}: now ${day}`;
    case "needs":
      return `${u.title || "Something"}: no date`;
  }
}

/** Your room or seat and the one that its site has given since. */
export const places = (e: Entry): Choice[] =>
  e.differs.flatMap(({ what, from, value }) => {
    const text = (v: string | null) => (v && what === "seat" ? `Seat ${v}` : (v ?? "None"));
    return [
      { from: "Yours", text: text(e[what]), action: { keep_written: what } },
      { from: siteName(from), text: text(value), action: { use_written: what } },
    ];
  });

/** A course that isn't broken between its letters and its number. */
export const whole = (course: string) => course.replaceAll(" ", "\u00a0");

/** "No outline: CS 241", for each thing that is wrong with some. */
export const outlineNotes = ({ outlines }: Saved, missing = "No outline", unread = "Outline not read yet"): string[] => {
  const note = (text: string, state: Outline["state"]) => {
    const those = outlines.filter((o) => o.state === state).map((o) => whole(o.course));
    return those.length ? [`${text}: ${those.join(", ")}`] : [];
  };
  return [...note(missing, "missing"), ...note("No dates in outline", "empty"), ...note(unread, "unread")];
};

/** "Old dates: CS 241", for courses whose page still has those of another semester.
 *  For LEARN also those whose calendar is full of what may be classes. */
export const oldNotes = ({ entries }: Saved, site?: Site): string[] => {
  const left = entries.filter((e) => e.need?.old && !e.need.later && !e.gone && !e.done && !e.when && (!site || e.from === site));
  const of = (name: string, typed: boolean) => {
    const those = [...new Set(left.filter((e) => e.need!.line === typed).map((e) => whole(e.course)))];
    return those.length ? [`${name}: ${those.join(", ")}`] : [];
  };
  return [...of("Old dates", false), ...(site ? of("LEARN calendar", true) : [])];
};

type Now = { day: string; time: string };
/** Without a date, and not answered yet. The soonest that may be meant comes first. */
export const questions = (undated: Entry[], sources: Source[]) => {
  const asked = undated.filter(({ need: n, when, from, closing }) => {
    if (!n || when || n.later || n.old || n.noted.length) return false;
    // When it closes is what counts, and nothing else is said.
    if (closing && !n.says && !n.days.length) return false;
    // What was over before the app read any of it is none.
    const first = sources.find((s) => s.site === (from === "Outline" ? "Outline" : "LEARN"))?.first;
    return !(n.line && first && n.days.length && n.days.every((d) => d.day < inWaterloo(new Date(first)).day));
  });
  const day = (e: Entry) => e.need!.days[0]?.day ?? "9";
  return asked.sort((a, b) => (day(a) < day(b) ? -1 : day(a) > day(b) ? 1 : 0));
};
/** On the next of the other days that it may be on, if one is ahead. */
export const maybe = (e: Entry, now: Now): Entry[] => {
  const next = e.maybe.find(({ when }) => !over(when, now));
  return next ? [{ ...e, ...next, closing: false }] : [];
};
/** What ends the question. Some of a row may have their dates already. */
export const noMore = (e: Entry) => (e.need?.made ? "No more dates" : "No date yet");
/** The day that it stands on isn't confirmed. When something closes is. */
export const unsure = (e: Entry) => !!e.need && !e.closing;
/** The other tests that are on at the same time, while both are ahead. */
export const sameTime = (e: Entry, dated: Entry[], now: Now) => {
  const ahead = (t: Entry) => t.test && !t.closing && !over(t.when!, now);
  return !e.need && ahead(e) ? dated.filter((t) => t.id !== e.id && ahead(t) && overlap(e.when!, t.when!)) : [];
};
const DAY = 86_400_000;
/** Nothing of your courses has ever been read. */
export const blank = ({ courses, sources }: Saved) => courses.length > 0 && !sources.some((s) => s.checked);
/** The courses are still to be chosen. */
const unset = ({ courses, no_courses }: Saved) => !courses.length && !no_courses;
/** What stands where there is nothing. */
export const none = (saved: Saved, text = "None") => (unset(saved) ? "No courses" : blank(saved) ? "Not checked" : text);
/** Why a day may hold more than what is seen on it. */
export const unknown = (saved: Saved, day: string) => {
  if (blank(saved)) return "Not checked";
  const { span, untimed } = saved;
  if (!span || day < span.first || day > span.last) return null;
  return unset(saved) ? "No courses" : untimed.length ? `No class times: ${untimed.join(", ")}` : null;
};

/** The term whose courses are to be chosen: this one if they never were, and the next once nothing of this one is ahead. */
export const nextTerm = (saved: Saved, now: Now): string | null => {
  const { semester, span, newer, no_courses, entries, lessons } = saved;
  if (!semester || !span) return null;
  if (now.day > span.last) return newer?.name ?? "New term";
  if (unset(saved)) return semester.name;
  const days = (e: Entry) => (e.when ? [e.when] : [...(e.need?.days ?? []), ...(e.closes ? [e.closes] : [])]);
  const ahead = (e: Entry) => !e.gone && !e.done && days(e).some((w) => !over(w, now));
  const classes = lessons.some((l) => l.dates.some(([, last]) => last >= now.day));
  return newer && !no_courses && !classes && !entries.some(ahead) ? newer.name : null;
};

export type OldSite = { name: string; text: string; problem: Problem | null };
/** The sites that weren't read for a day while the term is on, as one if it is all of them. A sign-in is told on its own. */
export const oldSites = ({ sources, span }: Saved, now: Now): OldSite[] => {
  if (!span || now.day < span.first || now.day > span.last) return [];
  const others = sources.filter((s) => s.problem !== "SignedOut");
  // One that was never read has no date, but then it has a problem.
  const old = others.filter((s) => !s.checked || Date.now() - Date.parse(s.checked) > DAY);
  const text = (why: string | null, at?: string | null) => {
    const last = at ? `last checked ${since(at, now.day)}` : "not checked";
    return why ? `${why}, ${last}` : last[0].toUpperCase() + last.slice(1);
  };
  // Without LEARN none of the others is read, and that is said already.
  const all = old.length === others.length && !sources.some((s) => s.site === "LEARN" && s.problem === "SignedOut");
  if (all && old.length > 1) {
    const bad = old.find((s) => s.problem);
    const why = bad && (bad.problem === "Offline" ? problems.Offline : `${siteNames[bad.site]}: ${lower(problems[bad.problem!])}`);
    const oldest = old.flatMap((s) => s.checked ?? []).sort()[0];
    return [{ name: "School", text: text(why ?? null, oldest), problem: bad?.problem ?? null }];
  }
  return old
    .filter((s) => all || s.problem)
    .map((s) => ({ name: siteNames[s.site], text: text(s.problem && problems[s.problem], s.checked), problem: s.problem }));
};

export const siteName = (from: string) => siteNames[from as Site] ?? from;

/** What was announced about it and may still matter. */
export const told = (e: Entry, now: Now): Told[] => {
  const past = (t: Told) => !!e.when && over(e.when, now) && (t.cancelled || (t.days.length > 0 && t.days.every((d) => over(d, now))));
  return e.gone || e.done ? [] : e.told.filter((t) => !past(t));
};
/** The sites disagree, one now gives another date than the one kept, or another was announced. */
export const twoDates = (e: Entry, now: Now) =>
  !e.gone && !e.done && !!e.when && (e.open || e.clash.length > 0 || told(e, now).some((t) => t.days.length > 0));
/** It is said to change or to be cancelled, without another day. */
export const changes = (e: Entry, now: Now) => !!e.when && !twoDates(e, now) && told(e, now).length > 0;
/** What is in doubt about it, in two words. */
export const doubt = (e: Entry, now: Now) => {
  if (!e.when || unsure(e)) return "";
  if (told(e, now).some((t) => t.cancelled)) return "Cancelled?";
  if (twoDates(e, now)) return "Two dates";
  if (changes(e, now)) return "Changed?";
  return e.differs.length ? (e.differs[0].what === "room" ? "Two rooms" : "Two seats") : "";
};

/** The days to choose from: when it closes, if its site says no more, and those in its words. */
export const offered = (e: Entry, last?: string): When[] => {
  const closes = e.closing && e.closes && (!last || e.closes.day <= last) ? [e.closes] : [];
  const same = (d: When) => closes.some((c) => c.day === d.day && (!d.time || d.time === c.time));
  return [...closes, ...e.need!.days.filter((d) => !same(d))];
};
/** Whether its site still takes it, if that matters now: it only closes, it is late, or your date comes after. */
export const closes = (e: Entry, now: Now): string => {
  if (!e.closes || !e.when || e.done || (e.test && !e.closing)) return "";
  if (over(e.closes, now)) return "Closed";
  if (e.closing) return "Closes";
  const early = `${e.closes.day} ${e.closes.time}` < `${e.when.day} ${e.when.time ?? "23:59"}`;
  return early || over(e.when, now) ? `Closes ${full(e.closes, now.day)}` : "";
};

/** For what its site has dropped. */
export const NOT_LISTED = "Not listed";

export type Choice = { from: string; text: string; action: Action };
/** The dates to choose between. */
export const choices = (e: Entry, now: Now): Choice[] => {
  const one = (from: string, when: When, action: Action, room?: string | null): Choice => ({
    from: siteName(from),
    text: [full(when, now.day), room].filter(Boolean).join(", "),
    action,
  });
  const settle = (when: When): Action => ({ date: { when, settle: true } });
  const sites = e.clash.length
    ? e.clash.map((c) => one(c.from, c.when, { use: c.when }))
    : e.open
      ? e.two.map((c) => one(c.from, c.when, settle(c.when)))
      : [];
  const announced = told(e, now).flatMap((t) => t.days.map((d) => one(t.from, d, settle(d), t.room)));
  if (!e.when || e.open || !(sites.length + announced.length)) return [...sites, ...announced];
  const yours = e.clash.length > 0 || e.added || !!e.ext || e.picked || !!e.was?.when;
  return [one(yours || !e.from ? "Yours" : e.from, e.when, "keep"), ...sites, ...announced];
};
