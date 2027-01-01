import type { DayItem } from "../api.ts";
import { bare, clock, length, minutes } from "../dates.ts";
import { Moving } from "../motion.tsx";
import { usePlanner } from "../state.tsx";
import { examName } from "../words.ts";

const name = (i: DayItem) =>
  i.kind === "due"
    ? `${i.title} ${i.closes ? "closes" : "due"}`
    : i.kind === "exam" || i.kind === "maybe"
      ? examName(i)
      : i.kind === "free"
        ? "Free"
        : i.title;
const side = (i: DayItem) => {
  if (i.kind === "free") return length(minutes(i.end!) - minutes(i.start!));
  if (i.kind === "due") return i.course;
  if (i.kind === "maybe") return "Not confirmed";
  return i.place ?? i.often ?? "";
};

/** A day from morning to night. What is for school opens it. */
export const DayList = ({ items, day, wide }: { items: DayItem[]; day: string; wide?: boolean }) => {
  const { now: today, edit, go } = usePlanner();
  return (
    <Moving as="ul" rows>
      {items.map((i, n) => {
        const free = i.kind === "free",
          maybe = i.kind === "maybe";
        const now = i.kind === "late" || (day === today.day && i.kind === "due" && !i.done);
        const money = i.kind === "money" || i.kind === "late";
        const inside = (
          <>
            <span className={`${wide ? "w-[52px]" : "w-[77px]"} shrink-0 whitespace-nowrap text-left text-mid`}>
              {i.start ? (wide ? bare : clock)(i.start) : maybe ? "" : "All day"}
            </span>
            <span
              aria-hidden
              className={`my-0.5 mr-3 w-1 shrink-0 self-stretch rounded-sm ${now ? "bg-alert" : free ? "bg-rule" : i.start && !maybe ? "bg-ink" : "bg-bar"}`}
            />
            <span
              className={`min-w-0 flex-1 truncate text-left ${free ? "text-mid" : "font-semibold"} ${i.done ? "text-quiet line-through" : ""}`}
            >
              {name(i)}
            </span>
            <span className="ml-3 shrink-0 text-mid">{side(i)}</span>
          </>
        );
        const row = `flex items-center ${wide ? "min-h-[34px]" : "min-h-10"} ${now ? "-mx-2 w-[calc(100%+16px)] rounded bg-row px-2" : "w-full"}`;
        const opens = ((i.kind === "due" || i.kind === "exam" || i.kind === "date" || maybe) && i.id) || money;
        return (
          <li key={`${i.kind} ${i.id} ${n}`}>
            {opens ? (
              <button
                type="button"
                data-flat=""
                className={`${row} phone:min-h-11 hover:[&>span:nth-child(3)]:underline`}
                onClick={() =>
                  i.kind === "date" ? go("relationship") : money ? go("money") : edit(i.id, maybe ? { day, time: i.start } : undefined)
                }
              >
                {inside}
              </button>
            ) : (
              <div className={row}>{inside}</div>
            )}
          </li>
        );
      })}
    </Moving>
  );
};
