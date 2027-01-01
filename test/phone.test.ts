import assert from "node:assert/strict";
import { after, before, beforeEach, test } from "node:test";
import type { Page } from "playwright";
import { dayBefore, on, semester, startBench, type Bench } from "./bench.ts";
import { startCloud } from "./cloud.ts";
import { box, fill, PIN } from "./purse.ts";

let bench: Bench;
before(async () => void (bench = await startBench()));
after(() => bench.stop());
const today = "2027-02-04";

const everything = async () => {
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
  await bench.call("set_event", { id: null, day: today, text: "Volleyball with everybody from the residence 7 pm weekly" });
  for (const [kind, text] of [
    ["date", "Anniversary Jun 12"],
    ["date", "Dinner with both families at the place by the river that is always full Feb 14 7 pm"],
    ["watch", "Being late, above all when nobody has said that it will be late, and by how much, and also why"],
  ])
    await bench.call("write_line", { kind, id: null, text, today });
  await fill(bench);
  await bench.call("set_note", { text: "<p><strong>Coffee</strong></p><ul><li><p>Oat milk latte</p></li></ul>" });
};
beforeEach(async (t) => void (t.name.startsWith("everything") || (await bench.seed(semester()))));

const tab = (page: Page, name: string) => page.getByRole("navigation").getByRole("button", { name }).click();
const go = async (page: Page, name: string) => {
  const [screen, part] = name.split(", ");
  if (screen === "Settings") {
    await tab(page, "Today");
    return page.getByRole("button", { name: "Settings" }).click();
  }
  await tab(page, screen);
  if (part === "Calculator") return page.getByRole("button", { name: part }).click();
  if (part === "Course") return page.getByRole("button", { name: /^MATH 239/ }).click();
  if (part) await page.getByRole("group", { name: "Show" }).getByRole("button", { name: part }).click();
};

/** What sticks out to the side, or is cut without "…". */
const cut = (page: Page) =>
  page.evaluate(() => {
    const bad: string[] = [];
    for (const box of [document.documentElement, ...document.querySelectorAll("main, nav, [role=dialog], [data-bar]")])
      if (box.scrollWidth > box.clientWidth) bad.push(`${box.tagName} scrolls sideways by ${box.scrollWidth - box.clientWidth}`);
    for (const e of document.querySelectorAll<HTMLElement>("body *")) {
      if (!e.checkVisibility() || e.matches("option, script, style") || e.closest("svg")) continue;
      // Only the words: a checkbox has an unseen copy beside it.
      const words = [...e.childNodes].filter((n) => n.nodeType === 3 && n.textContent!.trim());
      if (!words.length) continue;
      const range = document.createRange();
      range.setStartBefore(words[0]);
      range.setEndAfter(words.at(-1)!);
      const r = range.getBoundingClientRect(),
        hides = getComputedStyle(e).textOverflow === "ellipsis";
      if (!hides && (r.left < -1 || r.right > innerWidth + 1)) bad.push(`outside: ${e.textContent}`);
      if (!hides && r.width > e.getBoundingClientRect().width + 1) bad.push(`too wide: ${e.textContent}`);
      if (hides && e.scrollWidth > e.clientWidth + 1 && e.clientWidth < 60) bad.push(`too short: ${e.textContent} (${e.clientWidth})`);
    }
    // The words of a scale.
    for (const scale of document.querySelectorAll("[data-scale]")) {
      const words = [...scale.children].map((e) => ({ text: e.textContent, ...e.getBoundingClientRect().toJSON() }));
      words.slice(1).forEach((w, n) => w.left < words[n].right + 4 && bad.push(`touching: ${words[n].text} ${w.text}`));
    }
    return bad;
  });

/** What a finger misses: less than 44 px high or wide, with what is around it. */
const small = (page: Page) =>
  page.evaluate(() => {
    const bad: string[] = [];
    for (const e of document.querySelectorAll<HTMLElement>("button, select, input, [role=checkbox], [role=switch]")) {
      if (!e.checkVisibility() || e.matches(":disabled, [type=file], [tabindex='-1']:not([data-day])")) continue;
      const box = e.closest("label") ?? (e.matches("input") ? e.closest("[data-box]") : null) ?? e;
      const r = box.getBoundingClientRect(),
        more = getComputedStyle(box, "::after");
      const grown = more.content !== "none" && more.position === "absolute";
      const w = grown ? parseFloat(more.width) : r.width,
        h = grown ? parseFloat(more.height) : r.height;
      if (h < 43.5 || w < 40) bad.push(`${e.getAttribute("aria-label") ?? e.textContent}: ${Math.round(w)} × ${Math.round(h)}`);
    }
    return bad;
  });

/** What takes a finger away from the middle of a button, or from 44 px around it. */
const missed = (page: Page) =>
  page.evaluate(() => {
    const bad: string[] = [];
    for (const e of document.querySelectorAll<HTMLElement>("button, select, input, [role=checkbox], [role=switch]")) {
      if (!e.checkVisibility() || e.matches(":disabled, [type=file], [tabindex='-1']")) continue;
      e.scrollIntoView({ block: "center" });
      const box = e.closest("label") ?? (e.matches("input") ? e.closest("[data-box]") : null) ?? e;
      const r = box.getBoundingClientRect(),
        x = r.left + r.width / 2,
        y = r.top + r.height / 2;
      const hit = (by: number) => box.contains(document.elementFromPoint(x, y + by));
      let [up, down] = [0, 0];
      while (up < 44 && hit(-up - 1)) up++;
      while (down < 44 && hit(down + 1)) down++;
      if (up + down + 1 < 43) bad.push(`${e.getAttribute("aria-label") ?? e.textContent}: ${up} up, ${down} down`);
    }
    return bad;
  });

for (const width of [360, 412])
  test(`everything fits a phone ${width} wide`, async () => {
    if (width === 360) await everything();
    const { page, wrong } = await bench.open({ phone: true, width, height: width === 360 ? 640 : 860 });
    await tab(page, "Money");
    if (await page.getByLabel("PIN", { exact: true }).count()) {
      assert.deepEqual(await cut(page), []);
      await page.getByLabel("PIN", { exact: true }).fill(PIN);
      await page.getByRole("button", { name: "Unlock" }).click();
    }
    await page.getByRole("group", { name: "Show" }).waitFor();
    for (const name of [
      "Today",
      "School",
      "School, Course",
      "Money, Overview",
      "Money, Plan",
      "Money, Savings",
      "Money, Debt",
      "Money, Bills",
      "Money, Calculator",
      "Calendar",
      "Relationship",
      "Settings",
    ]) {
      await go(page, name);
      await page.waitForTimeout(200);
      assert.deepEqual(await cut(page), [], `${name} is cut`);
      assert.deepEqual(await small(page), [], `${name} is hard to press`);
      assert.deepEqual(await missed(page), [], `something lies on ${name}`);
      const close = page.getByRole("button", { name: "Close" });
      if (await close.count()) await close.click();
    }
    // The dialogs.
    await tab(page, "Today");
    for (const name of width === 360 ? ["Add", "Other", "Other, Edit buttons"] : ["Add", "Edit", "Other amount"]) {
      for (const button of name.split(", ")) await page.getByRole("button", { name: button, exact: true }).click();
      await page.getByRole("dialog").waitFor();
      assert.deepEqual(await cut(page), [], `${name} is cut`);
      assert.deepEqual(await small(page), [], `${name} is hard to press`);
      await page.getByRole("button", { name: "Close" }).click();
    }
    assert.deepEqual(wrong, []);
  });

test("one tap adds spending, and it can be taken back", async () => {
  const { page, wrong } = await bench.open({ phone: true });
  const bar = page.getByRole("region", { name: "Spending" });
  // No amount is made up: the first tap asks for it.
  await bar.getByRole("button", { name: /^Coffee/ }).click();
  const pad = page.getByRole("dialog");
  for (const k of ["4", ".", "2", "5"]) await pad.getByRole("button", { name: k, exact: true }).click();
  await pad.getByText("$4.25").waitFor();
  await pad.getByRole("button", { name: "Delete a digit" }).click();
  await pad.getByText("$4.2", { exact: true }).waitFor();
  await pad.getByRole("button", { name: "Food" }).click();
  await page.getByRole("status").getByText("Coffee $4.20 added").waitFor();
  await page.getByRole("button", { name: "Undo" }).click();
  await page.getByRole("status").getByText("Coffee").waitFor({ state: "detached" });

  await bar.getByRole("button", { name: "Edit" }).click();
  await pad.getByLabel("Amount").first().fill("4");
  await pad.getByLabel("Name").nth(1).fill("Bagel");
  await pad.getByRole("button", { name: "Delete Snack" }).click();
  await pad.getByRole("button", { name: "Save" }).click();
  await bar.getByText("Bagel").waitFor();
  assert.equal(await bar.getByText("Snack").count(), 0);
  await bar.getByRole("button", { name: /^Coffee/ }).click();
  await page.getByRole("status").getByText("Coffee $4 added").waitFor();
  const known = (await bench.call("quick", { today })) as any;
  assert.deepEqual(known.week.at(-1), [today, true]);
  assert.deepEqual(
    known.buttons.map((b: any) => [b.name, b.cents]),
    [
      ["Coffee", 400],
      ["Bagel", 0],
      ["Bus", 0],
    ],
  );
  assert.deepEqual(wrong, []);
});

test("on a small phone spending takes one row", async () => {
  const { page, wrong } = await bench.open({ phone: true, width: 360, height: 640 });
  const bar = page.getByRole("region", { name: "Spending" });
  await bar.getByRole("button", { name: /^Coffee/ }).waitFor();
  assert.ok((await bar.boundingBox())!.height <= 64);
  assert.equal(await bar.getByRole("button", { name: "Edit" }).isVisible(), false);
  // What stood in the second one is behind "Other".
  const pad = page.getByRole("dialog");
  await bar.getByRole("button", { name: "Other" }).click();
  await pad.getByRole("button", { name: "None today" }).click();
  await page.getByRole("status").getByText("No spending today").waitFor();
  const [toast, top] = [(await page.getByRole("status").boundingBox())!, (await bar.boundingBox())!.y];
  assert.ok(toast.y + toast.height <= top, "the message lies on the buttons");
  await bar.getByRole("button", { name: "Other" }).click();
  assert.equal(await pad.getByRole("button", { name: "None today" }).count(), 0);
  await pad.getByRole("button", { name: "Edit buttons" }).click();
  await page.getByRole("heading", { name: "Quick buttons" }).waitFor();
  await page.getByRole("dialog").getByRole("button", { name: "Cancel" }).click();
  await page.getByRole("dialog").waitFor({ state: "detached" });
  assert.deepEqual(wrong, []);
});

test("a message leaves Save free", async () => {
  const { page } = await bench.open({ phone: true });
  await page.getByRole("checkbox", { name: /^Quiz 3/ }).click();
  await page.getByRole("status").getByRole("button", { name: "Undo" }).waitFor();
  await page.getByRole("button", { name: "Settings" }).click();
  const save = page.getByRole("button", { name: "Save", exact: true });
  await save.waitFor();
  const free = await save.evaluate((e) => {
    const r = e.getBoundingClientRect();
    return [r.top + 1, r.bottom - 1].map((y) => e.contains(document.elementFromPoint(r.left + r.width / 2, y)));
  });
  assert.deepEqual(free, [true, true]);
  await page.getByRole("status").getByRole("button", { name: "Undo" }).click();
});

test("quick buttons are only on the phone", async () => {
  const { page } = await bench.open();
  await page.getByRole("region", { name: "Spending" }).waitFor();
  assert.equal(await page.getByRole("button", { name: /^Coffee/ }).count(), 0);
});

test("the phone collects nothing itself", async () => {
  await bench.seed(semester(), { ...semester(), problems: [{ part: "Crowdmark", problem: "SignedOut" }] });
  const { page } = await bench.open({ phone: true });
  await page.getByRole("region", { name: "To do" }).getByText("On laptop").waitFor();
  for (const name of ["Today", "School", "Settings"]) {
    await go(page, name);
    await page.waitForTimeout(100);
    for (const button of ["Sign in", "Refresh", "Open at login", "Choose"])
      assert.equal(await page.getByRole("button", { name: button }).count(), 0, `${name}: ${button}`);
  }
});

test("what is typed stays above the keyboard", async () => {
  await bench.call("set_note", { text: "<p>Tea</p>".repeat(20) + "<p>Oat milk</p>" });
  const { page } = await bench.open({ phone: true, width: 360, height: 640 });
  const seen = async (field: ReturnType<Page["getByLabel"]>, name: string) => {
    await field.scrollIntoViewIfNeeded();
    await field.focus();
    // The window gets smaller when the keyboard comes up.
    await page.setViewportSize({ width: 360, height: 340 });
    await page.waitForTimeout(150);
    const box = (await field.boundingBox())!;
    const free = await field.evaluate((e) => {
      const r = e.getBoundingClientRect(),
        at = document.elementFromPoint(r.left + 20, Math.min(r.bottom, innerHeight) - 6);
      return !!at && (at === e || e.contains(at));
    });
    assert.ok(box.y >= 0 && box.y < 340 - 20 && free, `${name}: ${JSON.stringify(box)}`);
    await page.setViewportSize({ width: 360, height: 640 });
  };
  await tab(page, "Relationship");
  await seen(page.getByRole("textbox", { name: "New line" }), "a line");
  await seen(page.getByRole("textbox", { name: "New date" }), "a date");
  await page.getByText("Oat milk").click();
  await page.setViewportSize({ width: 360, height: 340 });
  await page.waitForTimeout(150);
  const line = (await page.getByText("Oat milk").boundingBox())!;
  assert.ok(line.y > 0 && line.y < 300, JSON.stringify(line));
  await page.setViewportSize({ width: 360, height: 640 });
  await tab(page, "Calendar");
  await seen(page.getByRole("textbox", { name: "New event" }), "an event");
  await tab(page, "Today");
  await page.getByRole("button", { name: "Add", exact: true }).click();
  await seen(page.getByLabel("Name"), "a name");
  await seen(page.getByLabel("Time"), "a time");
});

test("the back button closes what is open, then goes to Today", async () => {
  const { page } = await bench.open({ phone: true });
  const back = () => page.evaluate(() => (window as any).back());
  await tab(page, "School");
  await page.getByRole("button", { name: /^MATH 239/ }).click();
  await page.getByRole("heading", { name: "Remaining" }).waitFor();
  assert.equal(await back(), true);
  await page.getByRole("heading", { name: "Grades" }).waitFor();
  await page.getByRole("button", { name: "Add", exact: true }).click();
  await page.getByRole("dialog").waitFor();
  await back();
  await page.getByRole("dialog").waitFor({ state: "detached" });
  await back();
  await page.getByRole("heading", { name: "Thursday, Feb 4" }).waitFor();
  assert.equal(await back(), false);
});

test("a new phone is filled by scanning the laptop's code", async () => {
  const [cloud, laptop] = await Promise.all([startCloud(), startBench()]);
  try {
    await laptop.seed(semester());
    await laptop.call("set_event", { id: null, day: today, text: "Volleyball 7 pm" });
    await laptop.call("sync_start", { url: cloud.url });
    await laptop.call("sync_now");
    const text = await laptop.call<string>("sync_invite");
    await bench.call("bench_reset");
    const { page, wrong } = await bench.open({ phone: true });
    // Said no to the camera.
    await page.evaluate(() => void ((window as any).fake.camera = "denied"));
    await page.getByRole("button", { name: "Scan laptop" }).click();
    await page.getByText("Camera not allowed").waitFor();
    await page.evaluate((t) => Object.assign((window as any).fake, { camera: "granted", scan: "https://example.com" }), text);
    await page.getByRole("button", { name: "Scan laptop" }).click();
    await page.getByRole("alert").getByText("Code used or too old").waitFor();
    await page.evaluate((t) => void ((window as any).fake.scan = t), text);
    await page.getByRole("button", { name: "Scan laptop" }).click();
    await page.getByRole("region", { name: "To do" }).getByText("Quiz 3").waitFor();
    await page.getByText("Volleyball").waitFor();
    assert.deepEqual(wrong, []);
  } finally {
    await Promise.all([cloud.stop(), laptop.stop()]);
  }
});

test("the camera is left with the back button, and nothing is said", async () => {
  await bench.call("bench_reset");
  const { page, wrong } = await bench.open({ phone: true });
  await page.evaluate(() => {
    const fake = (window as any).fake;
    fake.scan = () => new Promise((_, no) => (fake.stopScan = () => no("cancelled")));
  });
  const scan = page.getByRole("button", { name: "Scan laptop" });
  await scan.click();
  await page.getByRole("button", { name: "Loading" }).waitFor();
  assert.equal(await page.evaluate(() => (window as any).back()), true);
  await scan.waitFor();
  assert.equal((await page.getByRole("alert").textContent())!.trim(), "");
  assert.equal(await page.evaluate(() => (window as any).back()), false);
  assert.deepEqual(wrong, []);
});

test("on a phone, what is to be paid comes before the graphs", async () => {
  await bench.seed(semester());
  await bench.call("forget_money");
  await fill(bench);
  const { page } = await bench.open({ phone: true });
  await tab(page, "Money");
  const top = async (name: string) => (await box(page, name).boundingBox())!.y;
  await box(page, "Spending").waitFor();
  assert.ok((await top("Bills and income")) < (await top("Chequing balance")));
  assert.equal(await box(page, "Bills and income").count(), 1);
});

test("a finger opens Money after the PIN was used once", async () => {
  await bench.seed(semester());
  await bench.call("set_pin", { old: null, new: PIN });
  await bench.call("shut_money");
  const { page, wrong } = await bench.open({ phone: true });
  // The first one is not yours, or you would rather type.
  await page.evaluate(() => {
    let asked = 0;
    (window as any).fake.finger = () => ++asked > 1;
  });
  await tab(page, "Money");
  const finger = page.getByRole("button", { name: "Fingerprint" });
  await finger.waitFor();
  await page.waitForFunction(() => (window as any).fake.calls.some((c: any) => c[0] === "unlock_with_finger"));
  await page.getByLabel("PIN", { exact: true }).waitFor();
  await finger.click();
  await page.getByRole("button", { name: "Calculator" }).waitFor();
  assert.deepEqual(wrong, []);
});
