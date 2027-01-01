import { useEffect, useState, type ReactNode } from "react";
import { problems, siteNames, type Entry, type Part, type Source, type Update } from "../api.ts";
import { api } from "../api.ts";
import { Button } from "../components/ui/button.tsx";
import { Slider } from "../components/ui/slider.tsx";
import { full, monthDay, near, over, short, since } from "../dates.ts";
import { Add } from "../parts/Add.tsx";
import { ChooseOutline } from "../parts/Outline.tsx";
import { Count, Grow, Moving } from "../motion.tsx";
import { phone } from "../phone.ts";
import { Figure, Heading, Screen, ToCalendar, ToSettings } from "../parts/Shell.tsx";
import { SignIn } from "../parts/SignIn.tsx";
import { Name } from "../parts/Tick.tsx";
import { useEntries, usePlanner } from "../state.tsx";
import {
  changes,
  choices,
  closes,
  exact,
  lower,
  noMore,
  none,
  NOT_LISTED,
  offered,
  oldNotes,
  outlineNotes,
  percent,
  questions,
  sameTime,
  siteName,
  told,
  twoDates,
  updateText,
  whole,
  worth,
} from "../words.ts";

const partNames: Partial<Record<Part, string>> = {
  Submissions: "Submissions",
  Grades: "Grades",
  Announcements: "Announcements",
  Files: "PDFs",
};
const FEW = 6;

export const School = () => {
  const { saved, now, checking, check, signingIn, at } = usePlanner();
  const next = useEntries().timed.find((e) => !e.done && !over(e.when!, now) && e.when!.day >= now.day);
  useEffect(() => document.querySelector(`main [aria-label="${at}"]`)?.scrollIntoView(), []);
  const [picked, pick] = useState<string | null>(null);
  const course = saved.courses.find((c) => c === picked) ?? saved.courses.find((c) => saved.standings[c]) ?? saved.courses[0];
  const reading = checking?.all.find((c) => !checking.read.includes(c));
  if (phone && picked && course === picked)
    return (
      <Screen title={course} panel={<Course course={course} />} close={() => pick(null)}>
        {null}
      </Screen>
    );
  const small = phone && (
    <>
      <ToSettings />
      <Add />
    </>
  );
  if (!course)
    return (
      <Screen title="School" actions={small} panel={null}>
        <p className="border-t border-line pt-2.5 text-mid">No courses</p>
        <Deleted />
      </Screen>
    );
  return (
    <Screen
      title="School"
      actions={
        small || (
          <Button onClick={() => void check()} disabled={!!checking || !!signingIn}>
            {checking ? (reading ? `${reading}, ${checking.read.length + 1} of ${checking.all.length}` : "Checking") : "Refresh"}
          </Button>
        )
      }
      panel={<Course course={course} />}
      below={null}
    >
      <section aria-label="Grades" className="shrink-0 rounded-box border border-line px-1.5 pt-3.5 pb-3">
        <div className="mx-2.5 mb-2 flex min-h-6 items-center justify-between">
          <h2 className="head">Grades</h2>
          {phone ? <ToCalendar day={next?.when!.day} /> : <span className="w-[130px] text-[14px] text-mid">Due next</span>}
        </div>
        {saved.courses.map((c) => (
          <GradeRow key={c} course={c} on={c === course} press={() => pick(c)} />
        ))}
        <div aria-hidden className="flex px-2.5 pt-1 text-[12px] phone:hidden text-mid">
          <span className="w-[100px]" />
          <span className="flex flex-1 justify-between">
            <span>0%</span>
            <span>50%</span>
            <span>100%</span>
          </span>
          <span className="w-[218px]" />
        </div>
      </section>
      <Questions />
      <section aria-label="Updates" className="mt-6">
        <h2 className="head mb-2">Updates</h2>
        <Updates today={now.day} />
      </section>
      <section aria-label="Sources" className="mt-6">
        <h2 className="head mb-2">Sources</h2>
        {saved.sources.map((s) => (
          <SourceRow key={s.site} source={s} />
        ))}
        {!saved.sources.length && <p className="border-t border-line pt-2.5 text-mid">Not checked</p>}
      </section>
      {saved.unreadable.length > 0 && (
        <section aria-label="Unreadable PDFs" className="mt-6">
          <h2 className="head mb-2">Unreadable PDFs</h2>
          {saved.unreadable.map(([c, title]) => (
            <div key={`${c} ${title}`} className="flex min-h-10 items-center border-t border-line">
              <span className="w-40 shrink-0 font-semibold phone:w-[100px]">{c}</span>
              <span className="truncate text-mid">{title}</span>
            </div>
          ))}
        </section>
      )}
      <Deleted />
    </Screen>
  );
};

/** What you deleted this term, and events that would still come. */
const Deleted = () => {
  const { saved, now, change, attempt } = usePlanner();
  const [open, setOpen] = useState(false);
  const gone = saved.entries.filter((e) => e.gone),
    events = saved.gone_events.filter((g) => !g.last || g.last >= now.day);
  const row = (key: string, name: string, about: string, back: () => Promise<boolean>) => (
    <li key={key} className="flex min-h-[50px] items-center gap-3 border-t border-line">
      <div className="min-w-0 flex-1 leading-[1.3]">
        <span className="block truncate font-semibold">{name}</span>
        <span className="block truncate text-[14px] text-mid">{about}</span>
      </div>
      <button type="button" className="link reach" aria-label={`Put back ${name}`} onClick={() => void back()}>
        Put back
      </button>
    </li>
  );
  if (!gone.length && !events.length) return null;
  return (
    <Moving as="section" rows aria-label="Deleted" className="mt-6">
      <button type="button" className="link reach text-[14px]" aria-expanded={open} onClick={() => setOpen(!open)}>
        Deleted: {gone.length + events.length}
      </button>
      {open && (
        <Moving as="ul" rows className="mt-2.5">
          {gone.map((e) => {
            const name = e.title || e.need?.says || "Question";
            const about = [e.course, e.when && full(e.when, now.day)].filter(Boolean).join(", ");
            return row(e.id, name, about, () => change(e, "put_back", `${e.title || "Question"} put back`));
          })}
          {events.map(({ event: e }) =>
            row(`event ${e.id}`, e.text, "Event", () =>
              attempt(() => api.undoEvent({ events: [[e.id, e]], items: [] }), {
                text: `${e.text} put back`,
                undo: () => api.event(e.id, e.day, "").then((w) => w.saved),
              }),
            ),
          )}
        </Moving>
      )}
    </Moving>
  );
};

const GradeRow = ({ course, on, press }: { course: string; on: boolean; press: () => void }) => {
  const { saved, now } = usePlanner();
  const { timed } = useEntries();
  const aim = saved.standings[course];
  const next = timed.find((e) => e.course === course && !e.done && !over(e.when!, now));
  const day = next && (next.when!.day === now.day ? "today" : short(next.when!.day, now.day));
  if (phone)
    return (
      <button type="button" data-flat="" onClick={press} className="block w-full border-t border-line px-2.5 pt-2.5 pb-3 text-left">
        <span className="flex justify-between font-semibold">
          <span>{course}</span>
          <span>{aim ? percent(aim.now.average) : "–"}</span>
        </span>
        <span aria-hidden className="mt-1.5 block h-2 bg-rule">
          {aim && <Grow id={`average ${course}`} part={Math.min(100, aim.now.average)} className="h-2 bg-ink" />}
        </span>
        <span className="mt-1 block truncate text-[14px] text-mid">{next ? `${next.title}, ${day}` : none(saved, "Nothing due")}</span>
      </button>
    );
  return (
    <button
      type="button"
      data-flat=""
      onClick={press}
      aria-pressed={on}
      className={`group flex h-11 w-full items-center rounded px-2.5 text-left focus-visible:-outline-offset-2 ${on ? "bg-panel" : "wipe [--wipe:var(--color-row)]"}`}
    >
      <span className="w-[100px] shrink-0 truncate pr-2 font-semibold">{course}</span>
      <span aria-hidden className="relative h-4 flex-1 border-x border-rule">
        <span className="absolute inset-y-0 left-1/2 w-px bg-rule" />
        {aim && (
          <Grow
            id={`average ${course}`}
            part={Math.min(100, aim.now.average)}
            className={`relative h-4 rounded-r-[3px] transition-colors ${on ? "bg-ink" : "bg-bar group-hover:bg-mid"}`}
          />
        )}
      </span>
      <span className="w-16 shrink-0 text-right font-semibold">{aim ? percent(aim.now.average) : "–"}</span>
      <span className="ml-6 w-[130px] shrink-0 truncate text-mid">{next ? `${next.title}, ${day}` : ""}</span>
    </button>
  );
};

/** Its site, if its words don't start with that. */
const from = (e: Entry) => {
  const site = siteName(e.from ?? "Outline");
  return !e.need!.says?.startsWith(`${site}: `) && site;
};

/** What has no date, and what has two. */
const Questions = () => {
  const { saved, now, change, changeEach, edit } = usePlanner();
  const { dated, undated } = useEntries();
  const missing = questions(undated, saved.sources),
    two = dated.filter((e) => twoDates(e, now)),
    changed = dated.filter((e) => changes(e, now));
  const days = (e: Entry) => offered(e, saved.span?.last).slice(0, 5);
  return (
    <>
      {missing.length > 0 && (
        <Moving as="section" rows aria-label="Needs a date" className="mt-6">
          <h2 className="head mb-2">Needs a date</h2>
          {missing.map((e) => (
            <div
              key={e.id}
              className="flex items-center gap-5 border-t border-line py-2.5 phone:flex-col phone:items-start phone:gap-4 phone:pb-4"
            >
              <div className="min-w-0 flex-1 leading-[1.4]">
                <span className="font-semibold">{e.title || e.course}</span>{" "}
                <span className="text-mid">{[e.title && e.course, from(e), e.unlisted && NOT_LISTED].filter(Boolean).join(", ")}</span>
                {e.closes && (
                  <p className="words text-[14px] text-mid">
                    {over(e.closes, now) ? "Closed" : "Closes"} {full(e.closes, now.day)}
                  </p>
                )}
                {e.need!.says && <p className="words text-[14px] text-mid">{e.need!.says}</p>}
                <Announced entry={e} />
                <div className="mt-2 flex flex-wrap items-center gap-2 phone:min-h-11">
                  {days(e).map((d) => (
                    <button
                      key={full(d, now.day)}
                      type="button"
                      className="h-8 rounded border border-edge px-2.5 phone:h-11 text-[14px] font-semibold wipe hover:border-ink"
                      onClick={() => {
                        const when = { day: d.day, time: d.time, until: d.until };
                        // A sentence needs a name first.
                        if (!e.title) return edit(e.id, when);
                        void change(e, { date: { when, ...(e.need!.line && { title: e.title }) } }, `${e.title}: ${full(d, now.day)}`);
                      }}
                    >
                      {full(d, now.day)}
                    </button>
                  ))}
                  {e.need!.each && e.need!.days.length > 1 && (
                    <button
                      type="button"
                      className="h-8 rounded border border-edge px-2.5 phone:h-11 text-[14px] font-semibold wipe hover:border-ink"
                      onClick={() => {
                        const all = e.need!.days.map(({ day, time, until }) => ({ date: { when: { day, time, until } } }));
                        void changeEach(e, all, `${e.title}: ${all.length} dates`);
                      }}
                    >
                      All {e.need!.days.length}
                    </button>
                  )}
                  <button type="button" className="link reach mr-1 text-[14px]" onClick={() => edit(e.id)}>
                    {days(e).length ? "Other date" : "Add date"}
                  </button>
                </div>
              </div>
              <button
                type="button"
                className="link reach text-[14px]"
                onClick={() =>
                  void (e.need!.line
                    ? change(e, "delete", "Question removed")
                    : change(e, { later: true }, `${e.title}: ${lower(noMore(e))}`))
                }
              >
                {e.need!.line ? "Not a deadline" : noMore(e)}
              </button>
            </div>
          ))}
        </Moving>
      )}
      {two.length > 0 && (
        <Moving as="section" rows aria-label="Two dates" className="mt-6">
          <h2 className="head mb-2">Two dates</h2>
          {two.map((e) => (
            <Two key={e.id} entry={e} />
          ))}
        </Moving>
      )}
      {changed.length > 0 && (
        <Moving as="section" rows aria-label="Changes" className="mt-6">
          <h2 className="head mb-2">Changes</h2>
          {changed.map((e) => (
            <Changed key={e.id} entry={e} />
          ))}
        </Moving>
      )}
    </>
  );
};

/** The words of what was announced about it. */
const Announced = ({ entry: e, from = true }: { entry: Entry; from?: boolean }) => {
  const { now } = usePlanner();
  return told(e, now).map((t) => (
    <p key={t.says} className="words text-[14px] text-mid">
      {t.says}
      {from && <span className="block">{t.from}</span>}
    </p>
  ));
};

const Two = ({ entry: e }: { entry: Entry }) => {
  const { now, change } = usePlanner();
  return (
    <div className="flex items-center gap-4 border-t border-line py-2.5 phone:flex-wrap phone:gap-2">
      <div className="min-w-0 flex-1 leading-[1.4] phone:basis-full">
        <Name entry={e} className="block" />
        <span className="text-[14px] text-mid">{e.course}</span>
        <Announced entry={e} from={false} />
      </div>
      {choices(e, now).map((c) => (
        <button
          key={`${c.from} ${c.text}`}
          type="button"
          className="min-h-11 rounded border border-edge px-3 py-1 text-left leading-[1.3] wipe hover:border-ink phone:flex-1"
          onClick={() => void change(e, c.action, `${e.title}: ${c.text}`)}
        >
          <span className="block font-semibold">{c.text}</span>
          <span className="text-[14px] text-mid">{c.from}</span>
        </button>
      ))}
    </div>
  );
};

const Changed = ({ entry: e }: { entry: Entry }) => {
  const { now, change, edit } = usePlanner();
  const cancelled = told(e, now).some((t) => t.cancelled);
  return (
    <div className="flex items-center gap-4 border-t border-line py-2.5 phone:flex-wrap phone:gap-2 phone:pb-4">
      <div className="min-w-0 flex-1 leading-[1.4] phone:mb-1 phone:basis-full">
        <Name entry={e} className="block" />
        <span className="text-[14px] text-mid">{[e.course, full(e.when!, now.day)].join(", ")}</span>
        <Announced entry={e} />
      </div>
      <Button size="small" onClick={() => void change(e, "keep", `${e.title}: ${full(e.when!, now.day)}`)}>
        Keep
      </Button>
      {cancelled ? (
        <Button size="small" onClick={() => void change(e, "delete", `${e.title} deleted`)}>
          Delete
        </Button>
      ) : (
        <Button size="small" onClick={() => edit(e.id)}>
          Other date
        </Button>
      )}
    </div>
  );
};

const Updates = ({ today }: { today: string }) => {
  const { saved, edit } = usePlanner();
  const [all, setAll] = useState(false);
  const shown = saved.updates.filter((u) => u.kind !== "needs");
  if (!shown.length) return <p className="border-t border-line pt-2.5 text-mid">{none(saved)}</p>;
  const opens = (u: Update) => u.entry && saved.entries.some((e) => e.id === u.entry);
  return (
    <>
      {(all ? shown : shown.slice(0, FEW)).map((u) => (
        <div key={u.id} className="flex min-h-[50px] items-center gap-3 border-t border-line">
          <div className="min-w-0 flex-1 leading-[1.3]">
            <span className="block truncate font-semibold">{updateText(u, today)}</span>
            <span className="text-[14px] text-mid">
              {u.course}, {since(u.at, today)}
            </span>
          </div>
          {opens(u) && (
            <button type="button" className="link reach" aria-label={`View ${u.title}`} onClick={() => edit(u.entry)}>
              View
            </button>
          )}
        </div>
      ))}
      {shown.length > FEW && (
        <div className="border-t border-line pt-3">
          <button type="button" className="link reach text-[14px]" onClick={() => setAll(!all)}>
            {all ? "Show fewer" : `Show all ${shown.length}`}
          </button>
        </div>
      )}
    </>
  );
};

const SourceRow = ({ source: s }: { source: Source }) => {
  const { saved, now } = usePlanner();
  const at = s.checked && since(s.checked, now.day);
  const missing = s.missing.map((p) => partNames[p] ?? p);
  return (
    <div className="border-t border-line">
      <div className="flex min-h-10 items-center">
        <span className="w-40 shrink-0 font-semibold phone:w-[124px]">{siteNames[s.site]}</span>
        <span className={`min-w-0 flex-1 ${s.problem ? "text-alert" : "text-mid"}`}>
          {s.problem ? `${problems[s.problem]}${at ? `, last checked ${at}` : ""}` : (at ?? "Not checked")}
          {missing.length > 0 && <span className="text-mid">. Not available: {missing.join(", ")}</span>}
        </span>
        {s.problem === "SignedOut" && !phone && <SignIn site={s.site} solid className="my-1" />}
      </div>
      {s.site === "Outline" ? <Outlines /> : <Notes texts={oldNotes(saved, s.site)} />}
    </div>
  );
};

const noteRow = "flex min-h-8 items-center gap-4 phone:min-h-11";
/** What there is to know about a site's pages, under its name. */
const Notes = ({ texts, children }: { texts: string[]; children?: ReactNode }) => (
  <div className="pb-1.5 pl-40 empty:hidden phone:pl-[124px]">
    {texts.map((text) => (
      <p key={text} className={noteRow}>
        {text}
      </p>
    ))}
    {children}
  </div>
);

/** The courses whose outline isn't there, says nothing or isn't known. */
const Outlines = () => {
  const { saved } = usePlanner();
  const [choosing, choose] = useState<string | null>(null);
  return (
    <Notes texts={outlineNotes(saved, "Not found", "Not read yet")}>
      {saved.outlines
        .filter((o) => o.state === "several")
        .map((o) => (
          <div key={o.course} className={noteRow}>
            <span className="min-w-0 flex-1">
              {o.choices.length} outlines: {whole(o.course)}
            </span>
            <button type="button" className="link reach" aria-label={`Choose ${o.course} outline`} onClick={() => choose(o.course)}>
              Choose
            </button>
          </div>
        ))}
      <ChooseOutline course={choosing} close={() => choose(null)} />
    </Notes>
  );
};

const Course = ({ course }: { course: string }) => {
  const { saved, now, attempt, edit } = usePlanner();
  const { dated, timed, undated } = useEntries();
  const aim = saved.standings[course];
  const [target, setTarget] = useState(aim?.target ?? 80);
  useEffect(() => setTarget(aim?.target ?? 80), [course, aim?.target]);

  // One of many entries of the calendar, which aren't asked about singly.
  const isAhead = (e: Entry) => !!e.need?.old && !e.need.days.every((d) => over(d, now));
  const left = [
    ...timed.filter((e) => e.course === course && !e.done && !(e.test && over(e.when!, now))),
    ...undated.filter((e) => e.course === course && !e.closing && !e.need?.noted.length && (!e.need?.line || isAhead(e))),
  ];
  const marks = saved.grades.filter((g) => g.course === course);
  // As the Rust side works it out, to follow the handle while it moves.
  const share = aim ? 100 - aim.now.graded : 0;
  const needed = aim && share > 0 ? Math.max(0, (target * 100 - aim.now.average * aim.now.graded) / share) : null;
  const longest = Math.max(50, ...left.map((e) => e.weight ?? 0));
  return (
    <>
      <Figure label={phone ? "Average" : course} big={<Count id="average">{aim ? percent(aim.now.average) : "–"}</Count>}>
        <strong className="font-semibold">
          {aim ? `${percent(aim.now.graded)} of course graded` : marks.length ? "No average" : none(saved, "No grades")}
        </strong>
      </Figure>
      {aim && needed !== null && (
        <section aria-label="Target" className="mb-7">
          <div className="flex justify-between">
            <h2 className="head">Target</h2>
            <strong className="font-semibold">{percent(target)}</strong>
          </div>
          <Slider
            names={["Target"]}
            say={percent}
            filled
            min={50}
            max={100}
            step={1}
            value={[target]}
            onValueChange={([t]) => setTarget(t)}
            onValueCommit={([t]) => void attempt(() => api.target(course, t))}
          />
          <div className="flex justify-between">
            <span className="text-mid">Average needed</span>
            <strong className={`font-semibold ${needed > 100 ? "text-alert" : ""}`}>{percent(needed)}</strong>
          </div>
        </section>
      )}
      <section aria-label="Remaining">
        <Heading side={<ToCalendar day={left.find((e) => e.when && e.when.day >= now.day)?.when!.day} />}>Remaining</Heading>
        <Moving as="ul" rows className="mt-2">
          {left.map((e) => (
            <li key={e.id} className="min-h-12 border-t border-rule pt-2 pb-1.5">
              <div className="flex items-baseline">
                <div className="min-w-0 flex-1 [&>button]:font-normal">
                  <Name entry={e} className="block" />
                </div>
                {e.when && sameTime(e, dated, now).length > 0 && <span className="ml-3 shrink-0 text-alert">Same time</span>}
                {e.unlisted && <span className="ml-3 text-mid">{NOT_LISTED}</span>}
                {e.closing && <span className="ml-3 text-mid">{closes(e, now)}</span>}
                <span className={`ml-3 shrink-0 ${e.when && e.when.day <= now.day ? "text-alert" : "text-mid"}`}>
                  {e.when ? (e.when.day <= now.day ? near({ day: e.when.day }, now.day) : monthDay(e.when.day)) : "No date"}
                </span>
                <strong className="w-12 shrink-0 text-right font-semibold">{worth(e)}</strong>
              </div>
              {e.weight !== null && (
                <Grow id={`worth ${e.id}`} part={(e.weight / longest) * 96} className="mt-1.5 h-1.5 rounded-r-[3px] bg-ink" />
              )}
            </li>
          ))}
          {!left.length && <li className="border-t border-rule pt-2.5 text-mid">{none(saved)}</li>}
        </Moving>
      </section>
      {marks.length > 0 && (
        <section aria-label="Graded" className="mt-7">
          <h2 className="head mb-2">Graded</h2>
          <ul>
            {marks.map((g) => (
              <li key={g.id} className="flex min-h-[38px] items-center border-t border-rule phone:min-h-11">
                {g.entry ? (
                  <button type="button" className="reach min-w-0 flex-1 truncate text-left under" onClick={() => edit(g.entry!)}>
                    {g.title}
                  </button>
                ) : (
                  <span className="min-w-0 flex-1 truncate">{g.title}</span>
                )}
                <span className="ml-3 shrink-0 text-mid">
                  {g.percent !== null && g.weight ? `Worth ${exact(g.weight)}` : "Not counted"}
                </span>
                <strong className="ml-3 min-w-12 shrink-0 text-right font-semibold">
                  {g.percent === null ? g.shown : percent(g.percent)}
                </strong>
              </li>
            ))}
          </ul>
        </section>
      )}
    </>
  );
};
