import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { closing, dayBefore, doubtful, on, outlined, post, semester, startBench, type Bench, type Item, type Sites } from "./bench.ts";

let bench: Bench;
before(async () => void (bench = await startBench()));
after(() => bench.stop());

const school = async (...states: Sites[]) => {
  await bench.seed(...states);
  const { page, wrong } = await bench.open();
  await page.getByRole("navigation").getByRole("button", { name: "School" }).click();
  await page.getByRole("heading", { name: "Grades" }).waitFor();
  return { page, wrong, panel: page.getByRole("complementary") };
};
const RED = "rgb(176, 13, 38)";

test("grades and targets", async () => {
  const sites = semester();
  sites.grades = sites.grades!.map((g) => (g.course === "PHYS 121" ? { ...g, weight: null } : g));
  const { page, panel, wrong } = await school(sites);
  const grades = page.getByRole("region", { name: "Grades" });
  assert.equal(await grades.getByRole("button").count(), 4);
  await grades.getByRole("button", { name: /^STAT 231/ }).click();
  await panel.getByText("78%").first().waitFor();
  await panel.getByText("8% of course graded").waitFor();
  const needed = panel.getByText("Average needed").locator("xpath=following-sibling::*");
  assert.equal(await needed.textContent(), "80%");
  // To the end of the line, and it is kept.
  await panel.getByRole("slider", { name: "Target" }).focus();
  await page.keyboard.press("End");
  assert.equal(await needed.textContent(), "102%");
  assert.equal(await needed.evaluate((e) => getComputedStyle(e).color), RED);
  await grades.getByRole("button", { name: /^CS 241/ }).click();
  await grades.getByRole("button", { name: /^STAT 231/ }).click();
  await panel.locator('[role=slider][aria-valuetext="100%"]').waitFor();

  await grades.getByRole("button", { name: /^PHYS 121/ }).click();
  await panel.getByText("No average").waitFor();
  await panel.getByRole("region", { name: "Graded" }).getByText("Lab 1").waitFor();
  assert.equal(await panel.getByRole("slider").count(), 0);
  assert.deepEqual(wrong, []);
});

test("what needs a date", async () => {
  const { page } = await school(semester());
  const needs = page.getByRole("region", { name: "Needs a date" });
  const line = needs.locator("div.border-t", { hasText: "Reading log is due the week of February 22" });
  await line.getByText("Course outlines").waitFor();
  // A sentence without a name is named when its date is picked.
  await line.getByRole("button", { name: "Mon 22" }).click();
  assert.equal(await page.getByLabel("Date", { exact: true }).inputValue(), "2027-02-22");
  assert.equal(await page.getByRole("button", { name: "Save" }).isDisabled(), true);
  await page.getByLabel("Name").fill("Reading log");
  await page.getByRole("button", { name: "Save" }).click();
  await line.waitFor({ state: "detached" });
  await page.getByRole("status").getByRole("button", { name: "Undo" }).click();
  await line.getByRole("button", { name: "Not a deadline" }).click();
  await line.waitFor({ state: "detached" });
  const contract = needs.locator("div.border-t", { hasText: "Early in the term, with your group" });
  await contract.getByRole("button", { name: "No date yet" }).click();
  await needs.waitFor({ state: "detached" });
  // Its course still has it.
  await page.getByRole("complementary").getByText("Group contract").waitFor();
  await page.getByRole("status").getByRole("button", { name: "Undo" }).click();
  await contract.getByRole("button", { name: "Add date" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "No date yet" }).click();
  await needs.waitFor({ state: "detached" });
});

test("dates in doubt, and of last year", async () => {
  const { page, wrong } = await school(doubtful());
  const needs = page.getByRole("region", { name: "Needs a date" });
  const row = (title: string) => needs.locator("div.border-t", { hasText: title });
  // LEARN still has last year's date. It is no day to choose.
  const old = row("Assignment 4");
  assert.equal((await old.locator("p, span").allInnerTexts()).join(" | "), "Assignment 4 | CS 241 | LEARN: Feb 9, 2026");
  assert.deepEqual(await old.getByRole("button").allInnerTexts(), ["Add date", "No date yet"]);
  // Two sections, each on a line with its own day.
  const both = row("Project");
  assert.equal(await both.locator("p").innerText(), "Section 001 due: Mar 2, 5 pm\nSection 002 due: Mar 4, 5 pm");
  await both.getByRole("button", { name: "Tue Mar 2, 5:00 pm" }).waitFor();
  await both.getByRole("button", { name: "Thu Mar 4, 5:00 pm" }).click();
  await both.waitFor({ state: "detached" });

  // Most of a course from last year is one thing to know, and nothing to ask.
  assert.equal(await needs.getByText("Lab").count(), 0);
  await page.getByRole("region", { name: "Sources" }).getByText("Old dates: PHYS 121").waitFor();
  await page
    .getByRole("region", { name: "Grades" })
    .getByRole("button", { name: /^PHYS 121/ })
    .click();
  const left = page.getByRole("complementary").getByRole("listitem");
  await left.filter({ hasText: "Lab 3" }).getByText("No date").waitFor();
  // The day is clear and the time isn't, so the window has the words.
  await left.filter({ hasText: "Midterm" }).getByText("Mar 2").waitFor();
  await left.getByRole("button", { name: "Midterm" }).click();
  await page.getByRole("dialog").getByText("Mar 2 at 7:00").waitFor();
  assert.equal(await page.getByLabel("From").inputValue(), "");
  assert.deepEqual(wrong, []);
});

test("a row with a day for each of several", async () => {
  const title = "Discussion posts (4)";
  const sites = semester();
  const says = "Jan 22, Feb 12, Mar 5, Mar 26 (11:59 PM)";
  sites.items.push({ source: "Outline", course: "PHYS 121", title, says, worth: "10%" });
  const { page, wrong } = await school(sites);
  const row = page.getByRole("region", { name: "Needs a date" }).locator("div.border-t", { hasText: title });
  const buttons = async () => (await row.getByRole("button").allInnerTexts()).map((t) => t.replace(/, 11:59 pm/, ""));
  const made = async () => {
    const { entries } = await bench.call("saved");
    return entries.filter((e) => e.when && e.title.startsWith("Discussion")).map((e) => `${e.title}: ${e.when!.day.slice(5)}`);
  };
  await row.waitFor();
  assert.deepEqual(await buttons(), ["Fri Jan 22", "Fri 12", "Fri Mar 5", "Fri Mar 26", "All 4", "Other date", "No date yet"]);
  await row.getByRole("button", { name: "Fri 12" }).click();
  await row.getByRole("button", { name: "All 3" }).waitFor();
  assert.deepEqual(await buttons(), ["Fri Jan 22", "Fri Mar 5", "Fri Mar 26", "All 3", "Other date", "No more dates"]);
  // Another day is for one of them as well, and the row keeps its name.
  await row.getByRole("button", { name: "Other date" }).click();
  const item = page.getByRole("dialog", { name: "PHYS 121" });
  await item.getByLabel("Date", { exact: true }).fill("2027-03-08");
  await item.getByRole("button", { name: "Save" }).click();
  await row.getByRole("button", { name: "All 2" }).waitFor();
  assert.deepEqual(await made(), ["Discussion post 2: 02-12", "Discussion post 3: 03-08"]);
  // The rest at once, and back at once.
  await row.getByRole("button", { name: "All 2" }).click();
  await row.waitFor({ state: "detached" });
  assert.equal((await made()).length, 4);
  await page.getByRole("status").getByRole("button", { name: "Undo" }).click();
  await row.waitFor();
  assert.equal((await made()).length, 2);
  await row.getByRole("button", { name: "No more dates" }).click();
  await row.waitFor({ state: "detached" });
  assert.equal((await made()).length, 2);
  assert.deepEqual(wrong, []);
});

test("what only closes, and until when late work is taken", async () => {
  const sites = closing();
  // Its words may mean another day than the one it closes on.
  const draft: Item = {
    source: "LearnDropbox",
    course: "PHYS 121",
    title: "Draft",
    closes: on("02-05 23:59"),
    says: "In week 5",
    worth: "5%",
  };
  sites.items.push(draft);
  const { page, wrong } = await school(sites);
  const needs = page.getByRole("region", { name: "Needs a date" });
  const row = needs.locator("div.border-t", { hasText: "Draft" });
  await row.getByText("Closes Fri 5, 11:59 pm").waitFor();
  assert.equal(await needs.getByText("Reflection").count(), 0, "there is nothing to ask");
  await page.getByRole("region", { name: "Grades" }).getByText("Fri 5").first().waitFor();
  const panel = page.getByRole("complementary");
  const left = panel.getByRole("listitem");
  await page
    .getByRole("region", { name: "Grades" })
    .getByRole("button", { name: /^PHYS 121/ })
    .click();
  assert.match(await left.filter({ hasText: "Reflection" }).innerText(), /Closes\s+Feb 5\s+5%/);
  await row.getByRole("button", { name: "Fri 5, 11:59 pm" }).click();
  await row.waitFor({ state: "detached" });
  assert.match(await left.filter({ hasText: "Draft" }).innerText(), /^Draft\s+Feb 5\s+5%/);

  await page
    .getByRole("region", { name: "Grades" })
    .getByRole("button", { name: /^STAT 231/ })
    .click();
  await left.getByRole("button", { name: "Response" }).click();
  const closes = page.getByRole("dialog").getByText("Closes", { exact: true });
  assert.equal(await closes.locator("xpath=following-sibling::*").innerText(), "Sat 6, 5:00 pm");
  assert.deepEqual(wrong, []);
});

test("calendar entries that may be nothing to do", async () => {
  const typed = (title: string, when: string) => ({
    source: "LearnCalendar",
    course: "CS 241",
    title,
    when: on(when),
    says: "LEARN calendar",
  });
  const sites = semester();
  sites.items.push(typed("Client meeting", "02-09 14:00"));
  const { page, wrong } = await school(sites);
  const row = page.getByRole("region", { name: "Needs a date" }).locator("div.border-t", { hasText: "Client meeting" });
  await row.getByText("LEARN calendar: Tue Feb 9, 2:00 pm").waitFor();
  await row.getByRole("button", { name: "Not a deadline" }).waitFor();
  await row.getByRole("button", { name: "Tue 9, 2:00 pm" }).click();
  await row.waitFor({ state: "detached" });
  const entries = (await bench.call("saved")).entries;
  assert.equal(entries.find((e: { title: string }) => e.title === "Client meeting")?.when?.time, "14:00");
  await page.context().close();

  // The topics of its classes.
  for (let i = 0; i < 6; i++) sites.items.push(typed(`Graphs ${i}`, `02-${10 + i} 14:30`));
  const full = await school(sites);
  await full.page.getByRole("region", { name: "Sources" }).getByText("LEARN calendar: CS 241").waitFor();
  assert.equal(await full.page.getByRole("region", { name: "Needs a date" }).getByText("Graphs").count(), 0);
  await full.page
    .getByRole("region", { name: "Grades" })
    .getByRole("button", { name: /^CS 241/ })
    .click();
  await full.page.getByRole("complementary").getByRole("button", { name: "Graphs 3" }).waitFor();
  assert.deepEqual([wrong, full.wrong], [[], []]);
});

test("what a mark counts, and your own", async () => {
  const sites = semester();
  // The outline has one weight for all quizzes, and LEARN gives none.
  const words = "10%, shared by Quizzes 1-5";
  sites.items.push({ source: "Outline", course: "CS 241", title: "Quiz 1", when: on("02-01 23:59"), worth: words });
  sites.items.push({ source: "Outline", course: "CS 241", title: "Quiz 2", when: on("02-20 23:59"), worth: words });
  sites.grades!.push({ id: "q", course: "CS 241", title: "Quiz 1", shown: "6 / 10", percent: 60, weight: null });
  const { page, wrong } = await school(sites);
  await page
    .getByRole("region", { name: "Grades" })
    .getByRole("button", { name: /^CS 241/ })
    .click();
  const panel = page.getByRole("complementary");
  const rows = async (region: string) =>
    (await panel.getByRole("region", { name: region }).getByRole("listitem").allInnerTexts()).map((t) => t.replace(/\s+/g, " ").trim());
  assert.deepEqual(await rows("Graded"), ["A1 Worth 8% 84%", "Quiz 1 Not counted 60%"]);
  assert.ok((await rows("Remaining")).includes("Quiz 2 Feb 20"));

  const dialog = page.getByRole("dialog");
  await panel.getByRole("region", { name: "Graded" }).getByRole("button", { name: "Quiz 1" }).click();
  await dialog.getByText(words).waitFor();
  const [worth, mark] = [dialog.getByLabel("Worth (%)"), dialog.getByLabel("Mark (%)")];
  assert.deepEqual([await worth.inputValue(), await mark.inputValue()], ["", "60"]);
  const save = dialog.getByRole("button", { name: "Save" });
  await worth.fill("120");
  assert.equal(await save.isDisabled(), true);
  await worth.fill("2");
  await mark.fill("70");
  await save.click();
  await page.getByText("Quiz 1 saved").waitFor();
  assert.deepEqual(await rows("Graded"), ["A1 Worth 8% 84%", "Quiz 1 Worth 2% 70%"]);
  await panel.getByText("81%", { exact: true }).waitFor();
  // Without yours it is LEARN's again.
  await panel.getByRole("region", { name: "Graded" }).getByRole("button", { name: "Quiz 1" }).click();
  await mark.fill("");
  await save.click();
  await panel.getByText("Worth 2%").waitFor();
  await panel.getByText("60%", { exact: true }).waitFor();
  assert.deepEqual(wrong, []);
});

test("a question stays until it is answered, and one with a day comes first", async () => {
  const sites = semester();
  // The first was over before the app read any of it.
  sites.lines = {
    "PHYS 121": ["Lab 0 report is due January 15", "Reading log is due the week of February 22", "The test is on February 12"],
  };
  await bench.seed(sites);
  const asked = async (now?: string) => {
    const { page } = await bench.open({ now });
    await page.getByRole("navigation").getByRole("button", { name: "School" }).click();
    const rows = page.getByRole("region", { name: "Needs a date" }).locator("div.border-t p");
    await rows.first().waitFor();
    const all = await rows.allInnerTexts();
    await page.context().close();
    return all;
  };
  const all = ["The test is on February 12", "Reading log is due the week of February 22", "Early in the term, with your group"];
  assert.deepEqual(await asked(), all);
  assert.deepEqual(await asked("2027-03-10T12:00:00-05:00"), all);
});

test("two dates", async () => {
  const sites = semester();
  sites.items.push({ source: "Outline", course: "STAT 231", title: "Quiz 4", when: on("02-17") });
  const { page } = await school(sites);
  const two = page.getByRole("region", { name: "Two dates" });
  await two.getByRole("button", { name: "Tue 16, 11:59 pm LEARN" }).waitFor();
  await two.getByRole("button", { name: "Wed 17 Course outlines" }).click();
  await two.waitFor({ state: "detached" });
  const saved = await bench.call("saved");
  assert.equal(saved.entries.find((e) => e.title === "Quiz 4")!.when!.day, "2027-02-17");
});

test("a date that is announced waits on what it is about", async () => {
  const sites = semester();
  const SAYS = "The midterm is moved to Tuesday, February 9 at 7 pm in RCH 101.";
  sites.posts = { "MATH 239": [post(SAYS)] };
  const { page, wrong } = await school(sites);
  const midterm = async () => (await bench.call("saved")).entries.filter((e) => e.when && e.title === "Midterm" && e.course === "MATH 239");
  const two = page.getByRole("region", { name: "Two dates" });
  await two.getByText(SAYS).waitFor();
  assert.equal(await page.getByRole("region", { name: "Needs a date" }).getByText(SAYS).count(), 0);
  // Keeping what Odyssey says answers it too.
  await two.getByRole("button", { name: "Wed 10, 7:00 pm Odyssey" }).click();
  await two.waitFor({ state: "detached" });
  assert.equal((await midterm())[0].when!.day, "2027-02-10");
  await page.getByRole("button", { name: "Undo" }).click();
  await two.getByRole("button", { name: "Tue 9, 7:00 pm, RCH 101 Announcement, Feb 2" }).click();
  await two.waitFor({ state: "detached" });
  const [m, second] = await midterm();
  assert.deepEqual([m.when!.day, m.when!.time, m.room, second], ["2027-02-09", "19:00", "RCH 101", undefined]);
  // Where it is from can still be read.
  await page.getByRole("button", { name: /^MATH 239/ }).click();
  await page.getByRole("complementary").getByRole("button", { name: "Midterm" }).click();
  await page.getByRole("dialog").getByText(SAYS).waitFor();
  assert.deepEqual(wrong, []);
});

test("something cancelled or changed is kept until you say otherwise", async () => {
  const sites = semester();
  sites.posts = { "MATH 239": [post("The midterm is cancelled.")], "CS 241": [post("Everyone gets 48 more hours for A3.")] };
  const { page } = await school(sites);
  const changes = page.getByRole("region", { name: "Changes" });
  const row = (text: string) => changes.locator("div.border-t", { hasText: text });
  await row("The midterm is cancelled.").getByText("Announcement, Feb 2").waitFor();
  await row("48 more hours").getByRole("button", { name: "Other date" }).click();
  await page.getByLabel("Date", { exact: true }).fill("2027-02-07");
  await page.getByRole("button", { name: "Save" }).click();
  await row("48 more hours").waitFor({ state: "detached" });
  await row("The midterm is cancelled.").getByRole("button", { name: "Keep" }).click();
  await changes.waitFor({ state: "detached" });
  await page.getByRole("button", { name: "Undo" }).click();
  await changes.getByRole("button", { name: "Delete" }).click();
  await changes.waitFor({ state: "detached" });
  const { entries } = await bench.call("saved");
  assert.equal(entries.find((e) => e.title === "Midterm" && e.course === "MATH 239")!.gone, true);
  assert.equal(entries.find((e) => e.title === "A3")!.when!.day, "2027-02-07");
});

test("an edit stays when the site changes its date", async () => {
  const { page } = await school(semester());
  await page.getByRole("complementary").getByRole("button", { name: "A3" }).click();
  await page.getByLabel("Date", { exact: true }).fill("2027-02-07");
  await page.getByRole("button", { name: "Save" }).click();
  await page.getByText("A3 saved").waitFor();
  const later = semester();
  later.items.find((i) => i.title === "A3")!.when = on("02-08 23:59");
  await bench.call("bench_sites", later);
  await page.getByRole("button", { name: "Refresh" }).click();
  const two = page.getByRole("region", { name: "Two dates" });
  await two.getByRole("button", { name: "Sun 7, 11:59 pm Yours" }).waitFor();
  await two.getByRole("button", { name: "Mon 8, 11:59 pm LEARN" }).waitFor();
  assert.equal((await bench.call("saved")).entries.find((e) => e.title === "A3")!.when!.day, "2027-02-07");
  await two.getByRole("button", { name: /Yours/ }).click();
  await two.waitFor({ state: "detached" });
});

test("sources", async () => {
  const { page } = await school(semester(), {
    ...semester(),
    problems: [
      { part: "Crowdmark", problem: "SignedOut" },
      { part: "Submissions", problem: "Refused" },
    ],
  });
  const sources = page.getByRole("region", { name: "Sources" });
  const row = (name: string) => sources.locator("div.border-t", { hasText: name });
  await row("Odyssey").getByText("2:10 pm").waitFor();
  const out = row("Crowdmark").getByText("Signed out, last checked Wed 3");
  assert.equal(await out.evaluate((e) => getComputedStyle(e).color), RED);
  assert.equal(await row("Crowdmark").getByRole("button", { name: "Sign in" }).count(), 1);
  await row("LEARN").getByText("Not available: Submissions").waitFor();
});

test("an outline that is missing, or that there are two of", async () => {
  const { page, wrong } = await school(outlined());
  const sources = page.getByRole("region", { name: "Sources" });
  await sources.getByText("Not found: CS 241").waitFor();
  await sources.getByText("No dates in outline: PHYS 121").waitFor();
  await sources.getByText("2 outlines: MATH 239").waitFor();
  await sources.getByRole("button", { name: "Choose MATH 239 outline" }).click();
  const dialog = page.getByRole("dialog", { name: "MATH 239 outline" });
  await dialog.getByRole("button", { name: "Section 001, Made Up" }).waitFor();
  await dialog.getByRole("button", { name: "Section 002, Some One" }).click();
  await dialog.waitFor({ state: "detached" });
  // It is read at once, and only this one.
  await page.getByRole("region", { name: "Updates" }).getByText("Assignment 7 added, Tue 9").waitFor();
  await sources.getByText("2 outlines").waitFor({ state: "detached" });
  const { entries } = await bench.call("saved");
  assert.ok(!entries.some((e) => e.title === "Assignment 6"));

  // The wrong one, seen later. What only that one had goes with it.
  await page.getByRole("navigation").getByRole("button", { name: "Settings" }).click();
  const field = page.getByLabel("MATH 239 outline");
  assert.equal(await field.evaluate((s: HTMLSelectElement) => s.selectedOptions[0].text), "Section 002, Some One");
  await field.selectOption({ label: "Section 001, Made Up" });
  await page.getByRole("navigation").getByRole("button", { name: "School" }).click();
  await page.getByRole("region", { name: "Updates" }).getByText("Assignment 6 added, Mon 8").waitFor();
  const after = await bench.call("saved");
  assert.deepEqual(
    after.entries.filter((e) => /Assignment [67]/.test(e.title)).map((e) => e.title),
    ["Assignment 6"],
  );
  assert.deepEqual(wrong, []);
});

test("the choice of an outline waits until its site can be read", async () => {
  const { page } = await school(outlined());
  const sources = page.getByRole("region", { name: "Sources" });
  await page.evaluate(() => ((window as any).fake.fail = { check: { reason: "Problem", detail: "Offline" } }));
  await sources.getByRole("button", { name: "Choose MATH 239 outline" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Section 002, Some One" }).click();
  await sources.getByText("Not read yet: MATH 239").waitFor();
  assert.equal(await sources.getByText("2 outlines").count(), 0);
});

test("unreadable PDFs and updates", async () => {
  const sites = semester();
  sites.files = { "PHYS 121": [{ id: 1, title: "Lab manual.pdf", changed: null, lines: [], unreadable: true }] };
  const { page } = await school(dayBefore(), sites);
  await page.getByRole("region", { name: "Unreadable PDFs" }).getByText("Lab manual.pdf").waitFor();
  const updates = page.getByRole("region", { name: "Updates" });
  await updates.getByText("A3 moved to Fri 5").waitFor();
  await updates.getByRole("button", { name: "View A3" }).click();
  await page.getByRole("dialog", { name: "CS 241" }).waitFor();
});

test("what you deleted can be put back", async () => {
  await bench.seed(semester());
  const events = ["Volleyball 7 pm weekly", "Dentist Feb 2"].map((text) => ({ id: null, day: "2027-02-04", text }));
  for (const event of events) await bench.call("set_event", event);
  const saved = await bench.call("saved");
  await bench.call("bench_now", "2027-02-04T19:20:00Z");
  for (const e of saved.events) await bench.call("set_event", { id: e.id, day: e.day, text: "" });
  const lab = saved.entries.find((e) => e.title === "Lab 2")!,
    line = saved.entries.find((e) => e.need?.line)!;
  for (const e of [lab, line]) await bench.call("change", { id: e.id, mark: e.mark, action: "delete" });
  // Another check doesn't bring it back.
  await bench.call("check", { missing: false, only: null });
  for (const phone of [false, true]) {
    const { page, wrong } = await bench.open({ phone });
    await page.getByRole("navigation").getByRole("button", { name: "School" }).click();
    const gone = page.getByRole("region", { name: "Deleted" });
    // The dentist would be over.
    await gone.getByRole("button", { name: "Deleted: 3" }).click();
    const rows = gone.getByRole("listitem");
    assert.deepEqual(
      (await rows.allInnerTexts()).map((t) => t.split("\n").filter(Boolean).join(" | ")),
      [
        "Lab 2 | PHYS 121, Tue 9, 5:00 pm | Put back",
        "Reading log is due the week of February 22 | PHYS 121 | Put back",
        "Volleyball 7 pm weekly | Event | Put back",
      ],
    );
    if (!phone) {
      await page.context().close();
      continue;
    }
    const back = (name: string) => gone.getByRole("button", { name: `Put back ${name}` });
    await back("Lab 2").click();
    await page.getByRole("status").getByText("Lab 2 put back").waitFor();
    await gone.getByRole("button", { name: "Deleted: 2" }).waitFor();
    await page.getByRole("status").getByRole("button", { name: "Undo" }).click();
    await gone.getByRole("button", { name: "Deleted: 3" }).waitFor();
    await back("Lab 2").click();
    await back("Volleyball 7 pm weekly").click();
    await page.getByRole("status").getByText("Volleyball 7 pm weekly put back").waitFor();
    await back("Reading log is due the week of February 22").click();
    await gone.waitFor({ state: "detached" });
    const now = await bench.call("saved");
    assert.equal(now.entries.filter((e) => e.gone).length, 0);
    assert.deepEqual(
      now.events.map((e) => e.text),
      ["Volleyball 7 pm weekly"],
    );
    assert.deepEqual(wrong, []);
  }
});

test("refreshing", async () => {
  const { page } = await school(semester());
  await page.evaluate(() => ((window as any).fake.slow = 700));
  await page.getByRole("button", { name: "Refresh" }).click();
  const button = page.getByRole("main").getByRole("button").first();
  await page.getByRole("button", { name: /^\w+ \d+, 2 of 4$/ }).waitFor();
  assert.equal(await button.isDisabled(), true);
  await page.getByRole("button", { name: "Refresh" }).waitFor();
  assert.equal(await page.evaluate(() => (window as any).fake.calls.filter((c: any) => c[0] === "check").length), 1);
});

test("editing several things at once is undone at once", async () => {
  const { page } = await school(semester());
  await page.getByRole("button", { name: /^MATH 239/ }).click();
  await page.getByRole("complementary").getByRole("button", { name: "Midterm" }).click();
  await page.getByLabel("Room").fill("DC 1350");
  await page.getByLabel("Seat").fill("7");
  await page.getByLabel("Date", { exact: true }).fill("2027-02-11");
  await page.getByRole("button", { name: "Save" }).click();
  await page.getByText("Midterm saved").waitFor();
  const midterm = async () => (await bench.call("saved")).entries.find((e) => e.title === "Midterm" && e.course === "MATH 239")!;
  let m = await midterm();
  assert.deepEqual(
    [m.when!.day, m.when!.time?.slice(0, 5), m.when!.until?.slice(0, 5), m.room, m.seat],
    ["2027-02-11", "19:00", "20:50", "DC 1350", "7"],
  );
  await page.getByRole("button", { name: "Undo" }).click();
  await page.getByRole("status").getByText("Midterm saved").waitFor({ state: "detached" });
  await page.waitForTimeout(200);
  m = await midterm();
  assert.deepEqual([m.when!.day, m.room, m.seat], ["2027-02-10", "MC 4021", "112"]);
});
