import assert from "node:assert/strict";
import { after, before, beforeEach, test } from "node:test";
import type { Prefs } from "../src/api.ts";
import { semester, startBench, type Bench } from "./bench.ts";

let bench: Bench;
before(async () => void (bench = await startBench()));
after(() => bench.stop());
beforeEach(() => bench.seed(semester()).then(() => {}));

const settings = async () => {
  const { page, wrong } = await bench.open();
  await page.getByRole("navigation").getByRole("button", { name: "Settings" }).click();
  await page.getByRole("heading", { name: "Alerts" }).waitFor();
  return { page, wrong };
};
const alerts = async () => (await bench.call<{ alerts: Prefs }>("options")).alerts;
const DAY = 1440;

test("dragging a handle, saving and discarding", async () => {
  const { page, wrong } = await settings();
  const first = await alerts();
  assert.deepEqual(first.assignment, [2 * DAY, 240]);
  await page.getByText("No changes").waitFor();
  assert.equal(await page.getByRole("button", { name: "Discard" }).count(), 0);
  const handle = page.getByRole("slider", { name: "Assignments, time 1" });
  const at = (await handle.boundingBox())!;
  await page.mouse.move(at.x + 8, at.y + 12);
  await page.mouse.down();
  await page.mouse.move(at.x - 60, at.y + 12, { steps: 5 });
  await page.mouse.up();
  await page.getByText("1 unsaved change").waitFor();
  assert.equal(await handle.getAttribute("aria-valuetext"), "5 days before");
  assert.deepEqual(await alerts(), first, "nothing yet");
  await page.getByRole("button", { name: "Discard" }).click();
  assert.equal(await handle.getAttribute("aria-valuetext"), "2 days before");

  await handle.focus();
  await page.keyboard.press("ArrowLeft");
  assert.equal(await handle.getAttribute("aria-valuetext"), "3 days before");
  await page.getByRole("button", { name: "Save" }).click();
  await page.getByText("No changes").waitFor();
  assert.deepEqual((await alerts()).assignment, [3 * DAY, 240]);
  assert.deepEqual(wrong, []);
});

test("adding and removing times", async () => {
  const { page } = await settings();
  const group = page.getByRole("group", { name: "Assignments" });
  await group.getByRole("button", { name: "Add a time, Assignments" }).click();
  await group.getByRole("button", { name: "Add a time, Assignments" }).click();
  assert.equal(await group.getByRole("slider").count(), 4);
  const values = await group.getByRole("slider").evaluateAll((all) => all.map((e) => e.getAttribute("aria-valuetext")));
  assert.equal(new Set(values).size, 4, "each its own time");
  assert.ok(!values.includes("Evening before"));
  // Four is the most.
  assert.equal(await group.getByRole("button", { name: /^Add/ }).count(), 0);
  // One can't be pushed onto the next.
  await group.getByRole("slider").first().focus();
  for (let i = 0; i < 19; i++) await page.keyboard.press("ArrowRight");
  const pushed = await group.getByRole("slider").evaluateAll((all) => all.map((e) => e.getAttribute("aria-valuetext")));
  assert.equal(new Set(pushed).size, 4);
  while (await group.getByRole("button", { name: /^Remove/ }).count())
    await group
      .getByRole("button", { name: /^Remove/ })
      .first()
      .click();
  await group.getByText("Off").waitFor();
  await page.getByRole("button", { name: "Save" }).click();
  await page.getByText("No changes").waitFor();
  assert.deepEqual((await alerts()).assignment, []);
});

test("assignments step past the evening before", async () => {
  const { page } = await settings();
  const handle = page.getByRole("slider", { name: "Assignments, time 1" });
  await handle.focus();
  const seen = [];
  for (let i = 0; i < 3; i++) {
    await page.keyboard.press("ArrowRight");
    seen.push(await handle.getAttribute("aria-valuetext"));
  }
  assert.deepEqual(seen, ["1 day before", "12 hours before", "8 hours before"]);
  for (let i = 0; i < 2; i++) await page.keyboard.press("ArrowLeft");
  assert.equal(await handle.getAttribute("aria-valuetext"), "1 day before");
});

test("times of day and switches", async () => {
  const { page } = await settings();
  await page.getByRole("slider", { name: "Quiet from" }).focus();
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("ArrowRight");
  await page.getByText("12:30 am – 8:00 am").waitFor();
  await page.getByRole("switch", { name: "Daily summary" }).click();
  await page.getByRole("switch", { name: "Date changes" }).click();
  await page.getByText("3 unsaved changes").waitFor();
  await page.getByRole("button", { name: "Save" }).click();
  await page.getByText("No changes").waitFor();
  const now = await alerts();
  assert.deepEqual([now.quiet, now.summary, now.changes], [["00:30:00", "08:00:00"], null, false]);
});

test("alerts about money are for whole days", async () => {
  const { page, wrong } = await settings();
  const times = (name: string) =>
    page
      .getByRole("group", { name, exact: true })
      .getByRole("slider")
      .evaluateAll((all) => all.map((e) => e.getAttribute("aria-valuetext")));
  assert.deepEqual(await times("Bills"), ["5 days before", "1 day before"]);
  assert.deepEqual(await times("Card payments"), ["5 days before", "1 day before", "On the day"]);
  assert.deepEqual(await times("Tuition"), ["2 weeks before", "3 days before", "On the day"]);

  await page.getByRole("slider", { name: "Bills, time 2" }).focus();
  const seen = [];
  for (let i = 0; i < 3; i++) {
    await page.keyboard.press("ArrowRight");
    seen.push((await times("Bills"))[1]);
  }
  assert.deepEqual(seen, ["Evening before", "On the day", "On the day"]);
  const tuition = page.getByRole("group", { name: "Tuition", exact: true });
  await tuition.getByRole("button", { name: "Remove On the day, Tuition" }).click();
  await tuition.getByRole("button", { name: "Add a time, Tuition" }).click();
  assert.equal(new Set(await times("Tuition")).size, 3);

  await page.getByText("Sundays, 6:00 pm").waitFor();
  await page.getByRole("slider", { name: "Money check-in" }).focus();
  await page.keyboard.press("ArrowLeft");
  await page.getByText("Sundays, 5:30 pm").waitFor();
  await page.getByRole("switch", { name: "Tax return" }).click();
  await page.getByText("4 unsaved changes").waitFor();
  await page.getByRole("button", { name: "Save" }).click();
  await page.getByText("No changes").waitFor();
  const now = await alerts();
  assert.deepEqual(now.bills, [{ minutes: 5 * DAY }, { minutes: 0 }]);
  assert.deepEqual([now.check_in, now.tax], ["17:30:00", false]);
  await page.getByRole("switch", { name: "Money check-in" }).click();
  await page.getByRole("button", { name: "Save" }).click();
  await page.getByText("No changes").waitFor();
  assert.equal((await alerts()).check_in, null);
  assert.deepEqual(wrong, []);
});

test("leaving with unsaved changes asks", async () => {
  const { page } = await settings();
  await page.getByRole("switch", { name: "Date changes" }).click();
  const nav = page.getByRole("navigation");
  await nav.getByRole("button", { name: "Today" }).click();
  const ask = page.getByRole("dialog", { name: "Unsaved changes" });
  await page.keyboard.press("Escape");
  await ask.waitFor({ state: "detached" });
  await page.getByText("1 unsaved change").waitFor();
  await nav.getByRole("button", { name: "Today" }).click();
  await ask.getByRole("button", { name: "Save" }).click();
  await page.getByRole("heading", { name: "Thursday, February 4" }).waitFor();
  assert.equal((await alerts()).changes, false);
  // Nothing is asked on the way back out.
  await nav.getByRole("button", { name: "Settings" }).click();
  await page.getByRole("switch", { name: "Date changes" }).click();
  await nav.getByRole("button", { name: "School" }).click();
  await ask.getByRole("button", { name: "Discard" }).click();
  await page.getByRole("heading", { name: "School" }).waitFor();
  assert.equal((await alerts()).changes, false);
});

test("accounts, sections and deleting everything", async () => {
  const sites = semester();
  const lecture = sites.meetings!["CS 241"][0];
  sites.meetings!["CS 241"] = [lecture, { ...lecture, section: "002", days: [1, 3] }];
  await bench.seed(sites, { ...sites, problems: [{ part: "Crowdmark", problem: "SignedOut" }] });
  const { page } = await settings();
  const accounts = page.getByRole("region", { name: "Accounts" });
  assert.equal(await accounts.getByText("Connected").count(), 3);
  await accounts.getByText("Expired").waitFor();
  assert.equal(await accounts.getByRole("button", { name: "Sign in" }).count(), 1);
  await page.getByRole("region", { name: "Sections" }).getByRole("combobox").selectOption("002");
  await page.waitForTimeout(200);
  assert.equal((await bench.call("saved")).sections[0].chosen, "002");

  await page.getByRole("button", { name: "Delete everything" }).click();
  await page.getByText("Delete everything?").waitFor();
  assert.ok((await bench.call("saved")).semester);
  await page.getByRole("button", { name: "Delete", exact: true }).click();
  await page.getByRole("heading", { name: "Accounts" }).waitFor();
  assert.equal((await bench.call("saved")).semester, null);
});

test("only a site that was read is connected", async () => {
  const down = { ...semester(), problems: [{ part: "Odyssey", problem: "Down" }] };
  await bench.seed(semester(), down, down);
  for (const phone of [false, true]) {
    const { page } = await bench.open({ phone });
    if (phone) await page.getByRole("button", { name: "Settings" }).click();
    else await page.getByRole("navigation").getByRole("button", { name: "Settings" }).click();
    const row = page.getByRole("region", { name: "Accounts" }).locator("div.border-t", { hasText: "Odyssey" });
    await row.getByText("Site down").waitFor();
    assert.equal(await row.getByText("Connected").count(), 0);
    assert.equal(await page.getByRole("region", { name: "Accounts" }).getByText("Connected").count(), 3);
    // That of the oldest one.
    await page.locator("section", { hasText: "Last checked" }).last().getByText("Tue 2").waitFor();
    await page.context().close();
  }
});

test("a course that is gone", async () => {
  const gone = { ...semester(), courses: ["CS 241", "MATH 239", "PHYS 121"] };
  gone.items = gone.items.filter((i) => i.course !== "STAT 231");
  await bench.seed(semester(), gone);
  const { page, wrong } = await bench.open();
  await page.getByRole("button", { name: "Settings" }).click();
  await page.getByRole("button", { name: "Change" }).click();
  const row = page.locator("label").filter({ hasText: "STAT 231" });
  assert.equal(await row.innerText(), "STAT 231\nNot listed");
  await row.getByRole("checkbox").click();
  await page.getByRole("button", { name: "Done" }).click();
  await page.getByRole("heading", { name: "Thursday, February 4" }).waitFor();
  await bench.call("check", { missing: false, only: null });
  assert.deepEqual((await bench.call("saved")).courses, ["CS 241", "MATH 239", "PHYS 121"]);
  assert.deepEqual(wrong, []);
});

test("changing courses", async () => {
  const { page } = await settings();
  await page.getByRole("button", { name: "Change" }).click();
  await page.getByRole("checkbox", { name: "PHYS 121" }).click();
  await page.getByRole("button", { name: "Done" }).click();
  await page.getByRole("heading", { name: "Thursday, February 4" }).waitFor();
  assert.deepEqual((await bench.call("saved")).courses, ["CS 241", "MATH 239", "STAT 231"]);
});
