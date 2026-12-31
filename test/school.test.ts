import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { dayBefore, on, semester, startBench, type Bench, type Sites } from "./bench.ts";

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
  await needs.getByText("Early in the term, with your group").waitFor();
  await needs.getByRole("button", { name: "Add date" }).click();
  await page.getByRole("button", { name: "No date yet" }).click();
  await needs.waitFor({ state: "detached" });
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
