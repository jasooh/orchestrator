import { Component, createElement, useLayoutEffect, useRef, useState, type ReactNode, type RefObject } from "react";
import { phone } from "./phone.ts";

// All that moves. It never holds anything up: what is new is there at once, and
// only what is seen of it follows.

/** Starts at once and settles softly. */
const OUT = "cubic-bezier(0.2, 0.8, 0.2, 1)";
/** Goes a little too far first. */
const SPRING = "cubic-bezier(0.3, 1.6, 0.5, 1)";
const SWEEP = 400,
  /** Until then the old screen is covered. */
  COVERED = 150,
  DRAW = 450,
  CHANGE = 320;

/** Whether the system asks for no motion. */
export const still = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
const time = () => Number(document.timeline.currentTime ?? 0);

/** When the sweep uncovers what is below it. */
let uncovered = 0;
const delay = () => Math.max(0, uncovered - time());

/** Where a motion has brought it by now. */
const shift = (e: Element) => new DOMMatrix(getComputedStyle(e).transform);

/** A copy that is only looked at. */
const copy = (of: HTMLElement, kind: string) => {
  const c = of.cloneNode(true) as HTMLElement;
  c.inert = true;
  c.ariaHidden = "true";
  c.dataset.moving = kind;
  for (const e of [c, ...c.querySelectorAll("[id], [data-day], [data-back], [data-bar]")]) {
    for (const name of ["id", "data-day", "data-back", "data-bar"]) e.removeAttribute(name);
  }
  return c;
};
/** Takes it away when it is over, also if the window is hidden meanwhile. */
const gone = (e: HTMLElement, after: number) => void setTimeout(() => e.remove(), after);

const SLANT = 460,
  LEAN = 82;
/** The diagonal goes over the screen and back. To be called before it changes. */
export const sweep = () => {
  const main = document.querySelector<HTMLElement>("#root main");
  if (still() || !main) return;
  const before = document.querySelector("[data-moving=sheet]");
  const at = Number(before?.getAnimations()[0]?.currentTime ?? SWEEP);
  // On its way already, and the new screen is still below it.
  if (at < COVERED) return;
  const start = before ? `translateX(${shift(before).e}px)` : "none";
  for (const e of document.querySelectorAll("[data-moving=sheet], [data-moving=screen]")) e.remove();
  // On the phone with the bar below it, down to the icons.
  const of = phone ? main.parentElement! : main;
  const box = of.getBoundingClientRect();
  const old = copy(of, "screen");
  const nav = phone ? (of.querySelector("nav")?.offsetHeight ?? 0) : 0;
  old.querySelector("nav")?.remove();
  const inner = phone ? old.querySelector<HTMLElement>("main")! : old;
  inner.classList.remove("enter");
  const place = { left: box.left, top: box.top, width: box.width, height: box.height - nav };
  Object.assign(old.style, { position: "fixed", right: "auto", bottom: "auto", zIndex: 5, background: "#fff", pointerEvents: "none" });
  for (const [k, v] of Object.entries(place)) old.style.setProperty(k, `${v}px`);

  const sheet = document.createElement("div");
  sheet.dataset.moving = "sheet";
  sheet.ariaHidden = "true";
  // On the phone it comes from outside.
  const from = phone ? innerWidth : innerWidth - SLANT;
  Object.assign(sheet.style, {
    position: "fixed",
    zIndex: 6,
    top: 0,
    bottom: 0,
    left: `${from}px`,
    width: `${innerWidth + 2 * LEAN}px`,
    background: "var(--color-panel)",
    clipPath: `polygon(${LEAN}px 0, 100% 0, 100% 100%, 0 100%)`,
    pointerEvents: "none",
    willChange: "transform",
  });
  document.body.append(old, sheet);
  inner.scrollTop = main.scrollTop;

  const covers = `translateX(${-from - LEAN}px)`;
  old.animate([{ opacity: 1 }, { opacity: 0 }], { duration: COVERED, easing: "steps(1, end)", fill: "forwards" });
  sheet.animate(
    [
      { transform: start, easing: "cubic-bezier(0.5, 0, 0.9, 0.6)" },
      { transform: covers, offset: (COVERED - 15) / SWEEP },
      { transform: covers, offset: (COVERED + 15) / SWEEP, easing: OUT },
      { transform: "none" },
    ],
    { duration: SWEEP, fill: "forwards" },
  );
  uncovered = time() + COVERED;
  gone(old, SWEEP);
  gone(sheet, SWEEP + 60);
};

/** What each thing was when it was last seen. `null` if that isn't kept. */
const seen = new Map<string, string | null>();
/** What is behind the lock isn't remembered once it is closed. */
export const forget = () => {
  for (const id of seen.keys()) if (id.startsWith("money ")) seen.set(id, null);
};
/** Plays when something is first seen since the app was opened, with `null`, and
 * when it has changed, with what it was. */
const usePlay = (id: string, now: string, play: (was: string | null) => void) =>
  useLayoutEffect(() => {
    const known = seen.has(id),
      was = seen.get(id) ?? null;
    seen.set(id, now);
    if (!still() && (!known || (was !== null && was !== now))) play(known ? was : null);
  }, [id, now]);

const NUMBER = /\d[\d,]*(\.\d+)?/;
const read = (text: string) => {
  const m = NUMBER.exec(text);
  return m ? { n: +m[0].replaceAll(",", ""), after: m[1] ? m[1].length - 1 : 0, rest: text.replace(NUMBER, "") } : null;
};
const sign = (rest: string) => /[−-]/.test(rest);

/** A text with a figure that counts to its value. */
export const Count = ({ id, children: text }: { id: string; children: string }) => {
  const [shown, setShown] = useState<string | null>(null);
  const frame = useRef(0);
  const last = useRef(text);
  if (shown !== null) last.current = shown;
  usePlay(id, text, (was) => {
    const to = read(text),
      // From where it is, if it is on its way.
      from = was === null ? { n: 0, rest: to?.rest ?? "" } : (read(last.current) ?? read(was));
    if (!to || !from || sign(from.rest) !== sign(to.rest) || from.n === to.n) return setShown(null);
    cancelAnimationFrame(frame.current);
    const wait = delay(),
      long = was === null ? DRAW : CHANGE;
    // From its first frame on, as drawing a new screen takes a while.
    let start: number | null = null;
    const step = (first?: unknown) => {
      if (first !== undefined) start ??= time() + wait;
      const t = start === null ? 0 : Math.min(Math.max((time() - start) / long, 0), 1);
      const n = from.n + (to.n - from.n) * (1 - (1 - t) ** 3);
      const digits = { minimumFractionDigits: to.after, maximumFractionDigits: to.after };
      setShown(t < 1 ? text.replace(NUMBER, n.toLocaleString("en-US", digits)) : null);
      if (t < 1) frame.current = requestAnimationFrame(step);
      else last.current = text;
    };
    step();
  });
  useLayoutEffect(() => () => cancelAnimationFrame(frame.current), []);
  return shown ?? text;
};

/** A bar that grows to its part, in percent. */
export const Grow = ({ id, part, className }: { id: string; part: number; className: string }) => {
  const bar = useRef<HTMLElement>(null);
  const moving = useRef<Animation>(null);
  const width = `${part}%`;
  usePlay(id, width, (was) => {
    const e = bar.current!;
    let from = parseFloat(was ?? "0");
    if (moving.current?.playState === "running") from *= shift(e).a;
    moving.current?.cancel();
    if (!part) return;
    moving.current = e.animate([{ transform: `scaleX(${from / part})` }, { transform: "none" }], {
      duration: was === null ? DRAW : CHANGE,
      delay: delay(),
      easing: OUT,
      fill: "backwards",
    });
  });
  return <i ref={bar} className={`block origin-left ${className}`} style={{ width }} />;
};

/** Draws from left to right, for a graph. */
export const useDraw = (id: string, of: string): RefObject<SVGSVGElement | null> => {
  const graph = useRef<SVGSVGElement>(null);
  usePlay(id, of, () => {
    for (const a of graph.current!.getAnimations()) a.cancel();
    graph.current!.animate([{ clipPath: "inset(-8px 100% -8px 0)" }, { clipPath: "inset(-8px -8px -8px 0)" }], {
      duration: DRAW,
      delay: delay(),
      easing: "cubic-bezier(0.4, 0, 0.2, 1)",
      fill: "backwards",
    });
  });
  return graph;
};

/** Comes in from the side that it is on. */
export const useSlide = <T,>(at: T, side: (was: T, now: T) => number) => {
  const box = useRef<HTMLDivElement>(null);
  const last = useRef(at);
  const moving = useRef<Animation>(null);
  useLayoutEffect(() => {
    const was = last.current;
    last.current = at;
    if (was === at || still()) return;
    const e = box.current!;
    // The next one comes before this one is there: it doesn't start over.
    const seen = moving.current?.playState === "running" ? Number(getComputedStyle(e).opacity) : 0;
    moving.current?.cancel();
    const x = (side(was, at) > 0 ? 36 : -36) * (1 - seen);
    moving.current = e.animate(
      [
        { transform: `translateX(${x}px)`, opacity: seen },
        { transform: "none", opacity: 1 },
      ],
      { duration: 260, easing: OUT },
    );
  }, [at]);
  return box;
};

type Lies = { left: number; width: number };
const thumbs = new WeakMap<Element, { from: Lies; to: Lies; moving?: Animation }>();
/** Where the last one is by now. */
const reached = ({ from, to, moving }: { from: Lies; to: Lies; moving?: Animation }) => {
  const part = moving?.effect?.getComputedTiming().progress ?? 1;
  return { left: from.left + (to.left - from.left) * part, width: from.width + (to.width - from.width) * part };
};
/** Lies behind the chosen one of a group, and glides there from the last. */
export const Thumb = ({ className }: { className: string }) => {
  const box = useRef<HTMLSpanElement>(null);
  useLayoutEffect(() => {
    const e = box.current!,
      group = e.closest("[role=group]")!;
    const { left, width } = e.getBoundingClientRect(),
      last = thumbs.get(group),
      to = { left, width },
      from = last && !still() ? reached(last) : to;
    const moving =
      from === to
        ? undefined
        : e.animate(
            [{ transform: `translateX(${from.left - left}px) scaleX(${from.width / width})` }, { transform: "translateX(0) scaleX(1)" }],
            {
              duration: 240,
              easing: OUT,
            },
          );
    thumbs.set(group, { from, to, moving });
  }, []);
  return <span ref={box} aria-hidden className={`absolute inset-0 -z-10 origin-left ${className}`} />;
};

/** A short jump, such as of an icon that is chosen. */
export const pop = (e: Element | null | undefined) =>
  still() || e?.animate([{ transform: "scale(0.7)" }, { transform: "scale(1)" }], { duration: 300, easing: SPRING });
export const usePop = (id: string, now: string, on: boolean): RefObject<SVGSVGElement | null> => {
  const e = useRef<SVGSVGElement>(null);
  useLayoutEffect(() => {
    if (!on) return;
    const was = seen.get(id);
    seen.set(id, now);
    if (was && was !== now) pop(e.current);
  }, [on]);
  return e;
};
/** As a bell does. */
export const ring = (e: Element | null) =>
  still() ||
  e?.animate(
    [0, 18, -14, 9, -5, 0].map((d) => ({ transform: `rotate(${d}deg)` })),
    { duration: 420, easing: "ease-in-out" },
  );
/** No, that isn't it. */
export const shake = (e: Element | null) =>
  still() ||
  e?.animate(
    [0, -9, 8, -6, 4, 0].map((x) => ({ transform: `translateX(${x}px)` })),
    { duration: 320, easing: "ease-in-out" },
  );
/** The shackle goes up before the lock is gone. */
export const unlocking = async (shackle: Element | null) => {
  if (still() || !shackle) return;
  shackle.animate([{ transform: "none" }, { transform: "translateY(-3px) rotate(9deg)" }], {
    duration: 190,
    easing: SPRING,
    fill: "forwards",
  });
  await new Promise((r) => setTimeout(r, 200));
};

/** Draws the tick of a box, and not of one that was ticked before. */
export const useTicked = (on: boolean) => {
  const box = useRef<HTMLButtonElement>(null);
  const was = useRef(on);
  useLayoutEffect(() => {
    if (was.current === on) return;
    was.current = on;
    pop(box.current!.firstElementChild);
    if (!still())
      box.current!.querySelector("path")?.animate(
        [
          { strokeDasharray: "1", strokeDashoffset: "1" },
          { strokeDasharray: "1", strokeDashoffset: "0" },
        ],
        {
          duration: 220,
          delay: 60,
          easing: OUT,
          fill: "backwards",
        },
      );
  }, [on]);
  return box;
};

/** A tick behind the diagonal goes over a button that did its work. */
export const confirm = (button: HTMLElement) => {
  if (still() || !button.isConnected) return;
  const over = document.createElement("span");
  over.dataset.moving = "tick";
  over.ariaHidden = "true";
  over.className = "absolute inset-0 flex items-center justify-center bg-ink";
  over.innerHTML = `<svg viewBox="0 0 12 12" class="size-5 fill-none stroke-white stroke-2"><path pathLength="1" d="M2 6.5 4.7 9 10 3"/></svg>`;
  button.append(over);
  const edge = (from: number, to: number) => `polygon(${from}% 0, ${to}% 0, ${to - 20}% 100%, ${from - 20}% 100%)`;
  over.animate(
    [
      { clipPath: edge(0, 0), easing: OUT },
      { clipPath: edge(0, 120), offset: 0.35 },
      { clipPath: edge(0, 120), offset: 0.7, easing: "ease-in" },
      { clipPath: edge(120, 120) },
    ],
    { duration: 700, fill: "forwards" },
  );
  over.querySelector("path")!.animate(
    [
      { strokeDasharray: "1", strokeDashoffset: "1" },
      { strokeDasharray: "1", strokeDashoffset: "0" },
    ],
    {
      duration: 200,
      delay: 140,
      easing: OUT,
      fill: "backwards",
    },
  );
  gone(over, 700);
};

type MovingProps = {
  as?: string;
  /** What comes and goes in it moves too, and not only the rest. */
  rows?: boolean;
  className?: string;
  children?: ReactNode;
  "aria-label"?: string;
};
type Place = { top: number; left: number; width: number; height: number };
/** Its place, and how far it is from it. */
type Seen = Place & { x: number; y: number };
type Before = { width: number; all: Map<Element, Seen> } | null;
const MOST = 6,
  LEAVE = 220;

/** Its parts glide to where they are after a change. */
export class Moving extends Component<MovingProps> {
  box: HTMLElement | null = null;
  places(): Before {
    const box = this.box;
    if (!box || still()) return null;
    const all = new Map<Element, Seen>();
    for (const e of box.children) {
      if (!(e instanceof HTMLElement) || e.dataset.moving) continue;
      const own = e.offsetParent === box;
      const { e: x, f: y } = e.getAnimations().length ? shift(e) : { e: 0, f: 0 };
      all.set(e, {
        x,
        y,
        top: e.offsetTop - (own ? 0 : box.offsetTop + box.clientTop),
        left: e.offsetLeft - (own ? 0 : box.offsetLeft + box.clientLeft),
        width: e.offsetWidth,
        height: e.offsetHeight,
      });
    }
    return { width: box.offsetWidth, all };
  }
  getSnapshotBeforeUpdate() {
    return this.places();
  }
  componentDidUpdate(_: MovingProps, __: unknown, before: Before) {
    const now = before && this.places();
    if (!now || now.width !== before.width) return;
    const added: HTMLElement[] = [];
    for (const [e, at] of now.all) {
      const was = before.all.get(e);
      if (!was) added.push(e as HTMLElement);
      else if (was.top !== at.top || was.left !== at.left)
        e.animate([{ transform: `translate(${was.left - at.left + was.x}px, ${was.top - at.top + was.y}px)` }, { transform: "none" }], {
          duration: CHANGE,
          easing: OUT,
        });
    }
    if (!this.props.rows) return;
    for (const [i, e] of added.entries())
      e.animate(
        [
          { transform: "translateY(-10px)", opacity: 0 },
          { transform: "none", opacity: 1 },
        ],
        {
          duration: 260,
          delay: Math.min(i, MOST) * 25,
          easing: OUT,
          fill: "backwards",
        },
      );
    const left = [...before.all].filter(([e, p]) => !now.all.has(e) && p.height > 0);
    // One in place of another needs no goodbye.
    if (added.length || left.length > MOST) return;
    const box = this.box!;
    // Only for so long, as it would lie over what can be pressed near it.
    if (left.length && getComputedStyle(box).position === "static") {
      box.style.position = "relative";
      setTimeout(() => box.querySelector(":scope > [data-moving]") || (box.style.position = ""), LEAVE + 30);
    }
    for (const [e, { x: _, y: __, ...p }] of left) {
      const c = copy(e as HTMLElement, "row");
      Object.assign(c.style, { position: "absolute", margin: 0, pointerEvents: "none" });
      for (const [k, v] of Object.entries(p)) c.style.setProperty(k, `${v}px`);
      box.append(c);
      c.animate(
        [
          { transform: "none", opacity: 1 },
          { transform: "translateX(56px)", opacity: 0 },
        ],
        {
          duration: LEAVE,
          easing: "cubic-bezier(0.4, 0, 1, 1)",
          fill: "forwards",
        },
      );
      gone(c, LEAVE + 20);
    }
  }
  render() {
    const { as = "div", rows: _, ...rest } = this.props;
    return createElement(as, { ...rest, ref: (e: HTMLElement | null) => void (this.box = e) });
  }
}

/** What was there stays a moment longer, for it to leave. */
export const useLeaving = <T,>(now: T | null, long: number): [shown: T | null, leaving: boolean] => {
  const [last, setLast] = useState<T | null>(now);
  useLayoutEffect(() => {
    if (now !== null) return setLast(now);
    if (still()) return setLast(null);
    const timer = setTimeout(() => setLast(null), long);
    return () => clearTimeout(timer);
  }, [now]);
  return [now ?? last, now === null];
};
