import assert from "node:assert/strict";
import { after, before, beforeEach, test } from "node:test";
import type { Page } from "playwright";
import { on, semester, startBench, type Bench } from "./bench.ts";

let bench: Bench;
before(async () => void (bench = await startBench()));
after(() => bench.stop());
beforeEach(() => bench.seed(semester()).then(() => {}));

const calendar = async () => {
  const { page, wrong } = await bench.open();
  await page.getByRole("navigation").getByRole("button", { name: "Calendar" }).click();
  await page.getByRole("heading", { name: "February", exact: true }).waitFor();
  return { page, wrong };
};
const day = (page: Page, name: string) => page.getByRole("button", { name: new RegExp(`^\\w+, ${name}(,|$)`) });
const daysWith = (page: Page, title: string) =>
  page.locator("[data-day]", { hasText: title }).evaluateAll((all) => all.map((e) => (e as HTMLElement).dataset.day!.slice(5)));
/** The month follows the list a moment later. */
const daysAre = async (page: Page, title: string, days: string[]) => {
  for (let i = 0; i < 40 && String(await daysWith(page, title)) !== String(days); i++) await page.waitForTimeout(50);
  assert.deepEqual(await daysWith(page, title), days);
};

test("typing a weekly event", async () => {
  const { page, wrong } = await calendar();
  await day(page, "February 11").click();
  await page.getByLabel("New event").fill("Volleyball 7 pm weekly");
  await page.keyboard.press("Enter");
  await page.getByLabel("Event: Volleyball 7 pm weekly").waitFor();
  await daysAre(page, "Volleyball", ["02-11", "02-18", "02-25"]);
  // The next one can be typed at once.
  const next = page.getByLabel("New event");
  assert.equal(await next.inputValue(), "");
  assert.equal(await next.evaluate((e) => e === document.activeElement), true);
  await page.keyboard.type("Dentist 9:15");
  await page.keyboard.press("Enter");
  await page.getByLabel("Event: Dentist 9:15").waitFor();
  const rows = page.getByRole("region", { name: "Day" }).getByRole("listitem");
  assert.match((await rows.first().textContent())!, /^9:15 amDentist/);

  await page.getByLabel("Event: Volleyball 7 pm weekly").fill("");
  await page.keyboard.press("Tab");
  await page.getByLabel("Event: Volleyball 7 pm weekly").waitFor({ state: "detached" });
  await daysAre(page, "Volleyball", []);
  await page.getByRole("button", { name: "Undo" }).click();
  await page.getByLabel("Event: Volleyball 7 pm weekly").waitFor();
  await daysAre(page, "Volleyball", ["02-11", "02-18", "02-25"]);

  await page.getByRole("button", { name: "Skip Volleyball 7 pm weekly on Feb 11" }).click();
  await page.waitForFunction(() => !document.querySelector('[data-day="2027-02-11"]')!.textContent!.includes("Volleyball"));
  await daysAre(page, "Volleyball", ["02-18", "02-25"]);
  assert.deepEqual(wrong, []);
});

test("editing one from a later week keeps its first day", async () => {
  await bench.call("set_event", { id: null, day: "2027-02-04", text: "Climbing 6 pm weekly" });
  const { page } = await calendar();
  await day(page, "February 18").click();
  await page.getByLabel("Event: Climbing 6 pm weekly").fill("Climbing 8 pm weekly");
  await page.keyboard.press("Enter");
  await page.getByRole("region", { name: "Day" }).getByText("8:00 pm").waitFor();
  await daysAre(page, "Climbing", ["02-04", "02-11", "02-18", "02-25"]);
});

test("escape leaves the text as it was", async () => {
  await bench.call("set_event", { id: null, day: "2027-02-04", text: "Climbing 6 pm" });
  const { page } = await calendar();
  const line = page.getByLabel("Event: Climbing 6 pm");
  await line.fill("Something else");
  await page.keyboard.press("Escape");
  assert.equal(await line.inputValue(), "Climbing 6 pm");
});

test("filters", async () => {
  await bench.call("set_event", { id: null, day: "2027-02-04", text: "Climbing 6 pm" });
  const { page } = await calendar();
  const cell = page.locator('[data-day="2027-02-04"]');
  await cell.getByText("Climbing").waitFor();
  const filters = page.getByRole("group", { name: "Show" });
  await filters.getByRole("button", { name: "School" }).click();
  assert.equal(await cell.innerText().then((t) => t.includes("Quiz 3")), false);
  assert.equal(await cell.getByText("Climbing").count(), 1);
  assert.equal(await page.getByRole("region", { name: "Day" }).getByText("lecture").count(), 0);
  await filters.getByRole("button", { name: "School" }).click();
  await filters.getByRole("button", { name: "Events" }).click();
  await cell.getByText("Quiz 3").waitFor();
  assert.equal(await cell.getByText("Climbing").count(), 0);
});

test("a day in order, and opening an exam", async () => {
  const { page } = await calendar();
  await day(page, "February 10").click();
  const rows = page.getByRole("region", { name: "Day" }).getByRole("listitem");
  assert.deepEqual(await rows.allTextContents(), [
    "9:30 amMATH 239 lectureMC 4021",
    "10:20 amFree1 h 10 min",
    "11:30 amSTAT 231 lectureSTC 1012",
    "12:20 pmFree6 h 40 min",
    "7:00 pmMATH 239 midtermMC 4021",
  ]);
  await rows.last().getByRole("button").click();
  const item = page.getByRole("dialog", { name: "MATH 239" });
  assert.equal(await item.getByLabel("Seat").inputValue(), "112");
});

test("a day with something that isn't confirmed", async () => {
  const sites = semester();
  sites.lines = { "STAT 231": ["The bonus test is on February 11 at 4:30pm"] };
  await bench.seed(sites);
  const { page } = await calendar();
  await day(page, "February 11").click();
  await page.getByText("2 classes, 1 not confirmed").waitFor();
  const rows = page.getByRole("region", { name: "Day" }).getByRole("listitem");
  assert.deepEqual(await rows.allTextContents(), [
    "10:00 amPHYS 121 lectureDC 1351",
    "2:30 pmCS 241 lectureMC 4045",
    "4:30 pmSTAT 231 testNot confirmed",
  ]);
  assert.equal(await page.locator('[data-day="2027-02-11"] i').count(), 0, "no mark for a guess");
  await rows.last().getByRole("button").click();
  const item = page.getByRole("dialog", { name: "STAT 231" });
  assert.equal(await item.getByLabel("Date", { exact: true }).inputValue(), "2027-02-11");
  assert.equal(await item.getByLabel("Time").inputValue(), "16:30");
});

test("a full day, other months and the arrow keys", async () => {
  const sites = semester();
  for (const n of [1, 2, 3, 4, 5])
    sites.items.push({ source: "LearnDropbox", course: "CS 241", title: `Part ${n}`, when: on("02-08 17:00") });
  await bench.seed(sites);
  const { page } = await calendar();
  await page.locator('[data-day="2027-02-08"]').getByText("+2").waitFor();
  await page.locator('[data-day="2027-02-04"]').focus();
  await page.keyboard.press("ArrowRight");
  await page.locator('[data-day="2027-02-05"][aria-pressed=true]').waitFor();
  for (const name of ["March", "April", "May", "June"]) {
    await page.getByRole("button", { name, exact: true }).click();
    await page.getByRole("heading", { name, exact: true }).waitFor();
  }
  await page.getByRole("main").getByRole("button", { name: "Today" }).click();
  await page.locator('[data-day="2027-02-04"][aria-pressed=true]').waitFor();
});
