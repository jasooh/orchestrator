import { useEffect, useRef, useState } from "react";
import { why } from "../../api.ts";
import { Button } from "../../components/ui/button.tsx";
import { Dialog } from "../../components/ui/dialog.tsx";
import { money, type LockState } from "../../money.ts";
import { shake, unlocking } from "../../motion.tsx";
import { Field, Input } from "../../parts/fields.tsx";
import { sync, thisOne } from "../../sync.ts";
import { Screen } from "../../parts/Shell.tsx";

const Padlock = ({ className }: { className: string }) => (
  <svg aria-hidden viewBox="0 0 24 24" className={`fill-none stroke-current stroke-2 ${className}`} strokeLinejoin="round">
    <path d="M5 11h14v9H5z" />
    <path data-shackle="" className="origin-[16px_11px]" d="M8 11V8a4 4 0 0 1 8 0v3" />
  </svg>
);
export const LockButton = ({ press }: { press: () => void }) => (
  <button
    type="button"
    aria-label="Lock"
    onClick={press}
    className="flex size-10 items-center phone:size-11 justify-center rounded hover:bg-row"
  >
    <Padlock className="size-5" />
  </button>
);

export const Pin = ({ label, value, set, auto }: { label: string; value: string; set: (v: string) => void; auto?: boolean }) => (
  <Field label={label}>
    <Input
      type="password"
      inputMode="numeric"
      autoComplete="off"
      autoFocus={auto}
      maxLength={12}
      value={value}
      onChange={(e) => set(e.target.value.replace(/\D/g, ""))}
    />
  </Field>
);

export const Locked = ({ state, opened: open, refresh }: { state: LockState; opened: () => void; refresh: () => void }) => {
  const form = useRef<HTMLFormElement>(null);
  const opened = () => unlocking(form.current?.querySelector("[data-shackle]") ?? null).then(open);
  const [pin, setPin] = useState("");
  const [again, setAgain] = useState("");
  const [wrong, setWrong] = useState<string | null>(null);
  const [wait, setWait] = useState(state.wait);
  const [busy, setBusy] = useState(false);
  const [forgot, setForgot] = useState(false);
  const [synced, setSynced] = useState(false);
  useEffect(
    () =>
      void sync.state().then(
        (s) => setSynced(s.on),
        () => {},
      ),
    [],
  );
  useEffect(() => {
    if (wait <= 0) return;
    const timer = setTimeout(() => setWait(wait - 1), 1000);
    return () => clearTimeout(timer);
  }, [wait]);
  const [finger, setFinger] = useState(false);
  // Refused, or you would rather type: the PIN is still there.
  const touch = () => money.unlockWithFinger().then(opened, () => {});
  useEffect(() => {
    let here = true;
    const ask = (yes: boolean) => {
      if (!here || !yes) return;
      setFinger(true);
      void touch();
    };
    money.finger().then(ask, () => {});
    return () => void (here = false);
  }, []);
  const ready = pin.length >= 4 && (state.pin || again === pin) && wait <= 0 && !busy;
  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!ready) return;
    setBusy(true);
    try {
      await (state.pin ? money.unlock(pin) : money.setPin(null, pin));
      await opened();
    } catch (e) {
      const s = await money.lock().catch(() => null);
      setWait(s?.wait ?? 0);
      setWrong(why(e));
      shake(form.current);
      setPin("");
      setBusy(false);
    }
  };
  const said = wait > 0 ? `Try again in ${wait >= 60 ? `${Math.ceil(wait / 60)} min` : `${wait} s`}` : wrong;
  return (
    <Screen title="Money" panel={null}>
      <form ref={form} onSubmit={submit} className="m-auto flex w-[240px] flex-col items-center gap-4 pb-16">
        <Padlock className="size-14" />
        <h2 className="head text-[17px]">{state.pin ? "Locked" : "New PIN"}</h2>
        <div className="w-full">
          <Pin label={state.pin ? "PIN" : "PIN, 4 digits or more"} value={pin} set={setPin} auto />
        </div>
        {!state.pin && (
          <div className="w-full">
            <Pin label="PIN again" value={again} set={setAgain} />
          </div>
        )}
        <p role="alert" className="min-h-5 text-alert">
          {said ?? (!state.pin && again.length >= pin.length && again !== pin ? "Not the same" : "")}
        </p>
        <Button type="submit" variant="solid" disabled={!ready} className="w-full">
          {state.pin ? "Unlock" : "Save"}
        </Button>
        {finger && (
          <Button className="w-full" onClick={() => void touch()}>
            Fingerprint
          </Button>
        )}
        {state.pin && (
          <button type="button" className="link reach" onClick={() => setForgot(true)}>
            Forgot PIN
          </button>
        )}
      </form>
      <Dialog title="Delete Money?" open={forgot} onClose={() => setForgot(false)}>
        <p>
          Accounts, statements, bills, goals and terms are deleted. A new PIN can be set after that. No undo.
          {synced && ` This ${thisOne} stops syncing. Other devices keep Money, with the same PIN.`}
        </p>
        <div className="mt-6 flex justify-end gap-3">
          <Button onClick={() => setForgot(false)}>Cancel</Button>
          <Button
            variant="alert"
            onClick={async () => {
              await money.forget().then(refresh, (e) => setWrong(why(e)));
              setForgot(false);
            }}
          >
            Delete Money
          </Button>
        </div>
      </Dialog>
    </Screen>
  );
};
