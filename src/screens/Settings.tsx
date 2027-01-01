import { useEffect, useRef, useState } from "react";
import { api, problems, siteNames, type Before, type Prefs, type Site } from "../api.ts";
import { Button } from "../components/ui/button.tsx";
import { Dialog } from "../components/ui/dialog.tsx";
import { Slider } from "../components/ui/slider.tsx";
import { Switch } from "../components/ui/switch.tsx";
import { clock, inWaterloo, since } from "../dates.ts";
import { money } from "../money.ts";
import { Select } from "../parts/fields.tsx";
import { useOutline } from "../parts/Outline.tsx";
import { times } from "../parts/Sections.tsx";
import { SignIn } from "../parts/SignIn.tsx";
import { phone } from "../phone.ts";
import { Figure, Screen } from "../parts/Shell.tsx";
import { usePlanner } from "../state.tsx";
import { ChangePin } from "./money/ChangePin.tsx";
import { Devices } from "./settings/Devices.tsx";

const DAY = 1440;
/** From long before on the left to just before on the right. */
const stops: [string, Before][] = [
  ["3 weeks", { minutes: 21 * DAY }],
  ["2 weeks", { minutes: 14 * DAY }],
  ["10 days", { minutes: 10 * DAY }],
  ["7 days", { minutes: 7 * DAY }],
  ["6 days", { minutes: 6 * DAY }],
  ["5 days", { minutes: 5 * DAY }],
  ["4 days", { minutes: 4 * DAY }],
  ["3 days", { minutes: 3 * DAY }],
  ["2 days", { minutes: 2 * DAY }],
  ["1 day", { minutes: DAY }],
  ["Evening before", "evening"],
  ["12 hours", { minutes: 720 }],
  ["8 hours", { minutes: 480 }],
  ["6 hours", { minutes: 360 }],
  ["4 hours", { minutes: 240 }],
  ["3 hours", { minutes: 180 }],
  ["2 hours", { minutes: 120 }],
  ["1 hour", { minutes: 60 }],
  ["30 min", { minutes: 30 }],
  ["15 min", { minutes: 15 }],
];
const EVENING = 10;
/** Where the times of a slider stand, and those that are written above it. */
type Scale = { stops: [string, Before][]; ticks: [number, string][] };
const hours: Scale = {
  stops,
  ticks: [
    [0, "3 wk"],
    [3, "1 wk"],
    [9, "1 day"],
    [14, "4 h"],
    [19, "15 min"],
  ],
};
/** For what is due on a day, at no time. */
const days: Scale = {
  stops: [...stops.slice(0, EVENING + 1), ["On the day", { minutes: 0 }]],
  ticks: [
    [0, "3 wk"],
    [3, "1 wk"],
    [7, "3 days"],
    [11, "On the day"],
  ],
};
const MOST = 4;
const stopOf = (b: Before, { stops }: Scale) => {
  if (b === "evening") return EVENING;
  const exact = stops.findIndex(([, s]) => s !== "evening" && s.minutes === b.minutes);
  return exact >= 0 ? exact : stops.findIndex(([, s]) => s !== "evening" && s.minutes <= b.minutes);
};

const Ticks = ({ of: { ticks, stops }, className = "" }: { of: Scale; className?: string }) => {
  const last = stops.length - 1;
  return (
    <div aria-hidden data-scale="" className={`relative h-4 text-[12px] text-mid ${className}`}>
      {ticks.map(([i, t]) => (
        <span
          key={i}
          className="absolute whitespace-nowrap"
          style={
            i === 0
              ? { left: 0 }
              : i === last
                ? { right: 0 }
                : { left: `calc(8px + (100% - 16px) * ${i / last})`, transform: "translateX(-50%)" }
          }
        >
          {t}
        </span>
      ))}
    </div>
  );
};

/** The heading of some alerts, with the scale of their sliders. */
const Alerts = ({ name, of, className = "" }: { name: string; of: Scale; className?: string }) => (
  <div className={`flex shrink-0 items-end gap-6 pb-2 ${className}`}>
    <h2 className="head w-[318px] shrink-0 max-[1300px]:w-[210px]">{name}</h2>
    {!phone && <Ticks of={of} className="flex-1" />}
  </div>
);

const count = (time: string) => +time.slice(0, 2) * 60 + +time.slice(3, 5);
const time = (n: number) => `${String(Math.floor(n / 60) % 24).padStart(2, "0")}:${String(n % 60).padStart(2, "0")}:00`;

/** One setting, and what it is called when it has changed. */
const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

export const Settings = () => {
  const { saved, say, guard, go } = usePlanner();
  const [base, setBase] = useState<Prefs | null>(null);
  const [now, setNow] = useState<Prefs | null>(null);
  const [login, setLogin] = useState(false);
  const dirty = useRef(false);
  const [leaving, setLeaving] = useState<(() => void) | null>(null);
  useEffect(() => {
    // Another device may have changed them, which waits while something here isn't saved.
    if (dirty.current) return;
    void api.options().then((o) => {
      if (dirty.current) return;
      setBase(o.alerts);
      setNow(o.alerts);
      setLogin(o.open_at_login);
    });
  }, [saved]);
  const changed = base && now ? (Object.keys(now) as (keyof Prefs)[]).filter((k) => !same(now[k], base[k])).length : 0;
  dirty.current = changed > 0;
  useEffect(() => {
    guard((then) => {
      if (dirty.current) setLeaving(() => then);
      return !dirty.current;
    });
    return () => guard(null);
  }, []);
  const save = async () => {
    try {
      await api.setAlerts(now!);
      setBase(now);
      say({ text: "Settings saved" });
      return true;
    } catch {
      say({ text: "Couldn't be saved", bad: true });
      return false;
    }
  };
  const put = (o: Partial<Prefs>) => setNow((n) => n && { ...n, ...o });

  return (
    <Screen title="Settings" panel={<Panel login={login} setLogin={setLogin} />} close={() => go("today")}>
      {now && (
        <>
          <Alerts name="Alerts" of={hours} />
          <Times name="Assignments" value={now.assignment.map((minutes) => ({ minutes }))} set={(v) => put({ assignment: v.map(plain) })} />
          <Times name="Worth 15% or more" value={now.heavy.map((minutes) => ({ minutes }))} set={(v) => put({ heavy: v.map(plain) })} />
          <Times name="Exams" evening value={now.exam} set={(exam) => put({ exam })} />
          <Times name="Relationship dates" evening value={now.dates} set={(dates) => put({ dates })} />
          <Clock
            name="Daily summary"
            on={now.summary !== null}
            turn={(on) => put({ summary: on ? (base?.summary ?? "08:30:00") : null })}
            text={now.summary ? clock(now.summary) : "Off"}
          >
            <Slider
              names={["Daily summary"]}
              say={(n) => clock(time(n))}
              filled
              min={300}
              max={780}
              step={15}
              disabled={!now.summary}
              value={[now.summary ? count(now.summary) : 510]}
              onValueChange={([n]) => put({ summary: time(n) })}
            />
          </Clock>
          <Clock
            name="Quiet hours"
            on={now.quiet !== null}
            turn={(on) => put({ quiet: on ? (base?.quiet ?? ["23:00:00", "08:00:00"]) : null })}
            text={now.quiet ? `${clock(now.quiet[0])} – ${clock(now.quiet[1])}` : "Off"}
          >
            <Slider
              names={["Quiet from", "Quiet until"]}
              say={(n) => clock(time(n))}
              filled
              min={18 * 60}
              max={36 * 60}
              step={30}
              disabled={!now.quiet}
              value={(now.quiet ?? ["23:00:00", "08:00:00"]).map((t) => (count(t) < 18 * 60 ? count(t) + DAY : count(t)))}
              onValueChange={([a, b]) => put({ quiet: [time(a), time(b)] })}
            />
          </Clock>
          <Toggle name="Date changes" on={now.changes} turn={(changes) => put({ changes })} />
          <Toggle name="Sign-in expired" on={now.signed_out} turn={(signed_out) => put({ signed_out })} />
          <Alerts name="Money" of={days} className="mt-9" />
          <Times name="Card payments" of={days} evening value={now.cards} set={(cards) => put({ cards })} />
          <Times name="Tuition" of={days} evening value={now.tuition} set={(tuition) => put({ tuition })} />
          <Times name="Bills" of={days} evening value={now.bills} set={(bills) => put({ bills })} />
          <Clock
            name="Money check-in"
            on={now.check_in !== null}
            turn={(on) => put({ check_in: on ? (base?.check_in ?? "18:00:00") : null })}
            text={now.check_in ? `Sundays, ${clock(now.check_in)}` : "Off"}
          >
            <Slider
              names={["Money check-in"]}
              say={(n) => clock(time(n))}
              filled
              min={8 * 60}
              max={22 * 60}
              step={30}
              disabled={!now.check_in}
              value={[count(now.check_in ?? "18:00:00")]}
              onValueChange={([n]) => put({ check_in: time(n) })}
            />
          </Clock>
          <Toggle name="Tax return" on={now.tax} turn={(tax) => put({ tax })} />
          <div
            data-bar="low"
            className="sticky -bottom-6 -mb-6 phone:-bottom-16 flex h-[69px] shrink-0 items-center gap-3 border-t border-ink bg-white"
          >
            <span className="flex-1 text-mid">{changed ? `${changed} unsaved ${changed === 1 ? "change" : "changes"}` : "No changes"}</span>
            {changed > 0 && <Button onClick={() => setNow(base)}>Discard</Button>}
            <Button variant="solid" disabled={!changed} onClick={() => void save()}>
              Save
            </Button>
          </div>
          <Sections />
        </>
      )}
      <Dialog title="Unsaved changes" open={!!leaving} onClose={() => setLeaving(null)}>
        <div className="flex justify-end gap-3">
          <Button onClick={() => leaving?.()}>Discard</Button>
          <Button variant="solid" onClick={async () => ((await save()) ? leaving?.() : setLeaving(null))}>
            Save
          </Button>
        </div>
      </Dialog>
    </Screen>
  );
};

const plain = (b: Before) => (b === "evening" ? 720 : b.minutes);

type TimesProps = { name: string; value: Before[]; evening?: boolean; of?: Scale; set: (v: Before[]) => void };
/** Any number of times before, each with a handle of its own. */
const Times = ({ name, value, evening, of = hours, set }: TimesProps) => {
  const { stops } = of;
  const at = [...new Set(value.map((b) => stopOf(b, of)))].sort((a, b) => a - b);
  const put = (to: number[]) => set(to.map((i) => stops[i][1]));
  const slide = (to: number[]) => {
    // There is no evening before for assignments: go past it.
    const from = at.find((v) => !to.includes(v)) ?? 0;
    const next = to.map((v) => (v === EVENING && !evening ? (from < EVENING ? EVENING + 1 : EVENING - 1) : v));
    if (new Set(next).size === next.length) put(next);
  };
  const free = (of === days ? [9, 11, 5, 3, 7] : [8, 14, 3, 9, 16, 5]).find((i) => !at.includes(i));
  return (
    <div
      role="group"
      aria-label={name}
      className="flex min-h-[85px] shrink-0 items-center gap-6 border-t border-line phone:flex-col phone:items-stretch phone:gap-0 phone:pb-2.5"
    >
      <div className="w-[318px] shrink-0 py-2.5 max-[1300px]:w-[210px] phone:w-full phone:pb-0">
        <div className="flex min-h-7 items-center justify-between">
          <span className="font-semibold">{name}</span>
          {at.length < MOST && (
            <Button size="icon" aria-label={`Add a time, ${name}`} onClick={() => put([...at, free!].sort((a, b) => a - b))}>
              <svg aria-hidden viewBox="0 0 12 12" className="size-3 fill-none stroke-current stroke-[1.6]">
                <path d="M6 1v10M1 6h10" />
              </svg>
            </Button>
          )}
        </div>
        <div className="mt-[7px] flex min-h-7 flex-wrap items-center gap-1.5 phone:pb-2.5">
          {at.map((i) => (
            <span key={i} className="flex h-7 items-center rounded bg-panel pl-[9px] text-[14px] font-semibold whitespace-nowrap">
              {stops[i][0]}
              <button
                type="button"
                aria-label={`Remove ${stops[i][0]}, ${name}`}
                className="group relative flex h-7 w-7 items-center justify-center text-mid phone:after:absolute phone:after:-inset-2 hover:text-ink focus-visible:-outline-offset-2"
                onClick={() => put(at.filter((x) => x !== i))}
              >
                <svg aria-hidden viewBox="0 0 10 10" className="moves size-2.5 group-hover:rotate-90 fill-none stroke-current stroke-[1.3]">
                  <path d="M1 1 9 9M9 1 1 9" />
                </svg>
              </button>
            </span>
          ))}
          {!at.length && <span className="text-mid">Off</span>}
        </div>
      </div>
      <div className="flex-1 phone:flex-none">
        <Slider
          key={at.length}
          names={at.map((_, i) => `${name}, time ${i + 1}`)}
          say={(i) => (/^\d/.test(stops[i][0]) ? `${stops[i][0]} before` : stops[i][0])}
          ticks={of.ticks.map(([i]) => i)}
          min={0}
          max={stops.length - 1}
          step={1}
          value={at}
          onValueChange={slide}
        />
        {phone && <Ticks of={of} />}
      </div>
    </div>
  );
};

type ClockProps = { name: string; text: string; on: boolean; turn: (on: boolean) => void; children: React.ReactNode };
const Clock = ({ name, text, on, turn, children }: ClockProps) => (
  <div className="flex min-h-[63px] shrink-0 items-center gap-6 border-t border-line phone:flex-wrap phone:gap-x-4 phone:gap-y-0 phone:pt-3">
    <div className="w-[318px] shrink-0 leading-[1.35] max-[1300px]:w-[210px] phone:w-auto phone:flex-1">
      <span className="block font-semibold">{name}</span>
      <span className="text-[14px] text-mid">{text}</span>
    </div>
    <div className={`flex-1 phone:order-last phone:basis-full ${on ? "" : "opacity-40"}`}>{children}</div>
    <Switch checked={on} onCheckedChange={turn} aria-label={name} />
  </div>
);

const Toggle = ({ name, on, turn }: { name: string; on: boolean; turn: (on: boolean) => void }) => (
  <label className="flex min-h-[45px] shrink-0 items-center border-t border-line font-semibold">
    <span className="flex-1">{name}</span>
    <Switch checked={on} onCheckedChange={turn} />
  </label>
);

/** Which lecture or tutorial it is, where there are several. */
export const Sections = ({ heading = "Sections" }: { heading?: string }) => {
  const { saved, attempt } = usePlanner();
  const chooseOutline = useOutline();
  const several = saved.outlines.filter((o) => o.choices.length > 0);
  if (!saved.sections.length && !several.length) return null;
  return (
    <section aria-label="Sections" className="mt-10 shrink-0 pb-4">
      <h2 className="head mb-2">{heading}</h2>
      {saved.sections.map((s) => (
        <label
          key={`${s.course} ${s.kind}`}
          className="flex min-h-14 items-center gap-6 border-t border-line phone:flex-wrap phone:gap-1.5 phone:py-2.5"
        >
          <span className="flex-1 phone:basis-full">
            <span className="font-semibold">{s.course}</span> <span className="text-mid">{s.kind}</span>
          </span>
          <Select
            className="w-[340px] max-[1300px]:w-[270px] phone:w-full"
            value={s.chosen ?? ""}
            onChange={(e) => void attempt(() => api.section(s.course, s.kind, e.target.value || null))}
          >
            <option value="">Choose</option>
            {s.sections.map(([name, meetings]) => (
              <option key={name} value={name}>
                {name}: {times(meetings)}
              </option>
            ))}
          </Select>
        </label>
      ))}
      {several.map((o) => (
        <label key={o.course} className="flex min-h-14 items-center gap-6 border-t border-line phone:flex-wrap phone:gap-1.5 phone:py-2.5">
          <span className="flex-1 phone:basis-full">
            <span className="font-semibold">{o.course}</span> <span className="text-mid">outline</span>
          </span>
          <Select
            className="w-[340px] max-[1300px]:w-[270px] phone:w-full"
            value={o.chosen ?? ""}
            onChange={(e) => void chooseOutline(o, e.target.value || null)}
          >
            <option value="">Choose</option>
            {o.choices.map((c) => (
              <option key={c.id} value={c.id}>
                {c.label}
              </option>
            ))}
          </Select>
        </label>
      ))}
    </section>
  );
};

const Panel = ({ login, setLogin }: { login: boolean; setLogin: (on: boolean) => void }) => {
  const { saved, now, setup, attempt } = usePlanner();
  const [sure, setSure] = useState(false);
  const [pin, setPin] = useState(false);
  const [changing, setChanging] = useState(false);
  useEffect(() => void money.lock().then((l) => setPin(l.pin)), []);
  // That of the site that waits the longest.
  const checked = saved.sources.flatMap((s) => s.checked ?? []).sort()[0];
  const last = saved.last_checked;
  const next = last && inWaterloo(new Date(Date.parse(last) + 4 * 3600_000));
  const sites: Site[] = ["LEARN", "Outline", "Odyssey", "Crowdmark"];
  return (
    <>
      <Figure label="Last checked" big={checked ? since(checked, now.day) : "Never"}>
        {!phone && next && next.day === now.day && next.time > now.time && (
          <strong className="font-semibold">Next at {clock(next.time)}</strong>
        )}
      </Figure>
      <section aria-label="Accounts">
        <h2 className="head mb-3">Accounts</h2>
        {sites.map((site) => {
          const s = saved.sources.find((x) => x.site === site);
          const out = s?.problem === "SignedOut" || !s;
          const state = s?.problem ? (
            <span className="text-alert">{problems[s.problem]}</span>
          ) : (
            <span className="font-semibold">Connected</span>
          );
          return (
            <div key={site} className="flex min-h-[46px] items-center border-t border-rule">
              <span className="flex-1 font-semibold">
                {siteNames[site]}
                {s && out && !s.left_out && <span className="block text-[14px] font-normal text-alert">Expired</span>}
              </span>
              {phone ? !out && state : out ? <SignIn site={site} solid className="my-1.5" /> : state}
            </div>
          );
        })}
      </section>
      <section aria-label="Courses" className="mt-7">
        <h2 className="head mb-3">Courses</h2>
        <div className="flex min-h-[46px] items-center gap-4 border-t border-rule">
          <div className="min-w-0 flex-1 py-1.5">
            <span className="block font-semibold">{saved.semester?.name}</span>
            <span className="block text-[14px] text-mid">{saved.courses.join(", ") || "No courses"}</span>
          </div>
          {!phone && (
            <button type="button" className="link reach" onClick={() => setup(false)}>
              Change
            </button>
          )}
        </div>
      </section>
      <Devices />
      <section aria-label={phone ? "This phone" : "This Mac"} className="mt-7">
        <h2 className="head mb-3">{phone ? "This phone" : "This Mac"}</h2>
        {!phone && (
          <label className="flex min-h-[46px] items-center border-t border-rule font-semibold">
            <span className="flex-1">Open at login</span>
            <Switch
              checked={login}
              onCheckedChange={async (on) => {
                if (await attempt(() => api.openAtLogin(on).then(() => {}))) setLogin(on);
              }}
            />
          </label>
        )}
        {pin && (
          <div className="flex min-h-[46px] items-center border-t border-rule">
            <span className="flex-1 font-semibold">Money PIN</span>
            <button type="button" className="link reach" aria-label="Change PIN" onClick={() => setChanging(true)}>
              Change
            </button>
            <ChangePin open={changing} close={() => setChanging(false)} />
          </div>
        )}
        <div className="flex min-h-[46px] items-center gap-3 border-t border-rule">
          <span className="flex-1 font-semibold">{sure ? "Delete everything?" : "Saved data"}</span>
          {sure ? (
            <>
              <button type="button" className="link reach mr-2" onClick={() => setSure(false)}>
                Cancel
              </button>
              <Button
                variant="alert"
                size="small"
                className="my-1.5"
                onClick={async () => {
                  if (await attempt(() => api.forget().then(() => {}))) location.reload();
                }}
              >
                Delete
              </Button>
            </>
          ) : (
            <button type="button" className="link reach" onClick={() => setSure(true)}>
              Delete everything
            </button>
          )}
        </div>
      </section>
    </>
  );
};
