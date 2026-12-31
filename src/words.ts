import { OTHER, problems, siteNames, type Entry, type Problem, type Saved, type Source, type Update } from "./api.ts";
import { inWaterloo, over, overlap, short, since } from "./dates.ts";

const lower = (s: string) => (/^[A-Z][a-z]/.test(s) ? s[0].toLowerCase() + s.slice(1) : s);

/** "MATH 239 final exam" */
export const examName = (e: { course: string | null; title: string }) =>
  [e.course !== OTHER && e.course, e.title.replace(/\b(Final|Midterm|Term|Exam|Examination|Test|Quiz)\b/g, lower)]
    .filter(Boolean)
    .join(" ");

/** "MC 4021, seat 112" */
export const place = (e: { room: string | null; seat: string | null }) => [e.room, e.seat && `seat ${e.seat}`].filter(Boolean).join(", ");

export const percent = (n: number) => `${Math.round(n)}%`;

/** How much of the course, if its site says: "20%, best 4 of 5" is 20. */
export const weight = (e: Entry) => {
  const found = /(\d{1,3}(?:\.\d+)?)\s*%/.exec(e.worth ?? "");
  return found && +found[1] <= 100 ? +found[1] : null;
};
export const worth = (e: Entry) => (weight(e) === null ? "" : `${weight(e)}%`);

export const count = (n: number, one: string, many = `${one}s`) => n > 0 && `${n} ${n === 1 ? one : many}`;
/** "2 exams, 4 due, 45%", the last only if each of them has a weight of its own. */
export const asOne = (entries: Entry[]) => {
  const exams = entries.filter((e) => e.test).length;
  const own = entries.map((e) => (/^\d+(\.\d+)?%$/.test(e.worth ?? "") ? parseFloat(e.worth!) : NaN));
  const all = own.reduce((a, b) => a + b, 0);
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
    case "place":
    case "differs":
      return `${u.title}: ${lower(u.detail ?? "new room")}`.replace("Seat", "seat");
    case "two":
      return `${u.title}: two dates`;
    case "clash":
      return `${u.title}: now ${day}`;
    case "needs":
      return `${u.title || "Something"}: no date`;
  }
}

type Now = { day: string; time: string };
/** Without a date, and not answered yet. The soonest that may be meant comes first. */
export const questions = (undated: Entry[], sources: Source[]) => {
  const asked = undated.filter(({ need: n, when, from }) => {
    if (!n || when || n.later || n.noted.length) return false;
    // What was over before the app read any of it is none.
    const first = sources.find((s) => s.site === (from === "Outline" ? "Outline" : "LEARN"))?.first;
    return !(n.line && first && n.days.length && n.days.every((d) => d.day < inWaterloo(new Date(first)).day));
  });
  const day = (e: Entry) => e.need!.days[0]?.day ?? "9";
  return asked.sort((a, b) => (day(a) < day(b) ? -1 : day(a) > day(b) ? 1 : 0));
};
/** With the first day that it may be and that isn't over, if there is one. */
export const maybe = (e: Entry, now: Now): Entry[] => {
  const when = e.need!.days.find((d) => !over(d, now));
  return when ? [{ ...e, when }] : [];
};
/** The other tests that are on at the same time, while both are ahead. */
export const sameTime = (e: Entry, dated: Entry[], now: Now) => {
  const ahead = (t: Entry) => t.test && !over(t.when!, now);
  return !e.need && ahead(e) ? dated.filter((t) => t.id !== e.id && ahead(t) && overlap(e.when!, t.when!)) : [];
};
/** The sites disagree, or one now gives another date than the one kept. */
export const twoDates = (e: Entry) => !e.gone && !e.done && (e.open || e.clash.length > 0);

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
  const ahead = (e: Entry) => !e.gone && !e.done && (e.when ? [e.when] : (e.need?.days ?? [])).some((w) => !over(w, now));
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
