import assert from "node:assert/strict";
import { after, before, test } from "node:test";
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

test("a date in doubt is marked where it stands", async () => {
  const sites = semester();
  sites.items.find((i) => i.title === "Midterm" && i.course === "STAT 231")!.when = on("02-25 19:00-20:30");
  sites.posts = {
    "MATH 239": [post("The midterm is cancelled.")],
    "CS 241": [post("A3 is now due February 8.")],
    "STAT 231": [post("The midterm is moved up to February 9 at 7 pm.")],
  };
  await bench.seed(sites);
  for (const phone of [false, true]) {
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
    await (phone ? exam.getByRole("button") : exam.getByText("Cancelled?")).click();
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
    await row("Reflection").getByText("Closes, PHYS 121, 5%").waitFor();
    await row("Reflection").getByText("Tomorrow").waitFor();
    await row("Response").getByText("Closes Sat 6, 5:00 pm, STAT 231").waitFor();
    // It can be finished, although it has no date.
    await row("Reflection").getByRole("checkbox").click();
    await row("Reflection").getByRole("checkbox", { checked: true }).waitFor();
    await page.getByRole("status").getByRole("button", { name: "Undo" }).click();
    await row("Reflection").getByRole("checkbox", { checked: false }).waitFor();
    assert.deepEqual(wrong, []);
    await page.context().close();

    const friday = (await bench.open({ phone, now: "2027-02-05T12:00:00-05:00" })).page;
    await friday.locator("section").first().getByText("Reflection closes").waitFor();
    await friday.context().close();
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

test("later is short until asked", async () => {
  const sites = semester();
  for (let i = 0; i < 9; i++)
    sites.items.push({ source: "LearnDropbox", course: "CS 241", title: `Lab ${10 + i}`, when: on(`03-${10 + i} 17:00`) });
  await bench.seed(sites);
  const { page } = await bench.open();
  const later = page.getByRole("region", { name: "Later" });
  await later.getByRole("listitem").first().waitFor();
  assert.equal(await later.getByRole("listitem").count(), 5);
  await later.getByRole("button", { name: /^Show all/ }).click();
  await later.getByText("Lab 18").waitFor();
});
