import { useEffect, useState } from "react";
import { api, why } from "../api.ts";
import { Button } from "../components/ui/button.tsx";
import { Dialog } from "../components/ui/dialog.tsx";
import { amount, exact, quick, type Quick, type QuickButton } from "../money.ts";
import { confirm } from "../motion.tsx";
import { Cash } from "../screens/money/parts.tsx";
import { usePlanner } from "../state.tsx";
import { Input, Select } from "./fields.tsx";
import { SlantButton } from "./Shell.tsx";

const MOST = 4;

/** Spending in one tap, at the bottom of Today. */
export const QuickBar = () => {
  const { now, say, saved } = usePlanner();
  const [known, setKnown] = useState<Quick | null>(null);
  /** The button that asks for an amount, or "" for any other. */
  const [pad, setPad] = useState<string | null>(null);
  const [editing, setEditing] = useState(false);
  const look = () => quick.look(now.day).then(setKnown);
  useEffect(() => void look().catch(() => {}), [now.day, saved]);
  if (!known) return null;
  const back = (take: () => Promise<unknown>) => async () => {
    await take();
    await look();
    return api.saved();
  };
  const run = async (work: () => Promise<void>) => {
    try {
      await work();
      await look();
    } catch (e) {
      say({ text: why(e), bad: true });
    }
  };
  const add = (name: string, cents: number, category: string, by?: HTMLElement) =>
    run(async () => {
      const id = await quick.spend(name, cents, category, now.day);
      if (by) confirm(by);
      say({ text: `${name || category} ${exact(cents)} added`, undo: back(() => quick.back(id)) });
    });
  const none = () =>
    run(async () => {
      await quick.none(now.day, true);
      say({ text: "No spending today", undo: back(() => quick.none(now.day, false)) });
    });
  return (
    <section aria-label="Spending" data-bar="tall" className="shrink-0 bg-panel low:flex low:h-16 low:justify-end short:hidden">
      <div className="grid auto-cols-fr grid-flow-col gap-2 px-5 pt-3 pb-2.5 empty:hidden low:min-w-0 low:flex-1 low:gap-1.5 low:py-2 low:pr-2 low:pl-3">
        {known.buttons.map((b, i) => (
          <button
            key={i}
            type="button"
            onClick={(e) => (b.cents ? void add(b.name, b.cents, b.category, e.currentTarget) : setPad(b.name))}
            className="relative min-w-0 overflow-hidden rounded border border-edge bg-white px-1 py-[5px] text-[14px] leading-[18px]"
          >
            <span className="block truncate font-semibold">{b.name}</span>
            <span className="block text-mid">{b.cents ? exact(b.cents) : "Enter"}</span>
          </button>
        ))}
      </div>
      <div className="flex h-[60px] items-center gap-6 pl-5 low:h-full low:pl-0">
        {!known.week.at(-1)![1] && (
          <button type="button" className="link reach text-[14px] low:hidden" onClick={() => void none()}>
            None today
          </button>
        )}
        <button type="button" className="link reach text-[14px] low:hidden" onClick={() => setEditing(true)}>
          Edit
        </button>
        <span className="flex-1 low:hidden" />
        <SlantButton press={() => setPad("")}>
          Other<span className="low:hidden"> amount</span>
        </SlantButton>
      </div>
      <Dialog title={pad || "Spending"} open={pad !== null} onClose={() => setPad(null)}>
        <Pad
          lines={known.lines}
          done={(cents, category) => {
            const name = pad ?? "";
            setPad(null);
            void add(name, cents, category);
          }}
        />
        {/* A small phone has no room for them beside the buttons. */}
        {pad === "" && (
          <div className="mt-5 hidden justify-between low:flex">
            <button type="button" className="link reach text-[14px]" onClick={() => (setPad(null), setEditing(true))}>
              Edit buttons
            </button>
            {!known.week.at(-1)![1] && (
              <button type="button" className="link reach text-[14px]" onClick={() => (setPad(null), void none())}>
                None today
              </button>
            )}
          </div>
        )}
      </Dialog>
      <Dialog title="Quick buttons" open={editing} onClose={() => setEditing(false)}>
        <Edit
          known={known}
          close={() => setEditing(false)}
          save={(buttons) => {
            setEditing(false);
            void run(() => quick.setButtons(buttons).then(() => {}));
          }}
        />
      </Dialog>
    </section>
  );
};

const Pad = ({ lines, done }: { lines: string[]; done: (cents: number, category: string) => void }) => {
  const [text, setText] = useState("");
  const cents = amount(text) ?? 0;
  const type = (key: string) => {
    const next = key === "." && !text ? "0." : text + key;
    if (/^\d{0,5}(\.\d{0,2})?$/.test(next)) setText(next);
  };
  const key = "flex h-[52px] items-center justify-center rounded bg-panel text-[20px] font-semibold active:bg-rule";
  return (
    <>
      <div aria-live="polite" className={`big mb-3 text-[60px] ${text ? "" : "text-quiet"}`}>
        ${text || "0"}
      </div>
      <div className="grid grid-cols-3 gap-1.5">
        {["1", "2", "3", "4", "5", "6", "7", "8", "9", ".", "0"].map((k) => (
          <button key={k} type="button" className={key} onClick={() => type(k)}>
            {k}
          </button>
        ))}
        <button type="button" aria-label="Delete a digit" className={key} onClick={() => setText(text.slice(0, -1))}>
          <svg aria-hidden viewBox="0 0 24 24" className="size-6 fill-none stroke-current stroke-2" strokeLinejoin="round">
            <path d="M8 5h13v14H8l-6-7zM12 9.500l5 5M17 9.500l-5 5" />
          </svg>
        </button>
      </div>
      <div className="mt-3 grid grid-cols-3 gap-1.5">
        {lines.map((l) => (
          <Button key={l} disabled={!cents} className="min-w-0 px-1" onClick={() => done(cents, l)}>
            <span className="truncate">{l}</span>
          </Button>
        ))}
      </div>
    </>
  );
};

const Edit = ({ known, save, close }: { known: Quick; save: (b: QuickButton[]) => void; close: () => void }) => {
  const [all, setAll] = useState(known.buttons);
  const put = (i: number, o: Partial<QuickButton>) => setAll(all.map((b, n) => (n === i ? { ...b, ...o } : b)));
  const lines = [...new Set([...known.lines, ...known.buttons.map((b) => b.category)])];
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        save(all);
      }}
    >
      <div className="grid grid-cols-[1fr_76px_1fr_36px] items-center gap-x-1.5 gap-y-2">
        <span className="text-[14px] text-mid">Name</span>
        <span className="text-[14px] text-mid">Amount</span>
        <span className="text-[14px] text-mid">Category</span>
        <span />
        {all.map((b, i) => (
          <div key={i} className="contents">
            <Input aria-label="Name" className="!px-2" maxLength={12} value={b.name} onChange={(e) => put(i, { name: e.target.value })} />
            <Cash label="Amount" cents={b.cents} onType={(cents) => put(i, { cents: cents ?? 0 })} className="h-11 !px-2" />
            <Select aria-label="Category" className="!px-1" value={b.category} onChange={(e) => put(i, { category: e.target.value })}>
              {lines.map((l) => (
                <option key={l}>{l}</option>
              ))}
            </Select>
            <button
              type="button"
              aria-label={`Delete ${b.name || "button"}`}
              className="reach flex h-11 items-center justify-center text-mid"
              onClick={() => setAll(all.filter((_, n) => n !== i))}
            >
              <svg aria-hidden viewBox="0 0 10 10" className="size-3 fill-none stroke-current stroke-[1.3]">
                <path d="M1 1 9 9M9 1 1 9" />
              </svg>
            </button>
          </div>
        ))}
      </div>
      {all.length < MOST && (
        <Button className="mt-2 w-full" onClick={() => setAll([...all, { name: "", cents: 0, category: known.lines[0] ?? "Other" }])}>
          Add button
        </Button>
      )}
      <div className="mt-5 grid grid-cols-2 gap-2">
        <Button onClick={close}>Cancel</Button>
        <Button type="submit" variant="solid">
          Save
        </Button>
      </div>
    </form>
  );
};
