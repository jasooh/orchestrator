import assert from "node:assert/strict";
import { after, before, beforeEach, test } from "node:test";
import type { Page } from "playwright";
import { semester, startBench, type Bench } from "./bench.ts";
import { chequing, fill, PIN, statement, unlock } from "./purse.ts";

let bench: Bench;
before(async () => void (bench = await startBench()));
after(() => bench.stop());
beforeEach(async () => {
  await bench.seed(semester());
  await bench.call("forget_money");
});

const nav = (page: Page, name: string) => page.getByRole("navigation").getByRole("button", { name }).click();
const tab = (page: Page, name: string) => page.getByRole("group", { name: "Show" }).getByRole("button", { name }).click();
const box = (page: Page, name: string) => page.getByRole("region", { name, exact: true });
const flat = async (l: { innerText(): Promise<string> }) => (await l.innerText()).replace(/\s+/g, " ");
/** With made-up accounts, bills and terms, and the PIN typed. */
const filled = async () => {
  await fill(bench);
  await bench.call("shut_money");
  const { page, wrong } = await bench.open();
  await unlock(page);
  return { page, wrong };
};

test("the first time a PIN is chosen, then an account is added", async () => {
  const { page, wrong } = await bench.open();
  await nav(page, "Money");
  await page.getByRole("heading", { name: "New PIN" }).waitFor();
  const save = page.getByRole("button", { name: "Save" });
  await page.getByLabel("PIN, 4 digits or more").fill("12a3");
  assert.ok(await save.isDisabled());
  await page.getByLabel("PIN, 4 digits or more").fill(PIN);
  await page.getByLabel("PIN again").fill("4827");
  await page.getByText("Not the same").waitFor();
  await page.getByLabel("PIN again").fill(PIN);
  await page.keyboard.press("Enter");
  await box(page, "Accounts").getByText("None yet").waitFor();

  await page.getByRole("button", { name: "Add", exact: true }).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel("Name").fill("Chequing");
  await dialog.getByLabel("Balance today").fill("1,240.50");
  await dialog.getByRole("button", { name: "Save" }).click();
  await box(page, "Accounts").getByText("$1,240.50").waitFor();
  await box(page, "Left to spend").getByText("$1,240", { exact: true }).waitFor();
  await page.getByRole("button", { name: "Undo" }).click();
  await box(page, "Accounts").getByText("None yet").waitFor();
  assert.deepEqual(wrong, []);
});

test("a wrong PIN shows nothing, and five of them make it wait", async () => {
  await fill(bench);
  await bench.call("shut_money");
  const { page } = await bench.open();
  await nav(page, "Money");
  const pin = page.getByLabel("PIN", { exact: true });
  for (let i = 0; i < 5; i++) {
    await pin.fill("0000");
    await page.keyboard.press("Enter");
    await page.waitForFunction(() => !(document.querySelector("main input") as HTMLInputElement).value);
  }
  await page.getByText(/^Try again in (1 min|\d\d s)$/).waitFor();
  await pin.fill(PIN);
  assert.ok(await page.getByRole("button", { name: "Unlock" }).isDisabled());
  assert.ok(!(await page.locator("body").innerText()).includes("$"));
});

test("a forgotten PIN starts Money over", async () => {
  await fill(bench);
  await bench.call("shut_money");
  const { page } = await bench.open();
  await nav(page, "Money");
  await page.getByRole("button", { name: "Forgot PIN" }).click();
  await page.getByRole("button", { name: "Cancel" }).click();
  await page.getByRole("heading", { name: "Locked" }).waitFor();
  await page.getByRole("button", { name: "Forgot PIN" }).click();
  await page.getByRole("button", { name: "Delete Money" }).click();
  await page.getByRole("heading", { name: "New PIN" }).waitFor();
});

test("the lock takes everything off the screen", async () => {
  const { page } = await filled();
  await page.getByRole("button", { name: "Lock", exact: true }).click();
  await page.getByRole("heading", { name: "Locked" }).waitFor();
  assert.ok(!(await page.locator("body").innerText()).includes("$"));
  // Locked from elsewhere, the next change says so instead of failing.
  await page.getByLabel("PIN", { exact: true }).fill(PIN);
  await page.keyboard.press("Enter");
  await box(page, "Bills and income").waitFor();
  await bench.call("shut_money");
  await page.getByRole("checkbox", { name: /^Spotify/ }).click();
  await page.getByRole("heading", { name: "Locked" }).waitFor();
});

test("left to spend is chequing without the bills, and a purchase is tried on it", async () => {
  const { page, wrong } = await filled();
  const left = box(page, "Left to spend");
  assert.match(await flat(left), /\$1,211 Until Feb 12 In chequing \$1,240 Bills before Feb 12 −\$29/i);
  const calculator = box(page, "Purchase calculator");
  await calculator.getByLabel("Price").fill("60");
  await calculator.getByText("$1,211 → $1,151").waitFor();
  await calculator.getByText(/^Paid off \d+ days sooner$/).waitFor();
  await calculator.getByRole("combobox").selectOption("Dates");
  await calculator.getByRole("button", { name: "Add to spending" }).click();
  await left.getByText("$1,151", { exact: true }).waitFor();
  await page.getByRole("button", { name: "Undo" }).click();
  await left.getByText("$1,211", { exact: true }).waitFor();
  await calculator.getByLabel("Price").fill("85.50");
  await calculator.getByRole("button", { name: "Remind in 2 days" }).click();
  await calculator.getByText("Decide Feb 6").waitFor();
  await calculator.getByRole("button", { name: "Delete" }).click();
  await calculator.getByText("Decide Feb 6").waitFor({ state: "detached" });
  await calculator.getByLabel("Price").fill("abc");
  assert.equal(await calculator.getByRole("button", { name: "Skip purchase" }).count(), 0);
  assert.deepEqual(wrong, []);
});

test("money that comes in or moves is written down", async () => {
  const { page, wrong } = await filled();
  const dialog = page.getByRole("dialog");
  const accounts = box(page, "Accounts");
  const add = async (what: string, fields: () => Promise<unknown>) => {
    await page.getByRole("button", { name: "Add", exact: true }).click();
    await dialog.getByRole("group", { name: "What to add" }).getByRole("button", { name: what }).click();
    await fields();
    await dialog.getByRole("button", { name: "Save" }).click();
    await dialog.waitFor({ state: "detached" });
  };
  const type = (label: string, text: string) => dialog.getByLabel(label, { exact: true }).fill(text);
  const list = (name: string) => dialog.getByRole("combobox", { name, exact: true });
  const pick = (label: string, name: string) => list(label).selectOption({ label: name });
  await add("Income", async () => {
    await type("Amount", "200");
    await type("Name", "Birthday");
  });
  assert.match(await flat(accounts), /Chequing Chequing .*?\$1,440 /);
  await add("Transfer", async () => {
    await type("Amount", "300");
    await pick("To", "Savings");
  });
  assert.match(await flat(accounts), /Chequing Chequing .*?\$1,140 Savings Savings \$2,900 /);
  await add("Transfer", async () => {
    await type("Amount", "120");
    await pick("From", "Savings");
    // Not to where it comes from.
    assert.deepEqual(await list("To").locator("option").allInnerTexts(), ["Chequing", "Card A", "Card B"]);
    await pick("To", "Card B");
  });
  assert.match(await flat(accounts), /Savings Savings \$2,780 Card A Credit card −\$4,120 Card B Credit card −\$2,760/);
  await page.getByRole("button", { name: "Undo" }).click();
  await accounts.getByText("−$2,880").waitFor();
  assert.deepEqual(wrong, []);
});

test("a bill is ticked, and a trial is to be cancelled", async () => {
  const { page } = await filled();
  const bills = box(page, "Bills and income");
  await bills.getByRole("checkbox", { name: "Spotify, Feb 8, paid" }).click();
  await bills.getByText("Spotify").waitFor({ state: "detached" });
  await box(page, "Left to spend").getByText("$1,228", { exact: true }).waitFor();
  await page.getByText("Video: free trial ends Tue 9").waitFor();
  await page.getByRole("button", { name: "Remind to cancel" }).click();
  await page.getByText("Reminder set", { exact: true }).first().waitFor();
});

test("a statement is looked at, then saved, and only once", async () => {
  const { page, wrong } = await filled();
  const more = `${chequing()}Chequing,00000-0000000,2/3/2027,,"THE BOOK SHOP",,-31.20,\nChequing,00000-0000000,2/3/2027,,"ZEHRS WATERLOO",,-44.10,\n`;
  const file = page.getByLabel("Statement file");
  await file.setInputFiles(statement(more));
  const table = page.getByRole("table", { name: "Transactions" });
  const shop = table.getByRole("row", { name: /THE BOOK SHOP/ });
  await shop.getByText("Needs a category").waitFor();
  assert.equal(await table.getByRole("row").count(), 3);
  // The account number stays in the file.
  assert.ok(!(await page.content()).includes("00000-0000000"));
  await shop.getByRole("combobox").selectOption("Other");
  await shop.getByText("Needs a category").waitFor({ state: "detached" });
  await page.getByRole("button", { name: "Save 2 transactions" }).click();
  await box(page, "Transactions").getByText("THE BOOK SHOP").waitFor();
  await file.setInputFiles(statement(more));
  await page.getByText("Nothing new for Chequing").waitFor();
  await page.getByRole("button", { name: "Done" }).click();
  await box(page, "Transactions").waitFor();
  await file.setInputFiles(statement("Date,What\n1,2\n"));
  await page.getByText("Not a CSV from RBC or CIBC").waitFor();
  assert.deepEqual(wrong, []);
});

test("what was logged by hand is recognized in the statement", async () => {
  await fill(bench);
  await bench.call("quick_spend", { cents: 3120, category: "Dates", today: "2027-02-04" });
  await bench.call("shut_money");
  const { page } = await bench.open();
  await unlock(page);
  await page
    .getByLabel("Statement file")
    .setInputFiles(statement(`${chequing()}Chequing,00000-0000000,2/3/2027,,"THE BOOK SHOP",,-31.20,\n`));
  const row = page.getByRole("row", { name: /THE BOOK SHOP/ });
  await row.getByText("Already logged").waitFor();
  assert.equal(await row.getByRole("combobox").inputValue(), "Dates");
  await row.getByRole("button", { name: /^Count too/ }).click();
  await row.getByText("Counted too").waitFor();
});

test("plan: a budget line and a term, and what they do to the graph", async () => {
  const { page, wrong } = await filled();
  await tab(page, "Plan");
  const budget = box(page, "Monthly budget");
  const before = await flat(budget);
  await budget.getByLabel("New line").fill("Volleyball");
  await page.keyboard.press("Enter");
  await budget.getByLabel("Volleyball a month").fill("55");
  await page.keyboard.press("Enter");
  await budget.getByText("$55 left").waitFor();
  assert.notEqual(await flat(budget), before);

  await page.getByRole("button", { name: /^Spring 2027/ }).click();
  const term = box(page, "Spring 2027");
  assert.equal(await term.getByLabel("Tuition", { exact: true }).inputValue(), "4,800");
  await term.getByRole("switch", { name: "OSAP confirmed" }).click();
  await term.getByText("$0 counted").waitFor();
  await term.getByLabel("Tuition", { exact: true }).fill("30000");
  await page.keyboard.press("Enter");
  await term.getByText(/^\$[\d,]+ short$/).waitFor();
  await page.getByRole("button", { name: "Undo" }).click();
  await term.locator("input[value='4,800']").waitFor();
  assert.deepEqual(wrong, []);
});

test("savings: a goal is typed, and what is saved is written", async () => {
  const { page } = await filled();
  await tab(page, "Savings");
  await box(page, "For Spring 2027").getByText("Tuition").waitFor();
  const goals = box(page, "Saving goals");
  await goals.getByLabel("Name, amount and date").fill("Headphones $200 by Jun 1");
  await page.keyboard.press("Enter");
  await goals.getByLabel("Headphones, saved").fill("200");
  await page.keyboard.press("Enter");
  await goals.getByRole("img", { name: "Headphones, $200 of $200" }).waitFor();
});

test("debt: more each month is sooner", async () => {
  const { page, wrong } = await filled();
  await tab(page, "Debt");
  const debt = box(page, "Debt payoff");
  const months = async () => +/(\d+) months/.exec(await flat(debt))![1];
  const was = await months();
  const slider = debt.getByRole("slider", { name: "Study terms, each month" });
  await slider.focus();
  for (let i = 0; i < 40; i++) await page.keyboard.press("ArrowRight");
  await page.waitForTimeout(300);
  assert.ok((await months()) < was);
  // Pointing at the graph tells the amounts of that month.
  const graph = debt.getByRole("img", { name: /^Card debt/ });
  const r = (await graph.boundingBox())!;
  await page.mouse.move(r.x + r.width * 0.2, r.y + r.height / 2);
  await debt.getByText(/^Minimum only \$/).waitFor();
  assert.deepEqual(wrong, []);
});

test("bills: typed, and suggested from what repeats", async () => {
  const { page } = await filled();
  await tab(page, "Bills");
  await box(page, "Found in statements").getByRole("button", { name: "Add" }).first().click();
  await page.getByLabel(/^Bill: Cloud storage/).waitFor();
  await box(page, "Found in statements").waitFor({ state: "detached" });
  const bills = box(page, "Bills");
  await bills.getByLabel("Name, amount and day").fill("Transit pass");
  await page.keyboard.press("Enter");
  await bills.getByText("Needs an amount").waitFor();
});

test("a term about to start is planned in one place", async () => {
  await fill(bench);
  await bench.call("shut_money");
  // The next term but one is a guess until it is planned.
  const { page, wrong } = await bench.open({ now: "2027-08-20T14:10:00-04:00" });
  await unlock(page);
  await page.getByText("Fall 2027 isn't planned").waitFor();
  await page.getByRole("button", { name: "Plan term" }).click();
  await page.getByText("12 days").waitFor();
  await page.getByRole("button", { name: "Work", exact: true }).click();
  await page.getByLabel("Pay after tax").fill("1600");
  await page.keyboard.press("Enter");
  await page.getByRole("button", { name: "Start term" }).click();
  await page.getByText("Fall 2027 planned").waitFor();
  await page.getByText("Fall 2027 isn't planned").waitFor({ state: "detached" });
  assert.deepEqual(wrong, []);
});

test("today: spending is added while Money is locked, and no amounts are told", async () => {
  await fill(bench);
  await bench.call("shut_money");
  const { page, wrong } = await bench.open();
  const spending = box(page, "Spending");
  await spending.getByRole("img", { name: "Thu 4: not logged" }).waitFor();
  assert.ok(await spending.getByRole("button", { name: "Food" }).isDisabled());
  await spending.getByLabel("Amount spent").fill("12.50");
  await spending.getByRole("button", { name: "Food" }).click();
  await spending.getByRole("img", { name: "Thu 4: logged" }).waitFor();
  assert.equal(await spending.getByLabel("Amount spent").inputValue(), "");
  await page.getByRole("button", { name: "Undo" }).click();
  await spending.getByRole("img", { name: "Thu 4: not logged" }).waitFor();
  await spending.getByRole("button", { name: "None today" }).click();
  await spending.getByRole("img", { name: "Thu 4: logged" }).waitFor();
  assert.deepEqual(wrong, []);
});

test("the calendar has bills without their names, which open Money", async () => {
  await fill(bench);
  await bench.call("shut_money");
  const { page } = await bench.open();
  await nav(page, "Calendar");
  await page.getByRole("button", { name: /^Monday, February 8/ }).click();
  await page.locator("aside").getByText("Bill due").waitFor();
  assert.ok(!(await page.locator("body").innerText()).includes("Spotify"));
  await page
    .locator("aside")
    .getByRole("button", { name: /Bill due/ })
    .click();
  await page.getByRole("heading", { name: "Locked" }).waitFor();
});

test("the PIN is changed in Settings", async () => {
  await fill(bench);
  const { page } = await bench.open();
  await nav(page, "Settings");
  await page.getByRole("button", { name: "Change PIN" }).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel("PIN now").fill("1111");
  await dialog.getByLabel("New PIN, 4 digits or more").fill("9753");
  await dialog.getByLabel("New PIN again").fill("9753");
  await page.keyboard.press("Enter");
  await dialog.getByText("Wrong PIN").waitFor();
  await dialog.getByLabel("PIN now").fill(PIN);
  await page.keyboard.press("Enter");
  await page.getByText("PIN changed").waitFor();
  await bench.call("shut_money");
  await bench.call("unlock_money", { pin: "9753" });
});

test("a file that was open is gone once it was locked", async () => {
  const { page } = await filled();
  await page.getByLabel("Statement file").setInputFiles(statement(chequing()));
  await page.getByText("Nothing new for Chequing").waitFor();
  await bench.call("shut_money");
  await page.evaluate(() => dispatchEvent(new Event("focus")));
  await page.getByLabel("PIN", { exact: true }).fill(PIN);
  await page.keyboard.press("Enter");
  await box(page, "Bills and income").waitFor();
});

test("a payday is saved once it is typed in full", async () => {
  const { page } = await filled();
  await tab(page, "Plan");
  await page.getByLabel("Next payday").focus();
  await page.keyboard.type("02192027");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  await box(page, "Left to spend").getByText("Until Feb 19").waitFor();
  const saved = await page.evaluate(() => (window as any).fake.calls.filter(([n]: [string]) => n === "money_act").length);
  assert.equal(saved, 1);
});
