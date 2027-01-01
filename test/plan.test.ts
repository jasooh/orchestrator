import assert from "node:assert/strict";
import { after, before, beforeEach, test } from "node:test";
import type { Locator, Page } from "playwright";
import { semester, startBench, type Bench } from "./bench.ts";
import { box, fill, flat, opened, unlock } from "./purse.ts";

let bench: Bench;
before(async () => void (bench = await startBench()));
after(() => bench.stop());
beforeEach(async () => {
  await bench.seed(semester());
  await bench.call("forget_money");
});

const tab = (page: Page, name: string) => page.getByRole("group", { name: "Show" }).getByRole("button", { name }).click();
const red = (l: Locator) => l.evaluate((e) => getComputedStyle(e).color === "rgb(176, 13, 38)");
const today = "2027-02-04";
const view = () => bench.call<any>("money_view", { today });
const act = (act: object) => bench.call<any>("money_act", { act, today });
const filled = (now?: string) => opened(bench, now);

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
  const short = term.getByText(/^\$[\d,]+ short$/);
  await short.waitFor();
  assert.equal(await red(short), true);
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

test("savings: what was saved for is bought, and isn't spent a second time", async () => {
  const { page, wrong } = await filled();
  const was = await view();
  await tab(page, "Savings");
  const goals = box(page, "Saving goals"),
    saved = goals.getByLabel("Film camera, saved"),
    dialog = page.getByRole("dialog");
  await goals.getByRole("button", { name: "Film camera, bought" }).click();
  await dialog.getByRole("heading", { name: "Film camera" }).waitFor();
  assert.equal(await dialog.getByLabel("Price").inputValue(), "400");
  await dialog.getByLabel("Price").fill("110");
  assert.deepEqual(await dialog.getByLabel("Account").locator("option").allInnerTexts(), ["Chequing", "Savings", "Card A", "Card B"]);
  await dialog.getByLabel("Account").selectOption("Card A");
  await dialog.getByRole("button", { name: "Save" }).click();
  await page.getByText("Film camera bought").waitFor();
  await saved.waitFor({ state: "detached" });
  // Saved were $90 of it, and what this payday had for it isn't needed.
  const now = await view();
  assert.equal(now.goals.length, 1);
  assert.ok(now.left >= was.left - 2000 && now.left < was.left + 7000, `${was.left} ${now.left}`);
  await tab(page, "Overview");
  await box(page, "Left to spend").getByText("On cards").waitFor();
  await page.getByRole("button", { name: "Undo" }).click();
  await tab(page, "Savings");
  await saved.waitFor();
  assert.deepEqual(wrong, []);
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
  await page.getByLabel("Take-home each payday").fill("1600");
  await page.getByLabel("First payday").fill("2027-09-17");
  await page.keyboard.press("Enter");
  await page.getByRole("button", { name: "Save term" }).click();
  await page.getByText("Fall 2027 planned").waitFor();
  await page.getByText("Fall 2027 isn't planned").waitFor({ state: "detached" });
  const { terms } = await bench.call<any>("money_view", { today: "2027-08-20" });
  assert.deepEqual([terms[1].plan.pay, terms[1].plan.payday], [160_000, "2027-09-17"]);
  assert.deepEqual(wrong, []);
});

test("a payday is saved once it is typed in full", async () => {
  const { page } = await filled();
  await tab(page, "Plan");
  await page.getByLabel("Payday date").focus();
  await page.keyboard.type("02192027");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  await box(page, "Left to spend").getByText("Until Feb 19").waitFor();
  const saved = await page.evaluate(() => (window as any).fake.calls.filter(([n]: [string]) => n === "money_act").length);
  assert.equal(saved, 1);
});

test("what OSAP lends is owed, and what it grants isn't", async () => {
  const { page, wrong } = await filled();
  await tab(page, "Plan");
  await page.getByRole("button", { name: /^Spring 2027/ }).click();
  const term = box(page, "Spring 2027");
  assert.equal(await term.getByLabel("OSAP loans").inputValue(), "2,000");
  await term.getByLabel("OSAP grants").fill("1,500");
  await page.keyboard.press("Enter");
  await page.getByText("Spring 2027 saved").waitFor();
  assert.match(await flat(term), /OSAP debt at end \$2,000/);
  const { plan } = (await view()).terms[1];
  assert.deepEqual([plan.grant, plan.osap], [150_000, 200_000]);
  // A work term has none.
  await page.getByRole("button", { name: /^Winter 2027/ }).click();
  assert.equal(await box(page, "Winter 2027").getByText("OSAP debt at end").count(), 0);
  assert.deepEqual(wrong, []);
});

test("tuition has a day, which the calendar shows without a name or an amount", async () => {
  const { page, wrong } = await filled();
  await tab(page, "Plan");
  await page.getByRole("button", { name: /^Spring 2027/ }).click();
  await box(page, "Spring 2027").getByLabel("Tuition due").fill("2027-02-24");
  await page.keyboard.press("Enter");
  await page.getByText("Spring 2027 saved").waitFor();
  assert.equal((await view()).terms[1].plan.tuition_due, "2027-02-24");
  await page.getByRole("navigation").getByRole("button", { name: "Calendar" }).click();
  await page.getByRole("button", { name: /^Wednesday, February 24/ }).click();
  await page.locator("aside").getByText("Tuition due").waitFor();
  assert.deepEqual(wrong, []);
});

test("the next payday is shared out, and what is left of it is for spending", async () => {
  const { page } = await filled();
  await tab(page, "Plan");
  const rows = [
    "In chequing $61",
    "Pay $1,500",
    "Bills and card minimums −$230",
    "Next study term −$709",
    "Extra on cards −$341",
    "Saving goals −$63",
    "To spend $217",
  ];
  assert.ok((await flat(box(page, "Next payday"))).endsWith(rows.join(" ")), await flat(box(page, "Next payday")));
});

test("money that is missing only until OSAP is confirmed isn't red", async () => {
  await fill(bench);
  const [, spring] = (await view()).terms;
  await act({ term: { ...spring.plan, tuition: 1_300_000, osap: 700_000, osap_sure: false } });
  const { page } = await opened(bench, undefined, false);
  await tab(page, "Plan");
  await page.getByRole("button", { name: /^Spring 2027/ }).click();
  const short = box(page, "Spring 2027").getByText(/^\$[\d,]+ short until confirmed$/);
  await short.waitFor();
  assert.equal(await red(short), false);
});

test("the payments are the plan's until one is chosen, and again after that", async () => {
  await fill(bench);
  await act({ payments: { work: null, study: null } });
  const { page, wrong } = await opened(bench, undefined, false);
  await tab(page, "Debt");
  const debt = box(page, "Debt payoff");
  assert.equal(await debt.getByText("Automatic").count(), 2);
  assert.equal(await debt.getByRole("button", { name: /Automatic/ }).count(), 0);
  await debt.getByRole("slider", { name: "Study terms, each month" }).focus();
  for (let i = 0; i < 5; i++) await page.keyboard.press("ArrowRight");
  await debt.getByRole("button", { name: "Study terms: Automatic" }).waitFor();
  // The other one is still the plan's.
  assert.deepEqual((await view()).debt.chosen, [false, true]);
  await debt.getByRole("button", { name: "Study terms: Automatic" }).click();
  await debt.getByRole("button", { name: /Automatic/ }).waitFor({ state: "detached" });
  assert.deepEqual((await view()).debt.chosen, [false, false]);
  assert.deepEqual(wrong, []);
});

test("more than there is can't be paid, which is said", async () => {
  await fill(bench);
  await act({ payments: { work: 180_000, study: null } });
  const { page } = await opened(bench, undefined, false);
  await tab(page, "Debt");
  const most = box(page, "Debt payoff").getByText(/^Most possible \$[\d,]+$/);
  assert.equal(await red(most), true);
});

test("the cards have a term to be paid off by", async () => {
  const { page, wrong } = await filled();
  await tab(page, "Debt");
  const by = box(page, "Paid off by");
  await by.getByRole("combobox", { name: "Paid off by" }).selectOption({ label: "Fall 2027" });
  await by.getByText("Owed then").waitFor();
  // Nobody said what the last term is, so it is taken for one without pay.
  const { terms, debt } = await view();
  assert.equal(terms.find((t: any) => t.name === "Fall 2027").plan.doing, "study");
  const { needed, owed } = debt.graduation;
  assert.ok(owed > 500_000);
  const then = by.getByText(`$${Math.round(owed / 100).toLocaleString("en-US")}`, { exact: true });
  assert.equal(await red(then), true);
  // More than there is.
  assert.equal(await red(by.getByText(/a month$/)), true);
  assert.match(await flat(by), new RegExp(`Needed in work terms \\$${(needed / 100).toLocaleString("en-US")} a month`));
  await by.getByRole("combobox").selectOption({ label: "Not set" });
  await by.getByText("Owed then").waitFor({ state: "detached" });
  assert.deepEqual(wrong, []);
});

test("tuition that nobody typed is asked for where it is saved for", async () => {
  await fill(bench);
  const [, spring] = (await view()).terms;
  await act({ term: { ...spring.plan, tuition: 0 } });
  const { page, wrong } = await opened(bench, undefined, false);
  await tab(page, "Savings");
  const box1 = box(page, "For Spring 2027");
  const unset = box1.getByText("Not set");
  assert.equal(await red(unset), true);
  await box1.getByRole("button", { name: "Set tuition" }).click();
  await page.getByRole("heading", { name: "Spring 2027", level: 1 }).waitFor();
  await page.getByLabel("Tuition", { exact: true }).fill("4800");
  await page.getByRole("button", { name: "Save term" }).click();
  await box1.getByText("Not set").waitFor({ state: "detached" });
  assert.deepEqual(wrong, []);
});

test("a savings account is asked for if there is none", async () => {
  await fill(bench);
  const { accounts } = await view();
  await act({ remove_account: accounts[1].id });
  const { page, wrong } = await opened(bench, undefined, false);
  await tab(page, "Savings");
  await page.getByText("No savings account").waitFor();
  await page.getByRole("button", { name: "Add account" }).click();
  const dialog = page.getByRole("dialog");
  assert.equal(await dialog.getByLabel("Type").inputValue(), "savings");
  await dialog.getByLabel("Name").fill("Savings");
  await dialog.getByLabel("Balance today").fill("2600");
  await dialog.getByRole("button", { name: "Save" }).click();
  await page.getByText("No savings account").waitFor({ state: "detached" });
  assert.deepEqual(wrong, []);
});

test("how often a bill comes is picked", async () => {
  const { page, wrong } = await filled();
  await tab(page, "Bills");
  const bills = box(page, "Bills");
  await bills.getByRole("combobox", { name: "Domain, how often" }).selectOption("once");
  await bills.getByLabel("Bill: Domain $20 Mar 3 once").waitFor();
  assert.deepEqual(wrong, []);
});

test("an account whose balance wasn't touched keeps it", async () => {
  await fill(bench);
  const { accounts } = await view();
  const spend = { name: "", cents: 4_000, category: "Food", day: today, account: null };
  await act({ spend });
  const { page, wrong } = await opened(bench, "2027-02-06T14:10:00-05:00", false);
  await box(page, "Accounts")
    .getByRole("button", { name: /^Chequing/ })
    .click();
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel("Name").fill("Day to day");
  await dialog.getByRole("button", { name: "Save" }).click();
  await page.getByText("Day to day saved").waitFor();
  const now = (await bench.call<any>("money_view", { today: "2027-02-06" })).accounts[0];
  // It was typed on the 4th, and still is.
  assert.deepEqual([now.name, now.balance, now.known], ["Day to day", accounts[0].balance - 4_000, today]);
  assert.deepEqual(wrong, []);
});

test("an overdrawn account is typed with a minus", async () => {
  const { page, wrong } = await filled();
  const account = box(page, "Accounts").getByRole("button", { name: /^Chequing/ });
  await account.click();
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel("Balance today").fill("-35.20");
  await dialog.getByRole("button", { name: "Save" }).click();
  await account.getByText("−$35.20").waitFor();
  await account.click();
  assert.equal(await dialog.getByLabel("Balance today").inputValue(), "−35.20");
  assert.deepEqual(wrong, []);
});

test("rent that you pay is in the budget and among the bills", async () => {
  await fill(bench);
  const [winter] = (await view()).terms;
  await act({ term: { ...winter.plan, rent_mine: true } });
  const { page, wrong } = await opened(bench, "2027-02-27T14:10:00-05:00", false);
  await box(page, "Bills and income").getByRole("checkbox", { name: "Rent, Mar 1, paid" }).waitFor();
  await tab(page, "Plan");
  assert.match(await flat(box(page, "Monthly budget")), /Card minimums \$160 Bills \$101 Rent \$800/);
  assert.deepEqual(wrong, []);
});
