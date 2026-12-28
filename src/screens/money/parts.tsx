import { createContext, useContext, useEffect, useState, type ReactNode } from "react";
import { amount, plain, type Act, type View } from "../../money.ts";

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
  <section aria-label={title} className={`min-w-0 rounded-box border border-line px-4 pt-[15px] pb-3.5 phone:px-3.5 ${className}`}>
    <div className="mb-2 flex min-h-[23px] items-baseline justify-between gap-3">
      <h2 className="head">{title}</h2>
      <span className="shrink-0 text-[14px] text-mid">{side}</span>
    </div>
    {children}
  </section>
);

/** A name and an amount. */
export const Row = ({ name, children, strong }: { name: ReactNode; children: ReactNode; strong?: boolean }) => (
  <div className="flex min-h-[37px] items-center justify-between gap-3 border-t border-line">
    <span className={`min-w-0 truncate ${strong ? "font-semibold" : ""}`}>{name}</span>
    <span className="shrink-0 font-semibold">{children}</span>
  </div>
);

export const Bar = ({ part, of, label, bad }: { part: number; of: number; label: string; bad?: boolean }) => (
  <div role="img" aria-label={label} className="h-1.5 overflow-hidden rounded bg-rule">
    <div
      className={`h-full transition-[width] duration-200 ${bad ? "bg-alert" : "bg-ink"}`}
      style={{ width: `${of > 0 ? Math.min(Math.max(part / of, 0), 1) * 100 : 0}%` }}
    />
  </div>
);

type CashProps = {
  label: string;
  cents: number;
  onSave?: (cents: number) => void;
  onType?: (cents: number | null) => void;
  className?: string;
  before?: string;
  auto?: boolean;
};
/** An amount. Saved on Enter or when it is left, unless every key counts. */
export const Cash = ({ label, cents, onSave, onType, className = "h-10", before = "$", auto }: CashProps) => {
  const show = () => (cents ? plain(cents) : "");
  const [text, setText] = useState(show);
  useEffect(() => {
    if (amount(text) !== cents) setText(show());
  }, [cents]);
  const bad = amount(text) === null;
  const done = () => {
    const now = amount(text);
    if (now === null) return setText(show());
    if (now !== cents) onSave?.(now);
    setText(now ? plain(now) : "");
  };
  return (
    <span
      data-box=""
      className={`flex items-center rounded border bg-white phone:h-11 px-2.5 focus-within:border-ink hover:border-ink has-focus-visible:outline-2 has-focus-visible:outline-ink ${bad ? "border-alert" : "border-edge"} ${className}`}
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
          onType?.(amount(e.target.value));
        }}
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
