// Pictures of the phone's screens, to look at: node test/phone-shots.ts [folder] [width]
import { mkdir } from "node:fs/promises";
import { dayBefore, on, post, semester, startBench } from "./bench.ts";
import { fill, PIN } from "./purse.ts";

const folder = process.argv[2] ?? "shots",
  width = +(process.argv[3] ?? 390);
await mkdir(folder, { recursive: true });
const bench = await startBench();
try {
  const now = semester();
  now.problems = [{ part: "Crowdmark", problem: "SignedOut" }];
  now.items.push({ source: "Outline", course: "STAT 231", title: "Quiz 4", when: on("02-17") });
  now.posts = { "MATH 239": [post("The midterm is moved to February 11 at 4:30 pm.")] };
  await bench.seed(dayBefore(), now);
  const today = "2027-02-04";
  await bench.call("set_event", { id: null, day: today, text: "Volleyball 7 pm weekly" });
  for (const [kind, text] of [
    ["date", "Valentine’s Day Feb 14"],
    ["date", "Concert Mar 6"],
    ["watch", "Allergic to peanuts"],
    ["watch", "Hates being late"],
  ])
    await bench.call("write_line", { kind, id: null, text, today });
  await bench.call("set_note", {
    text: "<p><strong>Coffee</strong></p><ul><li><p>Oat milk latte</p></li><li><p>Decaf after 4 pm</p></li></ul>",
  });
  await bench.call("set_buttons", {
    buttons: [
      { name: "Coffee", cents: 400, category: "Food" },
      { name: "Lunch", cents: 1400, category: "Food" },
      { name: "Bus", cents: 350, category: "Transport" },
      { name: "Snack", cents: 0, category: "Food" },
    ],
  });
  await fill(bench);
  await bench.call("shut_money");
  const { page, wrong } = await bench.open({ phone: true, width, height: 844, scale: 1 });
  const shot = async (name: string, end = true) => {
    await page.waitForTimeout(250);
    await page.screenshot({ path: `${folder}/p-${name}.png` });
    const main = page.locator("main");
    if (end && (await main.evaluate((e) => e.scrollHeight > e.clientHeight + 30))) {
      await main.evaluate((e) => e.scrollTo(0, 99999));
      await page.waitForTimeout(100);
      await page.screenshot({ path: `${folder}/p-${name}-end.png` });
    }
  };
  const press = (name: string | RegExp) =>
    page
      .getByRole("button", { name, exact: typeof name === "string" })
      .first()
      .click();
  const tab = (name: string) => page.getByRole("navigation").getByRole("button", { name }).click();
  await shot("today");
  await press("Other amount");
  await shot("pad", false);
  await press("Close");
  await press("Edit");
  await shot("edit", false);
  await press("Close");
  await press("Lab 2");
  await shot("item", false);
  await press("Close");
  await press("Settings");
  await shot("settings");
  await press("Close");
  await tab("School");
  await shot("school");
  await press(/^MATH 239/);
  await shot("course");
  await tab("Calendar");
  await shot("calendar");
  await tab("Relationship");
  await shot("relationship");
  await tab("Money");
  await shot("lock");
  await page.getByLabel("PIN", { exact: true }).fill(PIN);
  await press("Unlock");
  for (const name of ["Overview", "Plan", "Savings", "Debt", "Bills"]) {
    await press(name);
    await shot(`money-${name.toLowerCase()}`);
  }
  await press("Calculator");
  await page.getByLabel("Price").fill("60");
  await shot("calculator");
  if (wrong.length) console.error(wrong);
} finally {
  await bench.stop();
}
