import { useEffect, useState } from "react";
import { api, why } from "../api.ts";
import { full, weekdayLetter } from "../dates.ts";
import { exact, quick, type Quick } from "../money.ts";
import { confirm } from "../motion.tsx";
import { Cash } from "../screens/money/parts.tsx";
import { usePlanner } from "../state.tsx";

const MOST = 6;
/** Spending, added without opening Money. It shows nothing of what is there. */
export const Spend = () => {
  const { now, say } = usePlanner();
  const [known, setKnown] = useState<Quick | null>(null);
  const [cents, setCents] = useState<number | null>(0);
  const look = () => quick.look(now.day).then(setKnown);
  useEffect(() => void look().catch(() => {}), [now.day]);
  if (!known) return null;
  const add = async (category: string, by: HTMLElement) => {
    if (!cents) return;
    try {
      const id = await quick.spend("", cents, category, now.day);
      confirm(by);
      setCents(0);
      await look();
      say({
        text: `${exact(cents)} added to ${category}`,
        undo: async () => {
          await quick.back(id);
          await look();
          return api.saved();
        },
      });
    } catch (e) {
      say({ text: why(e), bad: true });
    }
  };
  const done = known.week.at(-1)![1];
  return (
    <section aria-label="Spending" className="mt-10">
      <h2 className="head mb-3">Spending</h2>
      <Cash label="Amount spent" cents={cents ?? 0} onType={setCents} className="h-12" />
      <div className="mt-2 grid grid-cols-3 gap-2">
        {known.lines.slice(0, MOST).map((l) => (
          <button
            key={l}
            type="button"
            disabled={!cents}
            onClick={(e) => void add(l, e.currentTarget)}
            className="relative h-10 truncate rounded border border-edge bg-white px-2 text-[14px] font-semibold wipe enabled:hover:border-ink disabled:text-mid"
          >
            {l}
          </button>
        ))}
      </div>
      <div className="mt-4 flex items-end justify-between">
        <div className="flex gap-[5px]">
          {known.week.map(([day, on]) => (
            <span
              key={day}
              role="img"
              aria-label={`${full({ day }, now.day)}: ${on ? "logged" : "not logged"}`}
              className="flex w-4 flex-col items-center gap-0.5 text-[12px] text-mid"
            >
              <span aria-hidden>{weekdayLetter(day)}</span>
              <span
                className={`size-4 rounded-[3px] border transition-colors duration-300 ${on ? "border-ink bg-ink" : day === now.day ? "border-ink bg-white" : "border-edge"}`}
              />
            </span>
          ))}
        </div>
        {!done && (
          <button
            type="button"
            className="link reach text-[14px]"
            onClick={() =>
              void quick
                .none(now.day, true)
                .then(look)
                .then(
                  () =>
                    say({
                      text: "No spending today",
                      undo: async () => {
                        await quick.none(now.day, false);
                        await look();
                        return api.saved();
                      },
                    }),
                  (e) => say({ text: why(e), bad: true }),
                )
            }
          >
            None today
          </button>
        )}
      </div>
    </section>
  );
};
