import { createContext, useContext, useEffect, useState, type ReactNode } from "react";
import { between, monthDay } from "../../dates.ts";
import { amount, plain, type Account, type Act, type View } from "../../money.ts";
import { Count, Grow, Moving } from "../../motion.tsx";
import { Input } from "../../parts/fields.tsx";
import { usePlanner } from "../../state.tsx";

export type Tab = "overview" | "plan" | "savings" | "debt" | "bills";
type Money = {
  view: View;
  setView: (v: View) => void;
  /** Changes something, and offers to take it back. */
  act: (act: Act, text: string) => Promise<boolean>;
  /** Tells what went wrong, or locks if that is why. */
  failed: (error: unknown) => void;
  /** Offers to take back a change that was made elsewhere. */
  changed: (view: View, undo: number, text: string) => void;
  planTerm: (code: string) => void;
};
export const Context = createContext<Money | null>(null);
export const useMoney = () => useContext(Context)!;

export const Box = ({
  title,
  side,
  className = "",
  children,
}: {
  title: string;
  side?: ReactNode;
  className?: string;
  children: ReactNode;
}) => (
  <Moving
    as="section"
    rows
    aria-label={title}
    className={`min-w-0 rounded-box border border-line px-4 pt-[15px] pb-3.5 phone:px-3.5 ${className}`}
  >
    <div className="mb-2 flex min-h-[23px] items-baseline justify-between gap-3">
      <h2 className="head">{title}</h2>
      <span className="shrink-0 text-[14px] text-mid">{side}</span>
    </div>
    {children}
  </Moving>
);

/** A name and an amount. */
export const Row = ({ name, children, strong }: { name: ReactNode; children: ReactNode; strong?: boolean }) => (
  <div className="flex min-h-[37px] items-center justify-between gap-3 border-t border-line">
    <span className={`min-w-0 truncate ${strong ? "font-semibold" : ""}`}>{name}</span>
    <span className="shrink-0 font-semibold">{children}</span>
  </div>
);

export const Bar = ({ id, part, of, label, bad }: { id: string; part: number; of: number; label: string; bad?: boolean }) => (
  <div role="img" aria-label={label} className="h-1.5 overflow-hidden rounded bg-rule">
    <Grow
      id={`money ${id}`}
      part={of > 0 ? Math.min(Math.max(part / of, 0), 1) * 100 : 0}
      className={`h-full ${bad ? "bg-alert" : "bg-ink"}`}
    />
  </div>
);

/** A figure under its name. */
export const Stat = ({ name, children, bad }: { name: string; children: ReactNode; bad?: boolean }) => (
  <div className="min-w-0">
    <span className="block text-[14px] text-mid">{name}</span>
    <span className={`block text-[19px] font-semibold ${bad ? "text-alert" : ""}`}>
      {typeof children === "string" && name !== "Debt-free by" ? <Count id={`money ${name}`}>{children}</Count> : children}
    </span>
  </div>
);

/** Whether so much can have happened since that a balance says little. */
export const isOld = (a: Account, today: string) => between(a.known, today) >= (a.kind === "savings" || a.kind === "loan" ? 35 : 7);
/** From when a balance is, if it isn't from today. */
export const AsOf = ({ account }: { account: Account }) => {
  const { now } = usePlanner();
  if (account.known >= now.day) return null;
  return <span className={isOld(account, now.day) ? "font-semibold text-alert" : "text-mid"}>As of {monthDay(account.known)}</span>;
};

type DayProps = { label: string; day: string | null; save: (day: string | null) => void; from?: string; className?: string };
/** Half a date is a date too, so it is saved when it is left. */
export const Day = ({ label, day, save, from, className }: DayProps) => {
  const [text, setText] = useState(day ?? "");
  useEffect(() => setText(day ?? ""), [day]);
  const done = () => {
    if (text === (day ?? "")) return;
    if (from && text < from) setText(day ?? "");
    else save(text || null);
  };
  return (
    <Input
      type="date"
      aria-label={label}
      className={className}
      value={text}
      min={from}
      onChange={(e) => setText(e.target.value)}
      onBlur={done}
      onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
    />
  );
};

type CashProps = {
  label: string;
  /** `null` while what is typed is no amount. */
  cents: number | null;
  onSave?: (cents: number) => void;
  onType?: (cents: number | null) => void;
  className?: string;
  before?: string;
  auto?: boolean;
  /** It can be below zero. */
  signed?: boolean;
};
/** An amount. Saved on Enter or when it is left, unless every key counts. */
export const Cash = ({ label, cents, onSave, onType, className = "h-10", before = "$", auto, signed }: CashProps) => {
  const read = (t: string) => amount(t, signed);
  const write = (c: number) => (c ? `${signed && c < 0 ? "−" : ""}${plain(c)}` : "");
  const show = () => write(cents ?? 0);
  const [text, setText] = useState(show);
  useEffect(() => {
    if (cents !== null && read(text) !== cents) setText(show());
  }, [cents]);
  const bad = read(text) === null;
  const done = () => {
    const now = read(text);
    if (now === null) return setText(show());
    if (now !== cents) onSave?.(now);
    setText(write(now));
  };
  return (
    <span
      data-box=""
      className={`flex items-center rounded border bg-white phone:h-11 px-2.5 transition-colors focus-within:border-ink hover:border-ink has-focus-visible:outline-2 has-focus-visible:outline-ink ${bad ? "border-alert" : "border-edge"} ${className}`}
    >
      <span aria-hidden className="mr-1 shrink-0 text-mid">
        {before}
      </span>
      <input
        aria-label={label}
        aria-invalid={bad}
        autoFocus={auto}
        value={text}
        inputMode="decimal"
        placeholder="0"
        onChange={(e) => {
          setText(e.target.value);
          onType?.(read(e.target.value));
        }}
        onFocus={(e) => auto && e.target.select()}
        onBlur={onSave && done}
        onKeyDown={(e) => {
          if (!onSave) return;
          if (e.key === "Escape") setText(show());
          if (e.key === "Enter") e.currentTarget.blur();
        }}
        className="h-full w-full min-w-0 bg-transparent font-semibold outline-0"
      />
    </span>
  );
};
