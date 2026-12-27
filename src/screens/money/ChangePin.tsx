import { useEffect, useState } from "react";
import { why } from "../../api.ts";
import { Button } from "../../components/ui/button.tsx";
import { Dialog } from "../../components/ui/dialog.tsx";
import { money } from "../../money.ts";
import { usePlanner } from "../../state.tsx";
import { Pin } from "./Lock.tsx";

export const ChangePin = ({ open, close }: { open: boolean; close: () => void }) => {
  const { say } = usePlanner();
  const [old, setOld] = useState("");
  const [pin, setPin] = useState("");
  const [again, setAgain] = useState("");
  const [wrong, setWrong] = useState("");
  useEffect(() => {
    for (const set of [setOld, setPin, setAgain, setWrong]) set("");
  }, [open]);
  const differs = again.length >= pin.length && again !== pin;
  return (
    <Dialog title="Change PIN" open={open} onClose={close}>
      <form
        className="grid gap-4"
        onSubmit={async (e) => {
          e.preventDefault();
          try {
            await money.setPin(old, pin);
            say({ text: "PIN changed" });
            close();
          } catch (e) {
            setWrong(why(e));
          }
        }}
      >
        <Pin label="PIN now" value={old} set={setOld} auto />
        <Pin label="New PIN, 4 digits or more" value={pin} set={setPin} />
        <Pin label="New PIN again" value={again} set={setAgain} />
        <div className="flex items-center justify-between">
          <p role="alert" className="text-alert">
            {wrong || (differs ? "Not the same" : "")}
          </p>
          <Button type="submit" variant="solid" disabled={!old || pin.length < 4 || pin !== again}>
            Save
          </Button>
        </div>
      </form>
    </Dialog>
  );
};
