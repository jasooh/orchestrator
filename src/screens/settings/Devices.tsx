import { useCallback, useEffect, useState, type ReactNode } from "react";
import { encode } from "uqr";
import { why } from "../../api.ts";
import { Button } from "../../components/ui/button.tsx";
import { Dialog } from "../../components/ui/dialog.tsx";
import { since } from "../../dates.ts";
import { money } from "../../money.ts";
import { Field, Input } from "../../parts/fields.tsx";
import { usePlanner } from "../../state.tsx";
import { phone } from "../../phone.ts";
import { sync, thisOne, troubles, type Device, type State } from "../../sync.ts";
import { Pin } from "../money/Lock.tsx";

type Open = "start" | "recover" | "add" | "remove" | "off" | null;
const other = phone ? "laptop" : "phone";

export const Devices = () => {
  const { now, saved, say } = usePlanner();
  const [state, setState] = useState<State | null>(null);
  const [devices, setDevices] = useState<Device[]>([]);
  const [open, setOpen] = useState<Open>(null);
  const [code, setCode] = useState<string | null>(null);
  const look = useCallback(async () => {
    const s = await sync.state();
    setState(s);
    setDevices(s.on ? await sync.devices().catch(() => []) : []);
  }, []);
  useEffect(() => {
    void look();
    const stop = sync.onSynced(() => void look());
    return () => void stop.then((f) => f());
  }, [saved]);
  const close = () => setOpen(null);
  const again = async () => {
    await sync.now().catch(() => {});
    await look();
  };
  if (!state) return null;
  const others = devices.filter((d) => !d.me);
  const row = "flex min-h-[46px] items-center gap-3 border-t border-rule";
  return (
    <section aria-label="Devices" className="mt-7">
      <h2 className="head mb-3">Devices</h2>
      {!state.on ? (
        <div className={row}>
          <span className="flex-1 py-1.5">
            <span className="font-semibold">Sync</span>
            <span className="block text-[14px] text-mid">No copy</span>
          </span>
          <button type="button" className="link reach mr-2" onClick={() => setOpen("recover")}>
            Recovery code
          </button>
          {phone ? (
            <Scan done={() => void look()} failed={(e) => say({ text: why(e), bad: true })}>
              {(scan) => (
                <button type="button" className="link reach" onClick={scan}>
                  Scan laptop
                </button>
              )}
            </Scan>
          ) : (
            <button type="button" className="link reach" onClick={() => setOpen("start")}>
              Set up
            </button>
          )}
        </div>
      ) : (
        <>
          <div className={row}>
            <span className="flex-1 py-1.5">
              {state.trouble ? (
                <span className="font-semibold text-alert">{troubles[state.trouble]}</span>
              ) : (
                <span className="font-semibold">{state.last ? "Synced" : "Waiting"}</span>
              )}
              {state.last && <span className="block text-[14px] text-mid">{since(state.last, now.day)}</span>}
            </span>
            <button type="button" className="link reach" onClick={() => void again()}>
              Sync now
            </button>
          </div>
          {devices.map((d, i) => (
            <div key={i} className={row}>
              <span className="flex-1 font-semibold">{d.me ? `${d.name}, this one` : d.name}</span>
              {!d.me && <span className="text-mid">{since(new Date(d.seen).toISOString(), now.day)}</span>}
            </div>
          ))}
          <div className={`${row} flex-wrap justify-between`}>
            {!others.length ? (
              // A laptop has no camera to scan with. It takes the recovery code.
              !phone && (
                <button type="button" className="link reach" onClick={() => setOpen("add")}>
                  Add {other}
                </button>
              )
            ) : (
              <button type="button" className="link reach" onClick={() => setOpen("remove")}>
                Remove {others.length > 1 ? "others" : others[0].name.toLowerCase()}
              </button>
            )}
            <button type="button" className="link reach" onClick={() => setOpen("off")}>
              Turn off
            </button>
          </div>
        </>
      )}

      <Dialog title="Set up sync" open={open === "start"} onClose={close}>
        <Start
          done={(c) => {
            close();
            setCode(c);
            void again();
          }}
        />
      </Dialog>
      <Restore
        open={open === "recover"}
        close={close}
        done={() => {
          close();
          void look();
        }}
      />
      <Dialog title={`Add ${other}`} open={open === "add"} onClose={close}>
        <Guarded ask={sync.invite}>
          {(text) => (
            <Invite
              text={text}
              known={devices.length}
              done={() => {
                close();
                say({ text: `${other === "phone" ? "Phone" : "Laptop"} added` });
                void again();
              }}
            />
          )}
        </Guarded>
      </Dialog>
      <Dialog title="Remove?" open={open === "remove"} onClose={close}>
        <Remove
          names={others.map((d) => d.name)}
          close={close}
          done={(c) => {
            close();
            setCode(c);
            void look();
          }}
        />
      </Dialog>
      <Dialog title="Turn off sync" open={open === "off"} onClose={close}>
        <Leave
          done={() => {
            close();
            void look();
          }}
        />
      </Dialog>
      {/* Closed only by its button: it is never shown again. */}
      <Dialog title="Recovery code" open={code !== null} onClose={() => {}} fixed>
        <p data-testid="code" className="words my-6 text-center font-mono text-[22px] leading-[1.6] font-semibold tracking-wide">
          {code?.slice(0, 14)}
          <br />
          {code?.slice(15)}
        </p>
        <p className="mb-6 text-mid">{state.url}</p>
        <div className="flex justify-end">
          <Button variant="solid" onClick={() => setCode(null)}>
            Written down
          </Button>
        </div>
      </Dialog>
    </section>
  );
};

/** Joins what the laptop shows. */
export const Scan = ({
  done,
  failed,
  children,
}: {
  done: () => void;
  failed: (e: unknown) => void;
  children: (scan: () => void, busy: boolean) => ReactNode;
}) => {
  const [busy, setBusy] = useState(false);
  const scan = async () => {
    setBusy(true);
    try {
      const text = await sync.scan();
      if (text !== null) {
        await sync.join(text);
        await sync.now();
        done();
      }
    } catch (e) {
      failed(e);
    }
    setBusy(false);
  };
  return children(() => void scan(), busy);
};

/** Whatever lets someone into Money asks for its PIN first, if it is locked. */
const usePin = () => {
  const [ask, setAsk] = useState(false);
  const [pin, setPin] = useState("");
  const [wrong, setWrong] = useState("");
  const run = async <T,>(work: () => Promise<T>, done: (t: T) => void) => {
    setWrong("");
    try {
      if (ask) await money.unlock(pin);
      setAsk(false);
      done(await work());
    } catch (e) {
      if ((e as { reason?: string })?.reason === "Locked") setAsk(true);
      else setWrong(why(e));
      setPin("");
    }
  };
  const field = ask && <Pin label="PIN" value={pin} set={setPin} auto />;
  return { run, field, wrong, ready: !ask || pin.length >= 4 };
};

const Wrong = ({ children }: { children: ReactNode }) => (
  <p role="alert" className="min-w-0 flex-1 text-alert">
    {children}
  </p>
);

const Start = ({ done }: { done: (code: string) => void }) => {
  const [url, setUrl] = useState("");
  const [busy, setBusy] = useState(false);
  const pin = usePin();
  return (
    <form
      className="grid gap-4"
      onSubmit={async (e) => {
        e.preventDefault();
        setBusy(true);
        await pin.run(() => sync.start(url), done);
        setBusy(false);
      }}
    >
      <Address url={url} set={setUrl} />
      {pin.field}
      <div className="flex items-center justify-between gap-4">
        <Wrong>{pin.wrong}</Wrong>
        <Button type="submit" variant="solid" disabled={!url.trim() || busy || !pin.ready}>
          Start
        </Button>
      </div>
    </form>
  );
};

const Address = ({ url, set }: { url: string; set: (u: string) => void }) => (
  <Field label="Address">
    <Input
      autoFocus
      inputMode="url"
      autoCapitalize="none"
      spellCheck={false}
      placeholder="planner.name.workers.dev"
      value={url}
      onChange={(e) => set(e.target.value)}
    />
  </Field>
);

/** Fills a new device from the cloud, when no other one is left. */
export const Restore = ({
  open,
  close,
  done,
  fill = (url, code) => sync.recover(url, code).then(sync.now),
}: {
  open: boolean;
  close: () => void;
  done: () => void;
  fill?: (url: string, code: string) => Promise<unknown>;
}) => {
  const [url, setUrl] = useState("");
  const [code, setCode] = useState("");
  const [wrong, setWrong] = useState("");
  const [busy, setBusy] = useState(false);
  return (
    <Dialog title="Restore" open={open} onClose={close}>
      <form
        className="grid gap-4"
        onSubmit={async (e) => {
          e.preventDefault();
          setBusy(true);
          setWrong("");
          try {
            await fill(url, code);
            done();
          } catch (e) {
            setWrong(why(e));
          }
          setBusy(false);
        }}
      >
        <Address url={url} set={setUrl} />
        <Field label="Recovery code">
          <Input
            autoCapitalize="characters"
            autoComplete="off"
            spellCheck={false}
            className="font-mono uppercase"
            value={code}
            onChange={(e) => setCode(e.target.value)}
          />
        </Field>
        <div className="flex items-center justify-between gap-4">
          <Wrong>{wrong}</Wrong>
          <Button type="submit" variant="solid" disabled={!url.trim() || !code.trim() || busy}>
            {busy ? "Restoring" : "Restore"}
          </Button>
        </div>
      </form>
    </Dialog>
  );
};

/** Asks for something as soon as it is shown, and for the PIN if it has to. */
const Guarded = ({ ask, children }: { ask: () => Promise<string>; children: (text: string) => ReactNode }) => {
  const [text, setText] = useState<string | null>(null);
  const pin = usePin();
  useEffect(() => void pin.run(ask, setText), []);
  if (text !== null) return children(text);
  return (
    <form
      className="grid gap-4"
      onSubmit={(e) => {
        e.preventDefault();
        void pin.run(ask, setText);
      }}
    >
      {pin.field}
      <div className="flex min-h-10 items-center justify-between gap-4">
        <Wrong>{pin.wrong}</Wrong>
        {(pin.field || pin.wrong) && (
          <Button type="submit" variant="solid" disabled={!pin.ready}>
            {pin.field ? "Unlock" : "Try again"}
          </Button>
        )}
      </div>
    </form>
  );
};

const Invite = ({ text, known, done }: { text: string; known: number; done: () => void }) => {
  useEffect(() => {
    const timer = setInterval(
      () =>
        void sync.devices().then(
          (d) => d.length > known && done(),
          () => {},
        ),
      2000,
    );
    return () => clearInterval(timer);
  }, []);
  const { data, size } = encode(text, { ecc: "L", border: 2 });
  const path = data.flatMap((row, y) => row.map((on, x) => (on ? `M${x} ${y}h1v1h-1z` : ""))).join("");
  return (
    <>
      <svg
        role="img"
        aria-label="QR code"
        viewBox={`0 0 ${size} ${size}`}
        shapeRendering="crispEdges"
        className="mx-auto w-[340px] max-w-full"
      >
        <path d={path} />
      </svg>
      <p className="mt-3 text-center text-mid">Valid 10 minutes</p>
    </>
  );
};

const Remove = ({ names, close, done }: { names: string[]; close: () => void; done: (code: string) => void }) => {
  const [busy, setBusy] = useState(false);
  const pin = usePin();
  return (
    <form
      className="grid gap-5"
      onSubmit={async (e) => {
        e.preventDefault();
        setBusy(true);
        await pin.run(sync.removeOthers, done);
        setBusy(false);
      }}
    >
      <p>{names.join(", ")}. It keeps what it has and gets nothing new. The recovery code changes.</p>
      {pin.field}
      <div className="flex items-center justify-end gap-3">
        <Wrong>{pin.wrong}</Wrong>
        <Button onClick={close}>Cancel</Button>
        <Button type="submit" variant="alert" disabled={busy || !pin.ready}>
          Remove
        </Button>
      </div>
    </form>
  );
};

const Leave = ({ done }: { done: () => void }) => {
  const [wrong, setWrong] = useState("");
  const leave = (all: boolean) => sync.leave(all).then(done, (e) => setWrong(why(e)));
  return (
    <>
      <p>Everything stays on this {thisOne}.</p>
      <div className="mt-6 flex items-center justify-end gap-3">
        <Wrong>{wrong}</Wrong>
        <Button onClick={() => void leave(true)}>Delete the cloud copy</Button>
        <Button variant="solid" onClick={() => void leave(false)}>
          This {thisOne} only
        </Button>
      </div>
    </>
  );
};
