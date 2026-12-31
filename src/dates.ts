/** Dates are "2027-02-04" and times "23:59", both as in Waterloo. */
export type When = { day: string; time?: string | null; until?: string | null };

const MONTHS = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAYS = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

const utc = (day: string) => new Date(`${day}T00:00:00Z`);
const text = (d: Date) => d.toISOString().slice(0, 10);

const toronto = new Intl.DateTimeFormat("en-CA", {
  timeZone: "America/Toronto",
  year: "numeric",
  month: "2-digit",
  day: "2-digit",
  hour: "2-digit",
  minute: "2-digit",
  hourCycle: "h23",
});
/** What a clock in Waterloo shows. */
export function inWaterloo(at: Date): { day: string; time: string } {
  const p = Object.fromEntries(toronto.formatToParts(at).map((x) => [x.type, x.value]));
  return { day: `${p.year}-${p.month}-${p.day}`, time: `${p.hour}:${p.minute}` };
}

export const plus = (day: string, days: number) => text(new Date(utc(day).getTime() + days * 86_400_000));
export const between = (from: string, to: string) => Math.round((utc(to).getTime() - utc(from).getTime()) / 86_400_000);
export const monthName = (day: string) => MONTHS[utc(day).getUTCMonth()];
export const weekday = (day: string) => DAYS[utc(day).getUTCDay()];
export const weekdayLetter = (day: string) => weekday(day)[0];
export const dayNumber = (day: string) => utc(day).getUTCDate();
export const firstOf = (day: string) => `${day.slice(0, 8)}01`;
export const lastOf = (day: string) => plus(firstOf(plus(firstOf(day), 32)), -1);
export const mondayOf = (day: string) => plus(day, -((utc(day).getUTCDay() + 6) % 7));

/** "Thursday, February 4" */
export const long = (day: string) => `${weekday(day)}, ${monthName(day)} ${dayNumber(day)}`;
/** "Feb 4" */
export const monthDay = (day: string) => `${monthName(day).slice(0, 3)} ${dayNumber(day)}`;
/** "Mar 1–7", or "Mar 29–Apr 4" */
export const range = (from: string, to: string) =>
  from === to ? monthDay(from) : `${monthDay(from)}–${from.slice(0, 7) === to.slice(0, 7) ? dayNumber(to) : monthDay(to)}`;
/** "Thu 4", or "Thu Mar 4" in another month than today. */
export const short = (day: string, today: string) =>
  `${weekday(day).slice(0, 3)} ${day.slice(0, 7) === today.slice(0, 7) ? dayNumber(day) : monthDay(day)}`;

/** "2:30" */
export const bare = (time: string) => {
  const [h, m] = time.split(":");
  return `${((+h + 11) % 12) + 1}:${m}`;
};
/** "2:30 pm" */
export const clock = (time: string) => `${bare(time)} ${+time.slice(0, 2) < 12 ? "am" : "pm"}`;
export const minutes = (time: string) => +time.slice(0, 2) * 60 + +time.slice(3, 5);
/** Whether both are on at some moment. Without an end each counts as an hour. */
export const overlap = (a: When, b: When) => {
  if (a.day !== b.day || !a.time || !b.time) return false;
  const end = (w: When) => (w.until ? minutes(w.until) : minutes(w.time!) + 60);
  return minutes(a.time) < end(b) && minutes(b.time) < end(a);
};
/** "3 h 10 min" */
export const length = (n: number) => [n >= 60 && `${Math.floor(n / 60)} h`, n % 60 && `${n % 60} min`].filter(Boolean).join(" ");

/** "Tue 9, 5:00 pm" */
export const full = (w: When, today: string) => short(w.day, today) + (w.time ? `, ${clock(w.time)}` : "");
/** The time if it is today or tomorrow, and otherwise the day. */
export const near = (w: When, today: string) => {
  const days = between(today, w.day);
  if (days === 0) return w.time ? clock(w.time) : "Today";
  if (days === 1) return `Tomorrow${w.time ? `, ${clock(w.time)}` : ""}`;
  return days === -1 ? "Yesterday" : short(w.day, today);
};
/** When something happened: "2:10 pm" or "Tue 2". */
export const since = (at: string, today: string) => {
  const t = inWaterloo(new Date(at));
  return t.day === today ? clock(t.time) : short(t.day, today);
};
/** Whether it is over, going by the end of the day if it has no time. */
export const over = (w: When, now: { day: string; time: string }) =>
  w.day < now.day || (w.day === now.day && !!w.time && (w.until ?? w.time) <= now.time);
