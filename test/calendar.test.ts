import assert from "node:assert/strict";
import { after, before, beforeEach, test } from "node:test";
import type { Locator, Page } from "playwright";
import { type Bench, on, post, semester, startBench } from "./bench.ts";

let bench: Bench;
before(async () => void (bench = await startBench()));
after(() => bench.stop());
beforeEach(() => bench.seed(semester()).then(() => {}));

const calendar = async (how = {}) => {
  const { page, wrong } = await bench.open(how);
  await page.getByRole("navigation").getByRole("button", { name: "Calendar" }).click();
  await page.getByRole("heading", { name: "February", exact: true }).waitFor();
  return { page, wrong };
};
const day = (page: Page, name: string) => page.getByRole("button", { name: new RegExp(`^\\w+, ${name}(,|$)`) });
const daysWith = (page: Page, title: string) =>
  page.locator("[data-day]", { hasText: title }).evaluateAll((all) => all.map((e) => (e as HTMLElement).dataset.day!.slice(5)));
/** The message, which can be taken back. */
const says = (page: Page, text: string) =>
  page.waitForFunction((text) => document.querySelector("[role=status]")!.textContent === `${text}Undo`, text);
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

  // Without its text it is gone on this day only.
  await page.getByLabel("Event: Volleyball 7 pm weekly").fill("");
  await page.keyboard.press("Tab");
  await page.getByLabel("Event: Volleyball 7 pm weekly").waitFor({ state: "detached" });
  await daysAre(page, "Volleyball", ["02-18", "02-25"]);
  await page.getByRole("button", { name: "Undo" }).click();
  await page.getByLabel("Event: Volleyball 7 pm weekly").waitFor();
  await daysAre(page, "Volleyball", ["02-11", "02-18", "02-25"]);

  await page.getByRole("button", { name: "Skip Volleyball 7 pm weekly on Feb 11" }).click();
  await page.waitForFunction(() => !document.querySelector('[data-day="2027-02-11"]')!.textContent!.includes("Volleyball"));
  await daysAre(page, "Volleyball", ["02-18", "02-25"]);
  assert.deepEqual(wrong, []);
});

test("what was typed is said with its day and time", async () => {
  const { page, wrong } = await calendar();
  const line = page.getByLabel("New event");
  assert.equal(await line.getAttribute("placeholder"), "Volleyball 7 pm weekly");
  for (const [text, becomes] of [
    ["Office hours 1:30-2:30", "Office hours added, Thu 4, 1:30 pm"],
    ["Dentist friday 10am", "Dentist added, Fri 5, 10:00 am"],
    ["Group meeting every Tuesday 3pm until Feb 20", "Group meeting added, Tue 9, 3:00 pm, weekly until Feb 20"],
    ["Yoga Tue/Thu 6-7", "Yoga added, Thu 4, 6:00 pm, Tue/Thu"],
    ["Trip Feb 19-21", "Trip added, Fri 19, until Feb 21"],
    ["Flight Jan 3", "Flight added, Mon Jan 3, 2028"],
  ]) {
    await line.fill(text);
    await page.keyboard.press("Enter");
    await says(page, becomes);
    // The next one can be typed at once, also if this one is on another day.
    await page.waitForFunction(() => (document.activeElement as HTMLInputElement)?.value === "");
    assert.equal(await line.inputValue(), "");
    assert.equal(await line.evaluate((e) => e === document.activeElement), true, text);
  }
  await daysAre(page, "Dentist", ["02-05"]);
  await daysAre(page, "Group meeting", ["02-09", "02-16"]);
  await daysAre(page, "Trip", ["02-19", "02-20", "02-21"]);
  const events = () => page.getByRole("region", { name: "Events" }).getByRole("textbox");
  assert.deepEqual(await events().evaluateAll((all) => all.map((e) => (e as HTMLInputElement).value)), [
    "Office hours 1:30-2:30",
    "Yoga Tue/Thu 6-7",
    "",
  ]);
  assert.match((await page.getByRole("region", { name: "Day" }).textContent())!, /1:30 pmOffice hours.*6:00 pmYogaTue\/Thu/);
  await day(page, "February 5").click();
  await page.getByLabel("Event: Dentist 10am").waitFor();
  // Another day in the words moves it.
  await page.getByLabel("Event: Dentist 10am").fill("Dentist Feb 8 11 am");
  await page.keyboard.press("Enter");
  await says(page, "Dentist saved, Mon 8, 11:00 am");
  await daysAre(page, "Dentist", ["02-08"]);
  await page.getByRole("button", { name: "Undo" }).click();
  await daysAre(page, "Dentist", ["02-05"]);
  await page.getByLabel("Event: Dentist 10am").fill("");
  await page.keyboard.press("Tab");
  await says(page, "Dentist deleted");
  assert.deepEqual(wrong, []);
});

test("what is due is no event", async () => {
  const { page, wrong } = await calendar();
  const line = page.getByLabel("New event"),
    rows = page.getByRole("region", { name: "Day" }).getByRole("listitem");
  await line.fill("PHYS lab report due Friday 5pm");
  await page.keyboard.press("Enter");
  await says(page, "PHYS 121 Lab report added, Fri 5, 5:00 pm");
  assert.equal(await line.inputValue(), "");
  await day(page, "February 5").click();
  await rows.getByText("Lab report due").waitFor();
  assert.equal(await page.getByRole("region", { name: "Events" }).getByRole("textbox").count(), 1, "only the empty line");
  // It has a window like everything that is due.
  await rows.getByText("Lab report due").click();
  await page.getByRole("dialog", { name: "PHYS 121" }).getByRole("button", { name: "Close" }).click();
  await page.getByRole("button", { name: "Undo" }).click();
  await rows.getByText("Lab report due").waitFor({ state: "detached" });
  // An event that turns out to be due is no event any more.
  await line.fill("Poster 4 pm");
  await page.keyboard.press("Enter");
  await page.getByLabel("Event: Poster 4 pm").fill("Poster due 4 pm");
  await page.keyboard.press("Enter");
  await rows.getByText("Poster due").waitFor();
  assert.equal(await page.getByLabel("Event: Poster 4 pm").count(), 0);
  await page.getByRole("button", { name: "Undo" }).click();
  await page.getByLabel("Event: Poster 4 pm").waitFor();
  await rows.getByText("Poster due").waitFor({ state: "detached" });
  assert.deepEqual(wrong, []);
});

test("an event goes to another day, or away", async () => {
  await bench.call("set_event", { id: null, day: "2027-02-04", text: "Volleyball 7 pm weekly" });
  await bench.call("set_event", { id: null, day: "2027-02-11", text: "Dentist 10 am" });
  const { page, wrong } = await calendar();
  await day(page, "February 11").click();
  await page.getByRole("button", { name: "Edit Dentist 10 am" }).click();
  let edit = page.getByRole("dialog", { name: "Dentist" });
  await edit.getByLabel("Date").fill("2027-02-16");
  await edit.getByRole("button", { name: "Save" }).click();
  await says(page, "Dentist moved, Tue 16, 10:00 am");
  await daysAre(page, "Dentist", ["02-16"]);
  await page.getByRole("button", { name: "Undo" }).click();
  await daysAre(page, "Dentist", ["02-11"]);

  // Of a weekly one only this week.
  const weekly = page.getByRole("button", { name: "Edit Volleyball 7 pm weekly" });
  await weekly.click();
  edit = page.getByRole("dialog", { name: "Volleyball" });
  await edit.getByLabel("Move Feb 11 to").fill("2027-02-12");
  await edit.getByRole("button", { name: "Save" }).click();
  await says(page, "Volleyball moved, Fri 12, 7:00 pm");
  await daysAre(page, "Volleyball", ["02-04", "02-12", "02-18", "02-25"]);
  await page.getByRole("button", { name: "Undo" }).click();
  await daysAre(page, "Volleyball", ["02-04", "02-11", "02-18", "02-25"]);

  // All of it goes, and comes back without the week that was skipped.
  await page.getByRole("button", { name: "Skip Volleyball 7 pm weekly on Feb 11" }).click();
  await daysAre(page, "Volleyball", ["02-04", "02-18", "02-25"]);
  await day(page, "February 18").click();
  await weekly.click();
  await edit.getByRole("button", { name: "Delete all" }).click();
  await says(page, "Volleyball deleted");
  await daysAre(page, "Volleyball", []);
  await page.getByRole("button", { name: "Undo" }).click();
  await daysAre(page, "Volleyball", ["02-04", "02-18", "02-25"]);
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
  sites.lines = { "STAT 231": ["The bonus test is on February 11 at 4:30pm"], "PHYS 121": ["The reflection is due February 13 at 5 pm"] };
  await bench.seed(sites);
  const { page } = await calendar();
  await day(page, "February 13").click();
  await page.getByText("1 not confirmed", { exact: true }).waitFor();
  assert.equal(await page.locator('[data-day="2027-02-13"] i').count(), 0, "no mark for work that is a guess");
  await day(page, "February 11").click();
  await page.getByText("2 classes, 1 not confirmed").waitFor();
  const rows = page.getByRole("region", { name: "Day" }).getByRole("listitem");
  assert.deepEqual(await rows.allTextContents(), [
    "10:00 amPHYS 121 lectureDC 1351",
    "2:30 pmCS 241 lectureMC 4045",
    "4:30 pmSTAT 231 testNot confirmed",
  ]);
  // An exam has one, and that it isn't sure is said there as well.
  const cell = '[data-day="2027-02-11"]';
  assert.deepEqual(await page.locator(`${cell} [data-item]`).allTextContents(), ["STAT Test?"]);
  assert.match((await page.locator(cell).getAttribute("aria-label"))!, /, STAT 231 Test, not confirmed$/);
  const phone = await calendar({ phone: true });
  assert.equal(await phone.page.locator(`${cell} i`).count(), 1);
  await rows.last().getByRole("button").click();
  const item = page.getByRole("dialog", { name: "STAT 231" });
  assert.equal(await item.getByLabel("Date", { exact: true }).inputValue(), "2027-02-11");
  assert.equal(await item.getByLabel("From").inputValue(), "16:30");
  await item.getByLabel("Room").fill("MC 2065");
  await item.getByRole("button", { name: "Save" }).click();
  await rows.getByText("MC 2065").waitFor();
  assert.deepEqual(await page.locator(`${cell} [data-item]`).allTextContents(), ["STAT Test"]);
});

test("saving an announced day answers it", async () => {
  // With its time, and with only the day.
  for (const [text, time] of [
    ["The midterm is moved to February 11 at 4:30 pm.", "16:30"],
    ["The midterm is moved to February 11.", "19:00"],
  ]) {
    const sites = semester();
    sites.posts = { "MATH 239": [post(text)] };
    await bench.seed(sites);
    const { page, wrong } = await calendar();
    await day(page, "February 11").click();
    const row = page.getByRole("region", { name: "Day" }).getByRole("listitem").filter({ hasText: "MATH 239 midterm" });
    await row.getByText("Not confirmed").waitFor();
    await row.getByRole("button").click();
    const item = page.getByRole("dialog", { name: "MATH 239" });
    assert.equal(await item.getByLabel(/^(From|Time)$/).inputValue(), time);
    await item.getByRole("button", { name: "Save" }).click();
    await item.waitFor({ state: "detached" });
    await row.getByText("Not confirmed").waitFor({ state: "detached" });
    const midterm = (await bench.call("saved")).entries.find((e: { course: string; test: boolean }) => e.course === "MATH 239" && e.test);
    assert.deepEqual([midterm.when.day, midterm.when.time, midterm.told], ["2027-02-11", time, []], text);
    await day(page, "February 10").click();
    assert.equal(await page.getByRole("region", { name: "Day" }).getByText("Not confirmed").count(), 0);
    assert.deepEqual(wrong, []);
    await page.context().close();
  }
});

test("the month says which course, and shows an exam first", async () => {
  const { page } = await calendar();
  const cell = (day: string, on = page) => on.locator(`[data-day="2027-${day}"]`);
  const names = (day: string) => cell(day).locator("[data-item]").allTextContents();
  await cell("02-10").getByText("Midterm").waitFor();
  assert.deepEqual(await names("02-10"), ["MATH Midterm"]);
  assert.deepEqual(await names("02-18"), ["MATH Assignment 5"]);
  const weight = (day: string) =>
    cell(day)
      .locator("[data-item]")
      .first()
      .evaluate((e) => getComputedStyle(e).fontWeight);
  assert.deepEqual([await weight("02-10"), await weight("02-18")], ["700", "400"]);
  // Neither the exam nor what is due is hidden behind what else there is.
  for (const text of ["Gym 7 am", "Office hours 9 am", "Lunch 12 pm"]) await bench.call("set_event", { id: null, day: "2027-02-10", text });
  const more = { source: "LearnDropbox", when: on("02-10 23:59") } as const;
  const sites = semester();
  sites.items.push({ ...more, course: "CS 241", title: "Reading 12" }, { ...more, course: "CS 245", title: "Proof 3" });
  sites.courses.push("CS 245");
  await bench.seed(sites);
  for (const text of ["Gym 7 am", "Office hours 9 am", "Lunch 12 pm"]) await bench.call("set_event", { id: null, day: "2027-02-10", text });
  const next = await calendar();
  const full = next.page.locator('[data-day="2027-02-10"]');
  await full.getByText("+3").waitFor();
  // Two courses with the same letters have their numbers too.
  assert.deepEqual(await full.locator("[data-item]").allTextContents(), ["MATH Midterm", "CS 245 Proof 3", "CS 241 Reading 12"]);
  // On the phone there is a mark for each, up to three, and an exam's is longer.
  const small = await calendar({ phone: true });
  const wide = (day: string) =>
    small.page.locator(`[data-day="2027-${day}"] i`).evaluateAll((all) => all.map((e) => Math.round(e.getBoundingClientRect().width)));
  await small.page.locator('[data-day="2027-02-10"] i').first().waitFor();
  assert.deepEqual([await wide("02-10"), await wide("02-18"), await wide("02-13")], [[18, 8, 8], [8], []]);
});

test("the calendar opens where the link to it stands", async () => {
  await bench.seed(semester());
  await bench.call("write_line", { kind: "date", id: null, text: "Anniversary Jun 12", today: "2027-02-04" });
  const { page } = await bench.open();
  const nav = (name: string) => page.getByRole("navigation").getByRole("button", { name }).click();
  const link = (region: string) => page.getByRole("region", { name: region }).getByRole("button", { name: "Calendar" });
  const opened = async (link: Locator, month: string, day: string) => {
    await link.click();
    await page.getByRole("heading", { name: month }).waitFor();
    await page.getByRole("complementary").getByText(day, { exact: true }).waitFor();
  };
  await opened(link("Next 7 days"), "February", "Feb 9");
  await nav("School");
  await page.getByRole("button", { name: /^STAT 231/ }).click();
  await opened(link("Remaining"), "February", "Feb 4");
  await nav("School");
  await page.getByRole("button", { name: /^MATH 239/ }).click();
  await opened(link("Remaining"), "February", "Feb 10");
  await nav("Relationship");
  await opened(link("Dates"), "June", "Jun 12");
  // From the icon it is today, as before.
  await nav("Today");
  await nav("Calendar");
  await page.getByRole("complementary").getByText("Feb 4", { exact: true }).waitFor();
  const small = await bench.open({ phone: true });
  await small.page.getByRole("navigation").getByRole("button", { name: "Relationship" }).click();
  await small.page.locator("[data-bar]").getByRole("button", { name: "Calendar" }).click();
  await small.page.getByRole("heading", { name: "June" }).waitFor();
});

test("the week after this one is always there", async () => {
  // The last week of a month that ends on a Sunday.
  const now = "2027-02-22T09:00:00-05:00";
  for (const how of [{ now }, { now, width: 1120, height: 700 }, { now, phone: true }, { now, phone: true, width: 360, height: 640 }]) {
    const { page } = await calendar(how);
    const day = page.locator('[data-day="2027-03-03"]');
    await day.waitFor();
    const box = (await day.boundingBox())!;
    const end = how.phone ? (await page.getByRole("navigation").boundingBox())!.y : (how.height ?? 850);
    assert.ok(box.y >= 0 && box.y + 40 <= end, `${JSON.stringify(how)}: ${box.y}`);
    assert.equal(await page.locator('[data-day="2027-03-08"]').count(), 0);
    await page.context().close();
  }
  // Another month has only its own weeks.
  const { page } = await calendar({ now });
  await page.getByRole("button", { name: "January", exact: true }).click();
  await page.locator('[data-day="2027-01-04"]').waitFor();
  await page.locator('[data-day="2027-02-01"]').waitFor({ state: "detached" });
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
