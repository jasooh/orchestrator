import { useState } from "react";
import { OTHER } from "../api.ts";
import { Button } from "../components/ui/button.tsx";
import { Dialog } from "../components/ui/dialog.tsx";
import { usePlanner } from "../state.tsx";
import { Field, Input, Select } from "./fields.tsx";

export const Add = () => {
  const [open, setOpen] = useState(false);
  return (
    <>
      <Button onClick={() => setOpen(true)}>Add</Button>
      <Dialog title="Add" open={open} onClose={() => setOpen(false)}>
        <Form close={() => setOpen(false)} />
      </Dialog>
    </>
  );
};

const Form = ({ close }: { close: () => void }) => {
  const { saved, add, now } = usePlanner();
  const [title, setTitle] = useState("");
  const [course, setCourse] = useState(OTHER);
  const first = saved.span?.first;
  const [day, setDay] = useState(first && first > now.day ? first : now.day);
  const [time, setTime] = useState("");
  return (
    <form
      onSubmit={async (e) => {
        e.preventDefault();
        if (await add({ title, course, when: { day, time: time || null } })) close();
      }}
    >
      <div className="grid grid-cols-2 gap-4">
        <div className="col-span-2">
          <Field label="Name">
            <Input autoFocus value={title} onChange={(e) => setTitle(e.target.value)} maxLength={200} />
          </Field>
        </div>
        <div className="col-span-2">
          <Field label="Course">
            <Select value={course} onChange={(e) => setCourse(e.target.value)}>
              {[...saved.courses, OTHER].map((c) => (
                <option key={c}>{c}</option>
              ))}
            </Select>
          </Field>
        </div>
        <Field label="Date">
          <Input type="date" value={day} min={first} max={saved.span?.last} onChange={(e) => setDay(e.target.value)} />
        </Field>
        <Field label="Time">
          <Input type="time" value={time} onChange={(e) => setTime(e.target.value)} />
        </Field>
      </div>
      <div className="mt-6 flex justify-end">
        <Button type="submit" variant="solid" disabled={!title.trim() || !day}>
          Save
        </Button>
      </div>
    </form>
  );
};
