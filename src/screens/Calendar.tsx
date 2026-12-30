import { useRef, useState } from "react";
import { api, type DayItem } from "../api.ts";
import { Button } from "../components/ui/button.tsx";
import { dayNumber, firstOf, lastOf, long, mondayOf, monthDay, monthName, plus, weekday } from "../dates.ts";
import { DayList } from "../parts/DayList.tsx";
import { Typed, written } from "../parts/Typed.tsx";
import { phone } from "../phone.ts";
import { Figure, Screen } from "../parts/Shell.tsx";
import { useDays, usePlanner } from "../state.tsx";
import { unknown } from "../words.ts";

const kinds = ["school", "relationship", "money", "events"] as const;
type Kind = (typeof kinds)[number];
const kindOf = (i: DayItem): Kind =>
  i.kind === "event" ? "events" : i.kind === "date" ? "relationship" : i.kind === "money" ? "money" : "school";
const count = (n: number, one: string, many = `${one}s`) => n > 0 && `${n} ${n === 1 ? one : many}`;
const MOST = 3;

const Dot = ({ kind }: { kind: Kind }) => (
  <i
    aria-hidden
    className={`size-2 shrink-0 ${{ school: "rounded-[2px] bg-current", relationship: "rounded-full border-2 border-current", money: "rounded-[2px] border-[1.5px] border-current", events: "rounded-full bg-current" }[kind]}`}
  />
);

export const Calendar = () => {
  const { now } = usePlanner();
  const [day, setDay] = useState(now.day);
  const [month, setMonth] = useState(firstOf(now.day));
  const [off, setOff] = useState<Kind[]>([]);
  const from = mondayOf(month),
    to = plus(mondayOf(lastOf(month)), 6);
  const days = useDays(from, to);
  // The last one stays until the next is there.
  const last = useRef(days);
  if (days) last.current = days;
  const cells = Array.from({ length: Math.round((Date.parse(to) - Date.parse(from)) / 86_400_000) + 1 }, (_, i) => plus(from, i));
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
      <div className="grid flex-1 auto-rows-[minmax(112px,143px)] grid-cols-7 phone:flex-none phone:auto-rows-[52px]" onKeyDown={move}>
        {cells.map((d, n) => {
          // A day that isn't confirmed stands only in the list of that day.
          const items = at(d).filter((i) => seen(i) && i.kind !== "class" && i.kind !== "free" && i.kind !== "maybe");
          const on = d === day,
            outside = firstOf(d) !== month;
          return (
            <button
              key={d}
              type="button"
              data-day={d}
              tabIndex={on ? 0 : -1}
              aria-pressed={on}
              aria-label={[long(d), ...items.map((i) => i.title)].join(", ")}
              onClick={() => pick(d)}
              className={`flex min-w-0 flex-col items-stretch px-1.5 pt-2 text-left focus-visible:-outline-offset-2 ${n >= 7 ? "border-t border-line" : ""} ${
                on ? "rounded border-transparent bg-ink text-white focus-visible:outline-white" : "hover:bg-row"
              }`}
            >
              <span className={`mb-1 ${on ? "" : d === now.day ? "font-bold text-alert" : outside ? "text-quiet" : ""}`}>
                {dayNumber(d)}
              </span>
              {phone && (
                <span className="flex gap-[3px]">
                  {[...new Set(items.map(kindOf))].map((k) => (
                    <Dot key={k} kind={k} />
                  ))}
                </span>
              )}
              {(phone ? [] : items.slice(0, MOST)).map((i, k) => (
                <span
                  key={k}
                  className={`flex h-[23px] items-center gap-[5px] text-[14px] ${i.done ? (on ? "opacity-70" : "text-quiet") : ""}`}
                >
                  <Dot kind={kindOf(i)} />
                  <span className={`truncate ${i.done ? "line-through" : ""}`}>{i.title}</span>
                </span>
              ))}
              {!phone && items.length > MOST && <span className="pl-[13px] text-[13px] leading-[18px]">+{items.length - MOST}</span>}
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
  return (
    <>
      {!phone && (
        <Figure label={weekday(day).slice(0, 3)} big={monthDay(day)}>
          <strong className="font-semibold">{say.join(", ") || missing || "Nothing planned"}</strong>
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

/** Typed like a list. There is always an empty line at the end. */
const Events = ({ day, items }: { day: string; items: DayItem[] }) => {
  const { saved } = usePlanner();
  const here = items.map((i) => saved.events.find((e) => String(e.id) === i.id)).filter((e) => !!e);
  return (
    <section aria-label="Events">
      <h2 className="head mb-2">Events</h2>
      {here.map((e) => (
        <Line key={e.id} id={e.id} text={e.text} day={day} weekly={!!items.find((i) => i.id === String(e.id))?.weekly} />
      ))}
      <Line key={`new ${here.length}`} id={null} text="" day={day} weekly={false} />
    </section>
  );
};

const Line = ({ id, text, day, weekly }: { id: number | null; text: string; day: string; weekly: boolean }) => {
  const { saved, attempt, say } = usePlanner();
  const save = (now: string) =>
    attempt(async () => {
      const next = await api.event(id, day, now);
      const mine = id ?? next.events.find((e) => !saved.events.some((o) => o.id === e.id))?.id;
      const start = saved.events.find((e) => e.id === id)?.day ?? day;
      if (mine !== undefined) say({ text: written(text, now), undo: () => api.event(mine, start, text) });
      return next;
    });
  const skip = () =>
    attempt(() => api.skip(id!, day, true), { text: `${text}: ${monthDay(day)} skipped`, undo: () => api.skip(id!, day, false) });
  return (
    <div className="flex h-[45px] items-center gap-3 border-t border-rule">
      <Typed text={text} name="Event" empty="New event" save={save} />
      {weekly && (
        <button
          type="button"
          className="link reach text-[14px]"
          aria-label={`Skip ${text} on ${monthDay(day)}`}
          onClick={() => void skip()}
        >
          Skip
        </button>
      )}
    </div>
  );
};
