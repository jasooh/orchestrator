import assert from "node:assert/strict";
import { after, before, beforeEach, test } from "node:test";
import type { Page } from "playwright";
import { semester, startBench, type Bench } from "./bench.ts";
import { box, chequing, fill, flat, opened, PIN, statement, unlock } from "./purse.ts";

let bench: Bench;
before(async () => void (bench = await startBench()));
after(() => bench.stop());
beforeEach(async () => {
  await bench.seed(semester());
  await bench.call("forget_money");
});

/** Whether it is red. */
const red = (l: import("playwright").Locator) => l.evaluate((e) => getComputedStyle(e).color === "rgb(176, 13, 38)");
const nav = (page: Page, name: string) => page.getByRole("navigation").getByRole("button", { name }).click();
/** With made-up accounts, bills and terms, and the PIN typed. */
const filled = (now?: string) => opened(bench, now);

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

test("the day of a card's minimum is asked for, never guessed", async () => {
  const { page, wrong } = await filled();
  await page.getByRole("button", { name: "Add", exact: true }).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByRole("button", { name: "Account" }).click();
  await dialog.getByLabel("Name").fill("Card C");
  await dialog.getByLabel("Type").selectOption("Credit card");
  const due = dialog.getByLabel("Due day of the month"),
    save = dialog.getByRole("button", { name: "Save" });
  assert.equal(await save.isDisabled(), false);
  await dialog.getByLabel("Minimum a month").fill("40");
  assert.equal(await save.isDisabled(), true);
  assert.equal(await due.getAttribute("aria-invalid"), "true");
  await due.fill("32");
  assert.equal(await save.isDisabled(), true);
  await due.fill("9");
  await save.click();
  await page.getByRole("button", { name: "Bills", exact: true }).click();
  await box(page, "Card minimums").getByText("Card C, day 9").waitFor();
  assert.deepEqual(wrong, []);
});

test("the calendar opens on the day of the next bill", async () => {
  const { page, wrong } = await filled();
  for (const [tab, region] of [
    ["Overview", "Bills and income"],
    ["Bills", "Bills"],
  ]) {
    await page.getByRole("button", { name: tab, exact: true }).click();
    await box(page, region).getByRole("button", { name: "Calendar" }).click();
    await page.getByRole("complementary").getByText("Feb 8", { exact: true }).waitFor();
    await page
      .getByRole("complementary")
      .getByText(/\b1 bill$/)
      .waitFor();
    await nav(page, "Money");
  }
  assert.deepEqual(wrong, []);
});

test("a card payment that is late stands on Today", async () => {
  await fill(bench);
  await bench.call("shut_money");
  const now = "2027-02-13T17:00:00Z";
  await bench.call("bench_now", now);
  for (const phone of [false, true]) {
    const { page, wrong } = await bench.open({ phone, now });
    const row = page.getByRole("region", { name: "To do" }).locator("div.bg-row", { hasText: "Card payment" });
    assert.ok(await red(row.getByText("Late", { exact: true })));
    // Only there, and neither with a name nor with an amount.
    assert.equal(await page.getByText(/card payment/i).count(), 1);
    await row.getByRole("button", { name: "Money" }).click();
    await page.getByLabel("PIN", { exact: true }).waitFor();
    await nav(page, "Calendar");
    const late = box(page, "Day").getByRole("button", { name: /Card payment late/ });
    const bar = late.locator("span").nth(1);
    assert.equal(await bar.evaluate((e) => getComputedStyle(e).backgroundColor), "rgb(176, 13, 38)");
    if (!phone) {
      await page.locator('[data-day="2027-02-20"]').click();
      await page.getByRole("complementary").locator("strong", { hasText: "Card payment due" }).waitFor();
    }
    assert.deepEqual(wrong, []);
    await page.context().close();
  }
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

test("left to spend is chequing without the bills and what is set aside, and a purchase is tried on it", async () => {
  const { page, wrong } = await filled();
  const left = box(page, "Left to spend");
  assert.match(
    await flat(left),
    /\$441 Until Feb 12 In chequing \$1,240 Bills before Feb 12 −\$29 To savings −\$709 For later −\$60.54 Term savings \$2,110/i,
  );
  const calculator = box(page, "Purchase calculator");
  await calculator.getByLabel("Price").fill("60");
  await calculator.getByText("$441.46 → $381.46").waitFor();
  await calculator.getByText(/^Paid off \d+ days sooner$/).waitFor();
  await calculator.getByRole("combobox").selectOption("Dates");
  await calculator.getByRole("button", { name: "Add to spending" }).click();
  await left.getByText("$381", { exact: true }).waitFor();
  await page.getByRole("button", { name: "Undo" }).click();
  await left.getByText("$441", { exact: true }).waitFor();
  await calculator.getByLabel("Price").fill("85.50");
  await calculator.getByRole("button", { name: "Remind in 2 days" }).click();
  await calculator.getByText("Decide Feb 6").waitFor();
  await calculator.getByRole("button", { name: "Delete" }).click();
  await calculator.getByText("Decide Feb 6").waitFor({ state: "detached" });
  // A wrong key doesn't take away what was typed before it.
  await calculator.getByLabel("Price").fill("85.50");
  await page.keyboard.press("End");
  await page.keyboard.type("x");
  assert.equal(await calculator.getByLabel("Price").inputValue(), "85.50x");
  assert.equal(await calculator.getByRole("button", { name: "Skip purchase" }).count(), 0);
  assert.deepEqual(wrong, []);
});

test("what was bought with a card is taken off what is left, in red", async () => {
  await fill(bench);
  const { accounts } = await bench.call<any>("money_view", { today: "2027-02-04" });
  const spend = { name: "", cents: 4_000, category: "Dates", day: "2027-02-04", account: accounts[2].id };
  await bench.call("money_act", { act: { spend }, today: "2027-02-04" });
  const { page } = await opened(bench, undefined, false);
  const left = box(page, "Left to spend");
  assert.match(await flat(left), /\$401 .* On cards −\$40 /i);
  assert.equal(await red(left.getByText("−$40", { exact: true })), true);
});

test("an old balance says how old it is, in red after a week", async () => {
  await fill(bench);
  for (const [now, says, bad] of [
    ["2027-02-04T14:10:00-05:00", null, false],
    ["2027-02-09T14:10:00-05:00", "Feb 4", false],
    ["2027-02-12T14:10:00-05:00", "Feb 4", true],
  ] as const) {
    const { page } = await opened(bench, now, false);
    const old = box(page, "Left to spend").getByText(/^As of/);
    const listed = box(page, "Accounts").getByText(/^As of/);
    assert.equal(await old.count(), says ? 1 : 0);
    // The bank file of the chequing account is older than what was typed.
    assert.equal(await listed.count(), says ? 4 : 0);
    if (says) {
      assert.equal(await old.innerText(), `As of ${says}`);
      assert.deepEqual([await red(old), await red(listed.first())], [bad, bad]);
      // Little happens in a savings account.
      assert.equal(await red(listed.nth(1)), false);
    }
    await page.close();
  }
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
  await page.getByRole("button", { name: "Add", exact: true }).click();
  const kinds = await list("Category").locator("option").allInnerTexts();
  assert.deepEqual(kinds, ["Food", "Dates", "Transport", "Other", "Bills", "Interest", "Tuition"]);
  await dialog.getByRole("button", { name: "Close" }).click();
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
  // Money that is only expected can't be ticked yet.
  assert.equal(await bills.getByRole("checkbox", { name: /^Pay,/ }).count(), 0);
  await page.getByText("Video: free trial ends Tue 9").waitFor();
  await page.getByRole("button", { name: "Remind to cancel" }).click();
  await page.getByText("Reminder set", { exact: true }).first().waitFor();
});

test("what is to be saved is ticked, and changes nothing about what is left", async () => {
  const { page, wrong } = await filled();
  const bills = box(page, "Bills and income");
  await bills.getByRole("checkbox", { name: "To savings, Feb 4, moved" }).click();
  await page.getByText("$709 moved to savings").waitFor();
  await bills.getByText("To savings").waitFor({ state: "detached" });
  const left = await flat(box(page, "Left to spend"));
  assert.match(left, /\$441 Until Feb 12 In chequing \$531 .* Term savings \$2,8/i);
  assert.match(await flat(box(page, "Accounts")), /Savings Savings \$3,309/);
  assert.deepEqual(wrong, []);
});

test("another amount can be written for what was paid, and a card always asks", async () => {
  const { page, wrong } = await filled("2027-02-13T14:10:00-05:00");
  const bills = box(page, "Bills and income"),
    dialog = page.getByRole("dialog");
  await bills.getByRole("button", { name: "Amount of Phone plan, Feb 14" }).click();
  assert.equal(await dialog.getByLabel("Amount paid").inputValue(), "45");
  await dialog.getByLabel("Amount paid").fill("47.10");
  await page.keyboard.press("Enter");
  await page.getByText("Phone plan paid").waitFor();
  await box(page, "Transactions").getByText("$47.10").waitFor();
  // More than the least is often paid on a card.
  await bills.getByRole("checkbox", { name: "Card B minimum, Feb 20, paid" }).click();
  await dialog.getByLabel("Amount paid").fill("200");
  await dialog.getByRole("button", { name: "Save" }).click();
  await box(page, "Accounts").getByText("−$2,680").waitFor();
  assert.deepEqual(wrong, []);
});

test("each week is looked back at once", async () => {
  const { page, wrong } = await filled();
  const week = box(page, "Weekly check-in");
  assert.match(await flat(week), /Jan 25 to 31 Spent \$94 of \$126 New on cards \$0 No category 1 /i);
  await week.getByRole("button", { name: "Done" }).click();
  await week.waitFor({ state: "detached" });
  await page.getByRole("button", { name: "Undo" }).click();
  await week.waitFor();
  assert.deepEqual(wrong, []);
});

test("the tax return is there from March until it was filed", async () => {
  await fill(bench);
  const { page } = await opened(bench, "2027-03-02T14:10:00-05:00", false);
  await page.getByText("Tax return 2026").waitFor();
  await page.getByText("Due Apr 30").waitFor();
  await page.getByRole("button", { name: "Filed" }).click();
  await page.getByText("Tax return 2026", { exact: true }).waitFor({ state: "detached" });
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
  await row.getByRole("button", { name: /^Not this/ }).click();
  await row.getByText("Counted too").waitFor();
});

test("an amount that is nearly what was written by hand is asked about", async () => {
  await fill(bench);
  await bench.call("quick_spend", { cents: 4600, category: "Dates", today: "2027-02-04" });
  const { page, wrong } = await opened(bench, undefined, false);
  const file = statement(`${chequing()}Chequing,00000-0000000,2/3/2027,,"THE BOOK SHOP",,-51.98,\n`);
  await page.getByLabel("Statement file").setInputFiles(file);
  const row = page.getByRole("row", { name: /THE BOOK SHOP/ });
  const asked = row.getByText("Logged as $46");
  await asked.waitFor();
  assert.equal(await red(asked), true);
  assert.equal(await row.getByRole("button", { name: /^Not this/ }).count(), 1);
  await row.getByRole("button", { name: /^Same one/ }).click();
  assert.equal(await red(asked), false);
  await page.getByRole("button", { name: "Save 1 transaction" }).click();
  const all = box(page, "Transactions");
  await all.getByText("THE BOOK SHOP").waitFor();
  assert.equal(await all.getByText("$46", { exact: true }).count(), 0);
  assert.deepEqual(wrong, []);
});

test("what was written by hand and isn't in the file stays, unless it is deleted", async () => {
  await fill(bench);
  await bench.call("quick_spend", { cents: 1875, category: "Food", today: "2027-02-03" });
  await bench.call("quick_spend", { cents: 725, category: "Dates", today: "2027-02-03" });
  const { page, wrong } = await opened(bench, undefined, false);
  const file = statement(`${chequing()}Chequing,00000-0000000,2/4/2027,,"THE BOOK SHOP",,-31.20,\n`);
  await page.getByLabel("Statement file").setInputFiles(file);
  const missing = box(page, "Not in the file");
  await missing.getByRole("group", { name: "Food, Feb 3" }).getByRole("button", { name: "Delete" }).click();
  await page.getByRole("button", { name: "Save 1 transaction" }).click();
  const all = box(page, "Transactions");
  await all.getByText("$7.25").waitFor();
  assert.equal(await all.getByText("$18.75").count(), 0);
  assert.deepEqual(wrong, []);
});

test("the balance that the bank shows is the last word of an import", async () => {
  await fill(bench);
  const { page, wrong } = await opened(bench, "2027-02-08T14:10:00-05:00", false);
  const file = statement(`${chequing()}Chequing,00000-0000000,2/5/2027,,"THE BOOK SHOP",,-31.20,\n`);
  await page.getByLabel("Statement file").setInputFiles(file);
  const now = page.getByLabel("Balance now");
  await page.getByRole("row", { name: /THE BOOK SHOP/ }).waitFor();
  assert.equal(await now.inputValue(), "1,208.80");
  await page.getByRole("button", { name: "Save 1 transaction" }).click();
  const balance = box(page, "Accounts").getByRole("button", { name: /^Chequing/ });
  assert.match(await flat(balance), /\$1,208.80$/);
  await page.getByRole("button", { name: "Undo" }).click();
  await balance.getByText("$1,240").waitFor();
  await page.getByLabel("Statement file").setInputFiles(file);
  // Half an amount is not dropped in silence.
  const save = page.getByRole("button", { name: "Save 1 transaction" });
  await now.fill("1190.55x");
  assert.equal(await save.isDisabled(), true);
  await now.fill("1190.55");
  await save.click();
  await balance.getByText("$1,190.55").waitFor();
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
