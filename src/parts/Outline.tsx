import { api, type Outline } from "../api.ts";
import { Dialog } from "../components/ui/dialog.tsx";
import { phone } from "../phone.ts";
import { usePlanner } from "../state.tsx";

/** Says which outline of a course is yours. A laptop reads it at once. */
export const useOutline = () => {
  const { attempt, check } = usePlanner();
  return async (o: Outline, id: string | null) => {
    const set = (to: string | null) => api.outline(o.course, to);
    const name = o.choices.find((c) => c.id === id)?.label ?? "none chosen";
    const done = await attempt(() => set(id), { text: `${o.course} outline: ${name}`, undo: () => set(o.chosen) });
    if (done && id && !phone) void check(o.course);
    return done;
  };
};

/** The outlines of a course that has several, by section and instructor. */
export const ChooseOutline = ({ course, close }: { course: string | null; close: () => void }) => {
  const { saved } = usePlanner();
  const choose = useOutline();
  const of = saved.outlines.find((o) => o.course === course);
  return (
    <Dialog title={`${course} outline`} open={!!of} onClose={close}>
      <div className="flex flex-col gap-2">
        {of?.choices.map((c) => (
          <button
            key={c.id}
            type="button"
            aria-pressed={of.chosen === c.id}
            onClick={() => void choose(of, c.id).then((done) => done && close())}
            className={`min-h-12 rounded border px-3 py-1.5 text-left font-semibold ${of.chosen === c.id ? "border-ink bg-ink text-white" : "border-edge wipe hover:border-ink"}`}
          >
            {c.label}
          </button>
        ))}
      </div>
    </Dialog>
  );
};
