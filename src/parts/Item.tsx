import { useState } from "react";
import { api, type Action, type Entry } from "../api.ts";
import { Button } from "../components/ui/button.tsx";
import { Checkbox } from "../components/ui/checkbox.tsx";
import { Dialog } from "../components/ui/dialog.tsx";
import { full, over, type When } from "../dates.ts";
import { usePlanner } from "../state.tsx";
import { choices, lower, noMore, NOT_LISTED, places, siteName, told } from "../words.ts";
import { Field, Input } from "./fields.tsx";

/** Everything about one thing, to read or change. */
export const Item = () => {
  const { saved, editing, edit } = usePlanner();
  const entry = saved.entries.find((e) => e.id === editing?.id);
  return (
    <Dialog title={entry?.course ?? ""} open={!!entry} onClose={() => edit(null)}>
      {entry && <Form key={entry.id} entry={entry} offered={editing?.when} close={() => edit(null)} />}
    </Dialog>
  );
};

const shown = (n: number | null) => (n === null ? "" : String(+n.toFixed(1)));
/** Empty for what the sites say. */
const typed = (text: string) => (text.trim() ? +text.replace(/%\s*$/, "") : null);
const fits = (text: string, most: number) => (typed(text) ?? 0) >= 0 && (typed(text) ?? 0) <= most;

const Form = ({ entry: e, offered, close }: { entry: Entry; offered?: When; close: () => void }) => {
  const { saved, now, change, attempt, say, edit } = usePlanner();
  const [title, setTitle] = useState(e.title);
  const [day, setDay] = useState(offered?.day ?? e.when?.day ?? "");
  const [time, setTime] = useState(offered?.time ?? e.when?.time ?? "");
  const [until, setUntil] = useState(e.when?.until ?? "");
  const [room, setRoom] = useState(e.room ?? "");
  const [seat, setSeat] = useState(e.seat ?? "");
  const [worth, setWorth] = useState(shown(e.weight));
  const [mark, setMark] = useState(shown(e.score));
  const [test, setTest] = useState(e.test);
  const line = !!e.need?.line;

  const when: When = { day, time: time || null, until: (test && time && until) || null };
  const moved = day !== (e.when?.day ?? "") || time !== (e.when?.time ?? "") || (test && until !== (e.when?.until ?? ""));
  // One day of a row, or of a sentence, is a thing of its own.
  const own = line || (!!e.need?.each && !!day);
  const actions: Action[] = moved && day ? [{ date: { when, ...(own && { title }) } }] : [];
  // All that is changed with it is then about that one.
  if (test !== e.test) actions[own ? "push" : "unshift"]({ test });
  if (!own && title !== e.title) actions.push({ write: { what: "title", value: title } });
  if (room !== (e.room ?? "")) actions.push({ write: { what: "room", value: room } });
  if (seat !== (e.seat ?? "")) actions.push({ write: { what: "seat", value: seat } });
  if (worth !== shown(e.weight)) actions.push({ worth: typed(worth) });
  if (mark !== shown(e.score)) actions.push({ mark: typed(mark) });
  const wrong = !fits(worth, 100) || !fits(mark, 200);

  const save = () =>
    attempt(async () => {
      const { saved, undo } = await api.changeAll(e, actions);
      say({ text: `${title || e.title} saved`, undo: () => api.undo(undo) });
      return saved;
    });

  const one = async (action: Action, text: string) => {
    if (await change(e, action, text)) close();
  };
  const open = told(e, now);
  const says = [{ says: e.need?.says, from: "" }, ...open].filter((t) => t.says);
  // Without another day, only what it has now can be kept.
  const offers = choices(e, now);
  if (!offers.length && open.length && e.when)
    offers.push({ from: siteName(e.from ?? "Yours"), text: full(e.when, now.day), action: "keep" });
  offers.push(...places(e));
  const details = [
    e.worth && e.worth !== `${e.weight}%` && [siteName("Outline"), e.worth],
    e.closes && [over(e.closes, now) ? "Closed" : "Closes", full(e.closes, now.day)],
    e.from && ["Source", siteName(e.from)],
    e.submitted && !e.test && ["Status", "Submitted"],
    e.unlisted && ["Status", NOT_LISTED],
    e.ext && ["Before extension", full(e.ext, now.day)],
    e.was?.when && ["Original", full(e.was.when, now.day)],
    ...e.words.filter((w) => !says.some((t) => t.says === w.text)).map((w) => [siteName(w.from), w.text]),
  ].filter((x): x is string[] => !!x);
  const range = { min: saved.span?.first, max: saved.span?.last };

  return (
    <form
      onSubmit={async (event) => {
        event.preventDefault();
        if (!actions.length || (await save())) close();
      }}
    >
      {says.map((t) => (
        <p key={t.says} className="words mb-4 rounded bg-row px-3 py-2.5">
          {t.says}
          {t.from && <span className="block text-[14px] text-mid">{t.from}</span>}
        </p>
      ))}
      {offers.length > 0 && (
        <div className="mb-5 border-b border-line">
          {offers.map((c) => (
            <div key={`${c.from} ${c.text}`} className="flex min-h-12 items-center gap-4 border-t border-line">
              <span className="w-28 shrink-0 font-semibold">{c.from}</span>
              <span className="flex-1">{c.text}</span>
              <Button size="small" onClick={() => void one(c.action, `${e.title}: ${c.text}`)}>
                {c.action === "keep" || (typeof c.action === "object" && "keep_written" in c.action) ? "Keep" : "Use"}
              </Button>
            </div>
          ))}
        </div>
      )}
      <div className="grid grid-cols-2 gap-4">
        <div className="col-span-2">
          <Field label="Name">
            <Input autoFocus={line && !e.title} value={title} onChange={(x) => setTitle(x.target.value)} maxLength={200} />
          </Field>
        </div>
        {/* Two times beside a date are too narrow to read on a phone. */}
        <div className={test ? "phone:col-span-2" : ""}>
          <Field label="Date">
            <Input type="date" value={day} {...range} onChange={(x) => setDay(x.target.value)} />
          </Field>
        </div>
        <div className={test ? "grid grid-cols-2 gap-2 phone:col-span-2 phone:gap-4" : ""}>
          <Field label={test ? "From" : "Time"}>
            <Input type="time" value={time} onChange={(x) => setTime(x.target.value)} className={test ? "px-1.5" : ""} />
          </Field>
          {test && (
            <Field label="Until">
              <Input type="time" value={until} onChange={(x) => setUntil(x.target.value)} className="px-1.5" />
            </Field>
          )}
        </div>
        {test && (
          <>
            <Field label="Room">
              <Input value={room} onChange={(x) => setRoom(x.target.value)} />
            </Field>
            <Field label="Seat">
              <Input value={seat} onChange={(x) => setSeat(x.target.value)} />
            </Field>
          </>
        )}
        {!line && (
          <>
            <Field label="Worth (%)">
              <Input inputMode="decimal" value={worth} onChange={(x) => setWorth(x.target.value)} />
            </Field>
            <Field label="Mark (%)">
              <Input inputMode="decimal" value={mark} onChange={(x) => setMark(x.target.value)} />
            </Field>
          </>
        )}
      </div>
      {!line && (
        <div className="mt-3 -ml-[11px] flex gap-4">
          {!e.test && (!e.need || e.closing) && (
            <label className="flex items-center">
              <Checkbox
                checked={e.done}
                onCheckedChange={() => void one({ done: !e.done }, `${e.title} ${e.done ? "not done" : "done"}`)}
              />
              Done
            </label>
          )}
          <label className="flex items-center">
            <Checkbox checked={test} onCheckedChange={(on) => setTest(on === true)} />
            Exam
          </label>
        </div>
      )}
      {details.length > 0 && (
        <dl className="mt-4 border-b border-line">
          {details.map(([k, v]) => (
            <div key={`${k} ${v}`} className="flex min-h-10 items-center border-t border-line">
              <dt className="w-40 text-mid">{k}</dt>
              <dd className="words flex-1">{v}</dd>
            </div>
          ))}
        </dl>
      )}
      <div className="mt-6 flex items-center gap-5">
        <button
          type="button"
          className="link reach"
          onClick={async () => {
            edit(null);
            await change(e, "delete", `${e.title || "Question"} deleted`);
          }}
        >
          {line ? "Not a deadline" : "Delete"}
        </button>
        {e.was && !e.need && (
          <button type="button" className="link reach" onClick={() => void one("restore", `${e.title}: original`)}>
            Use original
          </button>
        )}
        {e.need && !e.need.later && (
          <button
            type="button"
            className="link reach"
            onClick={() => void one({ later: true }, `${e.title || "Question"}: ${lower(noMore(e))}`)}
          >
            {noMore(e)}
          </button>
        )}
        <span className="flex-1" />
        <Button type="submit" variant="solid" disabled={!actions.length || wrong || (line ? !day || !title.trim() : !title.trim())}>
          Save
        </Button>
      </div>
    </form>
  );
};
