import { useState } from "react";
import { Button } from "../../components/ui/button.tsx";
import { Dialog } from "../../components/ui/dialog.tsx";
import { Segments } from "../../components/ui/segments.tsx";
import { exact, kinds, type Account, type Kind } from "../../money.ts";
import { Field, Input, Select } from "../../parts/fields.tsx";
import { usePlanner } from "../../state.tsx";
import { Cash, useMoney } from "./parts.tsx";

export const AddMoney = () => {
  const { view } = useMoney();
  const [open, setOpen] = useState(false);
  const [what, setWhat] = useState<"spending" | "account">("spending");
  const close = () => setOpen(false);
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
          <Segments
            name="What to add"
            value={what}
            onChange={setWhat}
            options={[
              ["spending", "Spending"],
              ["account", "Account"],
            ]}
          />
        </div>
        {what === "spending" ? <Spending close={close} /> : <AccountForm close={close} />}
      </Dialog>
    </>
  );
};

const Spending = ({ close }: { close: () => void }) => {
  const { view, act } = useMoney();
  const { now } = usePlanner();
  const [cents, setCents] = useState<number | null>(0);
  const [name, setName] = useState("");
  const [category, setCategory] = useState(view.lines[0]?.name ?? "Bills");
  const [day, setDay] = useState(now.day);
  const from = view.accounts.filter((a) => a.kind !== "loan");
  // Without an account it is taken for chequing until a bank says otherwise.
  const chequing = from.find((a) => a.kind === "chequing")?.id ?? null;
  const [account, setAccount] = useState(chequing);
  return (
    <form
      onSubmit={async (e) => {
        e.preventDefault();
        if (
          cents &&
          (await act({ spend: { name, cents, category, day, account: account === chequing ? null : account } }, `${exact(cents)} added`))
        )
          close();
      }}
    >
      <div className="grid grid-cols-2 gap-4">
        <Field label="Amount">
          <Cash label="Amount" cents={cents ?? 0} onType={setCents} auto />
        </Field>
        <Field label="Date">
          <Input type="date" value={day} max={now.day} onChange={(e) => setDay(e.target.value)} />
        </Field>
        <Field label="Category">
          <Select value={category} onChange={(e) => setCategory(e.target.value)}>
            {view.categories.map((c) => (
              <option key={c}>{c}</option>
            ))}
          </Select>
        </Field>
        <Field label="Account">
          <Select value={account ?? ""} onChange={(e) => setAccount(+e.target.value || null)}>
            {from.length === 0 && <option value="">None</option>}
            {from.map((a) => (
              <option key={a.id} value={a.id}>
                {a.name}
              </option>
            ))}
          </Select>
        </Field>
        <div className="col-span-2">
          <Field label="Name">
            <Input value={name} onChange={(e) => setName(e.target.value)} maxLength={100} />
          </Field>
        </div>
      </div>
      <div className="mt-6 flex justify-end">
        <Button type="submit" variant="solid" disabled={!cents || !day}>
          Save
        </Button>
      </div>
    </form>
  );
};

export const AccountForm = ({ account, close }: { account?: Account; close: () => void }) => {
  const { act } = useMoney();
  const [name, setName] = useState(account?.name ?? "");
  const [kind, setKind] = useState<Kind>(account?.kind ?? "chequing");
  const owed = kind === "card" || kind === "loan";
  const before = account ? (owed ? -account.balance : account.balance) : 0;
  // An overdrawn or overpaid account stays as it is until something is typed.
  const [balance, setBalance] = useState<number | null>(before);
  const [rate, setRate] = useState(account ? String(account.rate / 100) : "");
  const [minimum, setMinimum] = useState<number | null>(account?.minimum ?? 0);
  const [due, setDue] = useState(account?.minimum ? String(account.due) : "");
  const [sure, setSure] = useState(false);
  const percent = /^\d{0,2}(\.\d{0,2})?$/.test(rate) ? Math.round(+rate * 100) : null;
  const day = +due || 1;
  const fine =
    !!name.trim() && balance !== null && (!owed || percent !== null) && (kind !== "card" || (minimum !== null && day >= 1 && day <= 31));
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
          balance: balance!,
          rate: owed ? percent! : 0,
          minimum: card ? minimum! : 0,
          due: card ? day : 1,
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
          <Cash label={owed ? "Owed today" : "Balance today"} cents={before} onType={setBalance} />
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
              <Cash label="Minimum a month" cents={account?.minimum ?? 0} onType={setMinimum} />
            </Field>
            <Field label="Due day of the month">
              <Input
                inputMode="numeric"
                value={due}
                placeholder="1"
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
