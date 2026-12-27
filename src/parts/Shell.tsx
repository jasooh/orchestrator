import type { ReactNode } from "react";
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
  return (
    <button
      type="button"
      onClick={() => go(name)}
      aria-current={screen === name ? "page" : undefined}
      className={`h-[78px] w-full pt-3.5 text-center text-[13px] capitalize focus-visible:-outline-offset-4 ${
        screen === name ? "font-bold text-ink" : "font-medium text-quiet hover:text-ink"
      }`}
    >
      <svg
        aria-hidden
        viewBox="0 0 24 24"
        className="mx-auto mb-1 size-6 fill-none stroke-current stroke-[1.8]"
        strokeLinecap="round"
        strokeLinejoin="round"
      >
        {icons[name]}
      </svg>
      {name}
    </button>
  );
};

const Nav = () => (
  <nav aria-label="Screens" className="absolute inset-y-0 left-0 flex w-24 flex-col border-r border-line pt-5 pb-3">
    <Tab name="today" />
    <Tab name="school" />
    <Tab name="money" />
    <Tab name="calendar" />
    <Tab name="relationship" />
    <div className="flex-1" />
    <Tab name="settings" />
  </nav>
);

type Props = { title: string; actions?: ReactNode; panel: ReactNode; nav?: boolean; children: ReactNode };

/** Everything stands in one straight box on each side of the diagonal. */
export const Screen = ({ title, actions, panel, nav = true, children }: Props) => (
  <div className="relative h-full">
    <div aria-hidden className="slant absolute inset-0 bg-panel" />
    {nav && <Nav />}
    <main className="absolute inset-y-0 right-[460px] left-24 flex flex-col scrolls pt-[34px] pr-[30px] pb-6 pl-8">
      <div className="mb-[18px] flex h-10 shrink-0 items-center justify-between gap-4">
        <h1 className="truncate font-head text-[25px] leading-[1.2] font-bold tracking-[-0.03em] uppercase">{title}</h1>
        {actions && <div className="flex shrink-0 items-center gap-3">{actions}</div>}
      </div>
      {children}
    </main>
    <aside aria-label="Details" className="absolute inset-y-0 right-0 w-[378px] scrolls pt-10 pr-10 pb-6 pl-7">
      {panel}
    </aside>
  </div>
);

/** The large figure at the top of the panel, always as high. */
export const Figure = ({ label, big, children }: { label: string; big: ReactNode; children?: ReactNode }) => (
  <section className="min-h-[200px]">
    <h2 className="head">{label}</h2>
    <div className="big mt-[7px] text-[84px] whitespace-nowrap">{big}</div>
    <div className="mt-3.5 leading-[1.45]">{children}</div>
  </section>
);

export const Heading = ({ children, side, className = "" }: { children: ReactNode; side?: ReactNode; className?: string }) => (
  <div className={`flex items-baseline justify-between gap-4 ${className}`}>
    <h2 className="head">{children}</h2>
    {side}
  </div>
);

export const ToCalendar = () => {
  const { go } = usePlanner();
  return (
    <button type="button" className="link reach text-[14px]" onClick={() => go("calendar")}>
      Calendar
    </button>
  );
};
