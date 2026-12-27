import { useEffect, useState } from "react";
import { Button } from "../../components/ui/button.tsx";
import { monthDay, monthName } from "../../dates.ts";
import { about, exact, money, type Found, type Given, type Preview, type Seen } from "../../money.ts";
import { Select } from "../../parts/fields.tsx";
import { Figure, Screen } from "../../parts/Shell.tsx";
import { usePlanner } from "../../state.tsx";
import { Bar, useMoney } from "./parts.tsx";

const FEW = 60;
const moves = ["Card payment", "Transfer", "Income"];

export const Import = ({ file, close }: { file: string; close: () => void }) => {
  const { view, changed, failed } = useMoney();
  const { now } = usePlanner();
  const [found, setFound] = useState<Found[] | null>(null);
  const [n, setN] = useState(0);
  const [account, setAccount] = useState<number | null>(null);
  const [preview, setPreview] = useState<Preview | null>(null);
  const [given, setGiven] = useState<Given>({});
  const [all, setAll] = useState(false);
  const [busy, setBusy] = useState(false);

  const begin = (list: Found[], at: number) => {
    setN(at);
    setAccount(list[at].account);
    setPreview(null);
    setGiven({});
    setAll(false);
  };
  const refused = (e: unknown) => {
    failed(e);
    close();
  };
  useEffect(() => {
    money.read(file).then((list) => {
      if (!list.length) return refused({ reason: "File", detail: "Empty" });
      setFound(list);
      begin(list, 0);
    }, refused);
  }, []);
  useEffect(() => {
    if (account === null) return;
    let here = true;
    money.preview(file, n, account).then((p) => here && setPreview(p), refused);
    return () => void (here = false);
  }, [account, n, found]);
  if (!found) return null;

  const of = found[n];
  const rows = [...(preview?.rows ?? [])].reverse().sort((a, b) => b.day.localeCompare(a.day));
  const category = (r: Seen) => given[r.n]?.category ?? r.category;
  const logged = (r: Seen) => r.logged !== null && !given[r.n]?.separate;
  const needs = (r: Seen) => !category(r) && r.cents < 0;
  const put = (r: Seen, what: Given[number]) => setGiven((g) => ({ ...g, [r.n]: { ...g[r.n], ...what } }));
  const months = [...new Set([of.from, of.to].map(monthName))].join(" to ");
  const sums = new Map<string, number>();
  for (const r of rows)
    if (r.cents < 0 && !moves.includes(category(r) ?? ""))
      sums.set(category(r) ?? "No category", (sums.get(category(r) ?? "No category") ?? 0) - r.cents);
  const by = [...sums].sort((a, b) => b[1] - a[1]);
  const name = [of.bank, of.kind].filter(Boolean).join(" ");
  const chosen = view.accounts.find((a) => a.id === account);

  const next = () => (n + 1 < found.length ? begin(found, n + 1) : close());
  const save = async () => {
    setBusy(true);
    try {
      const { view, undo } = await money.save(file, n, account!, given, now.day);
      changed(view, undo, `${rows.length} ${rows.length === 1 ? "transaction" : "transactions"} saved`);
      next();
    } catch (e) {
      failed(e);
    }
    setBusy(false);
  };
  const status = (r: Seen) => {
    if (r.logged !== null)
      return (
        <>
          <span className={r.unsure && logged(r) ? "text-alert" : ""}>{logged(r) ? "Already logged" : "Counted too"}</span>{" "}
          <button
            type="button"
            className="link reach text-[14px] text-ink"
            aria-label={`${logged(r) ? "Count too" : "Same one"}, ${r.name}, ${monthDay(r.day)}`}
            onClick={() => put(r, { separate: logged(r) })}
          >
            {logged(r) ? "Not this" : "Same one"}
          </button>
        </>
      );
    if (needs(r)) return <span className="text-alert">Needs a category</span>;
    return moves.includes(category(r) ?? "") ? "Not spending" : "";
  };
  const shown = all ? rows : rows.slice(0, FEW);
  const count = (f: (r: Seen) => boolean) => rows.filter(f).length;
  return (
    <Screen
      title="Import"
      actions={
        <>
          <button type="button" className="link reach" onClick={close}>
            Cancel
          </button>
          {preview && !rows.length ? (
            <Button variant="solid" onClick={next}>
              {n + 1 < found.length ? "Next account" : "Done"}
            </Button>
          ) : (
            <Button variant="solid" disabled={!rows.length || busy} onClick={() => void save()}>
              Save {rows.length || ""} {rows.length === 1 ? "transaction" : "transactions"}
            </Button>
          )}
        </>
      }
      panel={
        <>
          <Figure label="Transactions" big={of.count}>
            <strong className="font-semibold">
              {name}, {months}
            </strong>
          </Figure>
          {preview && (
            <section aria-label="Counts" className="mb-8">
              {(
                [
                  ["New", count((r) => !logged(r))],
                  ["Already logged", count(logged)],
                  ["Already imported", preview.again],
                  ["Needs a category", count(needs)],
                ] as const
              ).map(([t, c]) => (
                <div key={t} className="flex min-h-[42px] items-center justify-between border-t border-rule font-semibold">
                  <span>{t}</span>
                  <span>{c}</span>
                </div>
              ))}
            </section>
          )}
          {by.length > 0 && (
            <section aria-label="By category">
              <h2 className="head mb-2.5">By category</h2>
              {by.slice(0, 7).map(([c, cents]) => (
                <div key={c} className="mb-2.5">
                  <div className="mb-1 flex justify-between gap-3">
                    <span className="truncate">{c}</span>
                    <span className="font-semibold">{about(cents)}</span>
                  </div>
                  <Bar part={cents} of={by[0][1]} label={`${c}, ${about(cents)}`} />
                </div>
              ))}
            </section>
          )}
        </>
      }
    >
      <div className="mb-4 flex shrink-0 items-center gap-3">
        <label className="flex items-center gap-3">
          <span className="font-semibold">
            {name}
            {found.length > 1 && <span className="font-normal text-mid">, {`${n + 1} of ${found.length}`}</span>}
          </span>
          <span className="text-mid">into</span>
          <Select
            aria-label="Account"
            className={`!w-[200px] ${account === null ? "!border-alert" : ""}`}
            value={account ?? ""}
            onChange={(e) => {
              setPreview(null);
              setGiven({});
              setAccount(+e.target.value);
            }}
          >
            {account === null && <option value="">Choose an account</option>}
            {view.accounts.map((a) => (
              <option key={a.id} value={a.id}>
                {a.name}
              </option>
            ))}
          </Select>
        </label>
        {found.length > 1 && account === null && (
          <button type="button" className="link reach" onClick={next}>
            Skip
          </button>
        )}
      </div>
      {preview && !rows.length && <p className="text-mid">Nothing new for {chosen?.name}</p>}
      {rows.length > 0 && (
        <table className="w-full table-fixed border-collapse" aria-label="Transactions">
          <thead>
            <tr className="text-left text-mid [&>th]:pb-2 [&>th]:font-normal">
              <th className="w-[66px]">Date</th>
              <th>Name</th>
              <th className="w-[164px]">Category</th>
              <th className="w-[172px]">Status</th>
              <th className="w-[88px] !text-right">Amount</th>
            </tr>
          </thead>
          <tbody>
            {shown.map((r) => (
              <tr key={r.n} className="h-[50px] border-t border-line">
                <td className="text-mid">{monthDay(r.day)}</td>
                <td className="truncate pr-3 font-semibold" title={r.name}>
                  {r.name}
                </td>
                <td>
                  <Select
                    aria-label={`Category of ${r.name}, ${monthDay(r.day)}`}
                    className={`h-[34px] !w-[150px] ${needs(r) ? "!border-alert" : ""}`}
                    value={category(r) ?? ""}
                    onChange={(e) => put(r, { category: e.target.value })}
                  >
                    {!category(r) && <option value="">Select</option>}
                    {view.categories.map((c) => (
                      <option key={c}>{c}</option>
                    ))}
                  </Select>
                </td>
                <td className="text-mid">{status(r)}</td>
                <td className="text-right font-semibold">{r.cents > 0 ? `+${exact(r.cents)}` : exact(-r.cents)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {rows.length > shown.length && (
        <div className="shrink-0 border-t border-line py-4">
          <button type="button" className="link reach" onClick={() => setAll(true)}>
            Show {rows.length - shown.length} more
          </button>
        </div>
      )}
    </Screen>
  );
};
