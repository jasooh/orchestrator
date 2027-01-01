import { useEffect, useState } from "react";
import { Button } from "../../components/ui/button.tsx";
import { Segments } from "../../components/ui/segments.tsx";
import { monthDay, monthName } from "../../dates.ts";
import { about, exact, money, moves, type Decided, type Found, type Preview, type Seen } from "../../money.ts";
import { Field, Select } from "../../parts/fields.tsx";
import { Figure, Screen } from "../../parts/Shell.tsx";
import { usePlanner } from "../../state.tsx";
import { Bar, Box, Cash, useMoney } from "./parts.tsx";

const FEW = 60;
const NOTHING: Decided = { rows: {}, gone: [], balance: null };

export const Import = ({ file, close }: { file: string; close: () => void }) => {
  const { view, changed, failed } = useMoney();
  const { now } = usePlanner();
  const [found, setFound] = useState<Found[] | null>(null);
  const [n, setN] = useState(0);
  const [account, setAccount] = useState<number | null>(null);
  const [preview, setPreview] = useState<Preview | null>(null);
  const [decided, setDecided] = useState(NOTHING);
  /** The balance that the bank shows. `undefined` until something is typed, and `null` while that is no amount. */
  const [typed, setTyped] = useState<number | null>();
  const [all, setAll] = useState(false);
  const [busy, setBusy] = useState(false);

  const begin = (list: Found[], at: number) => {
    setN(at);
    setAccount(list[at].account);
    setPreview(null);
    setDecided(NOTHING);
    setTyped(undefined);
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
    // What was decided changes the balance after it.
    money.preview(file, n, account, decided, now.day).then((p) => here && setPreview(p), refused);
    return () => void (here = false);
  }, [account, n, found, decided.rows, decided.gone]);
  if (!found) return null;

  const of = found[n];
  const rows = [...(preview?.rows ?? [])].reverse().sort((a, b) => b.day.localeCompare(a.day));
  const missing = preview?.missing ?? [];
  const category = (r: Seen) => decided.rows[r.n]?.category ?? r.category;
  const logged = (r: Seen) => r.logged !== null && !decided.rows[r.n]?.separate;
  /** Whether nobody said yet if it is the one that was written by hand. */
  const asked = (r: Seen) => r.logged !== null && r.unsure && decided.rows[r.n]?.separate === undefined;
  const needs = (r: Seen) => !category(r);
  const put = (r: Seen, what: Decided["rows"][number]) =>
    setDecided((d) => ({ ...d, rows: { ...d.rows, [r.n]: { ...d.rows[r.n], ...what } } }));
  const months = [...new Set([of.from, of.to].map(monthName))].join(" to ");
  const sums = new Map<string, number>();
  for (const r of rows) {
    const of = category(r) ?? (r.cents < 0 ? "No category" : null);
    if (of && !moves.includes(of)) sums.set(of, (sums.get(of) ?? 0) - r.cents);
  }
  const by = [...sums].filter((s) => s[1] > 0).sort((a, b) => b[1] - a[1]);
  const name = [of.bank, of.kind].filter(Boolean).join(" ");
  const chosen = view.accounts.find((a) => a.id === account);
  const owed = chosen?.kind === "card" || chosen?.kind === "loan";
  const nothing = !rows.length && !decided.gone.length && decided.balance === null;

  const next = () => (n + 1 < found.length ? begin(found, n + 1) : close());
  const save = async () => {
    setBusy(true);
    try {
      const { view, undo } = await money.save(file, n, account!, decided, now.day);
      changed(
        view,
        undo,
        rows.length ? `${rows.length} ${rows.length === 1 ? "transaction" : "transactions"} saved` : `${chosen!.name} saved`,
      );
      next();
    } catch (e) {
      failed(e);
    }
    setBusy(false);
  };
  const status = (r: Seen) => {
    const answer = (text: string, separate: boolean) => (
      <button
        type="button"
        className="link reach mr-2.5 text-ink"
        aria-label={`${text}, ${r.name}, ${monthDay(r.day)}`}
        onClick={() => put(r, { separate })}
      >
        {text}
      </button>
    );
    if (r.logged !== null)
      return (
        <>
          <span className={`mr-2.5 inline-block ${asked(r) ? "font-semibold text-alert" : ""}`}>
            {!logged(r) ? "Counted too" : r.wrote === null ? "Already logged" : `Logged as ${exact(Math.abs(r.wrote))}`}
          </span>
          {(asked(r) || !logged(r)) && answer("Same one", false)}
          {logged(r) && answer("Not this", true)}
        </>
      );
    if (needs(r)) return <span className="text-alert">Needs a category</span>;
    return moves.includes(category(r) ?? "") ? "Not spending" : null;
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
          {preview && nothing ? (
            <Button variant="solid" onClick={next}>
              {n + 1 < found.length ? "Next account" : "Done"}
            </Button>
          ) : (
            <Button variant="solid" disabled={!preview || busy || typed === null} onClick={() => void save()}>
              {rows.length || !preview ? `Save ${rows.length || ""} ${rows.length === 1 ? "transaction" : "transactions"}` : "Save"}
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
            <section aria-label="Counts" className="mb-7">
              {(
                [
                  ["New", count((r) => !logged(r))],
                  ["Already logged", count(logged)],
                  ["Already imported", preview.again],
                  ["Needs a category", count(needs)],
                  ...(count(asked) ? [["Same one?", count(asked)] as const] : []),
                ] as const
              ).map(([t, c]) => (
                <div key={t} className="flex min-h-[42px] items-center justify-between border-t border-rule font-semibold">
                  <span>{t}</span>
                  <span className={t === "Same one?" ? "text-alert" : ""}>{c}</span>
                </div>
              ))}
              <div className="border-t border-rule pt-3">
                <Field label={owed ? "Owed now" : "Balance now"}>
                  <Cash
                    label={owed ? "Owed now" : "Balance now"}
                    cents={typed === undefined ? preview.after : typed}
                    onType={(cents) => {
                      setTyped(cents);
                      setDecided((d) => ({ ...d, balance: cents }));
                    }}
                    signed
                  />
                </Field>
              </div>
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
                  <Bar id="import" part={cents} of={by[0][1]} label={`${c}, ${about(cents)}`} />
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
              setDecided(NOTHING);
              setTyped(undefined);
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
              <th className="w-[150px]">Category</th>
              <th className="w-[92px] !text-right">Amount</th>
            </tr>
          </thead>
          <tbody>
            {shown.map((r) => (
              <tr key={r.n} className="h-[50px] border-t border-line">
                <td className="text-mid">{monthDay(r.day)}</td>
                <td className="py-1.5 pr-3 leading-[1.4]">
                  <span className="block truncate font-semibold" title={r.name}>
                    {r.name}
                  </span>
                  <span className="block text-[14px] text-mid">{status(r)}</span>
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
      {missing.length > 0 && (
        <Box title="Not in the file" className="mt-6 shrink-0">
          {missing.map((m) => (
            <div key={m.id} className="flex min-h-[52px] items-center gap-3 border-t border-line">
              <span className="w-[54px] shrink-0 text-mid">{monthDay(m.day)}</span>
              <span className="min-w-0 flex-1 truncate font-semibold">{m.name}</span>
              <span className="shrink-0 font-semibold">{m.cents > 0 ? `+${exact(m.cents)}` : exact(-m.cents)}</span>
              <Segments
                name={`${m.name}, ${monthDay(m.day)}`}
                value={decided.gone.includes(m.id) ? "gone" : "keep"}
                options={[
                  ["keep", "Keep"],
                  ["gone", "Delete"],
                ]}
                onChange={(v) => setDecided((d) => ({ ...d, gone: v === "gone" ? [...d.gone, m.id] : d.gone.filter((id) => id !== m.id) }))}
              />
            </div>
          ))}
        </Box>
      )}
    </Screen>
  );
};
