import { api, type Sections } from "../api.ts";
import { Dialog } from "../components/ui/dialog.tsx";
import { clock } from "../dates.ts";
import { usePlanner } from "../state.tsx";

const days = ["", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
/** Such as "Tue Thu 2:30 pm". */
export const times = (meetings: Sections["sections"][number][1]) =>
  meetings.map((m) => `${m.days.map((d) => days[d]).join(" ")} ${clock(m.from)}`).join(", ");

/** The lectures, tutorials or labs of a course, to choose yours. */
export const Section = ({ of: s, name, pick }: { of: Sections; name: string; pick: (section: string) => void }) => (
  <fieldset className="shrink-0 border-t border-line pt-3 pb-4">
    <legend className="float-left mb-2 w-full font-semibold">{name}</legend>
    <div className="clear-both flex flex-wrap gap-2">
      {s.sections.map(([name, meetings]) => (
        <button
          key={name}
          type="button"
          aria-pressed={s.chosen === name}
          onClick={() => pick(name)}
          className={`min-h-12 rounded border px-3 py-1.5 text-left leading-[1.35] ${s.chosen === name ? "border-ink bg-ink text-white" : "border-edge wipe hover:border-ink"}`}
        >
          <span className="block font-semibold">{name}</span> <span className="text-[14px]">{times(meetings)}</span>
        </button>
      ))}
    </div>
  </fieldset>
);

/** Closes once every one is chosen. */
export const ChooseSection = ({ course, close }: { course: string | null; close: () => void }) => {
  const { saved, attempt } = usePlanner();
  const here = saved.sections.filter((s) => s.course === course);
  const pick = async (s: Sections, name: string) => {
    const set = (to: string | null) => api.section(s.course, s.kind, to);
    const done = await attempt(() => set(name), { text: `${s.course} ${s.kind} ${name}`, undo: () => set(s.chosen) });
    if (done && here.every((o) => o === s || o.chosen)) close();
  };
  return (
    <Dialog title={`${course} section`} open={!!course} onClose={close}>
      {here.map((s) => (
        <Section key={s.kind} of={s} name={s.kind} pick={(name) => void pick(s, name)} />
      ))}
    </Dialog>
  );
};
