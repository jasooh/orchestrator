import { useState } from "react";
import type { Entry } from "../api.ts";
import { siteNames } from "../api.ts";
import { between, full, long, monthDay, weekday, near, over, plus, short, since } from "../dates.ts";
import { Add } from "../parts/Add.tsx";
import { DayList } from "../parts/DayList.tsx";
import { ChooseOutline } from "../parts/Outline.tsx";
import { QuickBar } from "../parts/QuickBar.tsx";
import { Figure, Heading, Screen, ToCalendar, ToSettings } from "../parts/Shell.tsx";
import { Spend } from "../parts/Spend.tsx";
import { Name, Tick } from "../parts/Tick.tsx";
import { Button } from "../components/ui/button.tsx";
import { phone } from "../phone.ts";
import { useDays, useEntries, usePlanner } from "../state.tsx";
import { closes, doubt, examName, needsDate, NOT_LISTED, oldNotes, outlineNotes, place, told, updateText, worth } from "../words.ts";

const FEW = 5;

export const Today = () => {
  const { saved, now, signIn, signingIn, nextTerm, setup } = usePlanner();
  const { timed: dated } = useEntries();
  const [all, setAll] = useState(false);
  const [choosing, choose] = useState<string | null>(null);
  // What was ticked just now stays where it is, to be seen and taken back.
  const [ticked, setTicked] = useState<string[]>([]);
  const keep = (id: string) => () => setTicked((t) => [...t, id]);

  const open = dated.filter((e) => (e.test ? !over(e.when!, now) : !e.done || ticked.includes(e.id)));
  const tomorrow = plus(now.day, 1),
    week = plus(now.day, 7);
  const doneToday = dated.filter((e) => e.when!.day === now.day && e.done && !ticked.includes(e.id));
  const soon = [...doneToday, ...open.filter((e) => e.when!.day <= tomorrow)].sort((a, b) =>
    `${a.when!.day} ${a.when!.time ?? "99"}`.localeCompare(`${b.when!.day} ${b.when!.time ?? "99"}`),
  );
  // An announcement may have it sooner than the calendar.
  const sooner = open.flatMap((e) => {
    const days = told(e, now).flatMap((t) => t.days.map((when) => ({ ...e, when, room: t.room, seat: null })));
    return days.filter(({ when }) => when.day < e.when!.day && when.day <= week && !over(when, now)).slice(0, 1);
  });
  const next = [...open.filter((e) => e.when!.day > tomorrow && e.when!.day <= week), ...sooner].sort((a, b) =>
    a.when!.day.localeCompare(b.when!.day),
  );
  const later = open.filter((e) => e.when!.day > week);
  const mustDo = dated.filter((e) => !e.test && (e.when!.day === now.day || (e.when!.day < now.day && (!e.done || ticked.includes(e.id)))));
  const left = mustDo.filter((e) => !e.done).length;
  const out = saved.sources.filter((s) => s.problem === "SignedOut");
  const unsure = saved.outlines.filter((o) => o.state === "several");
  const notes = [...outlineNotes(saved), ...oldNotes(saved)];

  const exam = dated.find((e) => e.test && !e.closing && !over(e.when!, now));
  const today = useDays(now.day, now.day)?.[0].items ?? [];
  const ahead = today.filter(
    (i) => !i.done && (i.start ? (i.end ?? i.start) > now.time : i.kind === "event" || i.kind === "date" || i.kind === "money"),
  );
  // Being free until the next thing needs no line.
  const first = ahead.findIndex((i) => i.kind !== "free");
  const rest = first < 0 ? [] : ahead.filter((i, n) => n >= first || i.kind !== "free");

  return (
    <Screen
      title={phone ? `${weekday(now.day)}, ${monthDay(now.day)}` : long(now.day)}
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
      <section className="grid shrink-0 grid-cols-[minmax(140px,36%)_minmax(0,1fr)] items-center gap-12 max-[1300px]:gap-6 rounded-box border border-line px-5 py-4 phone:block phone:border-0 phone:p-0">
        <div>
          <div className="flex items-baseline gap-2.5">
            <span className="big text-[76px] phone:text-[60px]">{left}</span>
            <span className="text-[17px] font-semibold">left today</span>
          </div>
          <div
            role="img"
            aria-label={`${mustDo.length - left} of ${mustDo.length} done`}
            className="mt-3.5 h-2 overflow-hidden rounded bg-rule"
          >
            <div
              className="h-2 bg-ink transition-[width] duration-200"
              style={{ width: `${mustDo.length ? ((mustDo.length - left) / mustDo.length) * 100 : 0}%` }}
            />
          </div>
        </div>
        <div className="min-w-0 phone:mt-5">
          <h2 className="head mb-1.5">Rest of day</h2>
          {rest.length ? <DayList items={rest} urgent wide /> : <p className="flex h-[34px] items-center text-mid">Free</p>}
        </div>
      </section>

      {(soon.length > 0 || out.length > 0 || unsure.length > 0 || nextTerm) && (
        <section aria-label="To do" className="mt-[26px] phone:mt-5">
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
                </div>
                <span className={`ml-4 whitespace-nowrap ${red ? "font-semibold text-alert" : "text-mid"}`}>{near(e.when!, now.day)}</span>
              </div>
            );
          })}
          {nextTerm && (
            <div className="mb-1 flex min-h-[52px] items-center rounded bg-row py-1 pr-2 pl-[47px] phone:pl-[51px]">
              <div className="min-w-0 flex-1">
                <span className="block font-semibold">{nextTerm}</span>
                <span className="block text-[14px] text-mid">Courses</span>
              </div>
              {phone ? (
                <span className="px-1 text-mid">On laptop</span>
              ) : (
                <Button size="small" onClick={setup}>
                  Choose
                </Button>
              )}
            </div>
          )}
          {unsure.map((o) => (
            <div key={o.course} className="mb-1 flex min-h-[52px] items-center rounded bg-row py-1 pr-2 pl-[47px] phone:pl-[51px]">
              <div className="min-w-0 flex-1">
                <span className="block font-semibold">{o.course} outline</span>
                <span className="block text-[14px] text-mid">{o.choices.length} outlines</span>
              </div>
              <Button size="small" onClick={() => choose(o.course)}>
                Choose
              </Button>
            </div>
          ))}
          {out.map((s) => (
            <div key={s.site} className="mb-1 flex min-h-[52px] items-center rounded bg-row py-1 pr-2 pl-[47px] phone:pl-[51px]">
              <div className="min-w-0 flex-1">
                <span className="block font-semibold">{siteNames[s.site]} sign-in</span>
                <span className="block text-[14px] text-mid">
                  {s.checked ? `Last checked ${since(s.checked, now.day)}` : "Not checked"}
                </span>
              </div>
              {phone ? (
                <span className="px-1 text-mid">On laptop</span>
              ) : (
                <Button size="small" disabled={!!signingIn} onClick={() => void signIn(s.site)}>
                  Sign in
                </Button>
              )}
            </div>
          ))}
        </section>
      )}

      <ChooseOutline course={choosing} close={() => choose(null)} />

      {phone && exam && (
        <section
          aria-label="Next exam"
          className="mt-5 flex min-h-[50px] shrink-0 items-center justify-between gap-4 border-y border-line py-1"
        >
          <div className="min-w-0">
            <Name entry={exam} className="block" text={examName(exam)} />
            <span className="block truncate text-[14px] text-mid">
              {[full(exam.when!, now.day), place(exam)].filter(Boolean).join(", ")}
            </span>
            {(doubt(exam, now) || exam.unlisted) && (
              <span className="block text-[14px] text-mid">
                <Marks entry={exam} />
              </span>
            )}
          </div>
          <span className="shrink-0 font-semibold">{examIn(exam, now.day)}</span>
        </section>
      )}

      <section aria-label="Next 7 days" className="mt-6">
        <Heading className="mb-1.5" side={<ToCalendar />}>
          Next 7 days
        </Heading>
        <Rows entries={next} keep={keep} />
      </section>
      {phone && notes.length > 0 && (
        <ul className="mt-5 border-b border-line">
          <Notes texts={notes} />
        </ul>
      )}
      {later.length > 0 && (
        <section aria-label="Later" className="mt-[22px]">
          <h2 className="head mb-1.5">Later</h2>
          <Rows entries={all ? later : later.slice(0, FEW)} keep={keep} />
          {later.length > FEW && (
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

const examIn = (e: Entry, today: string) => {
  const days = between(today, e.when!.day);
  return days === 0 ? "Today" : days === 1 ? "1 day" : `${days} days`;
};

/** That its date may be wrong, that its site has dropped it or until when it is taken, before the rest of the line. */
const Marks = ({ entry: e, more = [] }: { entry: Entry; more?: (string | null)[] }) => {
  const { now } = usePlanner();
  const text = doubt(e, now);
  const rest = [e.unlisted && NOT_LISTED, closes(e, now), ...more].filter(Boolean).join(", ");
  return (
    <>
      {text && <span className="font-semibold text-alert">{text}</span>}
      {text && rest && ", "}
      {rest}
    </>
  );
};

const Rows = ({ entries, keep }: { entries: Entry[]; keep: (id: string) => () => void }) => {
  const { now } = usePlanner();
  if (!entries.length) return <p className="flex h-[41px] items-center border-t border-line text-mid">Nothing due</p>;
  if (phone)
    return (
      <ul>
        {entries.map((e) => (
          <li key={`${e.id} ${e.when!.day}`} className="flex min-h-[52px] items-center border-t border-line">
            <div className="-ml-[13px] shrink-0">
              <Tick entry={e} onTick={keep(e.id)} />
            </div>
            <div className="ml-0.5 min-w-0 flex-1">
              <Name entry={e} className="block" />
              <span className="block truncate phone:whitespace-normal text-[14px] text-mid">
                <Marks entry={e} more={[e.course, worth(e)]} />
              </span>
            </div>
            <span className="ml-4 whitespace-nowrap text-mid">{short(e.when!.day, now.day)}</span>
          </li>
        ))}
      </ul>
    );
  const marked = (e: Entry) => !!doubt(e, now) || e.unlisted || !!closes(e, now);
  return (
    <ul>
      {entries.map((e) => (
        <li key={`${e.id} ${e.when!.day}`} className={`flex ${marked(e) ? "h-[52px]" : "h-[41px]"} items-center border-t border-line`}>
          <div className="-ml-[11px] shrink-0">
            <Tick entry={e} onTick={keep(e.id)} />
          </div>
          <div className="ml-[3px] flex w-[156px] min-w-[90px] shrink flex-col items-start pr-3">
            <Name entry={e} />
            {marked(e) && (
              <span className="text-[14px] text-mid">
                <Marks entry={e} />
              </span>
            )}
          </div>
          <span className="w-[106px] shrink-0 truncate pr-2">{e.course}</span>
          <span className="w-[60px] shrink-0">{worth(e)}</span>
          <span className="w-[158px] shrink-0 whitespace-nowrap">{full(e.when!, now.day)}</span>
          <span className="min-w-0 flex-1 truncate text-mid max-[1300px]:hidden">{place(e)}</span>
        </li>
      ))}
    </ul>
  );
};

/** What is wrong with the outlines and the pages. */
const Notes = ({ texts }: { texts: string[] }) =>
  texts.map((text) => (
    <li key={text} className="flex min-h-11 items-center border-t border-rule py-2 font-semibold phone:border-line">
      {text}
    </li>
  ));

const Panel = () => {
  const { saved, now, go, edit } = usePlanner();
  const { dated, undated } = useEntries();
  const exam = dated.find((e) => e.test && !over(e.when!, now));
  const missing = undated.filter((e) => needsDate(e, now));
  const names = missing.map((e) => e.title || e.course).slice(0, 3);
  // Questions have a line of their own.
  const updates = saved.updates.filter((u) => u.kind !== "needs").slice(0, missing.length ? 4 : 5);
  const notes = [...outlineNotes(saved), ...oldNotes(saved)];
  return (
    <>
      {exam && (
        <Figure label="Next exam" big={examIn(exam, now.day)}>
          <strong className="block truncate font-semibold">{examName(exam)}</strong>
          <span className="block text-mid">{[full(exam.when!, now.day), place(exam)].filter(Boolean).join(", ")}</span>
          {doubt(exam, now) && (
            <button type="button" className="link reach font-semibold text-alert" onClick={() => edit(exam.id)}>
              {doubt(exam, now)}
            </button>
          )}
          {exam.unlisted && <span className="block text-mid">{NOT_LISTED}</span>}
        </Figure>
      )}
      <h2 className="head">Updates</h2>
      <ul className="mt-3">
        {updates.map((u) => (
          <li key={u.id} className="flex min-h-14 flex-col justify-center border-t border-rule">
            <span className="truncate font-semibold">{updateText(u, now.day)}</span>
            <span className="text-[14px] text-mid">
              {u.course}, {since(u.at, now.day)}
            </span>
          </li>
        ))}
        {missing.length > 0 && (
          <li className="flex min-h-14 items-center gap-4 border-t border-rule">
            <div className="min-w-0 flex-1">
              <span className="block font-semibold">No date: {missing.length}</span>
              <span className="block truncate text-[14px] text-mid">{names.join(", ")}</span>
            </div>
            <button type="button" className="link reach" aria-label="Add dates" onClick={() => go("school")}>
              Add
            </button>
          </li>
        )}
        <Notes texts={notes} />
        {!updates.length && !missing.length && !notes.length && <li className="border-t border-rule pt-3 text-mid">None</li>}
      </ul>
      <Spend />
    </>
  );
};
