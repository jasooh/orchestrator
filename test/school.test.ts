import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { dayBefore, on, post, semester, startBench, type Bench, type Sites } from "./bench.ts";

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
