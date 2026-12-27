import "./theme.css";
import { StrictMode, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { api, why, type Saved } from "./api.ts";
import { Button } from "./components/ui/button.tsx";
import { Item } from "./parts/Item.tsx";
import { Calendar } from "./screens/Calendar.tsx";
import { Money } from "./screens/Money.tsx";
import { Relationship } from "./screens/Relationship.tsx";
import { School } from "./screens/School.tsx";
import { Settings } from "./screens/Settings.tsx";
import { Setup } from "./screens/Setup.tsx";
import { Today } from "./screens/Today.tsx";
import { Provider } from "./state.tsx";

const screens = { today: Today, school: School, money: Money, calendar: Calendar, relationship: Relationship, settings: Settings };

const App = () => {
  const [saved, setSaved] = useState<Saved | null>(null);
  const [setup, setSetup] = useState<"accounts" | "courses" | null>(null);
  const [wrong, setWrong] = useState("");
  const load = () =>
    api.saved().then(
      (s) => {
        setWrong("");
        setSaved(s);
        if (!s.semester) setSetup("accounts");
      },
      (e) => setWrong(e?.reason === "Internal" ? String(e.detail) : why(e)),
    );
  useEffect(() => void load(), []);

  if (wrong)
    return (
      <div className="p-10">
        <p className="words mb-4 max-w-[60ch] font-semibold text-alert">{wrong}</p>
        <Button onClick={() => void load()}>Try again</Button>
      </div>
    );
  if (!saved) return null;
  if (setup)
    return (
      <Setup
        from={setup}
        done={(s) => {
          setSaved(s);
          setSetup(null);
        }}
      />
    );
  return (
    <Provider first={saved} setup={() => setSetup("courses")}>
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
