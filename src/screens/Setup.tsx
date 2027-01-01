import { useEffect, useRef, useState, type ReactNode } from "react";
import { api, siteNames, why, type Course, type Saved, type Semesters, type Site } from "../api.ts";
import { Button } from "../components/ui/button.tsx";
import { Checkbox } from "../components/ui/checkbox.tsx";
import { Switch } from "../components/ui/switch.tsx";
import { Select } from "../parts/fields.tsx";
import { Section } from "../parts/Sections.tsx";
import { Figure, Screen } from "../parts/Shell.tsx";
import { sweep } from "../motion.tsx";
import { phone } from "../phone.ts";
import { Restore, Scan } from "./settings/Devices.tsx";

type Step = "accounts" | "courses" | "checking" | "sections" | "alerts";
const steps: [Step, string][] = [
  ["accounts", "Accounts"],
  ["courses", "Courses"],
  ["checking", "Check"],
  ["alerts", "Alerts"],
];
const sites: Site[] = ["LEARN", "Outline", "Odyssey", "Crowdmark"];

/** The phone gets everything from the laptop. */
const Fresh = ({ done }: { done: (s: Saved) => void }) => {
  const [wrong, setWrong] = useState("");
  const [restoring, setRestoring] = useState(false);
  const filled = () => void api.saved().then(done);
  return (
    <Screen title="Planner" nav={false} panel={null}>
      <Scan done={filled} failed={(e) => setWrong(why(e))}>
        {(scan, busy) => (
          <div className="m-auto flex w-[240px] flex-col items-center gap-4 pb-16">
            <Button variant="solid" className="w-full" disabled={busy} onClick={scan}>
              {busy ? "Loading" : "Scan laptop"}
            </Button>
            <p role="alert" className="min-h-5 text-alert">
              {!busy && wrong}
            </p>
            <button type="button" className="link reach" onClick={() => setRestoring(true)}>
              Recovery code
            </button>
            <button type="button" className="link reach mt-3" onClick={() => void api.skipSetup(null).then(done, (e) => setWrong(why(e)))}>
              Skip
            </button>
          </div>
        )}
      </Scan>
      <Restore open={restoring} close={() => setRestoring(false)} done={filled} />
    </Screen>
  );
};

/** From the beginning, or only for the courses of this term or of the next. */
export type From = "accounts" | "courses" | "next";
type SetupProps = { from: From; done: (s: Saved) => void };
export const Setup = (props: SetupProps) => (phone ? <Fresh done={props.done} /> : <Collect {...props} />);

/** From nothing to a filled planner. Later on only for its courses. */
const Collect = ({ from, done }: SetupProps) => {
  const first = from === "accounts";
  const [step, setShown] = useState<Step>(first ? "accounts" : "courses");
  const setStep = (to: Step) => {
    if (to !== step) sweep();
    setShown(to);
  };
  const [connected, setConnected] = useState<Site[]>([]);
  const [restoring, setRestoring] = useState(false);
  const [busy, setBusy] = useState<Site | "list" | null>(null);
  const [wrong, setWrong] = useState("");
  const [other, setOther] = useState<string | null>(null);
  const [list, setList] = useState<Semesters | null>(null);
  const [term, setTerm] = useState("");
  const [ticked, setTicked] = useState<Record<string, boolean>>({});
  /** The terms without courses. */
  const [without, setWithout] = useState<Record<string, boolean>>({});
  const none = !!without[term];
  const [progress, setProgress] = useState<{ all: string[]; read: string[] }>({ all: [], read: [] });
  const [saved, setSaved] = useState<Saved | null>(null);
  /** What is still under way has nothing to say any more. */
  const left = useRef(false);
  const leave = (s: Saved) => {
    left.current = true;
    if (!first) return done(s);
    setSaved(s);
    setStep("alerts");
  };
  const skip = () => {
    if (busy && busy !== "list") void api.cancelSignIn();
    void api.skipSetup(term || null).then(leave, (e) => setWrong(why(e)));
  };

  useEffect(() => {
    const stop = api.onProgress((p) => {
      if (p.step === "listed") setProgress({ all: p.courses, read: [] });
      if (p.step === "course") setProgress((c) => ({ ...c, read: [...c.read, p.report.course] }));
    });
    return () => void stop.then((f) => f());
  }, []);

  const show = (l: Semesters, chosen?: string) => {
    if (left.current) return;
    setList(l);
    setTerm(chosen ?? l.suggested.code);
    setTicked(Object.fromEntries([...l.semesters.flatMap((s) => s.courses), ...l.other].map((c) => [c.id, c.checked])));
    setWithout(Object.fromEntries(l.semesters.map((s) => [s.term.code, s.none])));
    setStep("courses");
  };
  const read = async (replace: boolean) => {
    setBusy("list");
    setWrong("");
    const present = async () => (from === "courses" ? (await api.saved()).semester?.code : undefined);
    try {
      show(await api.semesters(replace), await present());
      setOther(null);
    } catch (e) {
      const { reason, detail } = e as { reason?: string; detail?: string };
      if (reason === "DifferentStudent") setOther(detail ?? "");
      else {
        // The last list will do until the site is back.
        const known = first ? null : await api.knownSemesters().catch(() => null);
        if (known) show(known, await present());
        else if (detail === "SignedOut" && !left.current) setStep("accounts");
        setWrong(why(e));
      }
    } finally {
      setBusy(null);
    }
  };
  useEffect(() => {
    if (!first) void read(false);
  }, []);

  const signIn = async (site: Site) => {
    setBusy(site);
    setWrong("");
    try {
      if (await api.signIn(site)) {
        if (site === "Crowdmark") await api.crowdmark(true);
        setConnected((c) => [...c, site]);
      }
    } catch (e) {
      setWrong(why(e));
    } finally {
      setBusy(null);
    }
  };
  const start = async () => {
    setWrong("");
    setProgress({ all: [], read: [] });
    if (!none) setStep("checking");
    try {
      const chosen = await api.choose(term, ticked, none);
      if (none) return leave(chosen);
      const next = (await api.check(false)).saved;
      if (left.current) return;
      setSaved(next);
      if (next.sections.some((s) => !s.chosen)) setStep("sections");
      else leave(next);
    } catch (e) {
      if (!left.current) setWrong(why(e));
    }
  };

  const courses = list ? [...(list.semesters.find((s) => s.term.code === term)?.courses ?? []), ...list.other] : [];
  const picked = courses.filter((c) => ticked[c.id]);
  const shown = first ? steps : steps.slice(0, 3);
  const at = shown.findIndex(([s]) => s === (step === "sections" ? "checking" : step)) + 1;
  const panel = (
    <Figure label="Setup" big={`${at} of ${shown.length}`}>
      <ol>
        {shown.map(([s, name], i) => (
          <li key={s} aria-current={i + 1 === at ? "step" : undefined} className={i + 1 === at ? "font-semibold" : "text-mid"}>
            {name}
          </li>
        ))}
      </ol>
    </Figure>
  );
  const row = "flex min-h-[52px] shrink-0 items-center gap-4 border-t border-line";
  const error = wrong && (
    <p role="alert" className="mt-4 font-semibold text-alert">
      {wrong}
    </p>
  );

  if (step === "accounts")
    return (
      <Screen key={step} title="Accounts" nav={false} panel={panel}>
        {sites.map((site) => (
          <div key={site} className={row}>
            <span className="flex-1 font-semibold">{siteNames[site]}</span>
            {connected.includes(site) ? (
              <span className="font-semibold">Connected</span>
            ) : busy === site ? (
              <>
                <button type="button" className="link reach" onClick={() => void api.showSignIn().catch(() => {})}>
                  Show window
                </button>
                <Button size="small" onClick={() => void api.cancelSignIn()}>
                  Cancel
                </Button>
              </>
            ) : (
              <Button size="small" variant={site === "LEARN" ? "solid" : "plain"} disabled={!!busy} onClick={() => void signIn(site)}>
                Sign in
              </Button>
            )}
          </div>
        ))}
        {other !== null && (
          <div className={row}>
            <span className="flex-1 font-semibold text-alert">Saved data is not {other}’s</span>
            <Button size="small" onClick={() => void read(true)}>
              Replace it
            </Button>
          </div>
        )}
        <div className="flex items-center gap-3 border-t border-line pt-4">
          <span className="flex-1">
            {first && (
              <button type="button" className="link reach" onClick={() => setRestoring(true)}>
                Recovery code
              </button>
            )}
          </span>
          <Button onClick={skip}>{first ? "Skip" : "Cancel"}</Button>
          <Button variant="solid" disabled={!connected.includes("LEARN") || !!busy} onClick={() => void read(false)}>
            {busy === "list" ? "Finding courses" : "Next"}
          </Button>
        </div>
        {error}
        <Restore open={restoring} close={() => setRestoring(false)} done={() => void api.saved().then(leave)} />
      </Screen>
    );

  if (step === "courses")
    return (
      <Screen
        key={step}
        title="Courses"
        nav={false}
        panel={panel}
        actions={
          list && (
            <Select aria-label="Semester" className="w-44 font-semibold" value={term} onChange={(e) => setTerm(e.target.value)}>
              {list.semesters.map((s) => (
                <option key={s.term.code} value={s.term.code}>
                  {s.term.name}
                </option>
              ))}
            </Select>
          )
        }
      >
        {!list && busy && <p className="text-mid">Finding courses</p>}
        {courses.map((c: Course) => (
          <label key={c.id} className="flex min-h-[52px] shrink-0 items-center border-t border-line">
            <Checkbox
              className="mr-1.5 -ml-[11px]"
              checked={!none && !!ticked[c.id]}
              onCheckedChange={(on) => {
                setTicked({ ...ticked, [c.id]: on === true });
                setWithout({ ...without, [term]: false });
              }}
              aria-label={c.code}
            />
            <span className="w-32 shrink-0 font-semibold">{c.code}</span>
            <span className="truncate text-mid">{c.gone ? "Not listed" : c.name === c.code ? "" : c.name}</span>
          </label>
        ))}
        {list && (
          <label className="flex min-h-[52px] shrink-0 items-center border-t border-line font-semibold">
            <Checkbox
              className="mr-1.5 -ml-[11px]"
              checked={none}
              onCheckedChange={(on) => setWithout({ ...without, [term]: on === true })}
            />
            No courses
          </label>
        )}
        <div className="flex items-center justify-end gap-3 border-t border-line pt-4">
          <Button onClick={skip}>{first ? "Skip" : "Cancel"}</Button>
          <Button variant="solid" disabled={!none && !picked.length} onClick={() => void start()}>
            Done
          </Button>
        </div>
        {error}
      </Screen>
    );

  if (step === "sections" && saved) return <PickSections saved={saved} set={setSaved} done={leave} panel={panel} />;
  if (step === "alerts" && saved) return <Alerts done={() => done(saved)} panel={panel} />;

  return (
    <Screen key={step} title="Checking" nav={false} panel={panel}>
      {(progress.all.length ? progress.all : picked.map((c) => c.code)).map((c) => (
        <div key={c} className={row}>
          <span className="flex-1 font-semibold">{c}</span>
          <span className={progress.read.includes(c) ? "font-semibold" : "text-mid"}>
            {progress.read.includes(c) ? "Done" : wrong ? "" : "Waiting"}
          </span>
        </div>
      ))}
      <div className="flex items-center justify-end gap-3 border-t border-line pt-4">
        <Button onClick={skip}>Skip</Button>
        {wrong && (
          <Button variant="solid" onClick={() => void start()}>
            Try again
          </Button>
        )}
      </div>
      {error}
    </Screen>
  );
};

const PickSections = ({
  saved,
  set,
  done,
  panel,
}: {
  saved: Saved;
  set: (s: Saved) => void;
  done: (s: Saved) => void;
  panel: ReactNode;
}) => (
  <Screen title="Sections" nav={false} panel={panel}>
    {saved.sections.map((s) => (
      <Section
        key={`${s.course} ${s.kind}`}
        of={s}
        name={`${s.course} ${s.kind}`}
        pick={(name) => void api.section(s.course, s.kind, name).then(set)}
      />
    ))}
    <div className="flex justify-end border-t border-line pt-4">
      <Button variant="solid" onClick={() => done(saved)}>
        {saved.sections.every((s) => s.chosen) ? "Done" : "Skip"}
      </Button>
    </div>
  </Screen>
);

/** The system asks here whether alerts may be shown, and not at the first deadline. */
const Alerts = ({ done, panel }: { done: () => void; panel: ReactNode }) => {
  const [login, setLogin] = useState(true);
  const [wrong, setWrong] = useState("");
  useEffect(() => void api.finishSetup().then(setLogin, (e) => setWrong(why(e))), []);
  const turn = (on: boolean) => {
    setWrong("");
    void api.openAtLogin(on).then(
      () => setLogin(on),
      (e) => setWrong(why(e)),
    );
  };
  return (
    <Screen title="Alerts" nav={false} panel={panel}>
      <label className="flex min-h-[52px] shrink-0 items-center border-t border-line font-semibold">
        <span className="flex-1">Open at login</span>
        <Switch checked={login} onCheckedChange={turn} />
      </label>
      <div className="flex justify-end border-t border-line pt-4">
        <Button variant="solid" onClick={done}>
          Done
        </Button>
      </div>
      {wrong && (
        <p role="alert" className="mt-4 font-semibold text-alert">
          {wrong}
        </p>
      )}
    </Screen>
  );
};
