import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import type { Page } from "playwright";
import { semester, startBench, type Bench } from "./bench.ts";
import { box, fill, PIN } from "./purse.ts";

let bench: Bench;
before(async () => {
  bench = await startBench();
  await bench.seed(semester());
  await bench.call("forget_money");
  await fill(bench);
});
after(() => bench.stop());

const nav = (page: Page, name: string) => page.getByRole("navigation").getByRole("button", { name }).click();
/** Every text that an element had from now on. */
const watch = (page: Page, css: string) =>
  page.evaluate((css) => {
    const w = window as any;
    w.texts = [];
    const look = () => {
      const now = document.querySelector(css)?.textContent;
      if (now && w.texts.at(-1) !== now) w.texts.push(now);
      w.looking = requestAnimationFrame(look);
    };
    cancelAnimationFrame(w.looking);
    look();
  }, css);
const texts = (page: Page) => page.evaluate(() => (window as any).texts as string[]);
/** Until nothing moves any more, and nothing of it is left. */
const quiet = (page: Page) =>
  page.waitForFunction(
    () => !document.querySelector("[data-moving]") && document.getAnimations().every((a) => a.playState !== "running"),
    undefined,
    { timeout: 3000 },
  );
/** Notices one that is there for a moment only. */
const came = (page: Page, kind: string) =>
  page.evaluate((css) => {
    const w = window as any;
    w.came = false;
    const look = () => (document.querySelector(css) ? (w.came = true) : requestAnimationFrame(look));
    look();
  }, `[data-moving=${kind}]`);
const unlock = async (page: Page) => {
  await bench.call("shut_money");
  await nav(page, "Money");
  await page.getByLabel("PIN", { exact: true }).fill(PIN);
  await page.keyboard.press("Enter");
  await box(page, "Accounts").waitFor();
};

for (const phone of [false, true])
  test(`the diagonal sweeps over the screen, and the next one is there at once${phone ? ", on the phone" : ""}`, async () => {
    const { page, wrong } = await bench.open({ motion: true, phone });
    await quiet(page);
    await nav(page, "School");
    const during = await page.evaluate(() => ({
      moving: document.querySelectorAll("[data-moving]").length,
      title: document.querySelector("#root h1")!.textContent,
      // The old one lies over all of the new one.
      covered:
        document.querySelector("[data-moving=screen]")!.getBoundingClientRect().bottom >=
        document.querySelector("#root main")!.getBoundingClientRect().bottom,
    }));
    assert.deepEqual(during, { moving: 2, title: "School", covered: true });
    // Again before it is over.
    await nav(page, "Calendar");
    await nav(page, "Today");
    assert.equal(await page.locator("[data-moving=sheet]").count(), 1);
    await quiet(page);
    assert.deepEqual(wrong, []);
  });

test("nothing moves if the system says so", async () => {
  const { page } = await bench.open();
  await page.evaluate(() => {
    const w = window as any;
    w.moved = 0;
    const real = Element.prototype.animate;
    Element.prototype.animate = function (...a) {
      w.moved++;
      return real.apply(this, a);
    };
    addEventListener("animationstart", () => w.moved++);
    addEventListener("transitionrun", () => w.moved++);
  });
  await nav(page, "School");
  await unlock(page);
  await page.getByRole("button", { name: "Plan", exact: true }).click();
  await page.getByRole("button", { name: "Add", exact: true }).click();
  await page.keyboard.press("Escape");
  assert.equal(await page.getByRole("dialog").count(), 0);
  assert.equal(await page.evaluate(() => (window as any).moved), 0);
});

test("a figure counts up once, and then only from what it was", async () => {
  const { page, wrong } = await bench.open({ motion: true });
  const figure = "[aria-label='Left to spend'] .big";
  await bench.call("shut_money");
  await nav(page, "Money");
  await page.getByLabel("PIN", { exact: true }).fill(PIN);
  await watch(page, figure);
  await page.keyboard.press("Enter");
  await box(page, "Accounts").waitFor();
  await quiet(page);
  await page.waitForTimeout(500);
  const first = await texts(page),
    final = first.at(-1)!;
  assert.ok(first.length > 4, first.join());
  assert.match(final, /^\$\d/);

  await nav(page, "Today");
  await watch(page, figure);
  await nav(page, "Money");
  await box(page, "Accounts").waitFor();
  await page.waitForTimeout(600);
  assert.deepEqual(await texts(page), [final]);

  await page.getByLabel("Price", { exact: true }).fill("20");
  await watch(page, figure);
  await page.getByRole("button", { name: "Add to spending" }).click();
  await page.waitForFunction((f) => document.querySelector("[aria-label='Left to spend'] .big")!.textContent !== f, final);
  await page.waitForTimeout(600);
  const number = (t: string) => +t.replace(/[^\d]/g, "");
  const then = await texts(page);
  assert.ok(number(then.at(-1)!) < number(final));
  assert.ok(
    then.every((t) => number(t) <= number(final) && number(t) >= number(then.at(-1)!)),
    then.join(),
  );
  await page.getByRole("button", { name: "Undo" }).click();
  await page.waitForFunction((f) => document.querySelector("[aria-label='Left to spend'] .big")!.textContent === f, final);

  // Locked and opened again it stands still: nothing of Money is remembered.
  await page.getByRole("button", { name: "Lock", exact: true }).click();
  await page.getByLabel("PIN", { exact: true }).fill(PIN);
  await watch(page, figure);
  await page.keyboard.press("Enter");
  await box(page, "Accounts").waitFor();
  await page.waitForTimeout(600);
  assert.deepEqual(await texts(page), [final]);
  assert.deepEqual(wrong, []);
});

test("what is paid slides out of the list, and comes back", async () => {
  const { page, wrong } = await bench.open({ motion: true });
  await unlock(page);
  await quiet(page);
  const bills = box(page, "Bills and income"),
    ticks = bills.getByRole("checkbox");
  const many = await ticks.count();
  const spotify = bills.getByRole("checkbox", { name: /^Spotify/ }).first();
  await came(page, "row");
  await spotify.click();
  await page.waitForFunction(() => (window as any).came);
  // What slides out can't be pressed or read out any more.
  assert.equal(await ticks.count(), many - 1);
  await quiet(page);
  await page.getByRole("button", { name: "Undo" }).click();
  await spotify.waitFor();
  await quiet(page);
  assert.equal(await ticks.count(), many);
  assert.deepEqual(wrong, []);
});

test("a window that is closing keeps what it said, and takes no more", async () => {
  const { page, wrong } = await bench.open({ motion: true });
  await page.getByRole("button", { name: "Add", exact: true }).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel("Name").fill("Essay");
  await quiet(page);
  // Enter twice, the second time while it closes.
  await page.evaluate(() => {
    const form = document.querySelector<HTMLFormElement>("[role=dialog] form")!;
    const w = window as any;
    w.seen = [];
    new MutationObserver(() => {
      const d = document.querySelector<HTMLElement>("[role=dialog][data-state=closed]");
      if (d) w.seen.push([d.inert, d.querySelector("h2")!.textContent, !!d.querySelector("form")]);
    }).observe(document.body, { subtree: true, attributes: true, childList: true });
    form.requestSubmit();
  });
  await dialog.waitFor({ state: "detached" });
  const seen = await page.evaluate(() => (window as any).seen);
  assert.deepEqual(seen[0], [true, "Add", true]);
  const { entries } = await bench.call("saved");
  assert.equal(entries.filter((e) => e.title === "Essay").length, 1);

  await page.getByRole("button", { name: "Quiz 3", exact: true }).first().click();
  await quiet(page);
  await page.evaluate(() => ((window as any).seen = []));
  await page.keyboard.press("Escape");
  await dialog.waitFor({ state: "detached" });
  assert.deepEqual((await page.evaluate(() => (window as any).seen))[0], [true, "STAT 231", true]);
  assert.deepEqual(wrong, []);
});

test("a quick tap says on its button that it was added", async () => {
  await bench.call("set_buttons", { buttons: [{ name: "Coffee", cents: 300, category: "Food" }] });
  const { page, wrong } = await bench.open({ motion: true, phone: true });
  const tap = page.getByRole("region", { name: "Spending" }).getByRole("button").first();
  await came(page, "tick");
  await tap.click();
  await page.waitForFunction(() => (window as any).came);
  await page.getByText(/Coffee.* added/).waitFor();
  await quiet(page);
  assert.deepEqual(wrong, []);
});

test("everything that can be pressed answers the mouse", async () => {
  await bench.call("shut_money");
  // Without motion, so that it is there at once.
  const { page, wrong } = await bench.open();
  /** How it and all in it looks. */
  const look = (n: number) =>
    page.evaluate((n) => {
      const it = document.querySelector(`[data-n="${n}"]`)!,
        e = it.closest("[data-box]") ?? it;
      return [e, ...e.querySelectorAll("*")]
        .map((x) => {
          const s = getComputedStyle(x);
          return [
            s.color,
            s.borderColor,
            s.backgroundPosition,
            s.backgroundSize,
            s.backgroundColor,
            s.textDecoration,
            s.textUnderlineOffset,
            s.translate,
            s.scale,
            s.rotate,
          ].join();
        })
        .join("|");
    }, n);
  const dull: string[] = [];
  const all = async (where: string) => {
    const names = await page.evaluate(() => {
      for (const e of document.querySelectorAll("[data-n]")) e.removeAttribute("data-n");
      const css =
        "button:not(:disabled):not([aria-pressed=true]):not([aria-current]):not([tabindex='-1']), [role=slider], input:not([type=hidden]), select";
      return [...document.querySelectorAll<HTMLElement>(css)]
        .filter((e) => e.checkVisibility() && !e.closest("[inert]"))
        .map((e, n) => ((e.dataset.n = String(n)), e.ariaLabel || e.textContent || e.tagName));
    });
    assert.ok(names.length > 2, where);
    for (const [n, name] of names.entries()) {
      const e = page.locator(`[data-n="${n}"]`);
      await page.mouse.move(0, 0);
      const before = await look(n);
      await e.evaluate((e) => e.scrollIntoView({ block: "center" }));
      await e.hover({ force: true });
      if ((await look(n)) === before) dull.push(`${where}: ${name}`);
    }
  };
  for (const name of ["Today", "School", "Calendar", "Relationship", "Settings"]) {
    await nav(page, name);
    await all(name);
  }
  await nav(page, "Money");
  await page.getByLabel("PIN", { exact: true }).fill(PIN);
  await page.keyboard.press("Enter");
  await box(page, "Accounts").waitFor();
  for (const name of ["Overview", "Plan", "Savings", "Debt", "Bills"]) {
    await page.getByRole("button", { name, exact: true }).click();
    await all(`Money, ${name}`);
  }
  assert.deepEqual(dull, []);
  assert.deepEqual(wrong, []);
  await page.close();
});

test("the fill of a button slides in, and a finger leaves none", async () => {
  const { page } = await bench.open({ motion: true });
  const add = page.getByRole("button", { name: "Add", exact: true });
  await add.hover();
  const moving = await add.evaluate((e) => e.getAnimations().map((a) => (a as CSSTransition).transitionProperty));
  assert.ok(
    moving.some((p) => p.startsWith("background-position")),
    moving.join(),
  );
  await page.close();
  const phone = await bench.open({ motion: true, phone: true });
  assert.equal(await phone.page.evaluate(() => matchMedia("(hover: hover)").matches), false);
  await phone.page.close();
});

test("a motion that is interrupted goes on from where it is", async () => {
  await bench.call("shut_money");
  const { page } = await bench.open({ motion: true });
  await page.waitForTimeout(600);
  /** Where the sheet is before and after another screen is opened `ms` into the sweep. */
  const twice = (ms: number, first: string, second: string) =>
    page.evaluate(
      async ([ms, first, second]) => {
        const press = (name: unknown) =>
          [...document.querySelectorAll<HTMLElement>("nav button")].find((b) => b.textContent === name)!.click();
        const sheets = () => [...document.querySelectorAll("[data-moving=sheet]")];
        press(first);
        for (const a of document.getAnimations()) (a.pause(), (a.currentTime = ms as number));
        const before = sheets()[0].getBoundingClientRect().left;
        press(second);
        const now = sheets();
        const r = { jump: Math.round(Math.abs(now[0].getBoundingClientRect().left - before)), sheets: now.length };
        for (const a of document.getAnimations()) a.finish();
        await new Promise((r) => setTimeout(r, 700));
        return { ...r, left: sheets().length, title: document.querySelector("#root h1")!.textContent };
      },
      [ms, first, second],
    );
  assert.deepEqual(await twice(80, "school", "relationship"), { jump: 0, sheets: 1, left: 0, title: "Relationship" });
  assert.deepEqual(await twice(230, "calendar", "school"), { jump: 0, sheets: 1, left: 0, title: "School" });

  await nav(page, "Money");
  await page.getByLabel("PIN", { exact: true }).fill(PIN);
  await page.keyboard.press("Enter");
  await box(page, "Accounts").waitFor();
  await page.waitForTimeout(700);
  const jump = await page.evaluate(async () => {
    const drawn = () => new Promise((r) => setTimeout(r));
    const group = document.querySelector("main [role=group]")!;
    const press = (name: string) => [...group.querySelectorAll("button")].find((b) => b.textContent === name)!.click();
    const thumb = () => group.querySelector("span[aria-hidden]")!;
    press("Bills");
    await drawn();
    const a = thumb().getAnimations()[0];
    a.pause();
    a.currentTime = 60;
    const before = thumb().getBoundingClientRect();
    press("Plan");
    await drawn();
    const now = thumb().getBoundingClientRect();
    return Math.round(Math.abs(now.left - before.left) + Math.abs(now.width - before.width));
  });
  assert.ok(jump <= 1, `${jump}`);
  await page.close();
});
