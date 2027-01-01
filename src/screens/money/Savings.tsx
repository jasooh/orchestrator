import { useRef, useState } from "react";
import { Button } from "../../components/ui/button.tsx";
import { Dialog } from "../../components/ui/dialog.tsx";
import { monthDay } from "../../dates.ts";
import { about, exact, type Goal } from "../../money.ts";
import { Field } from "../../parts/fields.tsx";
import { Typed, written } from "../../parts/Typed.tsx";
import { AccountForm, Pick, places } from "./AddMoney.tsx";
import { Bar, Box, Cash, useMoney } from "./parts.tsx";

export const Savings = () => {
  const { view, act, planTerm } = useMoney();
  const { next_study: next } = view;
  const { payday, emergency, emergency_goal } = view.basics;
  const basics = { payday, emergency, emergency_goal };
  const [adding, setAdding] = useState(false);
  const [bought, setBought] = useState<Goal | null>(null);
  const last = useRef<Goal | null>(null);
  if (bought) last.current = bought;
  const unset = view.terms.find((t) => t.code === next?.unset);
  const each = view.goals.reduce((sum, g) => sum + (g.each ?? 0), 0);
  const save = (id: number | null, before: string) => (text: string) => act({ goal: { id, text } }, written(before, text));
  return (
    <div className="grid shrink-0 grid-cols-2 items-start gap-4 pb-6 max-[1300px]:grid-cols-1">
      {!view.accounts.some((a) => a.kind === "savings") && (
        <div className="col-span-full flex min-h-[62px] items-center gap-4 rounded-box border border-edge px-4">
          <strong className="flex-1 font-semibold">No savings account</strong>
          <Button variant="solid" onClick={() => setAdding(true)}>
            Add account
          </Button>
          <Dialog title="Savings account" open={adding} onClose={() => setAdding(false)}>
            <AccountForm is="savings" close={() => setAdding(false)} />
          </Dialog>
        </div>
      )}
      {next ? (
        <Box title={`For ${next.name}`} side={`by ${monthDay(next.by)}`}>
          <p className="mb-2 text-[19px] font-semibold">
            {about(next.saved)} of {about(next.total)}
          </p>
          <Bar id="next term" part={next.saved} of={next.total} label={`${about(next.saved)} of ${about(next.total)} saved`} />
          <p className="mt-2 mb-3 text-[14px] text-mid">
            {next.each > 0
              ? `${about(next.each)} a payday${next.paydays ? `, ${next.paydays} ${next.paydays === 1 ? "payday" : "paydays"}` : ""}`
              : "Saved"}
          </p>
          {unset && (
            <div className="flex min-h-[50px] items-center gap-3 border-t border-line">
              <span className="flex-1 font-semibold">Tuition{view.terms.length > 1 && next.name !== unset.name && `, ${unset.name}`}</span>
              <span className="font-semibold text-alert">Not set</span>
              <Button size="small" onClick={() => planTerm(unset.code)}>
                Set tuition
              </Button>
            </div>
          )}
          {next.parts.map(([name, have, need], i) => (
            <div key={name} className="border-t border-line pt-[7px] pb-2.5">
              <div className="mb-1.5 flex justify-between gap-3">
                <span className="truncate font-semibold">{name}</span>
                <span className={have ? "" : "text-mid"}>
                  {about(have)} of {about(need)}
                </span>
              </div>
              <Bar id={`part ${i}`} part={have} of={need} label={`${name}, ${about(have)} of ${about(need)}`} />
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
            id="emergency"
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
            <div className="flex justify-between gap-3 text-[14px]">
              <span className={g.cents && g.by ? "text-mid" : "text-alert"}>
                {!g.cents ? "Needs an amount" : !g.by ? "Needs a date" : g.each ? `${about(g.each)} a payday` : "Saved"}
              </span>
              {g.cents !== null && (
                <button type="button" className="link reach" aria-label={`${g.title}, bought`} onClick={() => setBought(g)}>
                  Bought
                </button>
              )}
            </div>
            {g.cents !== null && (
              <Kept
                id={`goal ${g.id}`}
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
        <Dialog title={last.current?.title ?? ""} open={!!bought} onClose={() => setBought(null)}>
          {last.current && <Bought key={last.current.id} goal={last.current} close={() => setBought(null)} />}
        </Dialog>
      </Box>
    </div>
  );
};

const Bought = ({ goal, close }: { goal: Goal; close: () => void }) => {
  const { view, act } = useMoney();
  const of = places(view.accounts, "spending");
  const chequing = of.find((a) => a.kind === "chequing")?.id ?? null;
  const [cents, setCents] = useState(goal.cents);
  const [account, setAccount] = useState(chequing);
  const save = () =>
    act({ bought: { goal: goal.id, cents: cents!, account: account === chequing ? null : account } }, `${goal.title} bought`);
  return (
    <form
      onSubmit={async (e) => {
        e.preventDefault();
        if (cents && (await save())) close();
      }}
    >
      <div className="grid grid-cols-2 gap-4">
        <Field label="Price">
          <Cash label="Price" cents={cents} onType={setCents} auto />
        </Field>
        <Pick label="Account" of={of} value={account} choose={setAccount} />
      </div>
      <div className="mt-6 flex justify-end">
        <Button type="submit" variant="solid" disabled={!cents}>
          Save
        </Button>
      </div>
    </form>
  );
};

type KeptProps = { id: string; name: string; saved: number; goal: number; save: (cents: number) => void; aim?: (cents: number) => void };
const Kept = ({ id, name, saved, goal, save, aim }: KeptProps) => (
  <>
    <div className="my-2 flex items-center gap-2 text-mid">
      <Cash label={`${name}, saved`} cents={saved} onSave={save} className="h-[34px] w-[100px] text-ink" />
      of {aim ? <Cash label={`${name}, goal`} cents={goal} onSave={aim} className="h-[34px] w-[100px] text-ink" /> : exact(goal)}
    </div>
    <Bar id={id} part={saved} of={goal} label={`${name}, ${about(saved)} of ${about(goal)}`} />
  </>
);
