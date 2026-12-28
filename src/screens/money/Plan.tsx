import { useState } from "react";
import { monthDay, plus } from "../../dates.ts";
import { about } from "../../money.ts";
import { Input } from "../../parts/fields.tsx";
import { Legend, Plot, type Series } from "../../parts/Plot.tsx";
import { phone } from "../../phone.ts";
import { Typed, written } from "../../parts/Typed.tsx";
import { usePlanner } from "../../state.tsx";
import { Bar, Box, Cash, Row, useMoney } from "./parts.tsx";
import { doing, TermForm } from "./TermForm.tsx";

/** The first day of a term, by its code: 1271 starts in January 2027. */
export const firstDay = (code: string) => `${1900 + Math.floor(+code / 10)}-0${+code % 10}-01`;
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
  return (
    <div className="grid shrink-0 gap-4 pb-6">
      <Box title="Terms">
        <Plot
          label="Term savings and card debt over five terms"
          height={190}
          series={series}
          ticks={[]}
          bands={view.terms.map((t, i) => ({
            from: firstDay(t.code),
            to: view.terms[i + 1] ? firstDay(view.terms[i + 1].code) : plus(view.curve.at(-1)!.day, 1),
            title: phone ? t.name.replace(/^(Fall|...)\w* ..(..)$/, "$1 $2") : t.name,
            text: names[t.plan.doing] + (t.planned || phone ? "" : ", guess"),
            bad: t.planned && t.short > 0 ? (phone ? "Short" : `${about(t.short)} short`) : undefined,
            on: t.code === term.code,
            press: () => setCode(t.code),
          }))}
        />
        <Legend of={series} />
      </Box>
      <div className="grid grid-cols-2 items-start gap-4 phone:grid-cols-1">
        <Budget />
        <Box
          title={term.name}
          side={
            short && (
              <span className="font-semibold text-alert">
                {about(short[1])} short{short[0] !== term.name && ` in ${short[0]}`}
              </span>
            )
          }
        >
          <TermForm key={term.code} plan={term.plan} change={(p) => void act({ term: { ...term.plan, ...p } }, `${term.name} saved`)} />
          {term === view.terms[0] && <EachPayday />}
          <Row name="Savings at end">{about(term.savings)}</Row>
          <Row name="Card debt at end">{about(term.debt)}</Row>
        </Box>
      </div>
    </div>
  );
};

const EachPayday = () => {
  const { view } = useMoney();
  const e = view.each;
  const rows: [string, number][] = [
    ["Bills and card minimums", e.bills],
    ["Next study term", e.next_term],
    ["Extra on cards", e.cards],
    ["Emergency fund", e.emergency],
    ["Saving goals", e.goals],
  ];
  return (
    <>
      <div className="flex min-h-[50px] items-center justify-between gap-3 border-t border-ink">
        <span className="font-semibold">Each payday</span>
        <Payday key={view.payday} />
      </div>
      {!view.payday_known && <p className="pb-2 text-[14px] text-alert">Date guessed</p>}
      {(e.pay > 0 || e.from_savings === 0) && <Row name="Pay">{about(e.pay)}</Row>}
      {e.from_savings > 0 && <Row name="From savings">{about(e.from_savings)}</Row>}
      {rows
        .filter(([, cents]) => cents > 0)
        .map(([name, cents]) => (
          <Row key={name} name={name}>
            {about(-cents)}
          </Row>
        ))}
      <div className="border-t border-ink">
        <Row name="Left to spend" strong>
          <span className={e.left < 0 ? "text-alert" : ""}>{about(e.left)}</span>
        </Row>
      </div>
    </>
  );
};

/** Half a date is a date too, so it is saved when it is left. */
const Payday = () => {
  const { view, act } = useMoney();
  const { now } = usePlanner();
  const [day, setDay] = useState(view.payday);
  const done = () => {
    if (day === view.payday) return;
    if (day < now.day) setDay(view.payday);
    else void act({ basics: { ...view.basics, payday: day } }, `Payday ${monthDay(day)}`);
  };
  return (
    <Input
      type="date"
      aria-label="Next payday"
      className="h-[34px] !w-[150px]"
      value={day}
      min={now.day}
      onChange={(e) => setDay(e.target.value)}
      onBlur={done}
    />
  );
};

const Budget = () => {
  const { view, act } = useMoney();
  const total = view.minimums + view.monthly_bills + view.lines.reduce((sum, l) => sum + l.monthly, 0);
  return (
    <Box title="Monthly budget" side={`${about(total)} a month`}>
      <Row name="Card minimums">{about(view.minimums)}</Row>
      <Row name="Bills">{about(view.monthly_bills)}</Row>
      {view.lines.map((l) => {
        const left = l.monthly - l.spent;
        const save = (name: string) => act({ line: { id: l.id, name, monthly: l.monthly } }, written(l.name, name));
        return (
          <div key={l.id} className="flex min-h-[52px] items-center gap-3 border-t max-[1300px]:gap-2 border-line">
            <div className="w-[96px] shrink-0 max-[1300px]:w-[72px]">
              <Typed text={l.name} name="Budget line" empty="New line" save={save} className="h-9 phone:h-11" />
            </div>
            <div className="min-w-0 flex-1">
              <span className={`mb-1 block text-[14px] ${left < 0 ? "font-semibold text-alert" : "text-mid"}`}>
                {left < 0 ? `${about(-left)} over` : `${about(left)} left`}
              </span>
              <Bar part={l.spent} of={l.monthly} bad={left < 0} label={`${about(l.spent)} of ${about(l.monthly)} spent this month`} />
            </div>
            <Cash
              label={`${l.name} a month`}
              cents={l.monthly}
              className="h-[34px] w-[84px] shrink-0 max-[1300px]:w-[74px] max-[1300px]:px-1.5"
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
