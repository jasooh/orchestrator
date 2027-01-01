import "./theme.css";
import { phone } from "./phone.ts";
import { StrictMode, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { api, why, type Saved } from "./api.ts";
import { Button } from "./components/ui/button.tsx";
import { Dialog } from "./components/ui/dialog.tsx";
import { Item } from "./parts/Item.tsx";
import { Calendar } from "./screens/Calendar.tsx";
import { Money } from "./screens/Money.tsx";
import { Relationship } from "./screens/Relationship.tsx";
import { School } from "./screens/School.tsx";
import { Settings } from "./screens/Settings.tsx";
import { Restore } from "./screens/settings/Devices.tsx";
import { Setup, type From } from "./screens/Setup.tsx";
import { sweep } from "./motion.tsx";
import { sync } from "./sync.ts";
import { Today } from "./screens/Today.tsx";
import { Provider } from "./state.tsx";

const screens = { today: Today, school: School, money: Money, calendar: Calendar, relationship: Relationship, settings: Settings };

const App = () => {
  const [saved, setSaved] = useState<Saved | null>(null);
  const [setup, setSetup] = useState<From | null>(null);
  const [wrong, setWrong] = useState("");
  const [lost, setLost] = useState(false);
  const [open, setOpen] = useState<"code" | "over" | null>(null);
  const load = () =>
    api.saved().then(
      async (s) => {
        // A phone has what the laptop has, even if that is nothing yet.
        const mine = !s.semester && !(phone && (await sync.state()).on);
        setWrong("");
        setSaved(s);
        if (mine) setSetup("accounts");
      },
      (e) => {
        setWrong(e?.reason === "Internal" ? String(e.detail) : why(e));
        setLost(e?.reason === "Unreadable");
      },
    );
  const again = () => {
    setOpen(null);
    void load();
  };
  useEffect(() => void load(), []);

  if (wrong)
    return (
      <div className="p-10">
        <p className="words mb-4 max-w-[60ch] font-semibold text-alert">{wrong}</p>
        <div className="flex flex-wrap items-center gap-3">
          <Button onClick={again}>Try again</Button>
          {lost && (
            <>
              <Button onClick={() => setOpen("code")}>Recovery code</Button>
              <button type="button" className="link reach" onClick={() => setOpen("over")}>
                Start over
              </button>
            </>
          )}
        </div>
        <Restore open={open === "code"} close={() => setOpen(null)} done={again} fill={api.restore} />
        <Dialog title="Start over?" open={open === "over"} onClose={() => setOpen(null)}>
          <p className="mb-6 text-mid">The old file is kept</p>
          <div className="flex justify-end gap-3">
            <Button onClick={() => setOpen(null)}>Cancel</Button>
            <Button variant="alert" onClick={() => void api.startOver().then(again, again)}>
              Start over
            </Button>
          </div>
        </Dialog>
      </div>
    );
  if (!saved) return null;
  if (setup)
    return (
      <Setup
        from={setup}
        done={(s) => {
          sweep();
          setSaved(s);
          setSetup(null);
        }}
      />
    );
  return (
    <Provider
      first={saved}
      setup={(next) => {
        sweep();
        setSetup(next ? "next" : "courses");
      }}
    >
      {({ screen }, toast) => {
        const Shown = screens[screen];
        return (
          <>
            <Shown />
            <Item />
            {toast}
          </>
        );
      }}
    </Provider>
  );
};

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
