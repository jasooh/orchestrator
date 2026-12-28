import { useState } from "react";
import { Button } from "../../components/ui/button.tsx";
import { between, long } from "../../dates.ts";
import { about, type Plan } from "../../money.ts";
import { phone } from "../../phone.ts";
import { Figure, Screen } from "../../parts/Shell.tsx";
import { usePlanner } from "../../state.tsx";
import { useMoney } from "./parts.tsx";
import { firstDay } from "./Plan.tsx";
import { TermForm } from "./TermForm.tsx";

export const NewTerm = ({ code, close }: { code: string; close: () => void }) => {
  const { view, act } = useMoney();
  const { now } = usePlanner();
  const term = view.terms.find((t) => t.code === code)!;
  const [plan, setPlan] = useState<Plan>(term.plan);
  const first = firstDay(code),
    days = between(now.day, first);
  // What is there when it starts.
  const n = view.terms.indexOf(term);
  const before = n > 0 ? view.terms[n - 1] : null;
  const rows: [string, string][] = [
    ["Term savings", about(before?.savings ?? view.savings)],
    ["Emergency fund", about(view.basics.emergency)],
    ["Card debt", about(before?.debt ?? view.debt.now)],
    ["Bills", `${about(view.monthly_bills)} a month`],
  ];
  const save = (
    <Button variant="solid" onClick={async () => (await act({ term: plan }, `${term.name} planned`)) && close()}>
      {days > 0 ? "Start term" : "Save term"}
    </Button>
  );
  return (
    <Screen
      title={term.name}
      close={close}
      bar={
        <div data-bar="low" className="grid shrink-0 border-t border-line px-5 py-3 short:hidden">
          {save}
        </div>
      }
      actions={
        !phone && (
          <>
            <button type="button" className="link reach" onClick={close}>
              Cancel
            </button>
            {save}
          </>
        )
      }
      panel={
        <>
          <Figure
            label={days < 0 ? "Days in" : "Starts in"}
            big={days === 0 ? "Today" : Math.abs(days) === 1 ? "1 day" : `${Math.abs(days)} days`}
          >
            <strong className="font-semibold">{long(first)}</strong>
          </Figure>
          <section aria-label="Carried over">
            <h2 className="head mb-3">{before ? "Carried over" : "Now"}</h2>
            {rows.map(([name, text]) => (
              <div key={name} className="flex min-h-[42px] items-center justify-between border-t border-rule font-semibold">
                <span>{name}</span>
                <span>{text}</span>
              </div>
            ))}
          </section>
        </>
      }
    >
      <div className="w-[440px] max-w-full">
        <TermForm plan={plan} change={(p) => setPlan((old) => ({ ...old, ...p }))} />
      </div>
    </Screen>
  );
};
