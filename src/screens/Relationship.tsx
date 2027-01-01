import { useEffect, useState } from "react";
import { api, type Dated, type Line, type Saved } from "../api.ts";
import { between, weekday } from "../dates.ts";
import { Notes } from "../parts/Notes.tsx";
import { Count, Moving, ring } from "../motion.tsx";
import { phone } from "../phone.ts";
import { Figure, Heading, Screen, SlantBar, ToCalendar } from "../parts/Shell.tsx";
import { Typed, written } from "../parts/Typed.tsx";
import { usePlanner } from "../state.tsx";

export const Relationship = () => {
  const { saved } = usePlanner();
  const save = useSave("watch", (s) => s.watch);
  return (
    <Screen title="Relationship" panel={<Panel />} bar={<NextBar />}>
      <Notes />
      <Moving as="section" rows aria-label="Watch out for" className="mt-7 shrink-0">
        <h2 className="head mb-2">Watch out for</h2>
        {saved.watch.map((l) => (
          <div key={l.id} className="flex h-[45px] border-t border-line">
            <Typed text={l.text} name="Line" empty="New line" save={(now) => save(l, now)} />
          </div>
        ))}
        <div key={`new ${saved.watch.length}`} className="flex h-[45px] border-t border-line">
          <Typed text="" name="Line" empty="New line" save={(now) => save(null, now)} />
        </div>
      </Moving>
    </Screen>
  );
};

/** Writes a line of one of the lists, and offers to take it back. */
const useSave = (kind: "watch" | "date", list: (s: Saved) => Line[]) => {
  const { saved, now, attempt, say } = usePlanner();
  return (line: Line | null, text: string) =>
    attempt(async () => {
      const next = await api.line(kind, line?.id ?? null, text, now.day);
      const id = line?.id ?? list(next).find((l) => !list(saved).some((o) => o.id === l.id))?.id;
      if (id !== undefined) say({ text: written(line?.text ?? "", text), undo: () => api.line(kind, id, line?.text ?? "", now.day) });
      return next;
    });
};

const far = (days: number) => (days === 0 ? "Today" : days === 1 ? "Tomorrow" : `In ${days} days`);
const says = (d: Dated, today: string) => {
  if (!d.next) return d.over ? "Over" : "No date";
  const again = d.again === "year" ? ", every year" : "";
  return `${d.again === "week" ? "Every week" : weekday(d.next).slice(0, 3)}${again}. ${far(between(today, d.next))}`;
};

const useDates = () => {
  const { saved, now } = usePlanner();
  const [dates, setDates] = useState<Dated[]>([]);
  useEffect(() => {
    let here = true;
    void api.dates(now.day).then((d) => here && setDates(d));
    return () => void (here = false);
  }, [saved, now.day]);
  const next = dates.filter((d) => d.next).sort((a, b) => a.next!.localeCompare(b.next!))[0];
  const days = next && between(now.day, next.next!);
  return { dates, next, big: !next ? "None" : days === 0 ? "Today" : days === 1 ? "1 day" : `${days} days` };
};

const NextBar = () => {
  const { go } = usePlanner();
  const { next, big } = useDates();
  return (
    <SlantBar big={<Count id="next date">{big}</Count>} action="Calendar" press={() => go("calendar", next?.next)}>
      <strong className="line-clamp-2 font-semibold">{next ? next.title : "Dates"}</strong>
    </SlantBar>
  );
};

const Panel = () => {
  const { now, attempt } = usePlanner();
  const save = useSave("date", (s) => s.dates);
  const { dates, next, big } = useDates();
  return (
    <>
      {!phone && (
        <section aria-label="Next date">
          <Figure label="Next date" big={<Count id="next date">{big}</Count>}>
            {next && <strong className="block truncate font-semibold">{next.title}</strong>}
          </Figure>
        </section>
      )}
      <Moving as="section" rows aria-label="Dates">
        <Heading className="mb-2" side={<ToCalendar day={next?.next} />}>
          Dates
        </Heading>
        {dates.map((d) => (
          <div key={d.id} className="flex h-[54px] items-center gap-2 border-t border-rule">
            <div className="min-w-0 flex-1">
              <Typed
                text={d.text}
                name="Date"
                empty="New date"
                save={(now) => save(d, now)}
                className="block h-[25px] phone:relative phone:-mt-2.5 phone:-mb-[9px] phone:h-11"
              />
              <span className="block text-[14px] leading-[19px] text-mid">{says(d, now.day)}</span>
            </div>
            {d.next && (
              <button
                type="button"
                aria-label={`Reminder: ${d.text}`}
                aria-pressed={d.remind}
                onPointerEnter={(e) => void (e.pointerType === "mouse" && ring(e.currentTarget.firstElementChild))}
                onClick={(e) => {
                  if (!d.remind) ring(e.currentTarget.firstElementChild);
                  void attempt(() => api.remind(d.id, !d.remind));
                }}
                className={`flex size-10 shrink-0 items-center phone:size-11 justify-center rounded border ${
                  d.remind ? "border-ink bg-ink text-white" : "border-edge wipe hover:border-ink"
                }`}
              >
                <svg
                  aria-hidden
                  viewBox="0 0 24 24"
                  className="size-5 fill-none stroke-current stroke-[1.8]"
                  strokeLinecap="round"
                  strokeLinejoin="round"
                >
                  <path d="M6 17V11a6 6 0 0 1 12 0v6l1.500 1.500h-15zM10 21h4" />
                </svg>
              </button>
            )}
          </div>
        ))}
        <div key={`new ${dates.length}`} className="flex h-[45px] border-t border-rule">
          <Typed text="" name="Date" empty="New date" save={(now) => save(null, now)} />
        </div>
      </Moving>
    </>
  );
};
