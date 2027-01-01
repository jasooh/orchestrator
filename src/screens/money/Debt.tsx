import { useEffect, useState } from "react";
import { Slider } from "../../components/ui/slider.tsx";
import { monthName } from "../../dates.ts";
import { about, exact, termAfter, termName } from "../../money.ts";
import { Select } from "../../parts/fields.tsx";
import { phone } from "../../phone.ts";
import { Legend, Plot, type Series } from "../../parts/Plot.tsx";
import { Box, Row, Stat, useMoney } from "./parts.tsx";

const monthYear = (day: string) => `${monthName(day).slice(0, 3)} ${day.slice(0, 4)}`;
const signed = (cents: number) => (cents > 0 ? `+${exact(cents)}` : exact(cents));

export const Debt = () => {
  const { view, act } = useMoney();
  const { debt } = view;
  const { planned, minimum } = debt;
  const cards = debt.cards.map((c) => ({ ...c, of: view.accounts.find((a) => a.id === c.id)! }));
  const series: Series[] = [
    { name: "Minimum only", points: minimum.curve, look: "light" },
    { name: "Planned payments", points: planned.curve },
  ];
  const end = [planned.curve.at(-1)![0], minimum.curve.at(-1)![0]].sort().at(-1)!;
  const start = planned.curve[0][0];
  const years = +end.slice(0, 4) - +start.slice(0, 4);
  const ticks: [string, string][] =
    years < 2
      ? planned.curve
          .concat(minimum.curve)
          .map(([d]) => d)
          .filter(
            (d, i, all) =>
              (phone ? ["01", "07"] : ["01", "04", "07", "10"]).includes(d.slice(5, 7)) && d.endsWith("-01") && all.indexOf(d) === i,
          )
          .map((d) => [d, `${monthName(d).slice(0, 3)}${d.slice(5, 7) === "01" ? ` ${d.slice(0, 4)}` : ""}`])
      : Array.from({ length: years }, (_, i) => +start.slice(0, 4) + 1 + i)
          .filter((_, i) => i % Math.ceil(years / (phone ? 5 : years < 12 ? 11 : 10)) === 0)
          .map((y) => [`${y}-01-01`, String(y)]);
  // Only what was chosen is saved. The plan decides the rest.
  const chosen = { work: debt.chosen[0] ? debt.work : null, study: debt.chosen[1] ? debt.study : null };
  const pay = (now: Partial<typeof chosen>) => void act({ payments: { ...chosen, ...now } }, "Payments saved");
  return (
    <div className="grid shrink-0 gap-6 pb-6">
      <Box title="Debt payoff">
        {debt.now === 0 ? (
          <p className="border-t border-line py-2 text-mid">No card debt</p>
        ) : (
          <>
            <div className="mb-4 grid grid-cols-4 items-end gap-3 phone:grid-cols-2">
              <Stat name="Debt-free by" bad={!planned.free}>
                {planned.free ? monthYear(planned.free) : "Never"}
              </Stat>
              <Stat name="Time left" bad={!planned.free}>
                {planned.free ? `${planned.months} ${planned.months === 1 ? "month" : "months"}` : "No end"}
              </Stat>
              <Stat name="Interest to pay">{planned.free ? about(planned.interest) : "No end"}</Stat>
              <Stat name="Saved vs minimum">
                {!planned.free ? "$0" : minimum.free ? about(minimum.interest - planned.interest) : "Minimum never ends"}
              </Stat>
            </div>
            <Plot id="money debt" label="Card debt until it is paid off" height={220} series={series} ticks={ticks} />
            <div className="mt-2 mb-3">
              <Legend of={[series[1], series[0]]} />
            </div>
            <div className="grid grid-cols-2 gap-7 max-[1300px]:grid-cols-1 max-[1300px]:gap-1">
              <Pay
                name="Work terms"
                cents={debt.work}
                least={view.minimums}
                most={debt.can}
                chosen={debt.chosen[0]}
                save={(work) => pay({ work })}
              />
              <Pay name="Study terms" cents={debt.study} least={view.minimums} chosen={debt.chosen[1]} save={(study) => pay({ study })} />
            </div>
          </>
        )}
      </Box>
      {debt.now > 0 && <PaidOffBy />}
      {phone && cards.length > 0 && (
        <Box title={monthName(debt.month)} side="Balance">
          {cards.map((c) => {
            const change = c.spent + c.interest - c.paid;
            return (
              <div key={c.id} className="border-t border-line py-2.5">
                <div className="flex justify-between gap-3 font-semibold">
                  <span className="truncate">{c.of.name}</span>
                  <span>{exact(Math.max(-c.of.balance, 0))}</span>
                </div>
                <p className="text-[14px] text-mid">
                  {c.of.rate / 100}% interest{c.first ? ", extra payments go here" : ""}
                </p>
                {c.known ? (
                  <dl className="mt-2 grid grid-cols-2 gap-x-5 text-[14px] [&>div]:flex [&>div]:justify-between [&_dt]:text-mid">
                    <div>
                      <dt>Spending</dt>
                      <dd className={c.spent > 0 ? "font-semibold text-alert" : ""}>{signed(c.spent)}</dd>
                    </div>
                    <div>
                      <dt>Interest</dt>
                      <dd>{signed(c.interest)}</dd>
                    </div>
                    <div>
                      <dt>Paid</dt>
                      <dd>{exact(-c.paid)}</dd>
                    </div>
                    <div>
                      <dt>Change</dt>
                      <dd className={`font-semibold ${change > 0 ? "text-alert" : ""}`}>{signed(change)}</dd>
                    </div>
                  </dl>
                ) : (
                  <p className="mt-1 text-[14px] text-mid">No statement</p>
                )}
              </div>
            );
          })}
        </Box>
      )}
      {!phone && cards.length > 0 && (
        <table className="w-full border-collapse" aria-label="Cards">
          <thead>
            <tr className="text-right text-mid [&>th]:pb-2 [&>th]:pl-3 [&>th]:font-normal">
              <th className="head !pl-0 text-left !font-bold text-ink">{monthName(debt.month)}</th>
              <th>New spending</th>
              <th>Interest</th>
              <th>Paid</th>
              <th>Change</th>
              <th>Balance</th>
            </tr>
          </thead>
          <tbody>
            {cards.map((c) => {
              const change = c.spent + c.interest - c.paid;
              return (
                <tr key={c.id} className="border-t border-line text-right [&>td]:py-1.5 [&>td]:pl-3 [&>td]:whitespace-nowrap">
                  <th className="py-1.5 text-left font-normal">
                    <span className="block font-semibold">{c.of.name}</span>
                    <span className="block text-[14px] text-mid">
                      {c.of.rate / 100}% interest{c.first ? ", extra payments go here" : ""}
                    </span>
                  </th>
                  {c.known ? (
                    <>
                      <td className={c.spent > 0 ? "font-semibold text-alert" : ""}>{signed(c.spent)}</td>
                      <td>{signed(c.interest)}</td>
                      <td>{exact(-c.paid)}</td>
                      <td className={`font-semibold ${change > 0 ? "text-alert" : ""}`}>{signed(change)}</td>
                    </>
                  ) : (
                    <td colSpan={4} className="text-mid">
                      No statement
                    </td>
                  )}
                  <td className="font-semibold">{exact(Math.max(-c.of.balance, 0))}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
      <Loans />
    </div>
  );
};

/** The term by which nothing should be owed on the cards. */
const PaidOffBy = () => {
  const { view, act } = useMoney();
  const { graduation, can } = view.debt;
  const terms = [view.terms[0].code];
  while (terms.length < 15) terms.push(termAfter(terms.at(-1)!));
  return (
    <Box title="Paid off by">
      <div className="grid grid-cols-3 items-end gap-3 border-t border-line pt-3 phone:grid-cols-2">
        <Select
          aria-label="Paid off by"
          className="phone:col-span-2"
          value={graduation?.code ?? ""}
          onChange={(e) =>
            void act({ graduation: +e.target.value || null }, e.target.value ? `Paid off by ${termName(e.target.value)}` : "Term removed")
          }
        >
          <option value="">Not set</option>
          {terms.map((code) => (
            <option key={code} value={code}>
              {termName(code)}
            </option>
          ))}
        </Select>
        {graduation && (
          <>
            <Stat name="Owed then" bad={graduation.owed > 0}>
              {about(graduation.owed)}
            </Stat>
            <Stat name="Needed in work terms" bad={graduation.needed === null || (can !== null && graduation.needed > can)}>
              {graduation.needed === null ? "No work term" : `${about(graduation.needed)} a month`}
            </Stat>
          </>
        )}
      </div>
    </Box>
  );
};

/** Not for the cards' plan, and paid back after school. */
const Loans = () => {
  const { view } = useMoney();
  const loans = view.accounts.filter((a) => a.kind === "loan");
  const then = view.terms.filter((t) => t.loans > 0).at(-1);
  if (!loans.length && !then) return null;
  return (
    <Box title="OSAP and loans">
      {loans.map((l) => (
        <Row
          key={l.id}
          name={
            <>
              <span className="font-semibold">{l.name}</span> <span className="text-mid">{l.rate ? `${l.rate / 100}% interest` : ""}</span>
            </>
          }
        >
          {exact(Math.max(-l.balance, 0))}
        </Row>
      ))}
      {then && <Row name={`After ${then.name}`}>{about(then.loans)}</Row>}
    </Box>
  );
};

const STEP = 1000;
/** The graph follows once the handle is let go. */
type PayProps = {
  name: string;
  cents: number;
  least: number;
  /** More than that isn't there. */
  most?: number | null;
  chosen: boolean;
  save: (cents: number | null) => void;
};
const Pay = ({ name, cents, least, most: can, chosen, save }: PayProps) => {
  const [now, setNow] = useState(cents);
  useEffect(() => setNow(cents), [cents]);
  const most = Math.max(200_000, least * 4, Math.ceil(cents / 100_000) * 100_000);
  const low = Math.floor(least / STEP) * STEP;
  const say = (n: number) => `${about(Math.max(n, least))} a month`;
  return (
    <div>
      <div className="flex items-baseline gap-3 phone:mb-2">
        <span className="flex-1">{name}</span>
        {chosen ? (
          <button type="button" className="link reach z-10 text-[14px]" aria-label={`${name}: Automatic`} onClick={() => save(null)}>
            Automatic
          </button>
        ) : (
          <span className="text-[14px] text-mid">Automatic</span>
        )}
        <span className="font-semibold">{say(now)}</span>
      </div>
      <Slider
        names={[`${name}, each month`]}
        say={say}
        filled
        min={low}
        max={most}
        step={STEP}
        value={[now]}
        onValueChange={([n]) => setNow(n)}
        onValueCommit={([n]) => Math.max(n, least) !== cents && save(Math.max(n, least))}
      />
      {chosen && can != null && cents > can && <p className="text-[14px] font-semibold text-alert">Most possible {about(can)}</p>}
    </div>
  );
};
