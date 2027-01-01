import { useEffect, useState } from "react";
import { Button } from "../../components/ui/button.tsx";
import { between, monthDay } from "../../dates.ts";
import { about, exact, money } from "../../money.ts";
import { Count } from "../../motion.tsx";
import { phone } from "../../phone.ts";
import { Heading, Figure, SlantBar } from "../../parts/Shell.tsx";
import { usePlanner } from "../../state.tsx";
import { AsOf, Bar, Cash, useMoney } from "./parts.tsx";
import { Select } from "../../parts/fields.tsx";

const Line = ({ name, children, bad }: { name: string; children: React.ReactNode; bad?: boolean }) => (
  <div className="flex min-h-7 items-center justify-between gap-3">
    <span className="min-w-0 truncate text-mid">{name}</span>
    <span className={`shrink-0 font-semibold ${bad ? "text-alert" : ""}`}>{children}</span>
  </div>
);

/** What makes up the figure, line by line. */
const Lines = () => {
  const { view } = useMoney();
  const { now } = usePlanner();
  const chequing = view.accounts.find((a) => a.kind === "chequing");
  return (
    <>
      <Line name="In chequing">
        <Count id="money chequing">{exact(view.chequing)}</Count>
      </Line>
      {chequing && chequing.known < now.day && (
        <p className="-mt-1 mb-1 text-[14px]">
          <AsOf account={chequing} />
        </p>
      )}
      <Line name={`Bills before ${monthDay(view.until)}`}>{exact(-view.due)}</Line>
      {view.set.map(([name, cents]) => (
        <Line key={name} name={name} bad={name === "On cards"}>
          {exact(-cents)}
        </Line>
      ))}
      <div className="mt-2 border-t border-rule pt-2">
        <Line name="Term savings">
          <Count id="money savings">{exact(view.savings)}</Count>
        </Line>
      </div>
    </>
  );
};
/** Until the next pay, or today's if it isn't there yet. */
const Until = () => {
  const { view } = useMoney();
  const { now } = usePlanner();
  return view.until > now.day ? monthDay(view.until) : "today's pay";
};

// Never more than there is.
const big = (left: number) => (
  <span className={left < 0 ? "text-alert" : ""}>
    <Count id="money left">{about(left < 0 ? left : Math.floor(left / 100) * 100)}</Count>
  </span>
);

/** What the phone has at the bottom of Money. */
export const LeftBar = ({ press }: { press: () => void }) => {
  const { view } = useMoney();
  return (
    <SlantBar big={big(view.left)} action="Calculator" press={press}>
      <strong className="block font-semibold">Left to spend</strong>
      <span className="text-mid">
        until <Until />
      </span>
    </SlantBar>
  );
};
/** And after the overview. */
export const Below = () => (
  <>
    <section aria-label="Left to spend">
      <h2 className="head mb-2">Left to spend</h2>
      <Lines />
    </section>
    <CardDebt />
  </>
);

export const Panel = () => {
  const { view } = useMoney();
  return (
    <>
      <section aria-label="Left to spend">
        <Figure label="Left to spend" big={big(view.left)}>
          <strong className="font-semibold">
            Until <Until />
          </strong>
        </Figure>
        <Lines />
      </section>
      <Calculator />
      <CardDebt />
    </>
  );
};

const CardDebt = () => {
  const { view } = useMoney();
  const cards = view.accounts.filter((a) => a.kind === "card");
  const paid = view.debt.most - view.debt.now;
  return (
    <>
      {cards.length > 0 && (
        <section aria-label="Card debt" className="mt-9">
          <Heading
            className="mb-3"
            side={
              <strong className="font-semibold">
                <Count id="money owed">{exact(view.debt.now)}</Count>
              </strong>
            }
          >
            Card debt
          </Heading>
          <Bar id="paid off" part={paid} of={view.debt.most} label={`${about(paid)} of ${about(view.debt.most)} paid off`} />
          <div className="mt-2 mb-2 flex justify-between text-[14px] text-mid">
            <span>Paid off</span>
            <span>
              {about(paid)} of {about(view.debt.most)}
            </span>
          </div>
          {cards.map((c) => (
            <div key={c.id} className="flex min-h-[50px] items-center justify-between gap-3 border-t border-rule">
              <span className="min-w-0">
                <span className="block truncate font-semibold">{c.name}</span>
                <span className="block text-[14px] text-mid">{c.rate / 100}% interest</span>
              </span>
              <span className="font-semibold">{exact(Math.max(-c.balance, 0))}</span>
            </div>
          ))}
        </section>
      )}
    </>
  );
};

export const Calculator = () => {
  const { view, act, failed } = useMoney();
  const { now, say } = usePlanner();
  const [price, setPrice] = useState<number | null>(0);
  const [category, setCategory] = useState("");
  const [sooner, setSooner] = useState<number | null>(null);
  const cents = price ?? 0;
  useEffect(() => {
    if (!cents || !view.debt.now) return setSooner(null);
    let here = true;
    const timer = setTimeout(() => void money.sooner(cents, now.day).then((n) => here && setSooner(n), failed), 150);
    return () => {
      here = false;
      clearTimeout(timer);
    };
  }, [cents, view]);
  const days = Math.max(between(now.day, view.until), 1);
  const after = view.left - cents;
  const each = (n: number) => about(Math.floor(Math.max(n, 0) / days / 100) * 100);
  const lines = view.lines.map((l) => l.name);
  const into = category || (lines.includes("Other") ? "Other" : lines[0]) || "";
  const clear = () => setPrice(0);
  return (
    <section aria-label="Purchase calculator" className="mt-6 phone:mt-0">
      {!phone && <h2 className="head mb-2.5">Purchase calculator</h2>}
      <Cash label="Price" before="Price $" cents={price} onType={setPrice} className="h-11" />
      {cents > 0 && (
        <>
          <div className="my-2.5">
            <Bar id="price" part={Math.max(after, 0)} of={Math.max(view.left, 1)} label={`${exact(after)} left`} />
          </div>
          <Line name="Left to spend">
            {exact(view.left)} → <span className={after < 0 ? "text-alert" : ""}>{exact(after)}</span>
          </Line>
          <Line name="Per day">
            {each(view.left)} → {each(after)}
          </Line>
          {sooner !== null && (
            <Line name="If put on debt">{sooner === 0 ? "Same day" : `Paid off ${sooner} ${sooner === 1 ? "day" : "days"} sooner`}</Line>
          )}
          {lines.length > 0 && (
            <label className="mt-1 flex min-h-10 items-center justify-between gap-3">
              <span className="text-mid">Category</span>
              <Select className="h-9 !w-[160px]" value={into} onChange={(e) => setCategory(e.target.value)}>
                {lines.map((l) => (
                  <option key={l}>{l}</option>
                ))}
              </Select>
            </label>
          )}
          <div className="mt-2 grid grid-cols-2 gap-2">
            <Button
              variant="solid"
              onClick={() => {
                clear();
                say({ text: "Purchase skipped" });
              }}
            >
              Skip purchase
            </Button>
            <Button
              onClick={async () => {
                if (await act({ spend: { name: "", cents, category: into, day: now.day, account: null } }, `${exact(cents)} added`))
                  clear();
              }}
            >
              Add to spending
            </Button>
            <Button className="col-span-2" onClick={async () => (await act({ wait: cents }, "Reminder set")) && clear()}>
              Remind in 2 days
            </Button>
          </div>
        </>
      )}
      {view.waits.map((w) => (
        <div key={w.id} className="mt-2 flex min-h-11 items-center gap-4 border-t border-rule">
          <span className="flex-1">
            <strong className="font-semibold">{exact(w.cents)}</strong>{" "}
            <span className="text-mid">{w.until <= now.day ? "Decide today" : `Decide ${monthDay(w.until)}`}</span>
          </span>
          <button type="button" className="link reach" onClick={() => setPrice(w.cents)}>
            Look
          </button>
          <button type="button" className="link reach" onClick={() => void act({ decided: w.id }, "Reminder deleted")}>
            Delete
          </button>
        </div>
      ))}
    </section>
  );
};
