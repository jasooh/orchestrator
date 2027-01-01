import { useState } from "react";
import { monthDay, plus } from "../../dates.ts";
import { about, firstDay } from "../../money.ts";
import { Legend, Plot, type Series } from "../../parts/Plot.tsx";
import { Typed, written } from "../../parts/Typed.tsx";
import { usePlanner } from "../../state.tsx";
import { Bar, Box, Cash, Day, Row, useMoney } from "./parts.tsx";
import { doing, TermForm } from "./TermForm.tsx";

const names = Object.fromEntries(doing);

export const Plan = () => {
  const { view, act } = useMoney();
  const [code, setCode] = useState(view.terms[0].code);
  const term = view.terms.find((t) => t.code === code) ?? view.terms[0];
  const series: Series[] = [
    { name: "Term savings", points: view.curve.map((p) => [p.day, p.savings]), area: true },
    { name: "Card debt", points: view.curve.map((p) => [p.day, p.debt]), look: "dash" },
  ];
  const short = term.ahead;
  /** Missing in the term itself, and not only until something is confirmed. */
  const missing = (t: typeof term) => (t.planned && t.short > 0 && !t.ahead?.unsure ? about(t.short) : null);
  return (
    <div className="grid shrink-0 gap-4 pb-6">
      <Box title="Terms">
        <Plot
          id="money terms"
          label="Term savings and card debt over five terms"
          height={190}
          series={series}
          ticks={[]}
          bands={view.terms.map((t, i) => ({
            from: firstDay(t.code),
            to: view.terms[i + 1] ? firstDay(view.terms[i + 1].code) : plus(view.curve.at(-1)!.day, 1),
            title: t.name,
            short: t.name.replace(/^(Fall|...)\w* ..(..)$/, "$1 $2"),
            text: names[t.plan.doing],
            guess: !t.planned,
            bad: missing(t) ?? undefined,
            on: t.code === term.code,
            press: () => setCode(t.code),
          }))}
        />
        <Legend of={series} />
      </Box>
      <div className="grid grid-cols-2 items-start gap-4 max-[1300px]:grid-cols-1">
        <Budget />
        <Box
          title={term.name}
          side={
            short && (
              <span className={`font-semibold ${short.unsure ? "" : "text-alert"}`}>
                {about(short.cents)} short{short.term !== term.name && ` in ${short.term}`}
                {short.unsure && " until confirmed"}
              </span>
            )
          }
        >
          <TermForm
            key={term.code}
            plan={term.plan}
            change={(p) => void act({ term: { ...term.plan, ...p } }, `${term.name} saved`)}
            first={term !== view.terms[0]}
          />
          {term === view.terms[0] && <NextPayday />}
          <Row name="Savings at end">{about(term.savings)}</Row>
          <Row name="Card debt at end">{about(term.debt)}</Row>
          {term.loans > 0 && <Row name="OSAP debt at end">{about(term.loans)}</Row>}
        </Box>
      </div>
    </div>
  );
};

const NextPayday = () => {
  const { view, act } = useMoney();
  const { now } = usePlanner();
  const e = view.each;
  const { payday: _, emergency, emergency_goal } = view.basics;
  const set = (payday: string | null) => void act({ basics: { payday, emergency, emergency_goal } }, `Payday ${monthDay(payday!)}`);
  const rows: [string, number][] = [
    ["In chequing", e.chequing],
    ["Pay", e.pay],
    ["From savings", e.from_savings],
    ["Bills and card minimums", -e.bills],
    ["Next study term", -e.next_term],
    ["Extra on cards", -e.cards],
    ["Emergency fund", -e.emergency],
    ["Saving goals", -e.goals],
    ["For later", -e.later],
  ];
  return (
    <section aria-label="Next payday" className="border-t border-ink">
      <div className="flex min-h-[50px] items-center justify-between gap-3">
        <span className="font-semibold">Next payday</span>
        <Day key={view.payday} label="Payday date" day={view.payday} save={set} from={now.day} className="h-[34px] !w-[150px]" />
      </div>
      {!view.payday_known && <p className="pb-2 text-[14px] text-alert">Date guessed</p>}
      {rows
        .filter(([, cents]) => cents !== 0)
        .map(([name, cents]) => (
          <Row key={name} name={name}>
            {about(cents)}
          </Row>
        ))}
      <div className="border-y border-ink">
        <Row name="To spend" strong>
          <span className={e.left < 0 ? "text-alert" : ""}>{about(e.left)}</span>
        </Row>
      </div>
    </section>
  );
};

const Budget = () => {
  const { view, act } = useMoney();
  const { rent, rent_mine } = view.terms[0].plan;
  const mine = rent_mine ? rent : 0;
  const total = view.minimums + view.monthly_bills + mine + view.lines.reduce((sum, l) => sum + l.monthly, 0);
  return (
    <Box title="Monthly budget" side={`${about(total)} a month`}>
      <Row name="Card minimums">{about(view.minimums)}</Row>
      <Row name="Bills">{about(view.monthly_bills)}</Row>
      {mine > 0 && <Row name="Rent">{about(mine)}</Row>}
      {view.lines.map((l) => {
        const left = l.monthly - l.spent;
        const save = (name: string) => act({ line: { id: l.id, name, monthly: l.monthly } }, written(l.name, name));
        return (
          <div key={l.id} className="flex min-h-[52px] items-center gap-3 border-t border-line">
            <div className="w-[96px] shrink-0">
              <Typed text={l.name} name="Budget line" empty="New line" save={save} className="h-9 phone:h-11" />
            </div>
            <div className="min-w-0 flex-1">
              <span className={`mb-1 block text-[14px] ${left < 0 ? "font-semibold text-alert" : "text-mid"}`}>
                {left < 0 ? `${about(-left)} over` : `${about(left)} left`}
              </span>
              <Bar
                id={`line ${l.id}`}
                part={l.spent}
                of={l.monthly}
                bad={left < 0}
                label={`${about(l.spent)} of ${about(l.monthly)} spent this month`}
              />
            </div>
            <Cash
              label={`${l.name} a month`}
              cents={l.monthly}
              className="h-[34px] w-[84px] shrink-0"
              onSave={(monthly) => void act({ line: { id: l.id, name: l.name, monthly } }, `${l.name} saved`)}
            />
          </div>
        );
      })}
      <div key={`new ${view.lines.length}`} className="flex h-[45px] border-t border-line">
        <Typed
          text=""
          name="Budget line"
          empty="New line"
          save={(name) => act({ line: { id: null, name, monthly: 0 } }, written("", name))}
        />
      </div>
    </Box>
  );
};
