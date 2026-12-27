import assert from "node:assert/strict";
import { after, before, beforeEach, test } from "node:test";
import { semester, startBench, type Bench } from "./bench.ts";

let bench: Bench;
before(async () => void (bench = await startBench()));
after(() => bench.stop());
beforeEach(() => bench.call("bench_reset"));

test("first run", async () => {
  await bench.call("bench_sites", semester());
  const { page, wrong } = await bench.open();
  const learn = page.locator("div", { has: page.getByText("LEARN", { exact: true }) }).last();
  assert.equal(await page.getByRole("button", { name: "Next" }).isDisabled(), true);
  // Next to it are Crowdmark and Odyssey, which can be left out.
  assert.equal(await page.getByText("Optional").count(), 3);
  await learn.getByRole("button", { name: "Sign in" }).click();
  await learn.getByText("Connected").waitFor();
  await page.getByRole("button", { name: "Next" }).click();
  await page.getByRole("checkbox", { name: "STAT 231" }).waitFor();
  assert.equal(await page.getByLabel("Semester").evaluate((e: HTMLSelectElement) => e.selectedOptions[0].text), "Winter 2027");
  assert.equal(await page.getByRole("checkbox", { checked: true }).count(), 4);
  await page.getByRole("button", { name: "Done" }).click();
  await page.getByRole("heading", { name: "Thursday, February 4" }).waitFor();
  await page.getByRole("button", { name: "Quiz 3", exact: true }).waitFor();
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
  await page.getByRole("button", { name: "Try again" }).click();
  await page.getByRole("heading", { name: "Thursday, February 4" }).waitFor();
});
