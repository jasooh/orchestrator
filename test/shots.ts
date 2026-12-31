// Pictures of every screen, to look at: node test/shots.ts [folder] [scale]
import { mkdir } from "node:fs/promises";
import { chequing, fill, statement, unlock } from "./purse.ts";
import { dayBefore, on, post, semester, startBench } from "./bench.ts";

const folder = process.argv[2] ?? "shots",
  scale = +(process.argv[3] ?? 1);
await mkdir(folder, { recursive: true });
const bench = await startBench();
try {
  const now = semester();
  now.problems = [{ part: "Crowdmark", problem: "SignedOut" }];
  now.items.push({ source: "Outline", course: "STAT 231", title: "Quiz 4", when: on("02-17") });
  now.posts = { "MATH 239": [post("The midterm is moved to February 11 at 4:30 pm.")] };
  await bench.seed(dayBefore(), now);
  for (const [day, text] of [
    ["2027-02-04", "Volleyball 7 pm weekly"],
    ["2027-02-07", "Drop-in 2 pm weekly"],
    ["2027-02-20", "9man tryouts 10 am"],
  ])
    await bench.call("set_event", { id: null, day, text });
  for (const [kind, text] of [
    ["date", "Valentine’s Day Feb 14"],
    ["date", "Concert Mar 6"],
    ["date", "Anniversary Jun 12"],
    ["date", "Birthday Sep 23"],
    ["watch", "Allergic to peanuts"],
    ["watch", "No surprise parties"],
    ["watch", "Hates being late"],
  ])
    await bench.call("write_line", { kind, id: null, text, today: "2027-02-04" });
  const list = (name: string, ...lines: string[]) =>
    `<p><strong>${name}</strong></p><ul>${lines.map((l) => `<li><p>${l}</p></li>`).join("")}</ul>`;
  await bench.call("set_note", {
    text:
      list("Coffee", "Oat milk latte, less ice", "Decaf after 4 pm") +
      list("Gift ideas", "Film camera", "Ceramics class for two", "Blue scarf from the market") +
      list("Favourites", "Tulips, not roses", "Window seat", "Matcha anything"),
  });
  await fill(bench);
  await bench.call("shut_money", {});
  for (const [width, height] of [
    [1360, 850],
    [1120, 700],
  ]) {
    const { page, wrong } = await bench.open({ width, height, scale });
    for (const name of ["Today", "School", "Calendar", "Relationship", "Settings"]) {
      await page.getByRole("navigation").getByRole("button", { name }).click();
      if (name === "Calendar" && width === 1360) await page.getByRole("button", { name: /^Thursday, February 11/ }).click();
      await page.waitForTimeout(250);
      await page.screenshot({ path: `${folder}/${name.toLowerCase()}-${width}.png` });
      if (name !== "Settings") continue;
      await page.locator("main").evaluate((e) => e.scrollTo(0, 9999));
      await page.screenshot({ path: `${folder}/settings-${width}-end.png` });
    }
    if (width === 1360) {
      await page.getByRole("navigation").getByRole("button", { name: "Money" }).click();
      await page.waitForTimeout(250);
      await page.screenshot({ path: `${folder}/lock.png` });
    }
    await bench.call("shut_money", {});
    await unlock(page);
    await page.getByLabel("Price").fill("60");
    for (const name of ["Overview", "Plan", "Savings", "Debt", "Bills"]) {
      await page.getByRole("button", { name, exact: true }).click();
      await page.waitForTimeout(300);
      await page.screenshot({ path: `${folder}/money-${name.toLowerCase()}-${width}.png` });
      const main = page.locator("main");
      if (await main.evaluate((e) => e.scrollHeight > e.clientHeight + 4)) {
        await main.evaluate((e) => e.scrollTo(0, 9999));
        await page.waitForTimeout(100);
        await page.screenshot({ path: `${folder}/money-${name.toLowerCase()}-${width}-end.png` });
      }
    }
    await page.getByRole("button", { name: "Overview", exact: true }).click();
    const more =
      chequing().trimEnd() +
      '\nChequing,00000-0000000,2/3/2027,,"THE BOOK SHOP",,-31.20,\nChequing,00000-0000000,2/3/2027,,"ZEHRS WATERLOO",,-44.10,\n';
    await page.getByLabel("Statement file").setInputFiles(statement(more));
    await page.getByRole("table").waitFor();
    await page.screenshot({ path: `${folder}/money-import-${width}.png` });
    await page.getByRole("button", { name: "Cancel" }).click();
    if (width === 1360) {
      await page.getByRole("navigation").getByRole("button", { name: "Today" }).click();
      await page.getByRole("button", { name: "Lab 2", exact: true }).click();
      await page.screenshot({ path: `${folder}/item.png` });
      await page.keyboard.press("Escape");
      await page.getByRole("button", { name: "Add", exact: true }).click();
      await page.screenshot({ path: `${folder}/add.png` });
    }
    if (wrong.length) console.error(width, wrong);
    await page.context().close();
  }
  // A bad day: nothing was read for days, and a card should have been paid.
  await bench.call("shut_money", {});
  await bench.call("bench_now", "2027-02-13T17:00:00Z");
  const { page } = await bench.open({ width: 1360, height: 850, scale, now: "2027-02-13T17:00:00Z" });
  await page.getByText("Card payment", { exact: true }).waitFor();
  await page.screenshot({ path: `${folder}/today-late.png` });
} finally {
  await bench.stop();
}
