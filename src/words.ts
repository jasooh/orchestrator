import { problems, siteNames, type Entry, type Problem, type Saved, type Update } from "./api.ts";
import { over, short, since } from "./dates.ts";

const lower = (s: string) => (/^[A-Z][a-z]/.test(s) ? s[0].toLowerCase() + s.slice(1) : s);

/** "MATH 239 midterm" */
export const examName = (e: { course: string | null; title: string }) => [e.course, lower(e.title)].filter(Boolean).join(" ");

/** "MC 4021, seat 112" */
export const place = (e: { room: string | null; seat: string | null }) => [e.room, e.seat && `seat ${e.seat}`].filter(Boolean).join(", ");

export const percent = (n: number) => `${Math.round(n)}%`;

/** How much of the course, if its site says: "20%, best 4 of 5" is 20. */
export const weight = (e: Entry) => {
  const found = /(\d{1,3}(?:\.\d+)?)\s*%/.exec(e.worth ?? "");
  return found && +found[1] <= 100 ? +found[1] : null;
};
export const worth = (e: Entry) => (weight(e) === null ? "" : `${weight(e)}%`);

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
/** Without a date, and still worth asking about. */
export const needsDate = (e: Entry, now: Now) => {
  const n = e.need;
  if (!n || e.gone || e.done || e.when || n.later || n.noted.length) return false;
  // A sentence about something that is over.
  return !(n.line && n.days.length > 0 && n.days.every((d) => over(d, now)));
};
/** The sites disagree, or one now gives another date than the one kept. */
export const twoDates = (e: Entry) => !e.gone && !e.done && (e.open || e.clash.length > 0);

const DAY = 86_400_000;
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
