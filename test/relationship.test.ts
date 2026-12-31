import assert from "node:assert/strict";
import { after, before, beforeEach, test } from "node:test";
import { semester, startBench, type Bench } from "./bench.ts";

let bench: Bench;
before(async () => void (bench = await startBench()));
after(() => bench.stop());
beforeEach(() => bench.seed(semester()).then(() => {}));

const today = "2027-02-04";
const open = async (look = {}) => {
  const { page, wrong } = await bench.open(look);
  await page.getByRole("navigation").getByRole("button", { name: "Relationship" }).click();
  await page.getByRole("heading", { name: "Relationship", exact: true }).waitFor();
  return { page, wrong };
};
const put = (kind: "watch" | "date", ...texts: string[]) =>
  texts.reduce((p, text) => p.then(() => bench.call("write_line", { kind, id: null, text, today }).then(() => {})), Promise.resolve());

test("dates: typed one after another, the next one is large", async () => {
  const { page, wrong } = await open();
  const dates = page.getByRole("region", { name: "Dates" });
  await dates.getByLabel("New date").fill("Birthday Sep 23");
  await page.keyboard.press("Enter");
  await dates.getByLabel("Date: Birthday Sep 23").waitFor();
  await page.waitForFunction(() => (document.activeElement as HTMLInputElement).value === "");
  await page.keyboard.type("Concert Mar 6");
  await page.keyboard.press("Enter");
  await dates.getByText("Sat. In 30 days").waitFor();
  await dates.getByText("Thu, every year. In 231 days").waitFor();
  const next = page.getByRole("region", { name: "Next date" });
  assert.equal(await next.innerText().then((t) => t.replace(/\s+/g, " ").toLowerCase()), "next date 30 days concert");
  // Birthdays have their bell on, others don't.
  const bell = (name: string) => dates.getByRole("button", { name: `Reminder: ${name}` });
  assert.equal(await bell("Birthday Sep 23").getAttribute("aria-pressed"), "true");
  await bell("Concert Mar 6").click();
  await dates.locator('[aria-label="Reminder: Concert Mar 6"][aria-pressed=true]').waitFor();
  assert.deepEqual(wrong, []);
});

test("dates: none in it, over, today and tomorrow", async () => {
  await put("date", "Something nice", "Dinner today, Feb 4", "Movie Feb 5", "Trip 2027-01-20");
  const { page } = await open();
  const dates = page.getByRole("region", { name: "Dates" });
  await dates.getByText("No date").waitFor();
  await dates.getByText("Thu. Today").waitFor();
  await dates.getByText("Fri. Tomorrow").waitFor();
  await dates.getByText("Over").waitFor();
  assert.equal(await dates.getByRole("button", { name: /^Reminder/ }).count(), 2);
  await page.getByRole("region", { name: "Next date" }).getByText("Today", { exact: true }).waitFor();
});

test("watch out for: writing, deleting and undoing", async () => {
  const { page } = await open();
  const list = page.getByRole("region", { name: "Watch out for" });
  for (const text of ["Allergic to peanuts", "Being late", "Surprise parties"]) {
    await list.getByLabel("New line").fill(text);
    await page.keyboard.press("Enter");
    await list.getByLabel(`Line: ${text}`).waitFor();
  }
  const all = () => list.getByRole("textbox").evaluateAll((e) => e.map((i) => (i as HTMLInputElement).value));
  await list.getByLabel("Line: Being late").fill("");
  await page.keyboard.press("Enter");
  await list.getByLabel("Line: Being late").waitFor({ state: "detached" });
  assert.deepEqual(await all(), ["Allergic to peanuts", "Surprise parties", ""]);
  await page.getByRole("button", { name: "Undo" }).click();
  await list.getByLabel("Line: Being late").waitFor();
  assert.deepEqual(await all(), ["Allergic to peanuts", "Being late", "Surprise parties", ""]);
});

test("notes: bold, lists, and they are there again", async () => {
  const { page, wrong } = await open();
  const notes = page.getByRole("textbox", { name: "Notes" });
  await notes.click();
  await page.getByRole("button", { name: "Bold" }).click();
  await page.keyboard.type("Coffee");
  assert.equal(await page.getByRole("button", { name: "Bold" }).getAttribute("aria-pressed"), "true");
  await page.getByRole("button", { name: "Bold" }).click();
  await page.keyboard.press("Enter");
  await page.getByRole("button", { name: "List" }).click();
  await page.keyboard.type("Oat milk latte");
  // Left at once, before anything could be saved on its own.
  await page.getByRole("navigation").getByRole("button", { name: "Today" }).click();
  await page.getByRole("navigation").getByRole("button", { name: "Relationship" }).click();
  await notes.getByText("Oat milk latte").waitFor();
  assert.equal(await notes.locator("strong").innerText(), "Coffee");
  assert.equal(await notes.locator("li").innerText(), "Oat milk latte");
  await notes.locator("li").click();
  await page.keyboard.press("End");
  await page.keyboard.type(", less ice");
  await page.waitForTimeout(1500);
  assert.match(await bench.call<string>("note"), /Oat milk latte, less ice/);
  assert.deepEqual(wrong, []);
});

test("notes: nothing is lit before they are clicked", async () => {
  await bench.call("set_note", { text: "<p><strong>Coffee</strong></p>" });
  const { page } = await open();
  await page.getByText("Coffee").waitFor();
  const bold = page.getByRole("button", { name: "Bold" });
  assert.equal(await bold.getAttribute("aria-pressed"), "false");
  await page.getByText("Coffee").click();
  await page.locator('[aria-label="Bold"][aria-pressed=true]').waitFor();
});

test("notes: undo there is undo of the words", async () => {
  await put("watch", "Being late");
  const { page } = await open();
  const line = page.getByLabel("Line: Being late");
  await line.fill("");
  await page.keyboard.press("Enter");
  await line.waitFor({ state: "detached" });
  await page.getByRole("textbox", { name: "Notes" }).click();
  await page.keyboard.type("Tulips");
  await page.keyboard.press("Control+z");
  await page.waitForTimeout(150);
  assert.equal(
    await page
      .getByRole("textbox", { name: "Notes" })
      .innerText()
      .then((t) => t.trim()),
    "",
  );
  assert.equal(await line.count(), 0);
});

test("notes: a page pasted in loses all but its words", async () => {
  const { page, wrong } = await open();
  await page.getByRole("textbox", { name: "Notes" }).click();
  await page.evaluate(() => {
    const data = new DataTransfer();
    data.setData(
      "text/html",
      `<h1 style="color:red">Title</h1><script>window.bad = 1</script><img src="https://example.com/x.png" onerror="window.bad = 1"><p>Some <b>bold</b> <a href="https://example.com">words</a></p>`,
    );
    document.activeElement!.dispatchEvent(new ClipboardEvent("paste", { clipboardData: data, bubbles: true, cancelable: true }));
  });
  await page.getByText("Title").waitFor();
  await page.waitForTimeout(1500);
  assert.equal(await bench.call<string>("note"), "<p>Title</p><p>Some <strong>bold</strong> words</p>");
  assert.equal(await page.evaluate(() => (window as any).bad), undefined);
  assert.deepEqual(wrong, []);
});

test("a note that couldn't be saved says so and is kept", async () => {
  const { page } = await open();
  await page.evaluate(() => ((window as any).fake.fail = { set_note: { reason: "Internal" } }));
  await page.getByRole("textbox", { name: "Notes" }).click();
  await page.keyboard.type("Tulips");
  await page.getByRole("status").getByText("Couldn't be saved").waitFor();
  await page.evaluate(() => ((window as any).fake.fail = {}));
  await page.keyboard.type("!");
  await page.waitForTimeout(1500);
  assert.equal(await bench.call<string>("note"), "<p>Tulips!</p>");
});

test("on the calendar, and back from there", async () => {
  await put("date", "Valentine’s Day Feb 14", "Dinner Feb 14 7 pm");
  const { page } = await open();
  await page.getByRole("region", { name: "Dates" }).getByRole("button", { name: "Calendar" }).click();
  const cell = page.locator('[data-day="2027-02-14"]');
  await cell.getByText("Valentine’s Day").waitFor();
  await cell.click();
  const day = page.getByRole("region", { name: "Day" });
  assert.deepEqual(await day.getByRole("listitem").allTextContents(), ["All dayValentine’s Day", "7:00 pmDinner"]);
  await page.getByText("2 dates").waitFor();
  const filter = page.getByRole("group", { name: "Show" }).getByRole("button", { name: "Relationship" });
  await filter.click();
  await cell.getByText("Dinner").waitFor({ state: "detached" });
  await filter.click();
  await day.getByRole("button", { name: /Dinner/ }).click();
  await page.getByRole("heading", { name: "Relationship", exact: true }).waitFor();
});

test("a date shows in today's rest of the day", async () => {
  await put("date", "Dinner Feb 4 7 pm", "Anniversary Feb 4");
  const { page } = await bench.open();
  await page.getByRole("main").getByText("Dinner").waitFor();
  await page.getByRole("main").getByText("Anniversary").waitFor();
});
