import { useState } from "react";
import { Button } from "../../components/ui/button.tsx";
import { Dialog } from "../../components/ui/dialog.tsx";
import { Segments } from "../../components/ui/segments.tsx";
import { exact, kinds, moves, type Account, type Kind } from "../../money.ts";
import { Field, Input, Select } from "../../parts/fields.tsx";
import { usePlanner } from "../../state.tsx";
import { Cash, useMoney } from "./parts.tsx";

type What = "spending" | "income" | "transfer" | "account";

export const AddMoney = () => {
  const { view } = useMoney();
  const [open, setOpen] = useState(false);
  const [what, setWhat] = useState<What>("spending");
  const close = () => setOpen(false);
  const options: (readonly [What, string])[] = [
    ["spending", "Spending"],
    ["income", "Income"],
    ...(places(view.accounts, "transfer").length && view.accounts.length > 1 ? [["transfer", "Transfer"] as const] : []),
    ["account", "Account"],
  ];
  return (
    <>
      <Button
        onClick={() => {
          setWhat(view.accounts.length ? "spending" : "account");
          setOpen(true);
        }}
      >
        Add
      </Button>
      <Dialog title="Add" open={open} onClose={close}>
        <div className="mb-4">
          <Segments name="What to add" value={what} onChange={setWhat} options={options} />
        </div>
        {what === "account" ? <AccountForm close={close} /> : <Entry key={what} what={what} close={close} />}
      </Dialog>
    </>
  );
};

/** Where money can be spent from, come in, or be moved from. */
export const places = (all: Account[], what: What) => all.filter((a) => a.kind !== "loan" && (what === "spending" || a.kind !== "card"));

type PickProps = { label: string; of: Account[]; value: number | null; choose: (id: number | null) => void };
export const Pick = ({ label, of, value, choose }: PickProps) => (
  <Field label={label}>
    <Select value={value ?? ""} onChange={(e) => choose(+e.target.value || null)}>
      {of.length === 0 && <option value="">None</option>}
      {of.map((a) => (
        <option key={a.id} value={a.id}>
          {a.name}
        </option>
      ))}
    </Select>
  </Field>
);

const Entry = ({ what, close }: { what: Exclude<What, "account">; close: () => void }) => {
  const { view, act } = useMoney();
  const { now } = usePlanner();
  const [cents, setCents] = useState<number | null>(0);
  const [name, setName] = useState("");
  const [category, setCategory] = useState(view.lines[0]?.name ?? "Bills");
  const [day, setDay] = useState(now.day);
  const from = places(view.accounts, what);
  // Without an account it is taken for chequing until a bank says otherwise.
  const chequing = from.find((a) => a.kind === "chequing")?.id ?? null;
  const [account, setAccount] = useState(chequing ?? (what === "transfer" ? from[0].id : null));
  const others = view.accounts.filter((a) => a.id !== account);
  const [other, setOther] = useState<number | null>(null);
  const to = others.find((a) => a.id === other) ?? others[0];
  const save = () => {
    const into = account === chequing ? null : account;
    if (what === "transfer")
      return act({ move: { from: account!, to: to.id, cents: cents!, day } }, `${exact(cents!)} moved to ${to.name}`);
    if (what === "income") return act({ receive: { name, cents: cents!, day, account: into } }, `${exact(cents!)} added`);
    return act({ spend: { name, cents: cents!, category, day, account: into } }, `${exact(cents!)} added`);
  };
  return (
    <form
      onSubmit={async (e) => {
        e.preventDefault();
        if (cents && (await save())) close();
      }}
    >
      <div className="grid grid-cols-2 gap-4">
        <Field label="Amount">
          <Cash label="Amount" cents={cents} onType={setCents} auto />
        </Field>
        <Field label="Date">
          <Input type="date" value={day} max={now.day} onChange={(e) => setDay(e.target.value)} />
        </Field>
        {what === "spending" && (
          <Field label="Category">
            <Select value={category} onChange={(e) => setCategory(e.target.value)}>
              {view.categories
                .filter((c) => !moves.includes(c))
                .map((c) => (
                  <option key={c}>{c}</option>
                ))}
            </Select>
          </Field>
        )}
        <Pick label={what === "transfer" ? "From" : "Account"} of={from} value={account} choose={setAccount} />
        {what === "transfer" ? (
          <Pick label="To" of={others} value={to.id} choose={setOther} />
        ) : (
          <div className={what === "spending" ? "col-span-2" : ""}>
            <Field label="Name">
              <Input value={name} onChange={(e) => setName(e.target.value)} maxLength={100} />
            </Field>
          </div>
        )}
      </div>
      <div className="mt-6 flex justify-end">
        <Button type="submit" variant="solid" disabled={!cents || !day}>
          Save
        </Button>
      </div>
    </form>
  );
};

export const AccountForm = ({ account, is = "chequing", close }: { account?: Account; is?: Kind; close: () => void }) => {
  const { act } = useMoney();
  const [name, setName] = useState(account?.name ?? "");
  const [kind, setKind] = useState<Kind>(account?.kind ?? is);
  const owed = kind === "card" || kind === "loan";
  const before = account ? (owed ? -account.balance : account.balance) : 0;
  const [balance, setBalance] = useState<number | null>(before);
  // One that wasn't typed is as old as it was.
  const [typed, setTyped] = useState(!account);
  const [rate, setRate] = useState(account ? String(account.rate / 100) : "");
  const [minimum, setMinimum] = useState<number | null>(account?.minimum ?? 0);
  const [due, setDue] = useState(account?.minimum ? String(account.due) : "");
  const [sure, setSure] = useState(false);
  const percent = /^\d{0,2}(\.\d{0,2})?$/.test(rate) ? Math.round(+rate * 100) : null;
  const dated = +due >= 1 && +due <= 31;
  // A minimum has a day, and nobody else knows it.
  const day = !minimum && !due ? 1 : dated ? +due : null;
  const fine = !!name.trim() && balance !== null && (!owed || percent !== null) && (kind !== "card" || (minimum !== null && day !== null));
  return (
    <form
      onSubmit={async (e) => {
        e.preventDefault();
        if (!fine) return;
        const card = kind === "card";
        const saved = {
          id: account?.id ?? null,
          name,
          kind,
          balance: typed ? balance : null,
          rate: owed ? percent! : 0,
          minimum: card ? minimum! : 0,
          due: card ? day! : 1,
        };
        if (await act({ account: saved }, `${name.trim()} ${account ? "saved" : "added"}`)) close();
      }}
    >
      <div className="grid grid-cols-2 gap-4">
        <Field label="Name">
          <Input autoFocus={!account} value={name} onChange={(e) => setName(e.target.value)} maxLength={40} />
        </Field>
        <Field label="Type">
          <Select value={kind} onChange={(e) => setKind(e.target.value as Kind)} disabled={!!account}>
            {Object.entries(kinds).map(([k, text]) => (
              <option key={k} value={k}>
                {text}
              </option>
            ))}
          </Select>
        </Field>
        <Field label={owed ? "Owed today" : "Balance today"}>
          <Cash
            label={owed ? "Owed today" : "Balance today"}
            cents={balance}
            onType={(cents) => {
              setTyped(true);
              setBalance(cents);
            }}
            signed
          />
        </Field>
        {owed && (
          <Field label="Interest a year, %">
            <Input
              inputMode="decimal"
              value={rate}
              aria-invalid={percent === null}
              onChange={(e) => setRate(e.target.value)}
              placeholder="0"
            />
          </Field>
        )}
        {kind === "card" && (
          <>
            <Field label="Minimum a month">
              <Cash label="Minimum a month" cents={minimum} onType={setMinimum} />
            </Field>
            <Field label="Due day of the month">
              <Input
                inputMode="numeric"
                value={due}
                aria-invalid={day === null}
                onChange={(e) => setDue(e.target.value.replace(/\D/g, "").slice(0, 2))}
              />
            </Field>
          </>
        )}
      </div>
      <div className="mt-6 flex items-center justify-between">
        {account ? (
          <Button
            variant={sure ? "alert" : "plain"}
            onClick={async () => {
              if (!sure) setSure(true);
              else if (await act({ remove_account: account.id }, `${account.name} deleted`)) close();
            }}
          >
            {sure ? "Delete with transactions" : "Delete"}
          </Button>
        ) : (
          <span />
        )}
        <Button type="submit" variant="solid" disabled={!fine}>
          Save
        </Button>
      </div>
    </form>
  );
};
