import { useCallback, useEffect, useState } from "react";
import { api, why } from "../api.ts";
import { Segments } from "../components/ui/segments.tsx";
import { money, type LockState, type View } from "../money.ts";
import { Screen } from "../parts/Shell.tsx";
import { usePlanner } from "../state.tsx";
import { AddMoney } from "./money/AddMoney.tsx";
import { Bills } from "./money/Bills.tsx";
import { Debt } from "./money/Debt.tsx";
import { Import } from "./money/Import.tsx";
import { Locked, LockButton } from "./money/Lock.tsx";
import { NewTerm } from "./money/NewTerm.tsx";
import { Overview } from "./money/Overview.tsx";
import { forget, useSlide } from "../motion.tsx";
import { phone } from "../phone.ts";
import { Below, Calculator, LeftBar, Panel } from "./money/Panel.tsx";
import { Context, type Tab } from "./money/parts.tsx";
import { Plan } from "./money/Plan.tsx";
import { Savings } from "./money/Savings.tsx";

const tabs = [
  ["overview", "Overview"],
  ["plan", "Plan"],
  ["savings", "Savings"],
  ["debt", "Debt"],
  ["bills", "Bills"],
] as const;
const LOOK = 10_000;

export const Money = () => {
  const { now, say, saved } = usePlanner();
  const [lock, setLock] = useState<LockState | null>(null);
  const [view, setView] = useState<View | null>(null);
  const [tab, setTab] = useState<Tab>("overview");
  const [file, setFile] = useState<string | null>(null);
  const [buying, setBuying] = useState(false);
  const [term, setTerm] = useState<string | null>(null);

  const order = tabs.map(([t]) => t);
  const shown = useSlide(tab, (was, now) => order.indexOf(now) - order.indexOf(was));

  const look = useCallback(async () => {
    const state = await money.lock();
    if (!state.open) {
      forget();
      setView(null);
      setFile(null);
      setTerm(null);
    }
    setLock(state);
  }, []);
  useEffect(() => void look(), []);

  // It locks by itself a minute after it was last looked at. What is on the
  // screen has to go then too.
  useEffect(() => {
    const here = () => document.visibilityState === "visible" && document.hasFocus();
    const timer = setInterval(() => void (here() ? money.stay().catch(look) : look()), LOOK);
    addEventListener("focus", look);
    return () => {
      clearInterval(timer);
      removeEventListener("focus", look);
    };
  }, []);

  const failed = (e: unknown) => {
    if ((e as { reason?: string })?.reason === "Locked") void look();
    else say({ text: why(e), bad: true });
  };
  useEffect(() => {
    if (lock?.open) money.view(now.day).then(setView, failed);
    // `saved` is new whenever another device sent something.
  }, [lock?.open, now.day, saved]);

  if (!lock) return <Screen title="Money" panel={null} children={null} />;
  if (!lock.open)
    return (
      <Locked key={String(lock.pin)} state={lock} opened={() => setLock({ ...lock, pin: true, open: true })} refresh={() => void look()} />
    );
  if (!view) return <Screen title="Money" panel={null} children={null} />;

  const changed = (next: View, undo: number, text: string) => {
    setView(next);
    say({
      text,
      undo: async () => {
        setView(await money.undo(undo, now.day));
        return api.saved();
      },
    });
  };
  const context = {
    view,
    setView,
    failed,
    changed,
    planTerm: setTerm,
    act: async (act: Parameters<typeof money.act>[0], text: string) => {
      try {
        const { view, undo } = await money.act(act, now.day);
        changed(view, undo, text);
        return true;
      } catch (e) {
        failed(e);
        return false;
      }
    },
  };
  const Shown = { overview: Overview, plan: Plan, savings: Savings, debt: Debt, bills: Bills }[tab];
  return (
    <Context value={context}>
      {file !== null ? (
        <Import file={file} close={() => setFile(null)} />
      ) : term ? (
        <NewTerm code={term} close={() => setTerm(null)} />
      ) : phone && buying ? (
        <Screen title="Calculator" panel={null} close={() => setBuying(false)}>
          <Calculator />
        </Screen>
      ) : (
        <Screen
          title="Money"
          actions={
            <>
              <LockButton press={() => void money.shut().then(look)} />
              <AddMoney />
            </>
          }
          panel={<Panel />}
          below={tab === "overview" ? <Below /> : null}
          bar={<LeftBar press={() => setBuying(true)} />}
        >
          <div className="mb-3.5 shrink-0 phone:grid">
            <Segments name="Show" value={tab} options={tabs} onChange={setTab} />
          </div>
          <div ref={shown} className="shrink-0">
            <Shown pick={setFile} />
          </div>
        </Screen>
      )}
    </Context>
  );
};
