import type { ReactNode } from "react";
import { Moving, usePop } from "../motion.tsx";
import { phone } from "../phone.ts";
import { usePlanner, type Screen as Name } from "../state.tsx";

const icons: Record<Name, ReactNode> = {
  today: <path d="M4 6l2 2 3-4M4 16l2 2 3-4M13 7h8M13 17h8" />,
  school: <path d="M12 6c-2-2-5-2-9-2v14c4 0 7 0 9 2 2-2 5-2 9-2V4c-4 0-7 0-9 2zM12 6v14" />,
  money: <path d="M3 5h18v14H3zM3 9.500h18M7 14.500h3" />,
  calendar: <path d="M4 5h16v15H4zM4 10h16M8 3v4M16 3v4" />,
  relationship: <path d="M12 20C5 15 3 12 3 8.500A4.500 4.500 0 0 1 12 7a4.500 4.500 0 0 1 9 1.500c0 3.500-2 6.500-9 11.500z" />,
  settings: (
    <>
      <path d="M4 7h9M19 7h1M4 17h1M11 17h9" />
      <circle cx="16" cy="7" r="2.5" />
      <circle cx="8" cy="17" r="2.5" />
    </>
  ),
};

const Tab = ({ name }: { name: Name }) => {
  const { screen, go } = usePlanner();
  const icon = usePop("tab", name, screen === name);
  return (
    <button
      type="button"
      data-flat=""
      onClick={() => go(name)}
      aria-current={screen === name ? "page" : undefined}
      data-back={name === "today" && screen !== "today" ? "" : undefined}
      className={`group h-[78px] w-full pt-3.5 text-center text-[13px] capitalize focus-visible:-outline-offset-4 phone:h-[68px] phone:w-auto phone:flex-1 phone:pt-2.5 phone:text-[12px] ${
        screen === name ? "font-bold text-ink" : "wipe font-medium text-quiet hover:text-ink"
      }`}
    >
      <svg
        ref={icon}
        aria-hidden
        viewBox="0 0 24 24"
        className="moves mx-auto mb-1 size-6 group-hover:-translate-y-0.5 group-hover:scale-110 fill-none stroke-current stroke-[1.8]"
        strokeLinecap="round"
        strokeLinejoin="round"
      >
        {icons[name]}
      </svg>
      {name}
    </button>
  );
};

const Nav = () =>
  phone ? (
    <nav aria-label="Screens" className="relative z-10 flex shrink-0 border-t border-line bg-white px-1 short:hidden">
      <Tab name="today" />
      <Tab name="school" />
      <Tab name="money" />
      <Tab name="calendar" />
      <Tab name="relationship" />
    </nav>
  ) : (
    <nav aria-label="Screens" className="absolute inset-y-0 left-0 z-10 flex w-24 flex-col border-r border-line bg-white pt-5 pb-3">
      <Tab name="today" />
      <Tab name="school" />
      <Tab name="money" />
      <Tab name="calendar" />
      <Tab name="relationship" />
      <div className="flex-1" />
      <Tab name="settings" />
    </nav>
  );

/** The phone has no room for it at the bottom. */
export const ToSettings = () => {
  const { go } = usePlanner();
  return (
    <button type="button" aria-label="Settings" onClick={() => go("settings")} className="flex size-11 items-center justify-center rounded">
      <svg aria-hidden viewBox="0 0 24 24" className="size-6 fill-none stroke-current stroke-[1.8]" strokeLinecap="round">
        {icons.settings}
      </svg>
    </button>
  );
};

type Props = {
  title: string;
  actions?: ReactNode;
  panel: ReactNode;
  nav?: boolean;
  children: ReactNode;
  /** On the phone: what comes after the rest, instead of the panel. */
  below?: ReactNode;
  /** On the phone: stays at the bottom. */
  bar?: ReactNode;
  /** On the phone: leaves a screen that has no icon below. */
  close?: () => void;
};

/** Everything stands in one straight box on each side of the diagonal. */
export const Screen = ({ title, actions, panel, nav = true, children, below = panel, bar, close }: Props) =>
  phone ? (
    <div className="flex h-full flex-col">
      {/* The last row can be moved above a message. */}
      <Moving as="main" className="enter flex min-h-0 flex-1 flex-col scrolls px-5 pt-3 pb-16">
        <div className="mb-3 flex h-11 shrink-0 items-center justify-between gap-3">
          <h1 className="truncate font-head text-[19px] leading-[1.2] font-bold tracking-[-0.03em] uppercase">{title}</h1>
          <div className="flex shrink-0 items-center gap-1">
            {actions}
            {close && (
              <button
                type="button"
                aria-label="Close"
                data-back=""
                onClick={close}
                className="-mr-3.5 flex size-11 items-center justify-center rounded"
              >
                <svg aria-hidden viewBox="0 0 14 14" className="size-4 fill-none stroke-current stroke-[1.6]">
                  <path d="M1 1 13 13M13 1 1 13" />
                </svg>
              </button>
            )}
          </div>
        </div>
        {children}
        {below && (
          <aside aria-label="Details" className="mt-7">
            {below}
          </aside>
        )}
      </Moving>
      {bar}
      {nav && <Nav />}
    </div>
  ) : (
    <div className="relative h-full">
      <div aria-hidden className="slant absolute inset-0 bg-panel" />
      {nav && <Nav />}
      <Moving as="main" className="enter absolute inset-y-0 right-[460px] left-24 flex flex-col scrolls pt-[34px] pr-[30px] pb-6 pl-8">
        <div className="mb-[18px] flex h-10 shrink-0 items-center justify-between gap-4">
          <h1 className="truncate font-head text-[25px] leading-[1.2] font-bold tracking-[-0.03em] uppercase">{title}</h1>
          {actions && <div className="flex shrink-0 items-center gap-3">{actions}</div>}
        </div>
        {children}
      </Moving>
      <aside aria-label="Details" className="enter absolute z-10 inset-y-0 right-0 w-[378px] scrolls pt-10 pr-10 pb-6 pl-7">
        {panel}
      </aside>
    </div>
  );

/** The diagonal of the phone. */
export const SlantButton = ({ press, children }: { press: () => void; children: ReactNode }) => (
  <button
    type="button"
    data-flat=""
    onClick={press}
    className="h-full shrink-0 bg-ink active:bg-[#444] pr-5 pl-9 font-semibold text-white [clip-path:polygon(16px_0,100%_0,100%_100%,0_100%)] focus-visible:-outline-offset-4 focus-visible:outline-white"
  >
    {children}
  </button>
);

/** One figure and one thing to do, at the bottom of the phone. */
export const SlantBar = ({ big, children, action, press }: { big: ReactNode; children: ReactNode; action: string; press: () => void }) => (
  <div data-bar="low" className="flex h-[72px] shrink-0 items-center gap-3 bg-panel pl-5 short:hidden">
    <span className="big shrink-0 text-[42px]">{big}</span>
    <span className="min-w-0 flex-1 text-[14px] leading-[1.3]">{children}</span>
    <SlantButton press={press}>{action}</SlantButton>
  </div>
);

/** The large figure at the top of the panel, always as high. */
export const Figure = ({ label, big, children }: { label: string; big: ReactNode; children?: ReactNode }) => (
  <section className="min-h-[200px] low:min-h-[184px] phone:mb-6 phone:min-h-0">
    <h2 className="head">{label}</h2>
    <div className="big mt-[7px] text-[84px] whitespace-nowrap phone:text-[60px]">{big}</div>
    <div className="mt-3.5 leading-[1.45]">{children}</div>
  </section>
);

export const Heading = ({ children, side, className = "" }: { children: ReactNode; side?: ReactNode; className?: string }) => (
  <div className={`flex items-baseline justify-between gap-4 ${className}`}>
    <h2 className="head">{children}</h2>
    {side}
  </div>
);

/** On the day of what stands below it. */
export const ToCalendar = ({ day }: { day?: string | null }) => {
  const { go } = usePlanner();
  return (
    <button type="button" className="link reach text-[14px]" onClick={() => go("calendar", day)}>
      Calendar
    </button>
  );
};
