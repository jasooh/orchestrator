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
