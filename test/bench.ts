// Opens the built app in a browser, with the real Rust side and SQLite behind
// it. Only the websites and the sign-in windows are made up.
import { spawn } from "node:child_process";
import { readFile } from "node:fs/promises";
import { createServer } from "node:http";
import { extname, join } from "node:path";
import { createRequire } from "node:module";
import type { Grade, Saved } from "../src/api.ts";

// Found also where it is installed for every project.
const { chromium } = createRequire(import.meta.url)("playwright") as typeof import("playwright");

const root = join(import.meta.dirname, "..");
type When = { day: string; time?: string; until?: string };
export type Item = {
  source: "LearnDropbox" | "Outline" | "Crowdmark" | "Odyssey";
  course: string;
  title: string;
  when?: When;
  closes?: When;
  says?: string;
  worth?: string;
  test?: boolean;
  room?: string;
  seat?: string;
  submitted?: boolean;
  /** Which of several outlines it is in. */
  outline?: string;
};
type Trouble = { part: string; problem: string };
export type Sites = {
  courses: string[];
  names?: Record<string, string>;
  items: Item[];
  lines?: Record<string, string[]>;
  no_outline?: string[];
  no_dates?: string[];
  several?: Record<string, { id: string; label: string }[]>;
  problems?: Trouble[];
  failing?: Record<string, Trouble[]>;
  newer?: string;
  grades?: Partial<Grade>[];
  posts?: Record<string, { text: string; from: string; posted?: string }[]>;
  files?: Record<string, { id: number; title: string; changed: null; lines: string[]; unreadable: boolean }[]>;
  meetings?: Record<
    string,
    { section: string; kind: string; days: number[]; dates: [string, string][]; from: string; until: string; room: string | null }[]
  >;
};

/** "02-05", "02-05 23:59" or "02-05 14:30-15:20", in 2027. */
export function on(text: string): When {
  const [day, times = ""] = text.split(" "),
    [time, until] = times.split("-");
  return { day: `2027-${day}`, ...(time && { time }), ...(until && { until }) };
}

/** Something announced on February 2. */
export const post = (text: string) => ({ text, from: "Announcement, Feb 2", posted: "2027-02-02" });

export async function startBench() {
  const child = spawn("cargo", ["test", "--quiet", "-p", "planner", "--lib", "bench::bench", "--", "--ignored", "--nocapture"], {
    cwd: root,
    stdio: ["pipe", "pipe", "inherit"],
  });
  const port = await new Promise<string>((done, fail) => {
    let said = "";
    child.stdout.on("data", (d) => {
      said += d;
      const m = /bench on (\d+)/.exec(said);
      if (m) done(m[1]);
    });
    child.on("exit", () => fail(new Error(`The Rust side didn't start: ${said}`)));
  });
  const ask = async (name: string, args: unknown = {}) =>
    (await (await fetch(`http://127.0.0.1:${port}`, { method: "POST", body: JSON.stringify({ name, args }) })).json()) as {
      ok?: unknown;
      error?: { reason: string };
    };
  const call = async <T = Saved>(name: string, args: unknown = {}): Promise<T> => {
    const { ok, error } = await ask(name, args);
    if (error) throw new Error(`${name}: ${JSON.stringify(error)}`);
    return ok as T;
  };

  const { csp } = JSON.parse(await readFile(join(root, "src-tauri/tauri.conf.json"), "utf8")).app.security;
  const types: Record<string, string> = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".woff2": "font/woff2" };
  const server = createServer(async (request, reply) => {
    const file = request.url === "/" ? "/index.html" : request.url!;
    const body = await readFile(join(root, "dist", file)).catch(() => undefined);
    reply.writeHead(body ? 200 : 404, { "content-type": types[extname(file)] ?? "text/plain", "content-security-policy": csp }).end(body);
  }).listen(0, "127.0.0.1");
  await new Promise((r) => server.once("listening", r));
  const url = `http://127.0.0.1:${(server.address() as { port: number }).port}/`;
  // With real scrollbars, which take their width from the page on Windows.
  const browser = await chromium.launch({ ignoreDefaultArgs: ["--hide-scrollbars"] });

  type Look = {
    now?: string;
    width?: number;
    height?: number;
    motion?: boolean;
    agent?: string;
    scale?: number;
    zone?: string;
    phone?: boolean;
  };
  /** What went wrong on a page: errors, and anything the CSP blocked. */
  const open = async ({
    now = "2027-02-04T14:10:00-05:00",
    phone,
    width = phone ? 412 : 1360,
    height = phone ? 860 : 850,
    motion,
    agent = phone ? "Mozilla/5.0 (Linux; Android 15) AppleWebKit/537.36 Chrome/140.0 Mobile" : undefined,
    scale,
    zone = "Asia/Tokyo",
  }: Look = {}) => {
    const context = await browser.newContext({
      viewport: { width, height },
      reducedMotion: motion ? "no-preference" : "reduce",
      timezoneId: zone,
      deviceScaleFactor: scale,
      userAgent: agent,
      ...(phone && { hasTouch: true, isMobile: true }),
    });
    const page = await context.newPage(),
      wrong: string[] = [];
    page.setDefaultTimeout(5000);
    page.on("pageerror", (e) => wrong.push(String(e.stack ?? e)));
    page.on("console", (m) => {
      if (m.type() === "error" || m.type() === "warning") wrong.push(m.text());
    });
    await page.clock.setFixedTime(new Date(now));
    await page.exposeFunction("bench", ask);
    await page.addInitScript(() => {
      const w = window as any,
        calls: unknown[][] = [],
        heard = new Map<string, number>(),
        back = new Map<number, (x: unknown) => void>();
      let last = 0,
        stop = () => {};
      // The tests set these to hold up or change what the app gets.
      w.fake = { calls, signIn: {}, slow: 0, before: undefined };
      // As if the background did something.
      w.fake.tell = (event: string, payload: unknown) => back.get(heard.get(event)!)!({ event, id: 1, payload });
      w.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
      w.__TAURI_INTERNALS__ = {
        metadata: { currentWindow: { label: "main" }, currentWebview: { label: "main" } },
        transformCallback: (f: (x: unknown) => void) => {
          back.set(++last, f);
          return last;
        },
        invoke: async (name: string, args: any) => {
          calls.push([name, args]);
          if (name === "plugin:event|listen") {
            heard.set(args.event, args.handler);
            return ++last;
          }
          if (name === "plugin:barcode-scanner|scan") return typeof w.fake.scan === "function" ? w.fake.scan() : { content: w.fake.scan };
          if (name === "plugin:barcode-scanner|request_permissions") return { camera: w.fake.camera ?? "granted" };
          if (name === "plugin:barcode-scanner|cancel") return w.fake.stopScan?.();
          if (name.startsWith("plugin:")) return null;
          if (name === "finger" && !w.fake.finger) return false;
          if (name === "unlock_with_finger" && !(await w.fake.finger?.())) throw { reason: "Locked" };
          if (["open_site", "show_sign_in", "disconnect", "open_at_login"].includes(name)) return null;
          if (name === "finish_setup") return true;
          // Both end a check that is running.
          if (name === "sign_in" || name === "check") stop();
          if (name === "cancel_sign_in") {
            w.fake.cancel?.();
            return null;
          }
          if (name === "sign_in")
            return typeof w.fake.signIn[args.site] === "function" ? w.fake.signIn[args.site]() : (w.fake.signIn[args.site] ?? true);
          const { ok, error } = w.fake.fail?.[name] ? { ok: null, error: w.fake.fail[name] } : await w.bench(name, args);
          if (error) throw error;
          if (name === "options") return { ...ok, refused: !!w.fake.refused };
          if (name !== "check") return ok;
          const stopped = new Promise((_, fail) => (stop = () => fail({ reason: "Stopped" })));
          stopped.catch(() => {});
          for (const payload of ok.events) {
            if (w.fake.slow) await new Promise((r) => setTimeout(r, w.fake.slow));
            back.get(heard.get("progress")!)!({ event: "progress", id: 1, payload });
          }
          await Promise.race([w.fake.before, stopped]);
          return ok.checked;
        },
      };
    });
    await page.goto(url);
    return { page, wrong };
  };

  /** A planner that has been set up, and checked once for each state of the sites. */
  const seed = async (...states: Sites[]) => {
    await call("bench_reset");
    for (const [n, sites] of states.entries()) {
      await call("bench_sites", sites);
      // The last check is at 2:10 pm of February 4, and each other a day before the next.
      await call("bench_now", new Date(Date.parse("2027-02-04T19:10:00Z") - (states.length - 1 - n) * 86_400_000).toISOString());
      if (n === 0) {
        await call("include_crowdmark", { include: true });
        await call("semesters", { replace: false });
        await call("choose_semester", { term: "1271", courses: {} });
      }
      await call("check", { missing: false, only: null });
    }
    return call("saved");
  };
  const stop = async () => {
    await browser.close();
    server.close();
    child.stdin.end();
  };
  return { ask, call, seed, open, stop };
}
export type Bench = Awaited<ReturnType<typeof startBench>>;

const every: [string, string][] = [
  ["2027-01-05", "2027-02-12"],
  ["2027-02-22", "2027-04-06"],
];
/** A made-up semester, as it is on February 4. */
export const semester = (): Sites => ({
  courses: ["CS 241", "MATH 239", "PHYS 121", "STAT 231"],
  items: [
    { source: "LearnDropbox", course: "STAT 231", title: "Quiz 3", when: on("02-04 23:59"), worth: "4%" },
    { source: "LearnDropbox", course: "CS 241", title: "A3", when: on("02-05 23:59"), worth: "8%" },
    { source: "LearnDropbox", course: "PHYS 121", title: "Lab 2", when: on("02-09 17:00"), worth: "2%" },
    {
      source: "Odyssey",
      course: "MATH 239",
      title: "Midterm",
      when: on("02-10 19:00-20:50"),
      test: true,
      room: "MC 4021",
      seat: "112",
      worth: "30%",
    },
    { source: "Outline", course: "CS 241", title: "Project proposal", when: on("02-12 23:59"), worth: "5%" },
    { source: "LearnDropbox", course: "STAT 231", title: "Quiz 4", when: on("02-16 23:59"), worth: "4%" },
    { source: "Crowdmark", course: "MATH 239", title: "Assignment 5", when: on("02-18 17:00"), worth: "3%" },
    { source: "Odyssey", course: "STAT 231", title: "Midterm", when: on("03-03 19:00-20:30"), test: true, worth: "25%" },
    { source: "Outline", course: "STAT 231", title: "Final", when: on("04-15 09:00"), test: true, worth: "50%" },
    { source: "Outline", course: "CS 241", title: "Group contract", says: "Early in the term, with your group", worth: "1%" },
  ],
  lines: { "PHYS 121": ["Reading log is due the week of February 22"] },
  posts: {},
  grades: [
    { id: "1", course: "STAT 231", title: "Quiz 1", shown: "8.2 / 10", percent: 82, weight: 4 },
    { id: "2", course: "STAT 231", title: "Quiz 2", shown: "7.4 / 10", percent: 74, weight: 4 },
    { id: "3", course: "CS 241", title: "A1", shown: "84 %", percent: 84, weight: 8 },
    { id: "4", course: "MATH 239", title: "Assignment 1", shown: "71 %", percent: 71, weight: 3 },
    { id: "5", course: "PHYS 121", title: "Lab 1", shown: "88%", percent: 88, weight: 2 },
  ],
  meetings: {
    "CS 241": [{ section: "001", kind: "LEC", days: [2, 4], dates: every, from: "14:30", until: "15:50", room: "MC 4045" }],
    "PHYS 121": [{ section: "001", kind: "LEC", days: [2, 4], dates: every, from: "10:00", until: "11:20", room: "DC 1351" }],
    "MATH 239": [{ section: "001", kind: "LEC", days: [1, 3, 5], dates: every, from: "09:30", until: "10:20", room: "MC 4021" }],
    "STAT 231": [{ section: "001", kind: "LEC", days: [1, 3, 5], dates: every, from: "11:30", until: "12:20", room: "STC 1012" }],
  },
});

/** The same one with a missing outline, one without dates, and two of MATH 239. */
export const outlined = (): Sites => {
  const s = semester();
  const outline = (n: number) => `/viewer/view/a${n}`;
  return {
    ...s,
    no_outline: ["CS 241"],
    no_dates: ["PHYS 121"],
    several: {
      "MATH 239": [
        { id: outline(1), label: "Section 001, Made Up" },
        { id: outline(2), label: "Section 002, Some One" },
      ],
    },
    items: [
      ...s.items,
      { source: "Outline", course: "MATH 239", title: "Assignment 6", when: on("02-08"), outline: outline(1) },
      { source: "Outline", course: "MATH 239", title: "Assignment 7", when: on("02-09"), outline: outline(2) },
    ],
  };
};

/** The same one with days in doubt, and pages that still have the dates of last year. */
export const doubtful = (): Sites => {
  const s = semester();
  const old = (course: string, title: string, day: string): Item => ({
    source: "LearnDropbox",
    course,
    title,
    when: { day: `2026-${day}`, time: "23:59" },
  });
  return {
    ...s,
    items: [
      ...s.items,
      old("CS 241", "Assignment 4", "02-09"),
      ...["Lab 3", "Lab 4", "Lab 5", "Lab 6"].map((lab) => old("PHYS 121", lab, "02-10")),
      {
        source: "Outline",
        course: "MATH 239",
        title: "Project",
        says: "Section 001 due: Mar 2, 5 pm\nSection 002 due: Mar 4, 5 pm",
      },
      { source: "Outline", course: "PHYS 121", title: "Midterm", test: true, when: on("03-02"), says: "Mar 2 at 7:00", worth: "20%" },
    ],
  };
};

/** The same one with something that only closes, and something late that is still taken. */
export const closing = (): Sites => {
  const s = semester();
  const items: Item[] = [
    { source: "LearnDropbox", course: "PHYS 121", title: "Reflection", closes: on("02-05 23:59"), worth: "5%" },
    { source: "LearnDropbox", course: "STAT 231", title: "Response", when: on("02-03 23:59"), closes: on("02-06 17:00") },
  ];
  return { ...s, items: [...s.items, ...items] };
};

/** The same one a day before: a date, a room and a mark are still to come. */
export const dayBefore = (): Sites => {
  const s = semester();
  s.items = s.items.map((i) =>
    i.title === "A3"
      ? { ...i, when: on("02-03 23:59") }
      : i.title === "Midterm" && i.course === "MATH 239"
        ? { ...i, room: undefined, seat: undefined }
        : i,
  );
  s.grades = s
    .grades!.filter((g) => g.title !== "Lab 1")
    .concat({ id: "0", course: "PHYS 121", title: "Lab 0", shown: "Pass", percent: null, weight: null });
  return s;
};
