import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { semester, startBench, type Bench } from "./bench.ts";

let bench: Bench;
before(async () => void (bench = await startBench()));
after(() => bench.stop());

test("cancelling a sign-in is not an error", async () => {
  await bench.seed(semester(), { ...semester(), problems: [{ part: "Crowdmark", problem: "SignedOut" }] });
  const { page } = await bench.open();
  await page.evaluate(() => {
    const fake = (window as any).fake;
    fake.signIn.crowdmark = () => new Promise((done) => (fake.cancel = () => done(false)));
  });
  await page.getByRole("button", { name: "Sign in" }).click();
  await page.getByRole("status").getByText("Crowdmark sign-in open").waitFor();
  await page.getByRole("status").getByRole("button", { name: "Cancel" }).click();
  await page.getByText("Crowdmark sign-in open").waitFor({ state: "detached" });
  assert.equal(await page.getByRole("status").innerText(), "");
  assert.equal(await page.getByRole("button", { name: "Sign in" }).isDisabled(), false);
});

test("a check in the background doesn't hold up Refresh", async () => {
  await bench.seed(semester());
  const { page } = await bench.open();
  await page.getByRole("navigation").getByRole("button", { name: "School" }).click();
  await page.evaluate(() => (window as any).fake.tell("progress", { step: "listed", courses: ["CS 241"], crowdmark: true, failed: [] }));
  await page.waitForTimeout(150);
  assert.equal(await page.getByRole("button", { name: "Refresh" }).isDisabled(), false);
});

test("what a check in the background found is shown", async () => {
  await bench.seed(semester());
  const { page } = await bench.open();
  await page.getByRole("button", { name: "Lab 2", exact: true }).waitFor();
  const next = semester();
  next.items.push({ source: "LearnDropbox", course: "CS 241", title: "Surprise", when: { day: "2027-02-05" } });
  await bench.call("bench_sites", next);
  await bench.call("check", { missing: false, only: null });
  await page.evaluate(() => (window as any).fake.tell("changed", null));
  await page.getByRole("button", { name: "Surprise", exact: true }).waitFor();
});

test("a new term", async () => {
  await bench.seed(semester());
  const row = async (now: string) => {
    const { page } = await bench.open({ now });
    await page.getByRole("heading", { name: "Next 7 days" }).waitFor();
    return page.getByRole("region", { name: "To do" }).getByRole("button", { name: "Choose" });
  };
  assert.equal(await (await row("2027-04-30T12:00:00-04:00")).count(), 0);
  const choose = await row("2027-05-01T12:00:00-04:00");
  await choose.click();
  await choose.page().getByRole("heading", { name: "Courses" }).waitFor();
});

test("the next term waits until nothing of this one is ahead", async () => {
  await bench.seed({ ...semester(), newer: "1275" });
  const at = async (now: string) => {
    const { page } = await bench.open({ now });
    await page.getByRole("heading", { name: "Next 7 days" }).waitFor();
    return page;
  };
  const row = "Spring 2027";
  // The final is on April 15 at 9 am.
  for (const now of ["2027-02-04T14:10:00-05:00", "2027-04-15T08:00:00-04:00"])
    assert.equal(await (await at(now)).getByText(row).count(), 0, now);
  const page = await at("2027-04-16T12:00:00-04:00");
  await page.getByRole("region", { name: "To do" }).getByText(row).waitFor();
  // It is known without another check, and is offered first.
  const chosen = () => page.getByLabel("Semester").evaluate((e: HTMLSelectElement) => e.selectedOptions[0].text);
  await page.getByRole("button", { name: "Choose" }).click();
  assert.equal(await chosen(), "Spring 2027");
  await page.getByRole("button", { name: "Cancel" }).click();
  await page.getByRole("navigation").getByRole("button", { name: "Settings" }).click();
  await page.getByRole("region", { name: "Courses" }).getByRole("button", { name: "Change" }).click();
  assert.equal(await chosen(), "Winter 2027");
  await page.getByRole("button", { name: "Cancel" }).click();

  // What you still have to do yourself counts too.
  const more = semester();
  more.items.push({ source: "LearnDropbox", course: "CS 241", title: "Report", when: { day: "2027-04-20" } });
  await bench.seed({ ...more, newer: "1275" });
  assert.equal(await (await at("2027-04-16T12:00:00-04:00")).getByText(row).count(), 0);
});
