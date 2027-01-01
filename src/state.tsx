import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api, siteNames, why, type Action, type Day, type Done, type Entry, type New, type Saved, type Site } from "./api.ts";
import { inWaterloo, type When } from "./dates.ts";
import { sweep, useLeaving } from "./motion.tsx";
import { sync, type State } from "./sync.ts";

export type Screen = "today" | "school" | "money" | "calendar" | "relationship" | "settings";
type Toast = { text: string; undo?: () => Promise<Saved>; bad?: boolean };
type Checking = { all: string[]; read: string[] };

type Planner = {
  saved: Saved;
  setSaved: (s: Saved) => void;
  now: { day: string; time: string };
  screen: Screen;
  /** Opens a screen, unless what is on this one has to be saved first. The
   * Calendar opens on the day that is asked for, School at the part. */
  go: (to: Screen, at?: string | null) => void;
  at: string | null;
  /** Asked before leaving a screen. `false` stays. */
  guard: (ask: ((then: () => void) => boolean) | null) => void;
  /** The entry that is open for editing. */
  editing: { id: string; when?: When } | null;
  /** Opens it, with a date filled in if one is offered. */
  edit: (id: string | null, when?: When) => void;
  say: (t: Toast) => void;
  /** Runs one change, and says why if it didn't work. */
  attempt: (work: () => Promise<Saved | void>, done?: Toast) => Promise<boolean>;
  change: (e: Entry, action: Action, text: string) => Promise<boolean>;
  /** One after the other, as each makes a thing of its own. All of them are kept
   * and undone, or none. */
  changeEach: (e: Entry, actions: Action[], text: string) => Promise<boolean>;
  add: (item: New) => Promise<boolean>;
  checking: Checking | null;
  /** Reads the sites, for every course or only one. */
  check: (only?: string) => Promise<void>;
  signIn: (site: Site) => Promise<void>;
  signingIn: Site | null;
  /** Where you signed in since the last check. */
  signedIn: Site[];
  /** Opens the choice of term and courses, at the next term if asked to. */
  setup: (next: boolean) => void;
};

const Context = createContext<Planner | null>(null);
export const usePlanner = () => useContext(Context)!;

const clockNow = () => inWaterloo(new Date());

export function Provider({
  first,
  setup,
  children,
}: {
  first: Saved;
  setup: (next: boolean) => void;
  children: (p: Planner, toast: ReactNode) => ReactNode;
}) {
  const [saved, setSaved] = useState(first);
  const [now, setNow] = useState(clockNow);
  const [{ screen, at }, setScreen] = useState<{ screen: Screen; at: string | null }>({ screen: "today", at: null });
  const [editing, setEditing] = useState<Planner["editing"]>(null);
  const edit: Planner["edit"] = (id, when) => setEditing(id === null ? null : { id, when });
  const [toast, say] = useState<Toast | null>(null);
  const [checking, setChecking] = useState<Checking | null>(null);
  const [signingIn, setSigningIn] = useState<Site | null>(null);
  const [signedIn, setSignedIn] = useState<Site[]>([]);
  const ask = useRef<((then: () => void) => boolean) | null>(null);
  const guard = useCallback((f: typeof ask.current) => void (ask.current = f), []);

  // Looks at the clock often, so that midnight is noticed after a sleep too.
  useEffect(() => {
    const tick = () => setNow((old) => (old.time === clockNow().time && old.day === clockNow().day ? old : clockNow()));
    const timer = setInterval(tick, 5000);
    addEventListener("focus", tick);
    return () => {
      clearInterval(timer);
      removeEventListener("focus", tick);
    };
  }, []);
  useEffect(() => {
    const stop = api.onChanged(() => void api.saved().then(setSaved));
    return () => void stop.then((f) => f());
  }, []);
  useEffect(() => {
    const stop = api.onProgress((p) => {
      // One in the background says so too, but keeps nobody waiting.
      if (p.step === "listed") setChecking((c) => c && { all: p.courses, read: [] });
      if (p.step === "course") setChecking((c) => c && { ...c, read: [...c.read, p.report.course] });
    });
    return () => void stop.then((f) => f());
  }, []);

  const attempt: Planner["attempt"] = async (work, done) => {
    try {
      const next = await work();
      if (next) setSaved(next);
      if (done) say(done);
      return true;
    } catch (e) {
      say({ text: why(e), bad: true });
      return false;
    }
  };
  const undo = () => {
    const back = toast?.undo;
    if (!back) return;
    say(null);
    void attempt(back);
  };
  useEffect(() => {
    if (!toast) return;
    const timer = setTimeout(() => say(null), 8000);
    const key = (e: KeyboardEvent) => {
      const typing = e.target instanceof HTMLInputElement || (e.target as HTMLElement).isContentEditable;
      if (e.key === "z" && (e.metaKey || e.ctrlKey) && !e.shiftKey && !typing && toast.undo) {
        e.preventDefault();
        undo();
      }
    };
    addEventListener("keydown", key);
    return () => {
      clearTimeout(timer);
      removeEventListener("keydown", key);
    };
  }, [toast]);

  const checks = useRef(0);
  const check = async (only?: string) => {
    const mine = ++checks.current;
    setChecking({ all: [], read: [] });
    try {
      setSaved((await api.check(false, only)).saved);
    } catch (e) {
      // Another check goes on instead.
      if (mine !== checks.current) return;
      // So does one after the sign-in that ended this one.
      if ((e as { reason?: string })?.reason === "Stopped") return setChecking(null);
      say({ text: why(e), bad: true });
      await api.saved().then(setSaved, () => {});
    }
    setChecking(null);
    if (!only) setSignedIn([]);
  };
  const signIn = async (site: Site) => {
    if (signingIn) return;
    setSigningIn(site);
    const ended = !!checking;
    let done = false;
    await attempt(async () => {
      done = await api.signIn(site);
      if (done && site === "Crowdmark") await api.crowdmark(true);
    });
    setSigningIn(null);
    if (done) setSignedIn((s) => [...s, site]);
    if (done || ended) await check();
  };

  const changeEach: Planner["changeEach"] = (e, actions, text) =>
    attempt(async () => {
      const made: Done[] = [];
      const back = async () => {
        let before = saved;
        for (const { undo } of made.splice(0).reverse()) before = await api.undo(undo);
        return before;
      };
      try {
        for (const action of actions) {
          const now = made.at(-1)?.saved.entries.find((x) => x.id === e.id);
          made.push(await api.change(now ?? e, action));
        }
      } catch (error) {
        await back();
        throw error;
      }
      say({ text, undo: back });
      return made.at(-1)?.saved;
    });

  const planner: Planner = {
    saved,
    setSaved,
    now,
    screen,
    at,
    go: (to, at = null) => {
      const leave = () => {
        ask.current = null;
        edit(null);
        if (to !== screen) sweep();
        setScreen({ screen: to, at });
      };
      if (to === screen || !ask.current || ask.current(leave)) leave();
    },
    guard,
    editing,
    edit,
    say,
    attempt,
    change: (e, action, text) => changeEach(e, [action], text),
    changeEach,
    add: (item) =>
      attempt(async () => {
        const { saved, undo } = await api.add(item);
        say({ text: `${item.title} added`, undo: () => api.undo(undo) });
        return saved;
      }),
    checking,
    check,
    signIn,
    signingIn,
    signedIn,
    setup,
  };
  const [bubble, leaving] = useLeaving(
    useMemo<(Toast & { press?: () => void; button?: string }) | null>(
      () =>
        toast ?? (signingIn && { text: `${siteNames[signingIn]} sign-in open`, button: "Cancel", press: () => void api.cancelSignIn() }),
      [toast, signingIn],
    ),
    150,
  );
  const shown = (
    <div
      role="status"
      className="fixed bottom-6 left-32 z-40 phone:inset-x-4 phone:bottom-[80px] phone:in-[body:has([data-bar=low])]:bottom-[152px] phone:in-[body:has([data-bar=tall])]:bottom-[214px] phone:low:in-[body:has([data-bar=tall])]:bottom-[152px]"
    >
      {bubble && (
        <Bubble
          key={bubble.text}
          text={bubble.text}
          bad={bubble.bad}
          button={bubble.button ?? (bubble.undo && "Undo")}
          press={bubble.press ?? undo}
          leaving={leaving}
        />
      )}
    </div>
  );
  return <Context value={planner}>{children(planner, shown)}</Context>;
}

type BubbleProps = { text: string; bad?: boolean; button?: string; press: () => void; leaving: boolean };
const Bubble = ({ text, bad, button, press, leaving }: BubbleProps) => (
  <div
    inert={leaving}
    className={`bubble flex min-h-11 items-center gap-5 phone:justify-between rounded px-4 font-semibold text-white shadow-[0_6px_20px_rgb(17_17_17/0.25)] ${bad ? "bg-alert" : "bg-ink"}`}
  >
    {text}
    {button && (
      <button
        type="button"
        onClick={press}
        className="reach font-semibold underline underline-offset-3 hover:underline-offset-5 focus-visible:outline-white"
      >
        {button}
      </button>
    )}
  </div>
);

/** How sync goes on this device. `null` until that is known. */
export function useSync(): State | null {
  const { saved } = usePlanner();
  const [state, setState] = useState<State | null>(null);
  useEffect(() => {
    let current = true;
    const look = () => void sync.state().then((s) => current && setState(s));
    look();
    const stop = sync.onSynced(look);
    return () => {
      current = false;
      void stop.then((f) => f());
    };
  }, [saved]);
  return state;
}

/** Whether the system shows no alerts, which only a phone can tell. Asked again
 * when you come back from its settings. */
export function useRefused(): boolean {
  const { now } = usePlanner();
  const [refused, setRefused] = useState(false);
  useEffect(() => {
    const look = () => void api.options().then((o) => setRefused(o.refused));
    look();
    addEventListener("focus", look);
    return () => removeEventListener("focus", look);
  }, [now.time]);
  return refused;
}

/** What is on each day, kept up with every change. */
export function useDays(from: string, to: string): Day[] | null {
  const { saved } = usePlanner();
  const [days, setDays] = useState<{ key: string; days: Day[] } | null>(null);
  const key = `${from} ${to}`;
  useEffect(() => {
    let current = true;
    void api.days(from, to).then((d) => current && setDays({ key, days: d }));
    return () => void (current = false);
  }, [key, saved]);
  return days?.key === key ? days.days : null;
}

/** Things that are still to be done or written, in order of time. */
export const useEntries = () => {
  const { saved } = usePlanner();
  return useMemo(() => {
    const at = (e: Entry) => `${e.when!.day} ${e.when!.time ?? "99"}`;
    const inOrder = (a: Entry, b: Entry) => (at(a) < at(b) ? -1 : at(a) > at(b) ? 1 : 0);
    const here = saved.entries.filter((e) => !e.gone);
    return {
      dated: here.filter((e) => e.when).sort(inOrder),
      undated: here.filter((e) => !e.when && !e.done),
      /** Everything at the time that counts, which may be when it closes. */
      timed: here
        .map((e) => (e.closing ? { ...e, when: e.closes } : e))
        .filter((e) => e.when)
        .sort(inOrder),
    };
  }, [saved]);
};
