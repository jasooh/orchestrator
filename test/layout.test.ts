import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import type { Page } from "playwright";
import { fill } from "./purse.ts";
import { dayBefore, on, semester, startBench, type Bench } from "./bench.ts";

let bench: Bench;
before(async () => {
  bench = await startBench();
  const full = semester();
  full.problems = [{ part: "Crowdmark", problem: "SignedOut" }];
  full.items.push(
    { source: "Outline", course: "STAT 231", title: "Quiz 4", when: on("02-17") },
    {
      source: "LearnDropbox",
      course: "CS 241",
      title: "Report on the measurements of the second experiment, with every appendix",
      when: on("02-04 20:00"),
    },
  );
  const lecture = full.meetings!["CS 241"][0];
  full.meetings!["CS 241"] = [lecture, { ...lecture, section: "002", days: [1, 3] }];
  await bench.seed(dayBefore(), full);
  await bench.call("set_event", { id: null, day: "2027-02-04", text: "Volleyball with everybody from the residence 7 pm weekly" });
  const today = "2027-02-04";
  for (const [kind, text] of [
    ["date", "Anniversary Jun 12"],
    ["date", "Dinner with both families at the place by the river that is always full Feb 4 7 pm"],
    ["date", "No idea when"],
    ["watch", "Allergic to peanuts"],
    ["watch", "Being late, above all when nobody has said that it will be late, and by how much, and also why"],
  ])
    await bench.call("write_line", { kind, id: null, text, today });
  await fill(bench);
  await bench.call("set_note", { text: "<p><strong>Coffee</strong></p><ul><li><p>Oat milk latte</p></li></ul>" });
});
after(() => bench.stop());

const names = [
  "Today",
  "School",
  "Money",
  "Money, Plan",
  "Money, Savings",
  "Money, Debt",
  "Money, Bills",
  "Calendar",
  "Relationship",
  "Settings",
];
const go = async (page: Page, name: string) => {
  const [screen, tab] = name.split(", ");
  await page.getByRole("navigation").getByRole("button", { name: screen }).click();
  if (tab) await page.getByRole("group", { name: "Show" }).getByRole("button", { name: tab }).click();
};

/** Text that is cut off, though nothing says so with "…", and boxes that stick out. */
const cut = (page: Page) =>
  page.evaluate(() => {
    const bad: string[] = [];
    for (const box of document.querySelectorAll<HTMLElement>("body *")) {
      const { overflowY, borderLeftWidth, borderRightWidth } = getComputedStyle(box);
      const bar = box.offsetWidth - box.clientWidth - parseFloat(borderLeftWidth) - parseFloat(borderRightWidth);
      if (/auto|scroll/.test(overflowY) && bar > 1) bad.push(`${box.tagName} shows a scroll bar`);
    }
    for (const box of [document.documentElement, ...document.querySelectorAll("main, aside")])
      if (box.scrollWidth > box.clientWidth) bad.push(`${box.tagName} scrolls sideways by ${box.scrollWidth - box.clientWidth}`);
    for (const area of document.querySelectorAll("main, aside")) {
      const { left, right } = area.getBoundingClientRect();
      for (const e of area.querySelectorAll<HTMLElement>("*")) {
        const own = [...e.childNodes].some((n) => n.nodeType === 3 && n.textContent!.trim());
        if (!own || e.matches("option")) continue;
        const range = document.createRange();
        range.selectNodeContents(e);
        const r = range.getBoundingClientRect(),
          style = getComputedStyle(e);
        const hides = style.textOverflow === "ellipsis";
        if (!hides && (r.left < left - 1 || r.right > right + 1)) bad.push(`outside: ${e.textContent}`);
        if (!hides && r.width > e.getBoundingClientRect().width + 1) bad.push(`too wide: ${e.textContent}`);
        // What is shortened still has to say something.
        if (hides && e.scrollWidth > e.clientWidth + 1 && e.clientWidth < 38) bad.push(`too short: ${e.textContent} (${e.clientWidth})`);
      }
    }
    // The words of a scale.
    for (const scale of document.querySelectorAll("[data-scale]")) {
      const words = [...scale.children].map((e) => ({ text: e.textContent, ...e.getBoundingClientRect().toJSON() }));
      words.slice(1).forEach((w, n) => w.left < words[n].right + 4 && bad.push(`touching: ${words[n].text} ${w.text}`));
    }
    return bad;
  });

/** Things in one row that lie on each other. */
const overlaps = (page: Page) =>
  page.evaluate(() => {
    const bad: string[] = [];
    const words = [...document.querySelectorAll<HTMLElement>("main *, aside *")].filter(
      (e) =>
        e.checkVisibility() &&
        [...e.childNodes].some((n) => n.nodeType === 3 && n.textContent!.trim()) &&
        !e.closest("[class*=sticky], select"),
    );
    const boxes = words.map((e) => {
      const range = document.createRange();
      range.selectNodeContents(e);
      const r = range.getBoundingClientRect(),
        own = e.getBoundingClientRect();
      const clip = getComputedStyle(e).textOverflow === "ellipsis";
      return { e, left: r.left, right: clip ? Math.min(r.right, own.right) : r.right, top: r.top + 3, bottom: r.bottom - 3 };
    });
    for (const [i, a] of boxes.entries())
      for (const b of boxes.slice(i + 1))
        if (
          !a.e.contains(b.e) &&
          !b.e.contains(a.e) &&
          a.left < b.right - 1 &&
          b.left < a.right - 1 &&
          a.top < b.bottom &&
          b.top < a.bottom
        )
          bad.push(`${a.e.textContent} | ${b.e.textContent}`);
    return bad;
  });

/** Every colour of text against what is behind it, below 4.5 to 1. */
const faint = (page: Page) =>
  page.evaluate(() => {
    const canvas = document.createElement("canvas").getContext("2d", { willReadFrequently: true })!;
    const rgb = (c: string) => {
      canvas.clearRect(0, 0, 1, 1);
      canvas.fillStyle = c;
      canvas.fillRect(0, 0, 1, 1);
      return [...canvas.getImageData(0, 0, 1, 1).data];
    };
    const light = (c: number[]) =>
      c.slice(0, 3).reduce((sum, v, i) => {
        const x = v / 255;
        return sum + [0.2126, 0.7152, 0.0722][i] * (x <= 0.04045 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4);
      }, 0);
    const bad = new Set<string>();
    for (const e of document.querySelectorAll<HTMLElement>("body *")) {
      if (!e.checkVisibility() || !([...e.childNodes].some((n) => n.nodeType === 3 && n.textContent!.trim()) || e.matches("input")))
        continue;
      if (e.closest(":disabled")) continue;
      let back = [255, 255, 255];
      for (let p: HTMLElement | null = e; p; p = p.parentElement) {
        const c = rgb(getComputedStyle(p).backgroundColor);
        if (c[3] > 250) {
          back = c;
          break;
        }
        if (p.tagName === "ASIDE") {
          back = [236, 237, 239];
          break;
        }
      }
      const a = light(rgb(getComputedStyle(e, e.matches("input:placeholder-shown") ? "::placeholder" : null).color)),
        b = light(back);
      const ratio = (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
      if (ratio < 4.5) bad.add(`${ratio.toFixed(2)}: ${e.textContent}`);
    }
    return [...bad];
  });

for (const [width, height] of [
  [1360, 850],
  [1120, 700],
  [1920, 1080],
])
  test(`everything fits in ${width} × ${height}`, async () => {
    const { page, wrong } = await bench.open({ width, height });
    for (const name of names) {
      await go(page, name);
      await page.getByRole("heading").nth(1).waitFor();
      await page.waitForTimeout(150);
      assert.deepEqual(await cut(page), [], `${name} is cut`);
      assert.deepEqual(await overlaps(page), [], `${name} overlaps`);
      assert.deepEqual(await faint(page), [], `${name} is hard to read`);
    }
    assert.deepEqual(wrong, []);
  });

test("a small window shows every spending button, and the names of classes", async () => {
  for (const [width, height] of [
    [1120, 700],
    [1280, 760],
    [1360, 850],
  ]) {
    const { page } = await bench.open({ width, height, now: "2027-02-05T08:00:00-05:00" });
    const spending = page.getByRole("complementary").getByRole("region", { name: "Spending" });
    await spending.getByRole("button").nth(1).waitFor();
    const box = (await spending.boundingBox())!;
    assert.ok(box.y + box.height <= height, `${width} × ${height}: spending ends ${box.y + box.height} px down`);
    // Of the updates there are as many as fit.
    assert.ok((await page.getByRole("complementary").getByRole("listitem").count()) >= 3);
    const rest = page.locator("section").first().getByRole("listitem");
    const names = await rest
      .locator("span:nth-child(3)")
      .evaluateAll((all) => all.map((e) => [e.textContent, e.scrollWidth <= e.clientWidth]));
    assert.deepEqual(names, [
      ["MATH 239 lecture", true],
      ["STAT 231 lecture", true],
      ["A3 due", true],
    ]);
  }
});

test("everything can be reached with the keyboard", async () => {
  const { page } = await bench.open({ width: 1120, height: 700 });
  for (const name of names) {
    await go(page, name);
    await page.waitForTimeout(150);
    const all = await page.evaluate(() => {
      const can = [...document.querySelectorAll<HTMLElement>("button, input, select, [role=slider], [contenteditable=true]")].filter(
        (e) => !e.matches(":disabled, [tabindex='-1'], [data-day]") && e.checkVisibility(),
      );
      can.forEach((e, i) => (e.dataset.n = String(i)));
      (document.activeElement as HTMLElement).blur();
      return can.length;
    });
    const seen = new Set<string>();
    for (let i = 0; i < all + 6; i++) {
      await page.keyboard.press("Tab");
      const at = await page.evaluate(() => {
        const e = document.activeElement as HTMLElement,
          r = e.getBoundingClientRect(),
          box = e.closest("[class*=has-focus-visible]"),
          s = getComputedStyle(box ?? e);
        const line =
          e.closest(
            "[aria-label=Events], [aria-label=Dates], [aria-label='Watch out for'], [aria-label='Monthly budget'], [aria-label='Saving goals'], [aria-label=Bills]",
          ) && e.matches("input");
        return {
          n: e.dataset.n,
          shown: r.bottom > 0 && r.top < innerHeight,
          ring: !!line || (s.outlineStyle !== "none" && s.outlineWidth !== "0px"),
          name: e.getAttribute("aria-label") ?? e.textContent,
        };
      });
      if (!at.n) continue;
      seen.add(at.n);
      assert.ok(at.shown, `${name}: ${at.name} is out of sight`);
      assert.ok(at.ring, `${name}: ${at.name} has no ring`);
    }
    assert.equal(seen.size, all, name);
  }
});

test("a dialog keeps the keyboard, and gives it back", async () => {
  const { page } = await bench.open();
  const add = page.getByRole("button", { name: "Add", exact: true });
  await add.focus();
  await page.keyboard.press("Enter");
  for (let i = 0; i < 12; i++) {
    await page.keyboard.press("Tab");
    assert.ok(await page.evaluate(() => !!document.activeElement!.closest("[role=dialog]")));
  }
  await page.keyboard.press("Escape");
  await page.getByRole("dialog").waitFor({ state: "detached" });
  assert.ok(await add.evaluate((e) => e === document.activeElement));
});
