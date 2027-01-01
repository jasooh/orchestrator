import { useEffect, useRef, useState } from "react";
import { between, monthDay } from "../dates.ts";
import { useDraw } from "../motion.tsx";
import { phone } from "../phone.ts";
import { about } from "../money.ts";

type Point = [day: string, cents: number];
export type Series = { name: string; points: Point[]; look?: "dash" | "light"; area?: boolean; step?: boolean };
type Band = {
  from: string;
  to: string;
  title: string;
  /** Where the whole one has no room. */
  short: string;
  text: string;
  guess: boolean;
  /** An amount that is missing. */
  bad?: string;
  on: boolean;
  press: () => void;
};
type Props = {
  id: string;
  label: string;
  height: number;
  series: Series[];
  ticks: [day: string, text: string][];
  bands?: Band[];
  cells?: boolean;
};

const LEFT = phone ? 46 : 48,
  BOTTOM = 24;
const steps = [1, 2, 2.5, 5, 10];

/** Two to four lines at round amounts. */
const scale = (most: number, least: number) => {
  const rough = Math.max(most - Math.min(least, 0), 10_000) / 3;
  const ten = 10 ** Math.floor(Math.log10(rough));
  const step = steps.find((s) => s * ten >= rough)! * ten;
  const all: number[] = [];
  for (let v = Math.floor(Math.min(least, 0) / step) * step; v < Math.max(most, 10_000) + step; v += step) all.push(v);
  return all;
};

const to = (x: number, y: number) => ({ transform: `translate(${x}px, ${y}px)` });

const value = (s: Series, day: string) => {
  const after = s.points.findIndex((p) => p[0] > day);
  if (after === 0) return null;
  const a = s.points[(after < 0 ? s.points.length : after) - 1];
  if (after < 0) return a[0] === day || a[1] === 0 ? a[1] : null;
  if (s.step) return a[1];
  const b = s.points[after];
  return a[1] + ((b[1] - a[1]) * between(a[0], day)) / between(a[0], b[0]);
};

/** Amounts over days. Pointing at it tells the amounts of a day. */
export const Plot = ({ id, label, height, series, ticks, bands = [], cells }: Props) => {
  const box = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(700);
  const [at, setAt] = useState<string | null>(null);
  useEffect(() => {
    const watch = new ResizeObserver(([e]) => setWidth(e.contentRect.width));
    watch.observe(box.current!);
    return () => watch.disconnect();
  }, []);
  const drawn = useDraw(id, JSON.stringify(series.map((s) => s.points)));
  const points = series.flatMap((s) => s.points);
  const days = [...points.map((p) => p[0]), ...bands.flatMap((b) => [b.from, b.to])].sort();
  const first = days[0],
    last = days.at(-1)!;
  const top = bands.length ? 56 : 8;
  const amounts = points.map((p) => p[1]);
  const lines = scale(Math.max(...amounts), Math.min(...amounts));
  const [low, high] = [lines[0], lines.at(-1)!];
  const long = Math.max(between(first, last), 1);
  const x = (day: string) => LEFT + (between(first, day) / long) * (width - LEFT - 8);
  const y = (cents: number) => top + ((high - cents) / (high - low)) * (height - top - BOTTOM);
  /** The middle of a day, where a day has a width. */
  const mid = (day: string) => x(day) + (cells ? (width - LEFT - 8) / long / 2 : 0);
  const path = (s: Series) =>
    s.points.map(([d, c], i) => (i === 0 ? `M${x(d)} ${y(c)}` : s.step ? `H${x(d)}V${y(c)}` : `L${x(d)} ${y(c)}`)).join("");
  const point = (e: React.PointerEvent) => {
    const px = e.clientX - box.current!.getBoundingClientRect().left;
    const n = (cells ? Math.floor : Math.round)(((px - LEFT) / (width - LEFT - 8)) * long);
    const day = new Date(Date.parse(first) + Math.min(Math.max(n, 0), cells ? long - 1 : long) * 86_400_000).toISOString().slice(0, 10);
    setAt(day);
  };
  const told = at ? series.map((s) => [s, value(s, at)] as const).filter(([, v]) => v !== null) : [];
  return (
    <div ref={box} className="relative" style={{ height }} onPointerMove={point} onPointerLeave={() => setAt(null)}>
      {bands.map((b) => {
        const wide = x(b.to) - x(b.from);
        const narrow = wide < 116;
        const small = wide < 70 ? "text-[12px]" : "text-[14px]";
        return (
          <button
            key={b.from}
            type="button"
            data-flat=""
            aria-pressed={b.on}
            aria-label={`${b.title}, ${b.bad ? `${b.bad} short` : b.text}${b.guess ? ", guess" : ""}`}
            onClick={b.press}
            className={`absolute top-0 flex flex-col overflow-hidden border-l border-line pt-0.5 text-left whitespace-nowrap focus-visible:-outline-offset-2 ${wide < 70 ? "px-px" : "px-2"} ${b.on ? "bg-row" : "wipe [--wipe:var(--color-row)]"}`}
            style={{ left: x(b.from), width: wide, height: height - BOTTOM }}
          >
            <span className={`block truncate font-semibold ${narrow ? small : ""}`}>{narrow ? b.short : b.title}</span>
            <span className={`block truncate ${small} ${b.bad ? "font-semibold text-alert" : "text-mid"}`}>
              {b.bad ? (narrow ? "Short" : `${b.bad} short`) : b.text + (b.guess ? (narrow ? "?" : ", guess") : "")}
            </span>
          </button>
        );
      })}
      <svg role="img" aria-label={label} className="pointer-events-none absolute inset-0 size-full overflow-visible text-[13px]">
        {lines.map((v) => (
          <g key={v}>
            <line x1={LEFT} x2={width - 8} y1={y(v)} y2={y(v)} className="stroke-line" />
            <text x={0} y={y(v) + 4} className="fill-mid">
              {about(v)}
            </text>
          </g>
        ))}
        {ticks.map(([d, t]) => (
          <text key={d} x={mid(d)} y={height - 4} textAnchor={mid(d) > width - 24 ? "end" : "middle"} className="fill-mid">
            {t}
          </text>
        ))}
      </svg>
      <svg ref={drawn} aria-hidden className="pointer-events-none absolute inset-0 size-full overflow-visible">
        {series.map((s) => (
          <g key={s.name}>
            {s.area && s.points.length > 1 && (
              <path
                d={`M${x(s.points[0][0])} ${y(0)}${s.points
                  .map(([d, c], i) => (s.step && i ? `H${x(d)}V${y(c)}` : `L${x(d)} ${y(c)}`))
                  .join("")}L${x(s.points.at(-1)![0])} ${y(0)}Z`}
                className="fill-ink opacity-[0.09]"
              />
            )}
            <path
              d={path(s)}
              className={`fill-none stroke-2 ${s.look ? "stroke-bar" : "stroke-ink"}`}
              strokeDasharray={s.look === "dash" ? "5 4" : undefined}
              strokeLinejoin="round"
            />
          </g>
        ))}
        {at && told.length > 0 && (
          <g>
            <line style={to(mid(at), 0)} className="glides stroke-ink" y1={top} y2={height - BOTTOM} strokeWidth={1} />
            {told.map(([s, v]) => (
              <circle key={s.name} style={to(mid(at), y(v!))} r={4} className="glides fill-ink stroke-white stroke-2" />
            ))}
          </g>
        )}
      </svg>
      {at && told.length > 0 && (
        <div
          className="glides pointer-events-none absolute left-0 z-10 rounded bg-ink px-2.5 py-1.5 text-[13px] leading-[18px] whitespace-nowrap text-white"
          style={{ top, transform: `translateX(${mid(at)}px) translateX(${mid(at) > width / 2 ? "calc(-100% - 10px)" : "10px"})` }}
        >
          <span className="block">{monthDay(at) + (long > 330 ? ` ${at.slice(0, 4)}` : "")}</span>
          {told.map(([s, v]) => (
            <span key={s.name} className="block font-semibold">
              {series.length > 1 && `${s.name} `}
              {about(v!)}
            </span>
          ))}
        </div>
      )}
    </div>
  );
};

export const Legend = ({ of }: { of: Series[] }) => (
  <div className="flex flex-wrap gap-x-5 gap-y-1 text-[14px] text-mid">
    {of.map((s) => (
      <span key={s.name} className="flex items-center gap-1.5">
        <svg aria-hidden viewBox="0 0 18 4" className="h-1 w-[18px]">
          <path
            d="M0 2H18"
            className={`stroke-2 ${s.look ? "stroke-bar" : "stroke-ink"}`}
            strokeDasharray={s.look === "dash" ? "5 3" : undefined}
          />
        </svg>
        {s.name}
      </span>
    ))}
  </div>
);
