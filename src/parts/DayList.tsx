import type { DayItem } from "../api.ts";
import { bare, clock, length, minutes } from "../dates.ts";
import { usePlanner } from "../state.tsx";
import { examName } from "../words.ts";

const name = (i: DayItem) => (i.kind === "due" ? `${i.title} due` : i.kind === "exam" ? examName(i) : i.kind === "free" ? "Free" : i.title);
const side = (i: DayItem) => {
  if (i.kind === "free") return length(minutes(i.end!) - minutes(i.start!));
  if (i.kind === "due") return i.course;
  return i.place ?? (i.weekly ? "Weekly" : "");
};

/** A day from morning to night. What is for school opens it. */
export const DayList = ({ items, urgent, wide }: { items: DayItem[]; urgent: boolean; wide?: boolean }) => {
  const { edit, go } = usePlanner();
  return (
    <ul>
      {items.map((i, n) => {
        const free = i.kind === "free";
        const now = urgent && i.kind === "due" && !i.done;
        const inside = (
          <>
            <span className={`${wide ? "w-[52px]" : "w-[77px]"} shrink-0 whitespace-nowrap text-left text-mid`}>
              {i.start ? (wide ? bare : clock)(i.start) : "All day"}
            </span>
            <span
              aria-hidden
              className={`my-0.5 mr-3 w-1 shrink-0 self-stretch rounded-sm ${now ? "bg-alert" : free ? "bg-rule" : i.start ? "bg-ink" : "bg-bar"}`}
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
        const opens = ((i.kind === "due" || i.kind === "exam" || i.kind === "date") && i.id) || i.kind === "money";
        return (
          <li key={`${i.kind} ${i.id} ${n}`}>
            {opens ? (
              <button
                type="button"
                className={`${row} relative phone:after:absolute phone:after:inset-x-0 phone:after:-inset-y-[5px] hover:[&>span:nth-child(3)]:underline`}
                onClick={() => (i.kind === "date" ? go("relationship") : i.kind === "money" ? go("money") : edit(i.id))}
              >
                {inside}
              </button>
            ) : (
              <div className={row}>{inside}</div>
            )}
          </li>
        );
      })}
    </ul>
  );
};
