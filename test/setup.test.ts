import assert from "node:assert/strict";
import { after, before, beforeEach, test } from "node:test";
import type { Page } from "playwright";
import { semester, startBench, type Bench } from "./bench.ts";

let bench: Bench;
before(async () => void (bench = await startBench()));
after(() => bench.stop());
beforeEach(() => bench.call("bench_reset"));
/** What a command was called with, each time. */
const calls = (page: Page, name: string) =>
  page.evaluate((name) => (window as any).fake.calls.filter((c: unknown[]) => c[0] === name).map((c: unknown[]) => c[1]), name);

test("first run", async () => {
  await bench.call("bench_sites", semester());
  const { page, wrong } = await bench.open();
  const learn = page.locator("div", { has: page.getByText("LEARN", { exact: true }) }).last();
  assert.equal(await page.getByRole("button", { name: "Next" }).isDisabled(), true);
  assert.equal(await page.getByText("Optional").count(), 0);
  await learn.getByRole("button", { name: "Sign in" }).click();
  await learn.getByText("Connected").waitFor();
  await page.getByRole("button", { name: "Next" }).click();
  await page.getByRole("checkbox", { name: "STAT 231" }).waitFor();
  assert.equal(await page.getByLabel("Semester").evaluate((e: HTMLSelectElement) => e.selectedOptions[0].text), "Winter 2027");
  assert.equal(await page.getByRole("checkbox", { checked: true }).count(), 4);
  await page.getByRole("button", { name: "Done" }).click();
  // The system asks about alerts now, not at the first deadline.
  await page.getByRole("heading", { name: "Alerts" }).waitFor();
  await page.getByRole("switch", { name: "Open at login", checked: true }).waitFor();
  assert.equal((await calls(page, "finish_setup")).length, 1);
  await page.getByRole("switch").click();
  await page.getByRole("switch", { checked: false }).waitFor();
  assert.deepEqual(await calls(page, "open_at_login"), [{ on: false }]);
  await page.getByRole("button", { name: "Done" }).click();
  await page.getByRole("heading", { name: "Thursday, February 4" }).waitFor();
  await page.getByRole("button", { name: "Quiz 3", exact: true }).waitFor();
  assert.deepEqual(wrong, []);
});

test("set-up can be skipped", async () => {
  await bench.call("bench_sites", semester());
  const { page, wrong } = await bench.open();
  await page.getByRole("button", { name: "Skip" }).click();
  await page.getByRole("button", { name: "Done" }).click();
  await page.getByRole("region", { name: "To do" }).getByText("Winter 2027").waitFor();
  assert.equal(await page.getByRole("region", { name: "To do" }).locator(":scope > div").count(), 1);
  assert.equal(await page.getByText("Free").count(), 0);
  assert.equal(await page.getByText("Nothing due").count(), 0);
  assert.equal(await page.getByText("No courses").count(), 2);
  const tab = (name: string) => page.getByRole("navigation").getByRole("button", { name });
  await tab("School").click();
  await page.getByText("No courses").waitFor();
  assert.equal(await page.getByRole("button", { name: "Refresh" }).count(), 0);
  await tab("Money").click();
  await page.getByRole("heading", { name: "Money" }).first().waitFor();
  // It isn't opened again, and what is missing can be done from Today.
  await page.reload();
  await page.evaluate(() => ((window as any).fake.fail = { semesters: { reason: "Problem", detail: "SignedOut" } }));
  await page.getByRole("button", { name: "Choose" }).click();
  await page.getByRole("heading", { name: "Accounts" }).waitFor();
  await page.evaluate(() => ((window as any).fake.fail = {}));
  await page.getByRole("button", { name: "Sign in" }).first().click();
  await page.getByRole("button", { name: "Next" }).click();
  await page.getByRole("button", { name: "Done" }).click();
  await page.getByRole("button", { name: "Quiz 3", exact: true }).waitFor();
  assert.equal(await page.getByRole("button", { name: "Choose" }).count(), 0);
  assert.deepEqual(wrong, []);
});

test("a check goes on when it is skipped", async () => {
  await bench.call("bench_sites", semester());
  const { page } = await bench.open();
  await page.getByRole("button", { name: "Sign in" }).first().click();
  await page.getByRole("button", { name: "Next" }).click();
  await page.evaluate(() => {
    const fake = (window as any).fake;
    fake.before = new Promise((done) => (fake.end = done));
  });
  await page.getByRole("button", { name: "Done" }).click();
  await page.getByRole("heading", { name: "Checking" }).waitFor();
  await page.getByRole("button", { name: "Skip" }).click();
  await page.getByRole("button", { name: "Done" }).click();
  await page.getByRole("heading", { name: "Thursday, February 4" }).waitFor();
  await page.evaluate(() => (window as any).fake.end());
  await page.waitForTimeout(100);
  await page.getByRole("heading", { name: "Thursday, February 4" }).waitFor();
  assert.equal(await page.getByRole("status").innerText(), "");
});

test("a term without courses", async () => {
  await bench.call("bench_sites", semester());
  const { page } = await bench.open();
  await page.getByRole("button", { name: "Sign in" }).first().click();
  await page.getByRole("button", { name: "Next" }).click();
  await page.getByRole("checkbox", { name: "No courses" }).click();
  assert.equal(await page.getByRole("checkbox", { checked: true }).count(), 1);
  // One or the other.
  await page.getByRole("checkbox", { name: "CS 241" }).click();
  assert.equal(await page.getByRole("checkbox", { name: "No courses" }).isChecked(), false);
  await page.getByRole("checkbox", { name: "No courses" }).click();
  await page.getByRole("button", { name: "Done" }).click();
  await page.getByRole("button", { name: "Done" }).click();
  await page.getByRole("heading", { name: "Thursday, February 4" }).waitFor();
  assert.equal((await calls(page, "check")).length, 0);
  assert.equal(await page.getByRole("region", { name: "To do" }).count(), 0);
  await page.getByText("Free").waitFor();
  await page.getByText("Nothing due").waitFor();
  await page.getByRole("navigation").getByRole("button", { name: "School" }).click();
  await page.getByText("No courses").waitFor();
  assert.equal(await page.getByRole("button", { name: "Refresh" }).count(), 0);
  // It can be changed again.
  await page.getByRole("navigation").getByRole("button", { name: "Settings" }).click();
  await page.getByRole("region", { name: "Courses" }).getByText("No courses").waitFor();
  await page.getByRole("region", { name: "Courses" }).getByRole("button", { name: "Change" }).click();
  await page.getByRole("checkbox", { name: "No courses", checked: true }).waitFor();
  await page.getByRole("checkbox", { name: "CS 241" }).click();
  assert.equal(await page.getByRole("checkbox", { checked: true }).count(), 4);
  await page.getByRole("button", { name: "Done" }).click();
  await page.getByRole("button", { name: "Quiz 3", exact: true }).waitFor();
});

test("a phone can be used without a laptop", async () => {
  const { page, wrong } = await bench.open({ phone: true });
  await page.getByRole("button", { name: "Skip" }).click();
  const todo = page.getByRole("region", { name: "To do" });
  await todo.getByText("Laptop").waitFor();
  await page.getByRole("button", { name: "Money" }).click();
  await page.getByRole("button", { name: "Today" }).click();
  await todo.getByRole("button", { name: "Scan" }).click();
  assert.equal((await calls(page, "plugin:barcode-scanner|scan")).length, 1);
  assert.deepEqual(wrong, []);
});

test("sections", async () => {
  const sites = semester();
  const lecture = sites.meetings!["CS 241"][0];
  sites.meetings!["CS 241"] = [lecture, { ...lecture, section: "002", days: [1, 3], from: "16:00", until: "17:20" }];
  await bench.call("bench_sites", sites);
  const { page } = await bench.open();
  await page.getByRole("button", { name: "Sign in" }).first().click();
  await page.getByRole("button", { name: "Next" }).click();
  await page.getByRole("button", { name: "Done" }).click();
  await page.getByRole("heading", { name: "Sections" }).waitFor();
  assert.equal(await page.getByRole("group").count(), 1);
  await page.getByRole("button", { name: /^001/ }).waitFor();
  await page.getByRole("button", { name: /^002/ }).click();
  await page.locator("[aria-pressed=true]", { hasText: "002" }).waitFor();
  await page.getByRole("button", { name: "Done" }).click();
  await page.getByRole("heading", { name: "Alerts" }).waitFor();
  await page.getByRole("button", { name: "Done" }).click();
  await page.getByRole("heading", { name: "Thursday, February 4" }).waitFor();
  const week = await bench.call<{ items: { title: string; start: string }[] }[]>("days", { from: "2027-02-08", to: "2027-02-12" });
  assert.deepEqual(
    week.map((d) => d.items.filter((i) => i.title.startsWith("CS 241")).map((i) => i.start.slice(0, 5))),
    [["16:00"], [], ["16:00"], [], []],
  );
});

test("a cancelled sign-in goes back to Sign in without an error", async () => {
  const { page } = await bench.open();
  await page.evaluate(() => {
    const fake = (window as any).fake;
    fake.signIn.learn = () => new Promise((done) => (fake.cancel = () => done(false)));
  });
  await page.getByRole("button", { name: "Sign in" }).first().click();
  await page.getByRole("button", { name: "Cancel" }).click();
  await page.getByRole("button", { name: "Cancel" }).waitFor({ state: "detached" });
  assert.equal(await page.getByRole("button", { name: "Sign in" }).count(), 4);
  assert.equal(await page.getByRole("alert").count(), 0);
});

test("a check without a connection can be tried again or skipped", async () => {
  await bench.call("bench_sites", semester());
  const { page } = await bench.open();
  await page.evaluate(() => ((window as any).fake.fail = { check: { reason: "Problem", detail: "Offline" } }));
  await page.getByRole("button", { name: "Sign in" }).first().click();
  await page.getByRole("button", { name: "Next" }).click();
  await page.getByRole("button", { name: "Done" }).click();
  await page.getByRole("alert").getByText("No connection").waitFor();
  await page.evaluate(() => ((window as any).fake.fail = {}));
  await page.getByRole("button", { name: "Skip" }).waitFor();
  await page.getByRole("button", { name: "Try again" }).click();
  await page.getByRole("heading", { name: "Alerts" }).waitFor();
  await page.getByRole("button", { name: "Done" }).click();
  await page.getByRole("heading", { name: "Thursday, February 4" }).waitFor();
});
