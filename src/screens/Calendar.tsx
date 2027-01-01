import { useRef, useState } from "react";
import { api, OTHER, type DayItem, type Wrote } from "../api.ts";
import { Button } from "../components/ui/button.tsx";
import { Dialog } from "../components/ui/dialog.tsx";
import { clock, dayNumber, firstOf, lastOf, long, mondayOf, monthDay, monthName, plus, short, weekday } from "../dates.ts";
import { DayList } from "../parts/DayList.tsx";
import { Field, Input } from "../parts/fields.tsx";
import { Typed } from "../parts/Typed.tsx";
import { useSlide } from "../motion.tsx";
import { phone } from "../phone.ts";
import { Figure, Screen } from "../parts/Shell.tsx";
import { useDays, usePlanner } from "../state.tsx";
import { count, unknown } from "../words.ts";

const kinds = ["school", "relationship", "money", "events"] as const;
type Kind = (typeof kinds)[number];
const kindOf = (i: DayItem): Kind =>
  i.kind === "event" ? "events" : i.kind === "date" ? "relationship" : i.kind === "money" || i.kind === "late" ? "money" : "school";
const MOST = 3;

/** Also one that may be on that day, which has a question mark in the month. */
const isExam = (i: DayItem) => i.kind === "exam" || (i.kind === "maybe" && i.exam);
/** Exams first, then what is due, and the rest as in the day. */
const first = (items: DayItem[]) => {
  const at = (i: DayItem) => (isExam(i) ? 0 : i.kind === "due" ? 1 : 2);
  return [...items].sort((a, b) => at(a) - at(b));
};
/** "STAT" and what it is, or "STAT 231" if two courses have the same letters. */
const subject = (i: DayItem, courses: string[]) => {
  if (!i.course || i.course === OTHER) return "";
  const letters = i.course.split(" ")[0];
  return `${courses.filter((c) => c.split(" ")[0] === letters).length > 1 ? i.course : letters} `;
};

/** An exam has a longer one, which is empty if its day isn't confirmed. */
const Dot = ({ kind, exam, open }: { kind: Kind; exam?: boolean; open?: boolean }) => (
  <i
    aria-hidden
    className={`${exam ? "h-3.5 w-2 phone:h-2 phone:w-[18px]" : "size-2"} shrink-0 ${open ? "rounded-[2px] border-[1.5px] border-current" : { school: "rounded-[2px] bg-current", relationship: "rounded-full border-2 border-current", money: "rounded-[2px] border-[1.5px] border-current", events: "rounded-full bg-current" }[kind]}`}
  />
);

export const Calendar = () => {
  const { saved, now, at: asked } = usePlanner();
  const [day, setDay] = useState(asked ?? now.day);
  const [month, setMonth] = useState(firstOf(day));
  const [off, setOff] = useState<Kind[]>([]);
  // The week after this one is always there, also at the end of a month.
  const nextWeek = plus(mondayOf(now.day), 7),
    lastWeek = mondayOf(lastOf(month));
  const from = mondayOf(month),
    to = plus(month === firstOf(now.day) && nextWeek > lastWeek ? nextWeek : lastWeek, 6);
  const days = useDays(from, to);
  // The last one stays until the next is there.
  const last = useRef(days);
  if (days) last.current = days;
  const cells = Array.from({ length: Math.round((Date.parse(to) - Date.parse(from)) / 86_400_000) + 1 }, (_, i) => plus(from, i));
  // Lower rows, so that as many weeks as there may be fit a small window.
  const low = !phone && (cells.length > 35 || innerHeight < 780);
  const at = (d: string) => last.current?.find((x) => x.day === d)?.items ?? [];
  const seen = (i: DayItem) => !off.includes(kindOf(i));

  const flip = (by: 1 | -1) => {
    const next = firstOf(by > 0 ? plus(month, 32) : plus(month, -1));
    setMonth(next);
    setDay(next === firstOf(now.day) ? now.day : next);
  };
  const pick = (d: string) => {
    setDay(d);
    if (firstOf(d) !== month) setMonth(firstOf(d));
  };
  const grid = useSlide(month, (was, now) => now.localeCompare(was));
  const before = plus(month, -1),
    after = plus(month, 32);
  const year = month.slice(0, 4) !== now.day.slice(0, 4) ? ` ${month.slice(0, 4)}` : "";
  const move = (e: React.KeyboardEvent) => {
    const by = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -7, ArrowDown: 7 }[e.key];
    if (!by) return;
    e.preventDefault();
    const to = plus(day, by);
    pick(to);
    requestAnimationFrame(() => document.querySelector<HTMLElement>(`[data-day="${to}"]`)?.focus());
  };

  return (
    <Screen
      title={monthName(month) + year}
      actions={
        <>
          {month !== firstOf(now.day) && <Button onClick={() => pick(now.day)}>Today</Button>}
          <Button aria-label={monthName(before)} onClick={() => flip(-1)}>
            {monthName(before).slice(0, 3)}
          </Button>
          <Button aria-label={monthName(after)} onClick={() => flip(1)}>
            {monthName(after).slice(0, 3)}
          </Button>
        </>
      }
      panel={<Panel key={day} day={day} items={at(day).filter(seen)} all={at(day)} />}
    >
      <div role="group" aria-label="Show" className="mb-3.5 flex shrink-0 gap-2 phone:gap-1.5">
        {kinds.map((k) => (
          <button
            key={k}
            type="button"
            aria-pressed={!off.includes(k)}
            onClick={() => setOff(off.includes(k) ? off.filter((x) => x !== k) : [...off, k])}
            className={`flex h-[34px] items-center gap-1.5 rounded border px-3 text-[14px] font-semibold capitalize phone:h-11 phone:flex-auto phone:justify-center phone:gap-1 phone:px-1 phone:text-[12.5px] ${
              off.includes(k) ? "border-rule text-quiet line-through" : "border-ink"
            }`}
          >
            <Dot kind={k} />
            {k}
          </button>
        ))}
      </div>
      <div aria-hidden className="grid shrink-0 grid-cols-7 border-b border-line pb-2 text-mid">
        {cells.slice(0, 7).map((d) => (
          <span key={d} className="pl-1.5">
            {weekday(d).slice(0, phone ? 1 : 3)}
          </span>
        ))}
      </div>
      <div
        ref={grid}
        className={`grid min-h-0 flex-1 grid-cols-7 phone:flex-none phone:auto-rows-[52px] ${low ? "auto-rows-[minmax(99px,143px)]" : "auto-rows-[minmax(112px,143px)]"}`}
        onKeyDown={move}
      >
        {cells.map((d, n) => {
          // Work that isn't confirmed stands only in the list of its day.
          const items = first(at(d).filter((i) => seen(i) && (isExam(i) || !["class", "free", "maybe"].includes(i.kind))));
          const name = (i: DayItem) =>
            [i.course !== OTHER && i.course, i.title].filter(Boolean).join(" ") + (i.exam ? ", not confirmed" : "");
          const shown = low && items.length > MOST ? MOST - 1 : MOST;
          const on = d === day,
            outside = firstOf(d) !== month;
          return (
            <button
              key={d}
              type="button"
              data-flat=""
              data-day={d}
              tabIndex={on ? 0 : -1}
              aria-pressed={on}
              aria-label={[long(d), ...items.map(name)].join(", ")}
              onClick={() => pick(d)}
              className={`flex min-w-0 flex-col items-stretch pt-2 pl-1.5 text-left focus-visible:-outline-offset-2 ${n >= 7 ? "border-t border-line" : ""} ${
                on ? "rounded border-transparent bg-ink text-white focus-visible:outline-white" : "wipe [--wipe:var(--color-row)]"
              }`}
            >
              <span className={`mb-1 ${on ? "" : d === now.day ? "font-bold text-alert" : outside ? "text-quiet" : ""}`}>
                {dayNumber(d)}
              </span>
              {phone && (
                <span className="flex gap-[3px]">
                  {items.slice(0, MOST).map((i, k) => (
                    <Dot key={k} kind={kindOf(i)} exam={isExam(i)} open={i.exam} />
                  ))}
                </span>
              )}
              {(phone ? [] : items.slice(0, shown)).map((i, k) => {
                // The number at its end stays if it is cut.
                const [, name, number] = /^(.*?)( \S*\d+)?$/.exec(subject(i, saved.courses) + i.title)!;
                return (
                  <span
                    key={k}
                    className={`flex h-[23px] items-center text-[13px] tracking-[-0.02em] ${isExam(i) ? "font-bold" : ""} ${i.done ? (on ? "opacity-70" : "text-quiet") : ""}`}
                  >
                    <Dot kind={kindOf(i)} exam={isExam(i)} open={i.exam} />
                    <span data-item="" className={`ml-1 flex min-w-0 whitespace-pre ${i.done ? "line-through" : ""}`}>
                      <span className="truncate">{name}</span>
                      <span className="shrink-0">
                        {number}
                        {i.exam && "?"}
                      </span>
                    </span>
                  </span>
                );
              })}
              {!phone && items.length > shown && <span className="pl-3 text-[13px] leading-[18px]">+{items.length - shown}</span>}
            </button>
          );
        })}
      </div>
    </Screen>
  );
};

const Panel = ({ day, items, all }: { day: string; items: DayItem[]; all: DayItem[] }) => {
  const { saved } = usePlanner();
  const missing = unknown(saved, day);
  const many = (kind: DayItem["kind"]) => items.filter((i) => i.kind === kind).length;
  const say = [
    count(many("class"), "class", "classes"),
    many("due") > 0 && `${many("due")} due`,
    count(many("exam"), "exam"),
    count(many("date"), "date"),
    count(items.filter((i) => i.kind === "money" && i.title === "Bill due").length, "bill"),
    count(many("event"), "event"),
    count(many("maybe"), "not confirmed", "not confirmed"),
  ].filter(Boolean);
  // Such as a payday, if there is nothing to count.
  const names = new Set(items.filter((i) => i.kind !== "free").map((i) => i.title));
  return (
    <>
      {!phone && (
        <Figure label={weekday(day).slice(0, 3)} big={monthDay(day)}>
          <strong className="font-semibold">{say.join(", ") || [...names].join(", ") || missing || "Nothing planned"}</strong>
          {say.length > 0 && missing && <span className="block text-mid">{missing}</span>}
        </Figure>
      )}
      {(items.length > 0 || (phone && missing)) && (
        <section aria-label="Day" className="mb-[26px]">
          <h2 className="head mb-1.5">{phone ? `${weekday(day).slice(0, 3)}, ${monthDay(day)}` : "Day"}</h2>
          {items.length > 0 && <DayList items={items} day={day} />}
          {phone && missing && <p className="mt-1 flex min-h-10 items-center text-mid">{missing}</p>}
        </section>
      )}
      <Events day={day} items={all.filter((i) => i.kind === "event")} />
    </>
  );
};

/** "Dentist added, Fri 5, 10:00 am" */
const told = ({ title, when, often }: Wrote, what: string, today: string) => {
  if (!when) return `${title} deleted`;
  const year = when.day.slice(0, 4);
  const on = short(when.day, today) + (year === today.slice(0, 4) ? "" : `, ${year}`);
  return [`${title} ${what}`, on, when.time && clock(when.time), often].filter(Boolean).join(", ");
};

type Write = (work: () => Promise<Wrote>, what: string) => Promise<boolean>;

/** Typed like a list. There is always an empty line at the end. */
const Events = ({ day, items }: { day: string; items: DayItem[] }) => {
  const { saved, now, attempt, say } = usePlanner();
  const [added, setAdded] = useState(0);
  const write: Write = (work, what) =>
    attempt(async () => {
      const wrote = await work();
      say({ text: told(wrote, what, now.day), undo: () => api.undoEvent(wrote.undo) });
      return wrote.saved;
    });
  return (
    <section aria-label="Events">
      <h2 className="head mb-2">Events</h2>
      {items.map((i) => {
        const e = saved.events.find((e) => String(e.id) === i.id);
        return e && <Line key={e.id} item={i} id={e.id} text={e.text} day={day} write={write} />;
      })}
      {/* A new one may go to another day, and this line is empty again. */}
      <div key={`new ${added}`} className="flex h-[45px] border-t border-rule">
        <Typed
          text=""
          name="Event"
          empty="New event"
          example="Volleyball 7 pm weekly"
          save={async (text) => (await write(() => api.event(null, day, text), "added")) && setAdded(added + 1)}
        />
      </div>
    </section>
  );
};

const Line = ({ item, id, text, day, write }: { item: DayItem; id: number; text: string; day: string; write: Write }) => {
  const { attempt } = usePlanner();
  const [open, setOpen] = useState(false);
  const skip = () =>
    attempt(() => api.skip(id, day, true), { text: `${text}: ${monthDay(day)} skipped`, undo: () => api.skip(id, day, false) });
  return (
    <div className="flex h-[45px] items-center gap-4 border-t border-rule">
      {/* Without its text it is gone on this day only. */}
      <Typed
        text={text}
        name="Event"
        empty="New event"
        save={(now) => (!now && item.often ? skip() : write(() => api.event(id, day, now), "saved"))}
      />
      {item.often && (
        <button
          type="button"
          className="link reach text-[14px]"
          aria-label={`Skip ${text} on ${monthDay(day)}`}
          onClick={() => void skip()}
        >
          Skip
        </button>
      )}
      <button type="button" className="link reach text-[14px]" aria-label={`Edit ${text}`} onClick={() => setOpen(true)}>
        Edit
      </button>
      <Dialog title={item.title} open={open} onClose={() => setOpen(false)}>
        <Edit item={item} id={id} day={day} write={write} close={() => setOpen(false)} />
      </Dialog>
    </div>
  );
};

const Edit = ({ item, id, day, write, close }: { item: DayItem; id: number; day: string; write: Write; close: () => void }) => {
  const [to, setTo] = useState(day);
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        close();
        void write(() => api.moveEvent(id, day, to), "moved");
      }}
    >
      <Field label={item.often ? `Move ${monthDay(day)} to` : "Date"}>
        <Input type="date" autoFocus value={to} onChange={(e) => setTo(e.target.value)} />
      </Field>
      <div className="mt-6 flex items-center justify-between">
        <button
          type="button"
          className="link reach"
          onClick={() => {
            close();
            void write(() => api.event(id, day, ""), "deleted");
          }}
        >
          {item.often ? "Delete all" : "Delete"}
        </button>
        <Button type="submit" variant="solid" disabled={!to || to === day}>
          Save
        </Button>
      </div>
    </form>
  );
};
