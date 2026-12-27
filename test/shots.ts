// Pictures of every screen, to look at: node test/shots.ts [folder]
import { mkdir } from "node:fs/promises";
import { dayBefore, on, semester, startBench } from "./bench.ts";

const folder = process.argv[2] ?? "shots";
await mkdir(folder, { recursive: true });
const bench = await startBench();
try {
  const now = semester();
  now.problems = [{ part: "Crowdmark", problem: "SignedOut" }];
  now.items.push({ source: "Outline", course: "STAT 231", title: "Quiz 4", when: on("02-17") });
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
  for (const [width, height] of [
    [1360, 850],
    [1120, 700],
  ]) {
    const { page, wrong } = await bench.open({ width, height, scale: 1 });
    for (const name of ["Today", "School", "Calendar", "Relationship", "Settings"]) {
      await page.getByRole("navigation").getByRole("button", { name }).click();
      if (name === "Calendar" && width === 1360) await page.getByRole("button", { name: /^Thursday, February 11/ }).click();
      await page.waitForTimeout(250);
      await page.screenshot({ path: `${folder}/${name.toLowerCase()}-${width}.png` });
    }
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
} finally {
  await bench.stop();
}
