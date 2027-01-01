import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import type { Locator, Page } from "playwright";
import { closing, dayBefore, doubtful, on, post, outlined, semester, startBench, type Bench } from "./bench.ts";

let bench: Bench;
before(async () => void (bench = await startBench()));
after(() => bench.stop());

test("what is left today", async () => {
  const sites = semester();
  sites.items.push(
    { source: "LearnDropbox", course: "CS 241", title: "Late lab", when: on("02-02 17:00") },
    { source: "LearnDropbox", course: "MATH 239", title: "Reading", when: on("02-04 20:00") },
  );
  await bench.seed(sites);
  const { page, wrong } = await bench.open();
  await page.getByRole("heading", { name: "Thursday, February 4" }).waitFor();
  const box = page.locator("section").first();
  await box.getByText("3left today").waitFor();
  const todo = page.getByRole("region", { name: "To do" });
  // Late first, and red. Nothing late is among what comes later.
  const names = await todo.locator("button:not([role])").allTextContents();
  assert.deepEqual(names, ["Late lab", "Reading", "Quiz 3", "A3"]);
  assert.equal(await todo.getByText("Tue 2").evaluate((e) => getComputedStyle(e).color), "rgb(176, 13, 38)");
  assert.equal(await page.getByRole("region", { name: "Later" }).getByText("Late lab").count(), 0);

  const bar = page.getByRole("img", { name: /of 3 done/ });
  assert.equal(await bar.getAttribute("aria-label"), "0 of 3 done");
  await todo.getByRole("checkbox", { name: /^Quiz 3/ }).click();
  await box.getByText("2left today").waitFor();
  assert.equal(await bar.getAttribute("aria-label"), "1 of 3 done");
  await page.getByRole("status").getByRole("button", { name: "Undo" }).click();
  await box.getByText("3left today").waitFor();
  assert.deepEqual(wrong, []);
});

/** The text of each row, its parts apart. */
const parts = async (rows: Locator) => (await rows.allInnerTexts()).map((t) => t.split("\n").filter(Boolean).join(" | "));

test("tomorrow has a time, and midnight belongs to the evening before", async () => {
  const sites = semester();
  sites.items.push(
    { source: "LearnDropbox", course: "PHYS 121", title: "Night lab", when: on("02-05 00:00") },
    { source: "LearnDropbox", course: "PHYS 121", title: "Lab 1", when: on("02-05 08:30") },
    { source: "LearnDropbox", course: "MATH 239", title: "Reading", when: on("02-05") },
  );
  await bench.seed(sites);
  const laptop = await bench.open();
  await laptop.page.locator("section").first().getByText("2left today").waitFor();
  assert.deepEqual(await parts(laptop.page.getByRole("region", { name: "To do" }).locator("div.bg-row")), [
    "Quiz 3 | STAT 231, 4% | 11:59 pm",
    "Night lab | PHYS 121 | 11:59 pm",
    "Lab 1 | PHYS 121, 2% | Tomorrow, 8:30 am",
    "A3 | CS 241, 8% | Tomorrow, 11:59 pm",
    "Reading | MATH 239 | Tomorrow",
  ]);
  const { page } = await bench.open({ phone: true });
  await page.locator("section").first().getByText("2left today").waitFor();
  const todo = await parts(page.getByRole("region", { name: "To do" }).locator("div.bg-row"));
  assert.deepEqual(todo.slice(2), [
    "Lab 1 | PHYS 121, 2% | Tomorrow | 8:30 am",
    "A3 | CS 241, 8% | Tomorrow | 11:59 pm",
    "Reading | MATH 239 | Tomorrow",
  ]);
  assert.deepEqual(await parts(page.getByRole("region", { name: "Next 7 days" }).getByRole("listitem")), [
    "Lab 2 | PHYS 121, 2% | Tue 9 | 5:00 pm",
    "Midterm | MATH 239, 30% | Wed 10 | 7:00 pm",
  ]);
});

test("rest of day starts with what is on now or next", async () => {
  await bench.seed(semester());
  const rows = async (now: string) => {
    const { page } = await bench.open({ now });
    const list = page.locator("section").first().getByRole("listitem");
    await list.first().waitFor();
    const all = await list.allTextContents();
    await page.context().close();
    return all;
  };
  assert.deepEqual(await rows("2027-02-04T14:10:00-05:00"), ["2:30CS 241 lectureMC 4045", "11:59Quiz 3 dueSTAT 231"]);
  assert.equal((await rows("2027-02-04T10:30:00-05:00"))[0], "10:00PHYS 121 lectureDC 1351");
  assert.deepEqual(await rows("2027-02-04T15:50:00-05:00"), ["11:59Quiz 3 dueSTAT 231"]);
});

test("a signed-out site is something to do", async () => {
  await bench.seed(semester(), { ...semester(), problems: [{ part: "Crowdmark", problem: "SignedOut" }] });
  const { page } = await bench.open();
  const row = page.getByRole("region", { name: "To do" });
  await row.getByText("Crowdmark sign-in").waitFor();
  await bench.call("bench_sites", semester());
  await row.getByRole("button", { name: "Sign in" }).click();
  await row.getByText("Crowdmark sign-in").waitFor({ state: "detached" });
  const calls = await page.evaluate(() => (window as any).fake.calls.filter((c: any) => c[0] === "sign_in"));
  assert.deepEqual(calls, [["sign_in", { site: "crowdmark" }]]);
});

const down = () => ({ ...semester(), problems: [{ part: "Assignments", problem: "Down" }] });
/** What To do says of the sites. */
const siteRows = async (now: string | undefined, phone: boolean) => {
  const { page, wrong } = await bench.open({ now, phone });
  await page.getByRole("heading", { name: "Next 7 days" }).waitFor();
  await page.waitForTimeout(100);
  const text = await parts(page.getByRole("region", { name: "To do" }).locator("div.bg-row", { hasText: "ast checked" }));
  assert.deepEqual(wrong, []);
  await page.context().close();
  return text;
};

test("a site that was left out is asked for until you say that you don't use it", async () => {
  await bench.call("bench_reset");
  const out = ["Outline", "Odyssey"].map((part) => ({ part, problem: "SignedOut" }));
  await bench.call("bench_sites", { ...semester(), problems: out });
  await bench.call("semesters", { replace: false });
  await bench.call("choose_semester", { term: "1271", courses: {} });
  await bench.call("check", { missing: false, only: null });
  const { page, wrong } = await bench.open();
  const todo = page.getByRole("region", { name: "To do" });
  const rows = todo.locator(":scope > div", { hasText: "Not used" });
  await rows.nth(2).waitFor();
  assert.deepEqual(await parts(rows), [
    "Course outlines | Not used | Sign in",
    "Odyssey | Not used | Sign in",
    "Crowdmark | Not used | Sign in",
  ]);
  const phone = await bench.open({ phone: true });
  // Nothing to do there, so it stands below what is due in the next days.
  const there = phone.page.getByRole("region", { name: "Sites" }).locator(":scope > div", { hasText: "On laptop" });
  await there.nth(2).waitFor();
  assert.deepEqual(await parts(there), ["Course outlines | On laptop", "Odyssey | On laptop", "Crowdmark | On laptop"]);

  const not = (site: string) => rows.filter({ hasText: site }).getByRole("button", { name: "Not used" });
  await not("Odyssey").click();
  await page.getByRole("status").getByText("Odyssey not used").waitFor();
  assert.equal(await rows.count(), 2);
  await page.getByRole("status").getByRole("button", { name: "Undo" }).click();
  await rows.nth(2).waitFor();
  for (const site of ["Crowdmark", "Odyssey", "Course outlines"]) await not(site).click();
  await rows.first().waitFor({ state: "detached" });
  // Also after the next check.
  await bench.call("check", { missing: false, only: null });
  await page.reload();
  await todo.waitFor();
  assert.equal(await rows.count(), 0);
  assert.deepEqual([...wrong, ...phone.wrong], []);
});

test("several sign-ins, one after another", async () => {
  const out = ["Outline", "Odyssey", "Crowdmark"].map((part) => ({ part, problem: "SignedOut" }));
  await bench.seed(semester(), { ...semester(), problems: out });
  await bench.call("bench_sites", semester());
  const { page, wrong } = await bench.open();
  await page.evaluate(() => {
    const fake = (window as any).fake;
    fake.before = new Promise((done) => (fake.end = done));
  });
  const row = (site: string) => page.getByRole("region", { name: "To do" }).locator(":scope > div", { hasText: `${site} sign-in` });
  for (const site of ["Course outlines", "Odyssey", "Crowdmark"]) {
    await row(site).getByRole("button", { name: "Sign in" }).click();
    // Read later, by the last of the checks.
    await row(site).getByText("Signed in").waitFor();
  }
  await page.waitForTimeout(100);
  assert.equal(await page.getByRole("status").innerText(), "");
  await page.evaluate(() => (window as any).fake.end());
  await row("Crowdmark").waitFor({ state: "detached" });
  assert.equal(await row("Odyssey").count(), 0);
  const checks = await page.evaluate(() => (window as any).fake.calls.filter(([name]: [string]) => name === "check").length);
  assert.equal(checks, 3, "each new one ended the one before");
  assert.equal(await page.getByRole("status").innerText(), "");
  assert.deepEqual(wrong, []);
});

test("a check that a sign-in ended is made again if you leave the sign-in", async () => {
  await bench.seed(semester(), { ...semester(), problems: [{ part: "Crowdmark", problem: "SignedOut" }] });
  const { page } = await bench.open();
  await page.evaluate(() => {
    const fake = (window as any).fake;
    fake.before = new Promise((done) => (fake.end = done));
    fake.signIn.crowdmark = () => new Promise((done) => (fake.cancel = () => done(false)));
  });
  const tab = (name: string) => page.getByRole("navigation").getByRole("button", { name });
  await tab("School").click();
  await page.getByRole("button", { name: "Refresh" }).click();
  await page.getByRole("button", { name: "Checking" }).waitFor();
  await page.getByRole("button", { name: "Sign in" }).click();
  // Nothing else until then.
  assert.equal(await page.getByRole("button", { name: "Refresh" }).isDisabled(), true);
  await page.getByRole("status").getByRole("button", { name: "Cancel" }).click();
  await page.getByRole("button", { name: "Checking" }).waitFor();
  await page.evaluate(() => (window as any).fake.end());
  await page.getByRole("button", { name: "Refresh" }).waitFor();
});

test("a site that wasn't read for a day is said", async () => {
  await bench.seed(semester(), down(), down());
  assert.deepEqual(await siteRows(undefined, false), ["LEARN | Site down, last checked Tue 2 | Refresh"]);
  assert.deepEqual(await siteRows(undefined, true), ["LEARN | Site down, last checked Tue 2"]);
  // Within a day it is no news yet.
  await bench.seed(semester(), down());
  assert.deepEqual(await siteRows(undefined, false), []);
});

test("if nothing was read for a day it is said once", async () => {
  await bench.seed(semester());
  assert.deepEqual(await siteRows("2027-02-05T14:00:00-05:00", false), []);
  assert.deepEqual(await siteRows("2027-02-06T14:20:00-05:00", false), ["School | Last checked Thu 4 | Refresh"]);
  assert.deepEqual(await siteRows("2027-02-06T14:20:00-05:00", true), ["School | Last checked Thu 4 | On laptop"]);
  // The term is over.
  assert.deepEqual(await siteRows("2027-05-02T12:00:00-04:00", false), []);
});

const TEST = "The bonus tutorial test is moved to Friday, February 5 at 4:30pm.";

test("what isn't confirmed is seen before its day", async () => {
  const sites = semester();
  sites.lines = { ...sites.lines, "STAT 231": [TEST] };
  await bench.seed(sites);
  const { page, wrong } = await bench.open();
  const next = page.getByRole("region", { name: "Next 7 days" }).getByRole("listitem");
  await next.nth(2).waitFor();
  assert.deepEqual(await parts(next), [
    "Test | Not confirmed | STAT 231 | Fri 5, 4:30 pm",
    "Lab 2 | PHYS 121 | 2% | Tue 9, 5:00 pm",
    "Midterm | MATH 239 | 30% | Wed 10, 7:00 pm | MC 4021, seat 112",
  ]);
  // It opens with the site's words, and that day to save.
  await next.first().getByRole("button").click();
  const item = page.getByRole("dialog", { name: "STAT 231" });
  await item.getByText(TEST).waitFor();
  assert.equal(await item.getByLabel("Date", { exact: true }).inputValue(), "2027-02-05");
  await item.getByRole("button", { name: "Save" }).click();
  await page.getByRole("region", { name: "To do" }).getByText("Tomorrow, 4:30 pm").waitFor();
  assert.equal(await next.count(), 2);
  assert.deepEqual(wrong, []);
});

test("an exam that may be on another day is seen there too", async () => {
  const sites = semester();
  sites.posts = { "MATH 239": [post("The midterm is moved to February 24 at 7 pm in RCH 101.")] };
  sites.items.push({ source: "Outline", course: "CS 241", title: "Midterm", test: true, says: "Feb 9, 7 pm (tentative)", worth: "20%" });
  await bench.seed(sites);
  // That you don't know either takes nothing away.
  const guess = (await bench.call("saved")).entries.find((e) => e.course === "CS 241" && e.title === "Midterm")!;
  await bench.call("change", { id: guess.id, mark: guess.mark, action: { later: true } });
  const { page, wrong } = await bench.open();
  const rows = (name: string) => page.getByRole("region", { name }).getByRole("listitem").filter({ hasText: "Midterm" });
  await rows("Later").first().waitFor();
  assert.deepEqual(await parts(rows("Next 7 days")), [
    "Midterm | Not confirmed | CS 241 | 20% | Tue 9, 7:00 pm",
    "Midterm | Two dates | MATH 239 | 30% | Wed 10, 7:00 pm | MC 4021, seat 112",
  ]);
  assert.deepEqual(await parts(rows("Later")), [
    "Midterm | Two dates | MATH 239 | 30% | Wed 24, 7:00 pm | RCH 101",
    "Midterm | STAT 231 | 25% | Wed Mar 3, 7:00 pm",
  ]);
  const panel = page.getByRole("complementary");
  await panel.getByText("CS 241 midterm", { exact: true }).waitFor();
  await panel.getByRole("button", { name: "Not confirmed" }).click();
  assert.equal(await page.getByRole("dialog", { name: "CS 241" }).getByLabel("Date", { exact: true }).inputValue(), "2027-02-09");
  // The day that the site still has is over, and the announced one is ahead.
  for (const phone of [false, true]) {
    const { page } = await bench.open({ phone, now: "2027-02-12T12:00:00-05:00" });
    const next = phone ? page.getByRole("region", { name: "Next exam" }) : page.getByRole("complementary");
    await next.getByText("MATH 239 midterm", { exact: true }).waitFor();
    await next.getByText("Wed 24, 7:00 pm, RCH 101").waitFor();
    await next.getByText("Two dates").waitFor();
  }
  assert.deepEqual(wrong, []);
});

test("what isn't confirmed is seen on the phone, and on its day", async () => {
  const sites = semester();
  sites.items = sites.items.filter((i) => i.title !== "A3");
  sites.lines = { ...sites.lines, "STAT 231": [TEST] };
  await bench.seed(sites);
  const phone = await bench.open({ phone: true });
  const next = phone.page.getByRole("region", { name: "Next 7 days" }).getByRole("listitem");
  await next.nth(2).waitFor();
  assert.equal((await parts(next))[0], "Test | STAT 231, Not confirmed | Fri 5 | 4:30 pm");
  const line = phone.page.locator("main").getByText("No date: 3");
  await line.waitFor();
  await phone.page.getByText("Test, PHYS 121, Group contract").waitFor();
  await phone.page.getByRole("button", { name: "Add dates" }).click();
  await phone.page.getByRole("heading", { name: "School" }).waitFor();
  for (const now of ["2027-02-06T08:00:00-05:00", "2027-02-05T15:00:00-05:00", "2027-02-05T18:00:00-05:00"]) {
    const { page } = await bench.open({ now });
    const rest = page.locator("section").first();
    await rest.getByText("left today").waitFor();
    await page.waitForTimeout(100);
    const text = await parts(rest.getByRole("listitem"));
    // Nobody knows when it is over.
    assert.deepEqual(text, now.includes("02-05") ? ["4:30 | STAT 231 test | Not confirmed"] : [], now);
    assert.equal(await rest.getByText("Free").count(), now.includes("02-05") ? 0 : 1, now);
    await page.context().close();
  }
});

test("a section that isn't chosen is asked for", async () => {
  const sites = semester();
  const lecture = sites.meetings!["CS 241"][0];
  sites.meetings!["CS 241"] = [lecture, { ...lecture, section: "002", days: [1, 3], from: "16:00", until: "17:20" }];
  await bench.seed(sites);
  for (const phone of [false, true]) {
    const { page, wrong } = await bench.open({ phone });
    const rest = page.locator("section").first(),
      row = page.getByRole("region", { name: "To do" }).locator("div.bg-row", { hasText: "CS 241 section" });
    await row.getByText("LEC", { exact: true }).waitFor();
    // Nobody knows whether there is a lecture today.
    await rest.getByText("No class times: CS 241 LEC").waitFor();
    assert.equal(await rest.getByText("Free").count(), 0);
    await row.getByRole("button", { name: "Choose" }).click();
    const choice = page.getByRole("dialog", { name: "CS 241 section" });
    await choice.getByRole("button", { name: "002 Mon Wed 4:00 pm" }).waitFor();
    await choice.getByRole("button", { name: "001 Tue Thu 2:30 pm" }).click();
    await choice.waitFor({ state: "detached" });
    await row.waitFor({ state: "detached" });
    await rest.getByText("CS 241 lecture").waitFor();
    assert.equal(await rest.getByText("No class times").count(), 0);
    await page.getByRole("status").getByRole("button", { name: "Undo" }).click();
    await row.waitFor();
    assert.deepEqual(wrong, []);
    await page.context().close();
  }
});

test("a course without class times is named", async () => {
  const sites = semester();
  delete sites.meetings!["CS 241"];
  delete sites.meetings!["MATH 239"];
  await bench.seed(sites);
  const { page } = await bench.open({ now: "2027-02-06T09:00:00-05:00" });
  const rest = page.locator("section").first();
  await rest.getByText("No class times: CS 241, MATH 239").waitFor();
  assert.equal(await rest.getByText("Free").count(), 0);
  await page.getByRole("navigation").getByRole("button", { name: "Calendar" }).click();
  const panel = page.getByRole("complementary");
  await panel.getByText("No class times: CS 241, MATH 239").waitFor();
  assert.equal(await panel.getByText("Nothing planned").count(), 0);
  // Outside the term there are none to miss.
  await page.getByRole("button", { name: "January" }).click();
  await page.locator('[data-day="2026-12-30"]').click();
  await panel.getByText("Nothing planned").waitFor();
  assert.equal(await panel.getByText("No class times").count(), 0);
});

test("nothing is said of what was never read", async () => {
  await bench.call("bench_reset");
  await bench.call("bench_sites", semester());
  await bench.call("include_crowdmark", { include: true });
  await bench.call("semesters", { replace: false });
  await bench.call("choose_semester", { term: "1271", courses: {} });
  for (const phone of [false, true]) {
    const { page, wrong } = await bench.open({ phone });
    const main = page.locator("main"),
      rest = page.locator("section").first();
    await rest.getByText("–left today").waitFor();
    await rest.getByText("Not checked").waitFor();
    await page.getByRole("region", { name: "Next 7 days" }).getByText("Not checked").waitFor();
    if (!phone) await page.getByRole("complementary").getByText("Not checked").waitFor();
    const nothing = page.getByText(/^(Free|Nothing due|None|Nothing planned|No grades|No class times.*)$/);
    assert.equal(await nothing.count(), 0);
    await page.getByRole("navigation").getByRole("button", { name: "School" }).click();
    await main.getByRole("region", { name: "Updates" }).getByText("Not checked").waitFor();
    assert.equal(await nothing.count(), 0);
    if (phone) await page.getByRole("button", { name: /^CS 241/ }).click();
    await page.getByRole("region", { name: "Remaining" }).getByText("Not checked").waitFor();
    assert.equal(await nothing.count(), 0);
    if (phone) await page.getByRole("button", { name: "Close" }).click();
    await page.getByRole("navigation").getByRole("button", { name: "Calendar" }).click();
    if (!phone) await page.getByRole("complementary").getByText("Not checked").waitFor();
    assert.equal(await nothing.count(), 0);
    assert.deepEqual(wrong, []);
    await page.context().close();
  }
  // What you wrote yourself counts all the same.
  await bench.call("add", { new: { course: "CS 241", title: "Reading", when: { day: "2027-02-04", time: null, until: null } } });
  const { page } = await bench.open();
  await page.locator("section").first().getByText("1left today").waitFor();
});

test("a phone that shows no alerts says so", async () => {
  await bench.seed(semester());
  const { page } = await bench.open({ phone: true });
  const todo = page.getByRole("region", { name: "To do" });
  await todo.getByText("Quiz 3").waitFor();
  assert.equal(await todo.getByText("Notifications off").count(), 0);
  const refuse = (yes: boolean) =>
    page.evaluate((yes) => {
      (window as any).fake.refused = yes;
      // Back from the system's settings.
      dispatchEvent(new Event("focus"));
    }, yes);
  await refuse(true);
  await todo.getByText("Notifications off").waitFor();
  await refuse(false);
  await todo.getByText("Notifications off").waitFor({ state: "detached" });
});

test("the next exam", async () => {
  await bench.seed(semester());
  const panel = async (now?: string) => {
    const { page } = await bench.open({ now });
    await page.getByRole("heading", { name: "Updates" }).waitFor();
    const text = await page.getByRole("complementary").innerText();
    await page.context().close();
    return text;
  };
  const ahead = await panel();
  for (const t of ["6 days", "MATH 239 midterm", "Wed 10, 7:00 pm, MC 4021, seat 112"]) assert.ok(ahead.includes(t), t);
  assert.ok((await panel("2027-02-10T12:00:00-05:00")).includes("Today"));
  assert.ok((await panel("2027-02-10T20:00:00-05:00")).includes("Today"), "still on");
  assert.ok((await panel("2027-02-10T20:51:00-05:00")).includes("STAT 231 midterm"));
  const none = semester();
  none.items = none.items.filter((i) => !i.test);
  await bench.seed(none);
  assert.ok(!/next exam/i.test(await panel()));
});

test("the day of an exam", async () => {
  const sites = semester();
  sites.items = sites.items.filter((i) => i.title !== "Quiz 3");
  const final = { source: "Odyssey", course: "CS 241", title: "Final Exam", when: on("02-04 19:30-22:00"), test: true } as const;
  sites.items.push({ ...final, room: "PAC 8", seat: "1204" });
  await bench.seed(sites);
  const head = (page: Page) => page.locator("section").first();
  const first = await bench.open();
  await head(first.page).getByText("Examtoday", { exact: true }).waitFor();
  assert.equal(await first.page.getByText("left today").count(), 0);
  await first.page.getByRole("complementary").getByText("CS 241 final exam", { exact: true }).waitFor();
  // Once it is over nothing is left.
  const later = await bench.open({ now: "2027-02-04T22:01:00-05:00", phone: true });
  await head(later.page).getByText("0left today", { exact: true }).waitFor();
  // What is due as well is counted beside it.
  sites.items.push({ source: "LearnDropbox", course: "MATH 239", title: "Reading", when: on("02-04 20:00") });
  await bench.seed(sites);
  const { page } = await bench.open({ phone: true });
  await head(page).getByText("Examtoday, 1 left", { exact: true }).waitFor();
  // On the phone it is among the rest of the day, so the one after it is next.
  await page.locator("section").first().getByText("CS 241 final exam").waitFor();
  await page.getByRole("region", { name: "Next exam" }).getByRole("button", { name: "MATH 239 midterm", exact: true }).waitFor();
  // And two of them are said to be two.
  sites.items.push({ ...final, course: "PHYS 121", when: on("02-04 09:00-11:30") });
  await bench.seed(sites);
  const two = await bench.open({ now: "2027-02-04T08:00:00-05:00" });
  await head(two.page).getByText("2exams today, 1 left", { exact: true }).waitFor();
});

test("two exams at the same time", async () => {
  const sites = semester();
  const more = { source: "Outline", title: "Test 1", test: true } as const;
  // Without an end it counts as an hour.
  sites.items.push({ ...more, course: "STAT 231", when: on("02-10 20:30") }, { ...more, course: "PHYS 121", when: on("02-10 20:50") });
  await bench.seed(sites);
  const laptop = await bench.open();
  const week = (page: Page) => page.getByRole("region", { name: "Next 7 days" }).getByRole("listitem");
  await week(laptop.page).getByText("Midterm").waitFor();
  assert.deepEqual((await parts(week(laptop.page))).slice(1), [
    "Midterm | Same time | MATH 239 | 30% | Wed 10, 7:00 pm | MC 4021, seat 112",
    "Test 1 | Same time | STAT 231 | Wed 10, 8:30 pm",
    "Test 1 | Same time | PHYS 121 | Wed 10, 8:50 pm",
  ]);
  const red = (e: Locator) => e.evaluate((e) => getComputedStyle(e).color);
  assert.equal(await red(week(laptop.page).getByText("Same time").first()), "rgb(176, 13, 38)");
  await laptop.page.getByRole("complementary").getByText("Same time: STAT 231 test 1", { exact: true }).waitFor();
  const { page } = await bench.open({ phone: true });
  await week(page).getByText("Midterm").waitFor();
  assert.deepEqual((await parts(week(page))).slice(1, 2), ["Midterm | MATH 239, 30% | Same time | Wed 10 | 7:00 pm"]);
  await page.getByRole("region", { name: "Next exam" }).getByText("Same time: STAT 231 test 1", { exact: true }).waitFor();
  // In School too, as long as both are ahead.
  await page.getByRole("navigation").getByRole("button", { name: "School" }).click();
  await page.getByRole("button", { name: /^PHYS 121/ }).click();
  await page
    .getByRole("region", { name: "Remaining" })
    .getByRole("listitem")
    .filter({ hasText: "Test 1" })
    .getByText("Same time")
    .waitFor();
  const last = await bench.open({ now: "2027-02-10T20:29:00-05:00" });
  await last.page.getByRole("region", { name: "To do" }).getByText("Same time").first().waitFor();
  const over = await bench.open({ now: "2027-02-10T20:31:00-05:00" });
  await over.page.getByRole("heading", { name: "Updates" }).waitFor();
  assert.equal(await over.page.getByText("Same time").count(), 0);
});

test("a date in doubt is marked where it stands", async () => {
  const sites = semester();
  sites.items.find((i) => i.title === "Midterm" && i.course === "STAT 231")!.when = on("02-25 19:00-20:30");
  sites.posts = {
    "MATH 239": [post("The midterm is cancelled.")],
    "CS 241": [post("A3 is now due February 8.")],
    "STAT 231": [post("The midterm is moved up to February 9 at 7 pm.")],
  };
  for (const phone of [false, true]) {
    await bench.seed(sites);
    const { page, wrong } = await bench.open({ phone });
    const region = (name: string) => page.getByRole("region", { name });
    const mark = region("To do").locator("div.bg-row", { hasText: "A3" }).getByText("Two dates");
    assert.equal(await mark.evaluate((e) => getComputedStyle(e).color), "rgb(176, 13, 38)");
    const row = (text: string) => region("Next 7 days").getByRole("listitem").filter({ hasText: text });
    await row("MATH 239").getByText("Cancelled?").waitFor();
    // It may be on the 9th, so it stands there too.
    await row("STAT 231").getByText("Two dates").waitFor();
    assert.match((await row("STAT 231").textContent())!, /Tue 9/);
    await region("Later").getByRole("listitem").filter({ hasText: "Thu 25" }).getByText("Two dates").waitFor();
    const exam = phone ? region("Next exam") : page.getByRole("complementary");
    const open = (doubt: string) => (phone ? exam.getByRole("button") : exam.getByText(doubt)).click();
    // The one that may come first is the next, until you have said when it is.
    await exam.getByText("STAT 231 midterm", { exact: true }).waitFor();
    await open("Two dates");
    await page.getByRole("dialog", { name: "STAT 231" }).getByRole("button", { name: "Keep" }).click();
    await exam.getByText("Cancelled?").waitFor();
    await open("Cancelled?");
    await page.getByRole("dialog", { name: "MATH 239" }).getByText("The midterm is cancelled.").waitFor();
    await page.getByRole("button", { name: "Keep" }).click();
    await exam.getByText("Cancelled?").waitFor({ state: "detached" });
    await page.getByRole("status").getByRole("button", { name: "Undo" }).click();
    await exam.getByText("Cancelled?").waitFor();
    assert.deepEqual(wrong, []);
    await page.context().close();
  }
});

test("a missing outline is told, and one of two asked for", async () => {
  for (const phone of [false, true]) {
    await bench.seed(outlined());
    const { page, wrong } = await bench.open({ phone });
    const where = phone ? page.getByRole("main") : page.getByRole("complementary");
    await where.getByText("No outline: CS 241").waitFor();
    await where.getByText("No dates in outline: PHYS 121").waitFor();
    const row = page.getByRole("region", { name: "To do" }).locator("div.bg-row", { hasText: "MATH 239 outline" });
    await row.getByRole("button", { name: "Choose" }).click();
    await page.getByRole("dialog", { name: "MATH 239 outline" }).getByRole("button", { name: "Section 002, Some One" }).click();
    await row.waitFor({ state: "detached" });
    const checks = () =>
      page.evaluate(() => (window as any).fake.calls.filter(([name]: [string]) => name === "check").map(([, a]: any) => a));
    if (phone) {
      // Only the laptop can read it.
      await where.getByText("Outline not read yet: MATH 239").waitFor();
      assert.deepEqual(await checks(), []);
    } else {
      await page.getByRole("region", { name: "Next 7 days" }).getByRole("button", { name: "Assignment 7" }).waitFor();
      assert.deepEqual(await checks(), [{ missing: false, only: "MATH 239" }]);
      await page.getByRole("status").getByRole("button", { name: "Undo" }).click();
      await row.waitFor();
    }
    assert.deepEqual(wrong, []);
    await page.context().close();
  }
});

test("pages with the dates of last year are told in one line", async () => {
  await bench.seed(doubtful());
  const { page } = await bench.open();
  const panel = page.getByRole("complementary");
  await panel.getByText("Old dates: PHYS 121").waitFor();
  await panel.getByText("No date: 4").waitFor();
  const phone = (await bench.open({ phone: true })).page;
  await phone.getByText("Old dates: PHYS 121").waitFor();
});

test("what closes stands on that day, and late work says how long it is taken", async () => {
  for (const phone of [false, true]) {
    await bench.seed(closing());
    const { page, wrong } = await bench.open({ phone });
    const region = (name: string) => page.getByRole("region", { name });
    const row = (title: string) => region("To do").locator("div.bg-row", { hasText: title });
    await row("Reflection").getByText("Closes, PHYS 121, 5%", { exact: true }).waitFor();
    await row("Reflection").getByText("Tomorrow").waitFor();
    await row("Response").getByText("Closes Sat 6, 5:00 pm, STAT 231").waitFor();
    // It can be finished, although it has no date.
    await row("Reflection").getByRole("checkbox").click();
    await row("Reflection").getByRole("checkbox", { checked: true }).waitFor();
    await page.getByRole("status").getByRole("button", { name: "Undo" }).click();
    await row("Reflection").getByRole("checkbox", { checked: false }).waitFor();
    assert.deepEqual(wrong, []);
    await page.context().close();

    // On the phone it stands right below, under To do.
    if (!phone) {
      const friday = (await bench.open({ now: "2027-02-05T12:00:00-05:00" })).page;
      await friday.locator("section").first().getByText("Reflection closes").waitFor();
      await friday.context().close();
    }
    const sunday = (await bench.open({ phone, now: "2027-02-07T12:00:00-05:00" })).page;
    for (const title of ["Reflection", "Response"])
      await sunday.getByRole("region", { name: "To do" }).locator("div.bg-row", { hasText: title }).getByText("Closed").waitFor();
    await sunday.context().close();
  }
});

test("what its site has dropped stays, and is marked", async () => {
  const without = semester();
  without.items = without.items.filter((i) => !["A3", "Project proposal", "Final", "Group contract"].includes(i.title));
  await bench.seed(semester(), without);
  for (const phone of [false, true]) {
    const { page, wrong } = await bench.open({ phone });
    const region = (name: string) => page.getByRole("region", { name });
    await region("To do").locator("div.bg-row", { hasText: "A3" }).getByText("Not listed").waitFor();
    for (const name of ["Project proposal", "Final"])
      await region("Later").getByRole("listitem").filter({ hasText: name }).getByText("Not listed").waitFor();
    await page.getByRole("navigation").getByRole("button", { name: "School" }).click();
    for (const name of ["A3", "Project proposal", "Final", "Group contract"])
      await region("Updates").getByText(`${name}: not listed`).waitFor();
    await region("Needs a date").locator("div.border-t", { hasText: "Group contract" }).getByText("Not listed").waitFor();
    assert.deepEqual(wrong, []);
    await page.context().close();
  }
});

test("updates since the last check", async () => {
  await bench.seed(dayBefore(), semester());
  const { page } = await bench.open();
  const panel = page.getByRole("complementary");
  for (const t of ["A3 moved to Fri 5", "Midterm: MC 4021, seat 112", "Lab 1 graded: 88%", "No date: 2"])
    await panel.getByText(t).waitFor();
  await panel.getByRole("button", { name: "Add dates" }).click();
  await page.getByRole("heading", { name: "Needs a date" }).waitFor();
});

test("another room than the one you wrote", async () => {
  await bench.seed(dayBefore());
  const { page: first } = await bench.open();
  await first.getByRole("region", { name: "Next 7 days" }).getByRole("button", { name: "Midterm", exact: true }).click();
  await first.getByLabel("Room").fill("RCH 101");
  await first.getByRole("button", { name: "Save" }).click();
  await first.getByText("Midterm saved").waitFor();
  await first.context().close();
  await bench.call("bench_sites", semester());
  await bench.call("check", { missing: false, only: null });

  for (const phone of [false, true]) {
    const { page, wrong } = await bench.open({ phone });
    if (!phone) await page.getByRole("complementary").getByText("Midterm: Odyssey MC 4021, seat 112").waitFor();
    const exam = page
      .locator(phone ? "main" : "aside")
      .getByText("Two rooms")
      .first();
    await exam.waitFor();
    assert.equal(await exam.evaluate((e) => getComputedStyle(e).color), "rgb(176, 13, 38)");
    await page.getByRole("region", { name: "Next 7 days" }).getByRole("button", { name: "Midterm", exact: true }).click();
    const dialog = page.getByRole("dialog");
    const rows = dialog.locator("div", { has: page.getByRole("button", { name: /^(Keep|Use)$/ }) }).filter({ hasNot: page.locator("div") });
    assert.deepEqual(await rows.allInnerTexts(), ["Yours\nRCH 101\nKeep", "Odyssey\nMC 4021\nUse"]);
    await rows.getByRole("button", { name: phone ? "Use" : "Keep" }).click();
    await dialog.waitFor({ state: "detached" });
    await page.getByText("Two rooms").first().waitFor({ state: "detached" });
    await page.getByText(phone ? "Wed 10, 7:00 pm, MC 4021, seat 112" : "Wed 10, 7:00 pm, RCH 101, seat 112").waitFor();
    if (!phone) await page.getByRole("status").getByRole("button", { name: "Undo" }).click();
    if (!phone) await page.getByText("Two rooms").first().waitFor();
    assert.deepEqual(wrong, []);
    await page.context().close();
  }
});

test("nothing due, and midnight", async () => {
  const sites = semester();
  sites.items = sites.items.filter((i) => i.title !== "Quiz 3");
  await bench.seed(sites);
  const { page } = await bench.open({ now: "2027-02-04T23:59:30-05:00" });
  await page.getByText("0left today").or(page.locator("section").first().getByText("0")).first().waitFor();
  await page.clock.setFixedTime(new Date("2027-02-05T00:00:10-05:00"));
  await page.getByRole("heading", { name: "Friday, February 5" }).waitFor({ timeout: 8000 });
  await page.getByRole("img", { name: "0 of 1 done" }).waitFor();
});

test("an exam of your own", async () => {
  await bench.seed(semester());
  for (const phone of [false, true]) {
    const { page, wrong } = await bench.open({ phone });
    await page.getByRole("button", { name: "Add", exact: true }).click();
    const dialog = page.getByRole("dialog");
    await dialog.getByLabel("Name").fill("Oral");
    await dialog.getByLabel("Course").selectOption("CS 241");
    await dialog.getByLabel("Date", { exact: true }).fill("2027-02-08");
    await dialog.getByRole("checkbox", { name: "Exam" }).click();
    await dialog.getByLabel("From").fill("13:00");
    await dialog.getByLabel("Until").fill("13:30");
    await dialog.getByLabel("Room").fill("DC 2310");
    await dialog.getByRole("button", { name: "Save" }).click();
    await page.getByText("Mon 8, 1:00 pm, DC 2310").waitFor();
    await page.getByText("CS 241 oral").waitFor();
    const row = page.getByRole("region", { name: "Next 7 days" }).getByRole("button", { name: "Oral", exact: true });
    // It isn't one after all.
    await row.click();
    assert.equal(await dialog.getByLabel("Until").inputValue(), "13:30");
    await dialog.getByRole("checkbox", { name: "Exam" }).click();
    assert.equal(await dialog.getByLabel("Room").count(), 0);
    await dialog.getByRole("button", { name: "Save" }).click();
    await page.getByText("Oral saved").waitFor();
    await page.getByText("Wed 10, 7:00 pm, MC 4021, seat 112").waitFor();
    await page.getByRole("region", { name: "Next 7 days" }).getByRole("checkbox", { name: /^Oral/ }).waitFor();
    await row.click();
    await dialog.getByRole("button", { name: "Delete" }).click();
    await row.waitFor({ state: "detached" });
    assert.deepEqual(wrong, []);
    await page.context().close();
  }
});

test("adding something", async () => {
  await bench.seed(semester());
  const { page } = await bench.open();
  await page.getByRole("button", { name: "Add", exact: true }).click();
  const save = page.getByRole("button", { name: "Save" });
  assert.equal(await save.isDisabled(), true);
  await page.getByLabel("Name").fill("Study plan");
  assert.equal(await page.getByLabel("Course").inputValue(), "Other");
  await page.getByLabel("Date", { exact: true }).fill("2027-02-05");
  await save.click();
  await page.getByRole("region", { name: "To do" }).getByRole("button", { name: "Study plan", exact: true }).waitFor();
  await page.getByRole("button", { name: "Undo" }).click();
  await page.getByRole("button", { name: "Study plan", exact: true }).waitFor({ state: "detached" });

  // One outside the term stays open, and says so.
  await page.getByRole("button", { name: "Add", exact: true }).click();
  await page.getByLabel("Name").fill("Essay");
  await page.getByLabel("Course").selectOption("CS 241");
  await page.getByLabel("Date", { exact: true }).fill("2027-02-08");
  await page.keyboard.press("Enter");
  await page.getByRole("region", { name: "Next 7 days" }).getByRole("button", { name: "Essay" }).waitFor();
});

test("before the term begins, Add starts with its first day", async () => {
  await bench.seed(semester());
  const { page } = await bench.open({ now: "2026-12-30T10:00:00-05:00" });
  await page.getByRole("button", { name: "Add", exact: true }).click();
  assert.equal(await page.getByLabel("Date", { exact: true }).inputValue(), "2027-01-01");
  await page.getByLabel("Name").fill("Buy a lab coat");
  await page.getByRole("button", { name: "Save" }).click();
  await page.getByRole("status").getByText("Buy a lab coat added").waitFor();
});

test("a fault that isn't known says no more than that it didn't work", async () => {
  await bench.seed(semester());
  const { page } = await bench.open();
  await page.evaluate(() => ((window as any).fake.fail = { check: { reason: "Internal" } }));
  await page.getByRole("navigation").getByRole("button", { name: "School" }).click();
  await page.getByRole("button", { name: "Refresh" }).click();
  await page.getByRole("status").getByText("Didn't work", { exact: true }).waitFor();
});

test("what was ticked by accident can be found again", async () => {
  const sites = semester();
  sites.items.push(
    { source: "LearnDropbox", course: "CS 241", title: "Old lab", when: on("01-20 17:00") },
    { source: "LearnDropbox", course: "PHYS 121", title: "Reading", when: on("02-04 20:00") },
  );
  await bench.seed(sites);
  const saved = await bench.call("saved");
  for (const title of ["Old lab", "Reading", "Lab 2", "Assignment 5"]) {
    const e = saved.entries.find((e) => e.title === title)!;
    await bench.call("change", { id: e.id, mark: e.mark, action: { done: true } });
  }
  for (const phone of [false, true]) {
    const { page, wrong } = await bench.open({ phone });
    const todo = page.getByRole("region", { name: "To do" });
    // What was due today stands there already.
    await todo.getByRole("button", { name: "Done: 3" }).click();
    const rows = todo.getByRole("listitem");
    assert.deepEqual(
      await parts(rows),
      phone
        ? [
            "Assignment 5 | MATH 239, 3% | Thu 18 | 5:00 pm",
            "Lab 2 | PHYS 121, 2% | Tue 9 | 5:00 pm",
            "Old lab | CS 241 | Wed Jan 20 | 5:00 pm",
          ]
        : [
            "Assignment 5 | MATH 239 | 3% | Thu 18, 5:00 pm",
            "Lab 2 | PHYS 121 | 2% | Tue 9, 5:00 pm",
            "Old lab | CS 241 | Wed Jan 20, 5:00 pm",
          ],
    );
    await rows.filter({ hasText: "Lab 2" }).getByRole("checkbox").click();
    await page.getByRole("region", { name: "Next 7 days" }).getByRole("button", { name: "Lab 2", exact: true }).waitFor();
    await todo.getByRole("button", { name: "Done: 2" }).waitFor();
    await page.getByRole("status").getByRole("button", { name: "Undo" }).click();
    await todo.getByRole("button", { name: "Done: 3" }).waitFor();
    assert.deepEqual(wrong, []);
  }
  // Also when there is nothing else to do.
  const after = await bench.open({ now: "2027-05-10T10:00:00-04:00" });
  await after.page
    .getByRole("region", { name: "To do" })
    .getByRole("button", { name: /^Done: / })
    .waitFor();
});

test("the phone has a line for updates", async () => {
  await bench.seed(dayBefore(), semester());
  const { page } = await bench.open({ phone: true });
  const line = page.getByRole("main").getByRole("listitem").filter({ hasText: "Updates: 3" });
  await line.waitFor();
  assert.deepEqual(await parts(line), ["Updates: 3 | A3 moved to Fri 5, CS 241 | School"]);
  await line.getByRole("button", { name: "School" }).click();
  await page.getByRole("region", { name: "Updates" }).getByText("A3 moved to Fri 5").waitFor();
  const top = (await page.getByRole("heading", { name: "Updates" }).boundingBox())!.y;
  assert.ok(top < 500, `it is ${top} px down`);
  // Without news there is no line.
  await bench.seed(semester());
  const quiet = await bench.open({ phone: true });
  await quiet.page.getByRole("main").getByText("No date: 2").waitFor();
  assert.equal(await quiet.page.getByText(/^Updates/).count(), 0);
});

test("later by weeks, with every exam", async () => {
  const sites = semester();
  for (let i = 0; i < 9; i++)
    sites.items.push({ source: "LearnDropbox", course: "CS 241", title: `Lab ${10 + i}`, when: on(`03-${10 + i} 17:00`) });
  await bench.seed(sites);
  const { page } = await bench.open();
  const later = page.getByRole("region", { name: "Later" });
  const weeks = async () => {
    const all = await later.locator("h3, li").evaluateAll((all) => all.map((e) => (e.tagName === "H3" ? "# " : "") + e.textContent));
    return all.map((t) => t.replace(/(#.*)|^(.*?)(MATH|STAT|CS|PHYS).*/, (_, week, name) => week ?? name));
  };
  await later.getByRole("listitem").first().waitFor();
  const near = ["# Feb 12–14, 1 due, 5%", "Project proposal", "# Feb 15–21, 2 due, 7%", "Quiz 4", "Assignment 5"];
  const exams = ["# Mar 1–7, 1 exam, 25%", "Midterm"];
  // Three weeks are always listed, and every exam.
  assert.deepEqual(await weeks(), [...near, ...exams, "# Apr 12–18, 1 exam, 50%", "Final"]);
  await later.getByRole("button", { name: "Show all 14" }).click();
  await later.getByText("Lab 18").waitFor();
  assert.deepEqual((await weeks()).slice(7, 10), ["# Mar 8–14, 5 due", "Lab 10", "Lab 11"]);
  await later.getByRole("button", { name: "Show fewer" }).click();
  await later.getByText("Lab 18").waitFor({ state: "detached" });
  // A week that is in two months, with both.
  sites.items.push({ source: "Odyssey", course: "PHYS 121", title: "Final", when: on("04-01 09:00-11:30"), test: true, worth: "40%" });
  await bench.seed(sites);
  const next = await bench.open({ now: "2027-03-15T09:00:00-04:00" });
  await next.page.getByRole("region", { name: "Later" }).getByText("Mar 29–Apr 4, 1 exam, 40%").waitFor();
});

test("what has been late for more than a week stands below", async () => {
  const sites = semester();
  const more = { source: "LearnDropbox", course: "CS 241" } as const;
  sites.items.push(
    { ...more, title: "Old lab", when: on("01-20 17:00") },
    { ...more, title: "Essay", when: on("01-28 17:00") },
    { ...more, title: "Lab 1", when: on("02-02 17:00") },
  );
  await bench.seed(sites);
  const { page } = await bench.open();
  const names = (region: string) => page.getByRole("region", { name: region, exact: true }).locator("button:not([role])").allTextContents();
  await page.locator("section").first().getByText("3left today, 1 late", { exact: true }).waitFor();
  assert.deepEqual(await names("To do"), ["Essay", "Lab 1", "Quiz 3", "A3"]);
  const late = page.getByRole("region", { name: "Late", exact: true });
  assert.deepEqual(await names("Late"), ["Old lab"]);
  assert.equal(await late.getByText("Wed Jan 20").evaluate((e) => getComputedStyle(e).color), "rgb(176, 13, 38)");
  const order = await page.getByRole("main").locator("section h2").allTextContents();
  assert.deepEqual(order, ["Rest of day", "To do", "Next 7 days", "Late", "Later"]);
  // It stays there when it is ticked, to be seen and taken back.
  await late.getByRole("checkbox").click();
  await page.locator("section").first().getByText("3left today", { exact: true }).waitFor();
  assert.deepEqual(await names("Late"), ["Old lab"]);
});

test("the phone's first look has the next exam and the next days", async () => {
  const sites = semester();
  sites.items.push({ source: "LearnDropbox", course: "MATH 239", title: "Reading", when: on("02-04 20:00") });
  await bench.seed(sites);
  await bench.call("set_event", { id: null, day: "2027-02-04", text: "Volleyball 7 pm" });
  const seen = async (size: object) => {
    const { page } = await bench.open({ phone: true, ...size });
    const bar = page.locator("[data-bar]");
    await bar.waitFor();
    const end = (await bar.boundingBox())!.y;
    return { page, seen: async (e: Locator) => ((b) => b.y + b.height <= end)((await e.boundingBox())!) };
  };
  const one = await seen({});
  assert.equal(await one.seen(one.page.getByRole("region", { name: "Next exam" })), true);
  assert.equal(await one.seen(one.page.getByRole("region", { name: "Next 7 days" }).getByText("Lab 2")), true);
  const small = await seen({ width: 360, height: 640 });
  assert.equal(await small.seen(small.page.getByRole("region", { name: "Next exam" })), true);
  // What is due stands under To do, and is not said twice.
  const rest = one.page.locator("section").first().getByRole("listitem");
  assert.deepEqual(await parts(rest), ["2:30 | CS 241 lecture | MC 4045", "7:00 | Volleyball"]);
  const evening = await bench.open({ phone: true, now: "2027-02-04T21:00:00-05:00" });
  await evening.page.getByRole("region", { name: "To do" }).getByText("Quiz 3").waitFor();
  assert.equal(await evening.page.getByText("Free").count(), 0, "something is still due");
});
