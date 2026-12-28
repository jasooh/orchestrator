import { monthDay } from "../../dates.ts";
import { about, exact } from "../../money.ts";
import { Typed, written } from "../../parts/Typed.tsx";
import { Bar, Box, Cash, useMoney } from "./parts.tsx";

export const Savings = () => {
  const { view, act } = useMoney();
  const { next_study: next, basics } = view;
  const each = view.goals.reduce((sum, g) => sum + (g.each ?? 0), 0);
  const save = (id: number | null, before: string) => (text: string) => act({ goal: { id, text } }, written(before, text));
  return (
    <div className="grid shrink-0 grid-cols-2 items-start gap-4 pb-6 phone:grid-cols-1">
      {next ? (
        <Box title={`For ${next.name}`} side={`by ${monthDay(next.by)}`}>
          <p className="mb-2 text-[19px] font-semibold">
            {about(next.saved)} of {about(next.total)}
          </p>
          <Bar part={next.saved} of={next.total} label={`${about(next.saved)} of ${about(next.total)} saved`} />
          <p className="mt-2 mb-3 text-[14px] text-mid">{next.each > 0 ? `${about(next.each)} a payday` : "Saved"}</p>
          {next.parts.map(([name, have, need]) => (
            <div key={name} className="border-t border-line pt-[7px] pb-2.5">
              <div className="mb-1.5 flex justify-between gap-3">
                <span className="truncate font-semibold">{name}</span>
                <span className={have ? "" : "text-mid"}>
                  {about(have)} of {about(need)}
                </span>
              </div>
              <Bar part={have} of={need} label={`${name}, ${about(have)} of ${about(need)}`} />
            </div>
          ))}
        </Box>
      ) : (
        <Box title="Next study term">
          <p className="border-t border-line py-2 text-mid">None planned</p>
        </Box>
      )}
      <Box
        title="Saving goals"
        side={
          each > 0 &&
          (view.goals_fit ? `${about(each)} a payday` : <span className="font-semibold text-alert">{about(each)} a payday, too much</span>)
        }
      >
        <div className="border-t border-line pt-2 pb-3">
          <span className="font-semibold">Emergency fund</span>
          <Kept
            name="Emergency fund"
            saved={basics.emergency}
            goal={basics.emergency_goal}
            save={(emergency) => void act({ basics: { ...basics, emergency } }, "Emergency fund saved")}
            aim={(emergency_goal) => void act({ basics: { ...basics, emergency_goal } }, "Emergency fund saved")}
          />
        </div>
        {view.goals.map((g) => (
          <div key={g.id} className="border-t border-line pt-1.5 pb-3">
            <Typed
              text={g.text}
              name="Goal"
              empty="Name, amount and date"
              save={save(g.id, g.text)}
              className="block h-[27px] phone:relative phone:-mt-2 phone:-mb-[9px] phone:h-11"
            />
            <span className={`block text-[14px] ${g.cents && g.by ? "text-mid" : "text-alert"}`}>
              {!g.cents ? "Needs an amount" : !g.by ? "Needs a date" : g.each ? `${about(g.each)} a payday` : "Saved"}
            </span>
            {g.cents !== null && (
              <Kept
                name={g.title}
                saved={g.saved}
                goal={g.cents}
                save={(cents) => void act({ saved: [g.id, cents] }, `${g.title}: ${exact(cents)} saved`)}
              />
            )}
          </div>
        ))}
        <div key={`new ${view.goals.length}`} className="flex h-[45px] border-t border-line">
          <Typed text="" name="Goal" empty="Name, amount and date" save={save(null, "")} />
        </div>
      </Box>
    </div>
  );
};

type KeptProps = { name: string; saved: number; goal: number; save: (cents: number) => void; aim?: (cents: number) => void };
const Kept = ({ name, saved, goal, save, aim }: KeptProps) => (
  <>
    <div className="my-2 flex items-center gap-2 text-mid">
      <Cash label={`${name}, saved`} cents={saved} onSave={save} className="h-[34px] w-[100px] text-ink" />
      of {aim ? <Cash label={`${name}, goal`} cents={goal} onSave={aim} className="h-[34px] w-[100px] text-ink" /> : exact(goal)}
    </div>
    <Bar part={saved} of={goal} label={`${name}, ${about(saved)} of ${about(goal)}`} />
  </>
);
