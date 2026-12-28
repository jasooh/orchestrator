import { useRef, useState } from "react";
import { Button } from "../../components/ui/button.tsx";
import { Checkbox } from "../../components/ui/checkbox.tsx";
import { Dialog } from "../../components/ui/dialog.tsx";
import { between, dayNumber, monthDay, plus, short } from "../../dates.ts";
import { about, exact, kinds, type Account } from "../../money.ts";
import { Select } from "../../parts/fields.tsx";
import { phone } from "../../phone.ts";
import { Plot } from "../../parts/Plot.tsx";
import { ToCalendar } from "../../parts/Shell.tsx";
import { usePlanner } from "../../state.tsx";
import { AccountForm } from "./AddMoney.tsx";
import { Box, useMoney } from "./parts.tsx";

const every = { month: "a month", year: "a year", once: "once" };

export const Overview = ({ pick }: { pick: (file: string) => void }) => {
  const { view, act, planTerm } = useMoney();
  const { now } = usePlanner();
  const term = view.terms.find((t) => t.code === view.new_term);
  const days = between(now.day, view.payday);
  return (
    <div className="grid shrink-0 gap-4 pb-6">
      {term && (
        <div className="flex min-h-[62px] items-center gap-4 rounded-box border border-edge px-4">
          <strong className="flex-1 font-semibold">{term.name} isn't planned</strong>
          <Button variant="solid" onClick={() => planTerm(term.code)}>
            Plan term
          </Button>
        </div>
      )}
      <Box title="Chequing balance" side={`Forecast to ${monthDay(view.payday)}`}>
        <Plot
          label={`Chequing balance, ${about(view.forecast[0][1])} today and ${about(view.forecast.at(-1)![1])} on ${monthDay(view.payday)}`}
          height={136}
          cells
          series={[
            { name: "Balance", points: [...view.forecast, [plus(view.payday, 1), view.forecast.at(-1)![1]]], area: true, step: true },
          ]}
          ticks={Array.from({ length: days + 1 }, (_, i) => plus(now.day, i))
            .filter((_, i) => i % (phone ? Math.ceil((days + 1) / 9) : 1) === 0)
            .map((d) => [d, String(dayNumber(d))])}
        />
      </Box>
      <div className="grid grid-cols-2 gap-4 phone:grid-cols-1">
        <Spending />
        <Box title="Bills and income" side={<ToCalendar />}>
          {view.coming.map((c) => (
            <div key={`${c.what} ${c.day}`} className="flex min-h-[39px] items-center border-t border-line">
              {c.what ? (
                <Checkbox
                  className="-ml-2.5"
                  checked={false}
                  aria-label={`${c.name}, ${monthDay(c.day)}, paid`}
                  onCheckedChange={() => void act({ pay: { what: c.what!, due: c.day, cents: -c.cents } }, `${c.name} paid`)}
                />
              ) : (
                <span className="w-[30px] shrink-0" />
              )}
              <span className={`w-[62px] shrink-0 ${c.late ? "font-semibold text-alert" : "text-mid"}`}>{short(c.day, now.day)}</span>
              <span className="min-w-0 flex-1 truncate font-semibold">{c.name}</span>
              <span className="ml-2 shrink-0 font-semibold">{c.cents > 0 ? `+${about(c.cents)}` : exact(-c.cents)}</span>
            </div>
          ))}
          {!view.coming.length && <p className="border-t border-line py-2 text-mid">None before {monthDay(view.payday)}</p>}
        </Box>
      </div>
      {view.trials.map((t) => (
        <div
          key={t.id}
          className="flex min-h-[62px] items-center gap-2 rounded-box border border-edge px-3.5 phone:flex-wrap phone:py-3 phone:[&>button]:flex-1"
        >
          <span className="flex-1 leading-[1.35] phone:mb-1 phone:basis-full">
            <strong className="block font-semibold">
              {t.title}: free trial ends {short(t.ends, now.day)}
            </strong>
            <span className="text-[14px] text-alert">
              {exact(t.cents)} {every[t.every]} after that
            </span>
          </span>
          <Button size="small" onClick={() => void act({ trial: [t.id, "keep"] }, `${t.title} kept`)}>
            Keep
          </Button>
          {t.cancel ? (
            <span className="px-3.5 font-semibold">Reminder set</span>
          ) : (
            <Button size="small" variant="solid" onClick={() => void act({ trial: [t.id, "cancel"] }, "Reminder set")}>
              Remind to cancel
            </Button>
          )}
        </div>
      ))}
      <Accounts pick={pick} />
      <Transactions />
    </div>
  );
};

const MOST = 6;
const Spending = () => {
  const { view } = useMoney();
  const all = view.spending.slice(0, MOST);
  const most = Math.max(...all.flatMap((s) => [s.cents, s.average ?? 0]), 1);
  const compared = all.some((s) => s.average !== null);
  return (
    <Box title="Spending" side="Last 30 days">
      {all.map((s) => {
        const above = s.category && s.average !== null && s.cents > s.average;
        return (
          <div key={s.category} className="flex h-[34px] items-center gap-3 max-[1300px]:gap-1.5">
            <span className="w-[92px] shrink-0 truncate max-[1300px]:w-[86px]">{s.category ?? "No category"}</span>
            <span
              role="img"
              aria-label={`${about(s.cents)}${!s.category || s.average === null ? "" : `, ${about(s.average)} on average`}`}
              className="relative h-3.5 flex-1"
            >
              <i
                className={`absolute inset-y-0 left-0 rounded-r-[3px] ${above ? "bg-alert" : "bg-ink"}`}
                style={{ width: `${(s.cents / most) * 100}%` }}
              />
              {s.category && s.average !== null && (
                <i
                  className="absolute -inset-y-1 w-0.5 bg-bar outline-1 outline-white"
                  style={{ left: `calc(${(s.average / most) * 100}% - 1px)` }}
                />
              )}
            </span>
            <span className="w-[52px] shrink-0 text-right font-semibold">{about(s.cents)}</span>
          </div>
        );
      })}
      {!all.length && <p className="border-t border-line py-2 text-mid">None</p>}
      {compared && (
        <div className="mt-1.5 flex gap-4 text-[14px] text-mid">
          <span className="flex items-center gap-1.5">
            <i className="h-3.5 w-0.5 bg-bar" />
            Monthly average
          </span>
          <span className="flex items-center gap-1.5">
            <i className="h-2.5 w-3.5 rounded-r-[3px] bg-alert" />
            Above average
          </span>
        </div>
      )}
    </Box>
  );
};

const Accounts = ({ pick }: { pick: (file: string) => void }) => {
  const { view } = useMoney();
  const { say } = usePlanner();
  const [open, setOpen] = useState<Account | null>(null);
  const last = useRef<Account | null>(null);
  if (open) last.current = open;
  const input = useRef<HTMLInputElement>(null);
  const read = async (file: File | undefined) => {
    if (!file) return;
    if (file.size > 5_000_000) return say({ text: "Too large for a statement", bad: true });
    const bytes = new Uint8Array(await file.arrayBuffer());
    let text = "";
    for (let i = 0; i < bytes.length; i += 8192) text += String.fromCharCode(...bytes.subarray(i, i + 8192));
    pick(btoa(text));
  };
  return (
    <Box title="Accounts">
      {view.accounts.map((a) => (
        <button
          key={a.id}
          type="button"
          onClick={() => setOpen(a)}
          className="group flex min-h-[41px] phone:min-h-11 w-full items-center gap-4 border-t border-line text-left focus-visible:-outline-offset-2"
        >
          <span className="w-[34%] truncate font-semibold group-hover:underline group-hover:underline-offset-3">{a.name}</span>
          <span className="w-[90px] shrink-0 text-mid">{kinds[a.kind]}</span>
          <span className="min-w-0 flex-1 truncate text-mid">{!phone && a.imported && `Imported to ${monthDay(a.imported)}`}</span>
          <span className={`font-semibold ${a.balance < 0 && a.kind !== "card" && a.kind !== "loan" ? "text-alert" : ""}`}>
            {exact(a.balance)}
          </span>
        </button>
      ))}
      <div className="flex items-center gap-4 border-t border-line pt-3 phone:hidden">
        <span className="flex-1 text-mid">{view.accounts.length ? "CSV from RBC or CIBC" : "None yet"}</span>
        <input
          ref={input}
          type="file"
          accept=".csv,text/csv"
          aria-label="Statement file"
          tabIndex={-1}
          className="hidden"
          onChange={(e) => {
            void read(e.target.files?.[0]);
            e.target.value = "";
          }}
        />
        <Button disabled={!view.accounts.length} onClick={() => input.current!.click()}>
          Import statement
        </Button>
      </div>
      <Dialog title={last.current?.name ?? ""} open={!!open} onClose={() => setOpen(null)}>
        {last.current && <AccountForm key={last.current.id} account={last.current} close={() => setOpen(null)} />}
      </Dialog>
    </Box>
  );
};

const FEW = 8;
const Transactions = () => {
  const { view, act } = useMoney();
  const [all, setAll] = useState(false);
  const [open, setOpen] = useState(false);
  if (!view.entries.length) return null;
  const needs = (e: (typeof view.entries)[0]) => !e.category && e.cents < 0;
  const listed = open ? view.entries.filter(needs) : view.entries;
  const shown = all || open ? listed : listed.slice(0, FEW);
  return (
    <Box
      title="Transactions"
      side={
        view.uncategorized > 0 || open ? (
          <button type="button" className="link reach text-alert" onClick={() => setOpen(!open)}>
            {open ? "Show all" : `${view.uncategorized} ${view.uncategorized === 1 ? "needs" : "need"} a category`}
          </button>
        ) : null
      }
    >
      {shown.map((e) => (
        <div
          key={e.id}
          className="flex min-h-[45px] items-center gap-3 border-t border-line phone:grid phone:grid-cols-[52px_1fr_auto] phone:gap-x-2 phone:gap-y-1.5 phone:pt-3 phone:pb-2"
        >
          <span className="w-[60px] shrink-0 text-mid phone:w-auto">{monthDay(e.day)}</span>
          <span className="min-w-0 flex-1 truncate font-semibold">{e.name}</span>
          <Select
            aria-label={`Category of ${e.name}, ${monthDay(e.day)}`}
            className={`h-[34px] !w-[150px] shrink-0 phone:col-start-2 phone:row-start-2 ${needs(e) ? "!border-alert" : ""}`}
            value={e.category ?? ""}
            onChange={(x) => void act({ category: [e.id, x.target.value] }, `${e.name}: ${x.target.value}`)}
          >
            {!e.category && <option value="">Select</option>}
            {[...new Set([...view.categories, ...(e.category ? [e.category] : [])])].map((c) => (
              <option key={c}>{c}</option>
            ))}
          </Select>
          <span className="w-[86px] shrink-0 text-right font-semibold phone:w-auto">
            {e.cents > 0 ? `+${exact(e.cents)}` : exact(-e.cents)}
          </span>
          <span className="w-12 shrink-0 text-right phone:col-start-3 phone:row-start-2 phone:justify-self-end">
            {!e.bank && (
              <button
                type="button"
                className="link reach text-[14px]"
                aria-label={`Delete ${e.name}, ${monthDay(e.day)}`}
                onClick={() => void act({ remove_entry: e.id }, `${e.name} deleted`)}
              >
                Delete
              </button>
            )}
          </span>
        </div>
      ))}
      {!all && !open && listed.length > FEW && (
        <div className="border-t border-line pt-3">
          <button type="button" className="link reach" onClick={() => setAll(true)}>
            Show {listed.length - FEW} more
          </button>
        </div>
      )}
    </Box>
  );
};
