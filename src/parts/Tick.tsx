import type { Entry } from "../api.ts";
import { Checkbox } from "../components/ui/checkbox.tsx";
import { usePlanner } from "../state.tsx";
import { unsure } from "../words.ts";

/** A test is over by itself, so it has no box. Nor has what isn't confirmed. */
export const Tick = ({ entry: e, onTick }: { entry: Entry; onTick?: () => void }) => {
  const { change } = usePlanner();
  if (e.test || unsure(e)) return <span className="block size-10 shrink-0 phone:size-11" />;
  const press = () => {
    onTick?.();
    void change(e, { done: !e.done }, `${e.title} ${e.done ? "not done" : "done"}`);
  };
  return <Checkbox checked={e.done} onCheckedChange={press} aria-label={`${e.title}, ${e.course}, done`} />;
};

/** Its name, which opens it. With the day that it may be, if none is confirmed. */
export const Name = ({ entry: e, className = "", text }: { entry: Entry; className?: string; text?: string }) => {
  const { edit } = usePlanner();
  return (
    <button
      type="button"
      onClick={() => edit(e.id, (unsure(e) && e.when) || undefined)}
      title={e.title}
      className={`max-w-full truncate text-left font-semibold phone:relative phone:-my-3 phone:w-full phone:py-3 hover:underline hover:underline-offset-3 ${e.done ? "text-quiet line-through" : ""} ${className}`}
    >
      {text ?? (e.title || e.need?.says || "Unnamed")}
    </button>
  );
};
