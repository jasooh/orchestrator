import { siteNames, type Action, type Entry, type Outline, type Saved, type Site, type Told, type Update } from "./api.ts";
import { full, over, short, type When } from "./dates.ts";

const lower = (s: string) => (/^[A-Z][a-z]/.test(s) ? s[0].toLowerCase() + s.slice(1) : s);

/** "MATH 239 midterm" */
export const examName = (e: { course: string | null; title: string }) => [e.course, lower(e.title)].filter(Boolean).join(" ");

/** "MC 4021, seat 112" */
export const place = (e: { room: string | null; seat: string | null }) => [e.room, e.seat && `seat ${e.seat}`].filter(Boolean).join(", ");

export const percent = (n: number) => `${Math.round(n)}%`;

/** "12.5%" */
export const exact = (n: number) => `${+n.toFixed(1)}%`;
/** How much of the course, if that is known. */
export const worth = (e: Entry) => (e.weight === null ? "" : exact(e.weight));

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
/** Without a date, and still worth asking about. */
export const needsDate = (e: Entry, now: Now) => {
  const n = e.need;
  if (!n || e.gone || e.done || e.when || n.later || n.old || n.noted.length) return false;
  // A sentence about something that is over.
  return !(n.line && n.days.length > 0 && n.days.every((d) => over(d, now)));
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
  if (!e.when) return "";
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
