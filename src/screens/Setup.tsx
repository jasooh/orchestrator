import { useEffect, useState } from "react";
import { api, siteNames, why, type Course, type Saved, type Semesters, type Site } from "../api.ts";
import { Button } from "../components/ui/button.tsx";
import { Checkbox } from "../components/ui/checkbox.tsx";
import { Select } from "../parts/fields.tsx";
import { Figure, Screen } from "../parts/Shell.tsx";
import { clock } from "../dates.ts";
import { phone } from "../phone.ts";
import { Restore, Scan } from "./settings/Devices.tsx";

type Step = "accounts" | "courses" | "checking" | "sections";
const steps: [Step, string][] = [
  ["accounts", "Accounts"],
  ["courses", "Courses"],
  ["checking", "Check"],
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
          </div>
        )}
      </Scan>
      <Restore open={restoring} close={() => setRestoring(false)} done={filled} />
    </Screen>
  );
};

type SetupProps = { from: "accounts" | "courses"; done: (s: Saved) => void };
export const Setup = (props: SetupProps) => (phone ? <Fresh done={props.done} /> : <Collect {...props} />);

/** From nothing to a filled planner. Later on only for its courses. */
const Collect = ({ from, done }: SetupProps) => {
  const [step, setStep] = useState<Step>(from);
  const [connected, setConnected] = useState<Site[]>([]);
  const [restoring, setRestoring] = useState(false);
  const [busy, setBusy] = useState<Site | "list" | null>(null);
  const [wrong, setWrong] = useState("");
  const [other, setOther] = useState<string | null>(null);
  const [list, setList] = useState<Semesters | null>(null);
  const [term, setTerm] = useState("");
  const [ticked, setTicked] = useState<Record<string, boolean>>({});
  const [progress, setProgress] = useState<{ all: string[]; read: string[] }>({ all: [], read: [] });
  const [saved, setSaved] = useState<Saved | null>(null);

  useEffect(() => {
    const stop = api.onProgress((p) => {
      if (p.step === "listed") setProgress({ all: p.courses, read: [] });
      if (p.step === "course") setProgress((c) => ({ ...c, read: [...c.read, p.report.course] }));
    });
    return () => void stop.then((f) => f());
  }, []);

  const show = (l: Semesters, chosen?: string) => {
    setList(l);
    setTerm(chosen ?? l.suggested.code);
    setTicked(Object.fromEntries([...l.semesters.flatMap((s) => s.courses), ...l.other].map((c) => [c.id, c.checked])));
    setStep("courses");
  };
  const read = async (replace: boolean) => {
    setBusy("list");
    setWrong("");
    try {
      const now = await api.saved();
      show(await api.semesters(replace), from === "courses" ? now.semester?.code : undefined);
      setOther(null);
    } catch (e) {
      const { reason, detail } = e as { reason?: string; detail?: string };
      if (reason === "DifferentStudent") setOther(detail ?? "");
      else {
        // The last list will do until the site is back.
        const known = from === "courses" ? await api.knownSemesters().catch(() => null) : null;
        if (known) show(known, (await api.saved()).semester?.code);
        setWrong(why(e));
      }
    } finally {
      setBusy(null);
    }
  };
  useEffect(() => {
    if (from === "courses") void read(false);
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
    setStep("checking");
    setWrong("");
    setProgress({ all: [], read: [] });
    try {
      await api.choose(term, ticked);
      const next = (await api.check(false)).saved;
      setSaved(next);
      if (next.sections.some((s) => !s.chosen)) setStep("sections");
      else done(next);
    } catch (e) {
      setWrong(why(e));
    }
  };

  const courses = list ? [...(list.semesters.find((s) => s.term.code === term)?.courses ?? []), ...list.other] : [];
  const picked = courses.filter((c) => ticked[c.id]);
  const at = Math.min(3, steps.findIndex(([s]) => s === (step === "sections" ? "checking" : step)) + 1);
  const panel = (
    <Figure label="Setup" big={`${at} of 3`}>
      <ol>
        {steps.map(([s, name], i) => (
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
      <Screen title="Accounts" nav={false} panel={panel}>
        {sites.map((site) => (
          <div key={site} className={row}>
            <span className="flex-1 font-semibold">{siteNames[site]}</span>
            {site !== "LEARN" && !connected.includes(site) && <span className="text-mid">Optional</span>}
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
        <div className="flex items-center justify-end border-t border-line pt-4">
          <Button variant="solid" disabled={!connected.includes("LEARN") || !!busy} onClick={() => void read(false)}>
            {busy === "list" ? "Finding courses" : "Next"}
          </Button>
        </div>
        {error}
        <div className="mt-6 flex justify-end">
          <button type="button" className="link reach" onClick={() => setRestoring(true)}>
            Recovery code
          </button>
        </div>
        <Restore open={restoring} close={() => setRestoring(false)} done={() => void api.saved().then(done)} />
      </Screen>
    );

  if (step === "courses")
    return (
      <Screen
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
              checked={!!ticked[c.id]}
              onCheckedChange={(on) => setTicked({ ...ticked, [c.id]: on === true })}
              aria-label={c.code}
            />
            <span className="w-32 shrink-0 font-semibold">{c.code}</span>
            <span className="truncate text-mid">{c.gone ? "Not listed" : c.name === c.code ? "" : c.name}</span>
          </label>
        ))}
        <div className="flex items-center justify-end gap-3 border-t border-line pt-4">
          {from === "courses" && <Button onClick={() => void api.saved().then(done)}>Cancel</Button>}
          <Button variant="solid" disabled={!picked.length} onClick={() => void start()}>
            Done
          </Button>
        </div>
        {error}
      </Screen>
    );

  if (step === "sections" && saved) return <PickSections saved={saved} set={setSaved} done={done} panel={panel} />;

  return (
    <Screen title="Checking" nav={false} panel={panel}>
      {(progress.all.length ? progress.all : picked.map((c) => c.code)).map((c) => (
        <div key={c} className={row}>
          <span className="flex-1 font-semibold">{c}</span>
          <span className={progress.read.includes(c) ? "font-semibold" : "text-mid"}>
            {progress.read.includes(c) ? "Done" : wrong ? "" : "Waiting"}
          </span>
        </div>
      ))}
      <div className="border-t border-line" />
      {error}
      {wrong && (
        <div className="mt-4 flex gap-3">
          <Button variant="solid" onClick={() => void start()}>
            Try again
          </Button>
          <Button onClick={() => void api.saved().then(done)}>Skip</Button>
        </div>
      )}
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
  panel: React.ReactNode;
}) => {
  const days = ["", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
  return (
    <Screen title="Sections" nav={false} panel={panel}>
      {saved.sections.map((s) => (
        <fieldset key={`${s.course} ${s.kind}`} className="shrink-0 border-t border-line pt-3 pb-4">
          <legend className="float-left mb-2 w-full font-semibold">
            {s.course} {s.kind}
          </legend>
          <div className="clear-both flex flex-wrap gap-2">
            {s.sections.map(([name, meetings]) => (
              <button
                key={name}
                type="button"
                aria-pressed={s.chosen === name}
                onClick={() => void api.section(s.course, s.kind, name).then(set)}
                className={`min-h-12 rounded border px-3 py-1.5 text-left leading-[1.35] ${s.chosen === name ? "border-ink bg-ink text-white" : "border-edge hover:border-ink"}`}
              >
                <span className="block font-semibold">{name}</span>
                <span className="text-[14px]">
                  {meetings.map((m) => `${m.days.map((d) => days[d]).join(" ")} ${clock(m.from)}`).join(", ")}
                </span>
              </button>
            ))}
          </div>
        </fieldset>
      ))}
      <div className="flex justify-end border-t border-line pt-4">
        <Button variant="solid" onClick={() => done(saved)}>
          Done
        </Button>
      </div>
    </Screen>
  );
};
