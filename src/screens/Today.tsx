import { useState, type ReactNode } from "react";
import { api, siteNames, why, type Entry, type Saved, type Site } from "../api.ts";
import { between, full, long, mondayOf, monthDay, weekday, near, over, plus, range, since } from "../dates.ts";
import { Add } from "../parts/Add.tsx";
import { DayList } from "../parts/DayList.tsx";
import { ChooseOutline } from "../parts/Outline.tsx";
import { QuickBar } from "../parts/QuickBar.tsx";
import { ChooseSection } from "../parts/Sections.tsx";
import { Figure, Heading, Screen, ToCalendar, ToSettings } from "../parts/Shell.tsx";
import { SignIn } from "../parts/SignIn.tsx";
import { Spend } from "../parts/Spend.tsx";
import { Name, Tick } from "../parts/Tick.tsx";
import { Button } from "../components/ui/button.tsx";
import { Count, Grow, Moving } from "../motion.tsx";
import { phone } from "../phone.ts";
import { troubles } from "../sync.ts";
import { useDays, useEntries, usePlanner, useRefused, useSync } from "../state.tsx";
import {
  asOne,
  blank,
  closes,
  doubt,
  examName,
  maybe,
  nextTerm,
  none,
  NOT_LISTED,
  oldNotes,
  oldSites,
  outlineNotes,
  place,
  questions,
  sameTime,
  unknown,
  unsure,
  updateText,
  worth,
} from "../words.ts";
import { Scan } from "./settings/Devices.tsx";

const at = (e: Entry) => `${e.when!.day} ${e.when!.time ?? "99"}`;
const inOrder = (a: Entry, b: Entry) => at(a).localeCompare(at(b));

export const Today = () => {
  const { saved, setSaved, now, go, signingIn, setup, check, checking, say, attempt } = usePlanner();
  const { timed: dated, undated } = useEntries();
  const [all, setAll] = useState(false);
  const [showDone, setShowDone] = useState(false);
  // What was ticked just now stays where it is, to be seen and taken back.
  const [ticked, setTicked] = useState<string[]>([]);
  const keep = (id: string) => () => setTicked((t) => [...t, id]);

  const open = dated.filter((e) => (e.test ? !over(e.when!, now) : !e.done || ticked.includes(e.id)));
  const tomorrow = plus(now.day, 1),
    week = plus(now.day, 7),
    weekAgo = plus(now.day, -7);
  const doneToday = dated.filter((e) => e.when!.day === now.day && e.done && !ticked.includes(e.id));
  const soon = [...doneToday, ...open.filter((e) => e.when!.day >= weekAgo && e.when!.day <= tomorrow)].sort(inOrder);
  const late = open.filter((e) => e.when!.day < weekAgo);
  // Of what is done, all that doesn't stand somewhere here already.
  const done = [...dated].reverse().filter((e) => e.done && !doneToday.includes(e) && !ticked.includes(e.id));
  const asked = questions(undated, saved.sources);
  // Another day that it may be on stands here also for today and tomorrow.
  const other = saved.entries.flatMap((e) => maybe(e, now));
  const next = [...open.filter((e) => e.when!.day > tomorrow), ...other].filter((e) => e.when!.day <= week).sort(inOrder);
  const later = [...open, ...other.filter((e) => e.test)].filter((e) => e.when!.day > week).sort(inOrder);
  // Three weeks and the rest of the last one, and every exam.
  const soonest = plus(mondayOf(plus(now.day, 21)), 6);
  const few = later.filter((e) => e.test || e.when!.day <= soonest);
  const mustDo = soon.filter((e) => !e.test && e.when!.day <= now.day);
  const left = mustDo.filter((e) => !e.done).length;
  const sync = useSync(),
    refused = useRefused();
  // A phone gets its dates by sync, so there is one reason for both.
  const out = saved.sources.filter((s) => s.problem === "SignedOut" && !s.left_out),
    old = phone && sync?.stopped ? [] : oldSites(saved, now);
  const unused: Site[] = saved.sources.filter((s) => s.left_out).map((s) => s.site);
  if (saved.crowdmark === null && saved.sources.some((s) => s.checked)) unused.push("Crowdmark");
  // A phone has nothing of its own to choose from.
  const alone = phone && !saved.courses.length && sync?.on === false;
  const term = alone ? null : nextTerm(saved, now);
  const [choosing, choose] = useState<{ outline?: string; section?: string }>({});
  const unchosen = saved.sections.filter((s) => !s.chosen);
  const several = saved.outlines.filter((o) => o.state === "several");
  const notes = [...outlineNotes(saved), ...oldNotes(saved)];

  const exams = dated.filter((e) => e.test && !e.closing && e.when!.day === now.day && !over(e.when!, now)).length;
  const today = useDays(now.day, now.day)?.[0].items ?? [];
  const ahead = today.filter(
    (i) =>
      !i.done &&
      (i.kind === "maybe" || (i.start ? (i.end ?? i.start) > now.time : i.kind === "event" || i.kind === "date" || i.kind === "money")),
  );
  // Being free until the next thing needs no line.
  const first = ahead.findIndex((i) => i.kind !== "free");
  const rest = first < 0 ? [] : ahead.filter((i, n) => n >= first || i.kind !== "free");
  const missing = unknown(saved, now.day);
  const news = updates(saved);
  // What it is and how much stands behind the lock.
  const owed = [...new Set(today.filter((i) => i.kind === "late").map((i) => i.title.replace(/ late$/, "")))];
  // On the phone what is due stands right below, and the time between in the Calendar.
  const seen = phone ? rest.filter((i) => i.kind !== "free" && i.kind !== "due") : rest;
  const further = phone && nextExam(dated, saved, now).find((e) => !e.closing && e.when!.day > now.day);
  const notUsed = unused.map((site) => {
    const leave = (out: boolean) => api.leaveOut(site, out);
    return (
      <Notice key={site} name={siteNames[site]}>
        {phone ? (
          onLaptop
        ) : (
          <>
            <button
              type="button"
              className="link reach mr-4"
              onClick={() => void attempt(() => leave(true), { text: `${siteNames[site]} not used`, undo: () => leave(false) })}
            >
              Not used
            </button>
            <SignIn site={site} />
          </>
        )}
      </Notice>
    );
  });

  return (
    <Screen
      title={phone ? `${weekday(now.day).slice(0, innerWidth < 400 ? 3 : 9)}, ${monthDay(now.day)}` : long(now.day)}
      actions={
        phone ? (
          <>
            <ToSettings />
            <Add />
          </>
        ) : (
          <Add />
        )
      }
      panel={<Panel />}
      below={null}
      bar={<QuickBar />}
    >
      <section className="grid shrink-0 grid-cols-[minmax(140px,36%)_minmax(0,1fr)] items-center gap-12 max-[1300px]:grid-cols-[140px_minmax(0,1fr)] max-[1300px]:gap-6 rounded-box border border-line px-5 py-4 phone:block phone:border-0 phone:p-0">
        <div>
          <div className="flex items-baseline gap-2.5">
            <span className="big text-[76px] phone:text-[60px]">
              <Count id="left today">{exams > 1 ? `${exams}` : exams ? "Exam" : !mustDo.length && none(saved, "") ? "–" : `${left}`}</Count>
            </span>
            <span className="text-[17px] font-semibold">
              {[
                exams ? `${exams > 1 ? "exams " : ""}today` : "left today",
                exams > 0 && left > 0 && `${left} left`,
                late.some((e) => !e.done) && `${late.filter((e) => !e.done).length} late`,
              ]
                .filter(Boolean)
                .join(", ")}
            </span>
          </div>
          <div
            role="img"
            aria-label={`${mustDo.length - left} of ${mustDo.length} done`}
            className="mt-3.5 h-2 overflow-hidden rounded bg-rule"
          >
            <Grow id="done today" part={mustDo.length ? ((mustDo.length - left) / mustDo.length) * 100 : 0} className="h-2 bg-ink" />
          </div>
        </div>
        {further && (
          <section aria-label="Next exam" className="mt-3 flex min-h-[50px] items-center justify-between gap-4 border-b border-line pb-1">
            <div className="min-w-0">
              <Name entry={further} className="block" text={examName(further)} />
              <span className="block truncate text-[14px] text-mid">
                {[full(further.when!, now.day), place(further)].filter(Boolean).join(", ")}
              </span>
              {(doubt(further, now) || unsure(further) || further.unlisted) && (
                <span className="block text-[14px] text-mid">
                  <Marks entry={further} />
                </span>
              )}
              <SameTime entry={further} named />
            </div>
            <span className="shrink-0 font-semibold">{examIn(further, now.day)}</span>
          </section>
        )}
        {(seen.length > 0 || missing || !rest.length) && (
          <div className="min-w-0 phone:mt-5">
            <h2 className="head mb-1.5">Rest of day</h2>
            {seen.length > 0 && <DayList items={seen} day={now.day} wide />}
            {(missing || !seen.length) && (
              <p className={`flex min-h-[34px] items-center text-mid ${seen.length ? "mt-1" : ""}`}>{missing ?? "Free"}</p>
            )}
          </div>
        )}
      </section>

      {(soon.length > 0 ||
        owed.length > 0 ||
        out.length > 0 ||
        old.length > 0 ||
        (!phone && unused.length > 0) ||
        unchosen.length > 0 ||
        several.length > 0 ||
        term ||
        alone ||
        refused ||
        sync?.stopped ||
        done.length > 0) && (
        <Moving as="section" rows aria-label="To do" className="mt-[26px] phone:mt-5">
          <h2 className="head mb-2">To do</h2>
          {soon.map((e) => {
            const red = !e.done && e.when!.day <= now.day;
            return (
              <div key={e.id} className="mb-1 flex min-h-[52px] items-center rounded bg-row pr-3 pl-0.5">
                <Tick entry={e} onTick={keep(e.id)} />
                <div className="ml-[5px] min-w-0 flex-1">
                  <Name entry={e} className="block" />
                  <span className="block truncate phone:whitespace-normal text-[14px] text-mid">
                    <Marks entry={e} more={[e.course, worth(e), place(e)]} />
                  </span>
                  <SameTime entry={e} />
                </div>
                <span className={`ml-4 whitespace-nowrap ${red ? "font-semibold text-alert" : "text-mid"}`}>
                  <Due text={near(e.when!, now.day)} />
                </span>
              </div>
            );
          })}
          {owed.map((name) => (
            <Notice key={name} name={name} text="Late" bad>
              <Button size="small" onClick={() => go("money")}>
                Money
              </Button>
            </Notice>
          ))}
          {alone && (
            <Notice name="Laptop" text="Not connected">
              <Scan done={() => void api.saved().then(setSaved)} failed={(e) => say({ text: why(e), bad: true })}>
                {(scan, busy) => (
                  <Button size="small" disabled={busy} onClick={scan}>
                    Scan
                  </Button>
                )}
              </Scan>
            </Notice>
          )}
          {term && (
            <Notice name={term} text="Courses">
              {phone ? (
                onLaptop
              ) : (
                <Button size="small" onClick={() => setup(true)}>
                  Choose
                </Button>
              )}
            </Notice>
          )}
          {[...new Set(unchosen.map((s) => s.course))].map((course) => (
            <Notice
              key={course}
              name={`${course} section`}
              text={unchosen
                .filter((s) => s.course === course)
                .map((s) => s.kind)
                .join(", ")}
            >
              <Button size="small" onClick={() => choose({ section: course })}>
                Choose
              </Button>
            </Notice>
          ))}
          {several.map((o) => (
            <Notice key={o.course} name={`${o.course} outline`} text={`${o.choices.length} outlines`}>
              <Button size="small" onClick={() => choose({ outline: o.course })}>
                Choose
              </Button>
            </Notice>
          ))}
          {out.map((s) => (
            <Notice
              key={s.site}
              name={`${siteNames[s.site]} sign-in`}
              text={s.checked ? `Last checked ${since(s.checked, now.day)}` : "Not checked"}
            >
              {phone ? onLaptop : <SignIn site={s.site} />}
            </Notice>
          ))}
          {old.map((s) => (
            <Notice key={s.name} name={s.name} text={s.text} bad={!!s.problem}>
              {!phone ? (
                <Button size="small" disabled={!!checking || !!signingIn} onClick={() => void check()}>
                  Refresh
                </Button>
              ) : (
                !s.problem && onLaptop
              )}
            </Notice>
          ))}
          {sync?.stopped && (
            <Notice name={`Not synced since ${since(sync.stopped, now.day)}`} text={sync.trouble ? troubles[sync.trouble] : undefined} bad>
              <Button size="small" onClick={() => go("settings")}>
                Settings
              </Button>
            </Notice>
          )}
          {!phone && notUsed}
          {refused && <Notice name="Notifications off" text="No alerts on this phone" />}
          {done.length > 0 && (
            <button type="button" className="link reach mt-2 text-[14px]" aria-expanded={showDone} onClick={() => setShowDone(!showDone)}>
              Done: {done.length}
            </button>
          )}
          {showDone && done.length > 0 && (
            <div className="mt-2.5">
              <Rows entries={done} />
            </div>
          )}
        </Moving>
      )}
      <ChooseSection course={choosing.section ?? null} close={() => choose({})} />
      <ChooseOutline course={choosing.outline ?? null} close={() => choose({})} />

      <section aria-label="Next 7 days" className="mt-6">
        <Heading className="mb-1.5" side={<ToCalendar day={next[0]?.when!.day} />}>
          Next 7 days
        </Heading>
        <Rows entries={next} keep={keep} />
      </section>
      {phone && (asked.length > 0 || news.length > 0 || notes.length > 0) && (
        <ul className="mt-5 border-b border-line">
          {news.length > 0 && (
            <Line name={`Updates: ${news.length}`} text={`${updateText(news[0], now.day)}, ${news[0].course}`} at="Updates">
              School
            </Line>
          )}
          {asked.length > 0 && <NoDate asked={asked} />}
          <Notes texts={notes} />
        </ul>
      )}
      {phone && notUsed.length > 0 && (
        <section aria-label="Sites" className="mt-5">
          {notUsed}
        </section>
      )}
      {late.length > 0 && (
        <section aria-label="Late" className="mt-[22px]">
          <h2 className="head mb-1.5">Late</h2>
          <Rows entries={late} keep={keep} />
        </section>
      )}
      {later.length > 0 && (
        <section aria-label="Later" className="mt-[22px]">
          <h2 className="head">Later</h2>
          {byWeek(later, week).map(([name, those]) => {
            const rows = those.filter((e) => all || few.includes(e));
            const what = asOne(those.filter((e) => !e.done));
            return (
              rows.length > 0 && (
                <div key={name}>
                  <h3 className="mt-2.5 mb-1.5 text-[14px] text-mid">
                    <strong className="font-semibold text-ink">{name}</strong>
                    {what && `, ${what}`}
                  </h3>
                  <Rows entries={rows} keep={keep} />
                </div>
              )
            );
          })}
          {few.length < later.length && (
            <div className="border-t border-line pt-3">
              <button type="button" className="link reach text-[14px]" onClick={() => setAll(!all)}>
                {all ? "Show fewer" : `Show all ${later.length}`}
              </button>
            </div>
          )}
        </section>
      )}
    </Screen>
  );
};

/** With the days of each week. The first may have begun before them. */
const byWeek = (entries: Entry[], after: string) => {
  const weeks = new Map<string, Entry[]>();
  for (const e of entries) {
    const monday = mondayOf(e.when!.day);
    const name = range(monday > after ? monday : plus(after, 1), plus(monday, 6));
    weeks.set(name, [...(weeks.get(name) ?? []), e]);
  }
  return [...weeks];
};

/** Something else to see to, among what there is to do. */
const Notice = ({ name, text, bad, children }: { name: string; text?: string; bad?: boolean; children?: ReactNode }) => (
  <div className="mb-1 flex min-h-[52px] items-center rounded bg-row py-1 pr-2 pl-[47px] phone:pl-[51px]">
    <div className="min-w-0 flex-1">
      <span className="block font-semibold">{name}</span>
      {text && <span className={`block text-[14px] ${bad ? "text-alert" : "text-mid"}`}>{text}</span>}
    </div>
    {children}
  </div>
);
const onLaptop = <span className="px-1 text-mid">On laptop</span>;

/** You can't write two exams at once. */
const SameTime = ({ entry, named }: { entry: Entry; named?: boolean }) => {
  const { now } = usePlanner();
  const others = sameTime(entry, useEntries().dated, now);
  if (!others.length) return null;
  return (
    <span className="block text-[14px] text-alert">
      {["Same time", named && others.map(examName).join(", ")].filter(Boolean).join(": ")}
    </span>
  );
};

/** The exams that aren't over, also on another day that they may be on. */
const nextExam = (dated: Entry[], saved: Saved, now: { day: string; time: string }) =>
  [...dated.filter((e) => !over(e.when!, now)), ...saved.entries.flatMap((e) => maybe(e, now))].filter((e) => e.test).sort(inOrder);
const examIn = (e: Entry, today: string) => {
  const days = between(today, e.when!.day);
  return days === 0 ? "Today" : days === 1 ? "1 day" : `${days} days`;
};

/** On a phone the time stands below the day, so that names keep their room. */
const Due = ({ text }: { text: string }) =>
  phone
    ? text.split(", ").map((part, n) => (
        <span key={n} className={`block text-right ${n ? "text-[14px]" : ""}`}>
          {part}
        </span>
      ))
    : text;

/** That its date may be wrong, that its site has dropped it or until when it is taken, before the rest of the line. */
const Marks = ({ entry: e, more = [] }: { entry: Entry; more?: (string | null)[] }) => {
  const { now } = usePlanner();
  const text = doubt(e, now);
  const rest = [e.unlisted && NOT_LISTED, closes(e, now), ...more, unsure(e) && "Not confirmed"].filter(Boolean).join(", ");
  return (
    <>
      {text && <span className="font-semibold text-alert">{text}</span>}
      {text && rest && ", "}
      {rest}
    </>
  );
};

const Rows = ({ entries, keep }: { entries: Entry[]; keep?: (id: string) => () => void }) => {
  const { saved, now } = usePlanner();
  const overdue = (e: Entry) => !e.done && e.when!.day < now.day;
  if (!entries.length) return <p className="flex h-[41px] items-center border-t border-line text-mid">{none(saved, "Nothing due")}</p>;
  if (phone)
    return (
      <Moving as="ul" rows>
        {entries.map((e) => (
          <li key={`${e.id} ${at(e)}`} className="flex min-h-[52px] items-center border-t border-line">
            <div className="-ml-[13px] shrink-0">
              <Tick entry={e} onTick={keep?.(e.id)} />
            </div>
            <div className="ml-0.5 min-w-0 flex-1">
              <Name entry={e} className="block" />
              <span className="block truncate phone:whitespace-normal text-[14px] text-mid">
                <Marks entry={e} more={[e.course, worth(e)]} />
              </span>
              <SameTime entry={e} />
            </div>
            <span className={`ml-4 whitespace-nowrap ${overdue(e) ? "text-alert" : "text-mid"}`}>
              <Due text={full(e.when!, now.day)} />
            </span>
          </li>
        ))}
      </Moving>
    );
  const marked = (e: Entry) => !!doubt(e, now) || e.unlisted || !!closes(e, now) || unsure(e);
  return (
    <Moving as="ul" rows>
      {entries.map((e) => (
        <li key={`${e.id} ${at(e)}`} className="flex min-h-[41px] items-center border-t border-line">
          <div className="-ml-[11px] shrink-0">
            <Tick entry={e} onTick={keep?.(e.id)} />
          </div>
          <div className="ml-[3px] flex w-[156px] min-w-[90px] shrink flex-col items-start py-1 pr-3">
            <Name entry={e} />
            {marked(e) && (
              <span className="text-[14px] text-mid">
                <Marks entry={e} />
              </span>
            )}
            <SameTime entry={e} />
          </div>
          <span className="w-[106px] shrink-0 truncate pr-2">{e.course}</span>
          <span className="w-[60px] shrink-0">{worth(e)}</span>
          <span className={`w-[158px] shrink-0 whitespace-nowrap ${overdue(e) ? "text-alert" : ""}`}>{full(e.when!, now.day)}</span>
          <span className="min-w-0 flex-1 truncate text-mid max-[1300px]:hidden">{place(e)}</span>
        </li>
      ))}
    </Moving>
  );
};

type LineProps = { name: string; text: string; at: string; label?: string; children: string };
/** What School has more of, and where. */
const Line = ({ name, text, at, label, children }: LineProps) => {
  const { go } = usePlanner();
  return (
    <li className="flex min-h-14 items-center gap-4 border-t border-rule phone:border-line">
      <div className="min-w-0 flex-1">
        <span className="block font-semibold">{name}</span>
        <span className="block truncate text-[14px] text-mid">{text}</span>
      </div>
      <button type="button" className="link reach" aria-label={label} onClick={() => go("school", at)}>
        {children}
      </button>
    </li>
  );
};
const NoDate = ({ asked }: { asked: Entry[] }) => {
  const names = asked.map((e) => e.title || e.course).slice(0, 3);
  return (
    <Line name={`No date: ${asked.length}`} text={names.join(", ")} at="Needs a date" label="Add dates">
      Add
    </Line>
  );
};
/** Questions have a line of their own. */
const updates = (saved: Saved) => saved.updates.filter((u) => u.kind !== "needs");

/** What is wrong with the outlines and the pages. */
const Notes = ({ texts }: { texts: string[] }) =>
  texts.map((text) => (
    <li key={text} className="flex min-h-11 items-center border-t border-rule py-2 font-semibold phone:border-line">
      {text}
    </li>
  ));

const Panel = () => {
  const { saved, now, edit } = usePlanner();
  const { dated, undated } = useEntries();
  const notes = [...outlineNotes(saved), ...oldNotes(saved)];
  const [exam] = nextExam(dated, saved, now);
  const sure = exam && (unsure(exam) ? "Not confirmed" : doubt(exam, now));
  const asked = questions(undated, saved.sources);
  // As many as leave room for the buttons below them.
  const room = Math.max(2, Math.min(5, Math.floor((innerHeight - 532) / 56)));
  const news = updates(saved).slice(0, Math.max(1, room - notes.length - (asked.length ? 1 : 0)));
  return (
    <>
      {exam && (
        <Figure label="Next exam" big={<Count id="next exam">{examIn(exam, now.day)}</Count>}>
          <strong className="block truncate font-semibold">{examName(exam)}</strong>
          <span className="block text-mid">{[full(exam.when!, now.day), place(exam)].filter(Boolean).join(", ")}</span>
          <SameTime entry={exam} named />
          {sure && (
            <button
              type="button"
              className={`link reach ${unsure(exam) ? "" : "font-semibold text-alert"}`}
              onClick={() => edit(exam.id, unsure(exam) ? exam.when! : undefined)}
            >
              {sure}
            </button>
          )}
          {exam.unlisted && <span className="block text-mid">{NOT_LISTED}</span>}
        </Figure>
      )}
      <h2 className="head">Updates</h2>
      <ul className="mt-3">
        {news.map((u) => (
          <li key={u.id} className="flex min-h-14 flex-col justify-center border-t border-rule">
            <span className="truncate font-semibold">{updateText(u, now.day)}</span>
            <span className="text-[14px] text-mid">
              {u.course}, {since(u.at, now.day)}
            </span>
          </li>
        ))}
        {asked.length > 0 && <NoDate asked={asked} />}
        <Notes texts={notes} />
        {!news.length && !asked.length && !notes.length && (
          <li className="border-t border-rule pt-3 text-mid">{blank(saved) ? "Not checked" : "None"}</li>
        )}
      </ul>
      <Spend />
    </>
  );
};
