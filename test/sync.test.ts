// Two devices and the cloud service between them, all on this computer.
import assert from "node:assert/strict";
import { after, before, beforeEach, afterEach, test } from "node:test";
import { semester, startBench, type Bench } from "./bench.ts";
import { startCloud } from "./cloud.ts";
import { fill, PIN } from "./purse.ts";

let laptop: Bench, phone: Bench, cloud: Awaited<ReturnType<typeof startCloud>>;
before(async () => {
  [laptop, phone] = await Promise.all([startBench(), startBench()]);
  await phone.call("bench_phone");
});
after(() => Promise.all([laptop.stop(), phone.stop()]));
beforeEach(async () => {
  [cloud] = await Promise.all([startCloud(), laptop.seed(semester()), phone.call("bench_reset")]);
});
afterEach(() => cloud.stop());

const start = () => laptop.call<string>("sync_start", { url: cloud.url });
const pair = async () => {
  const code = await start();
  await laptop.call("sync_now");
  await phone.call("sync_join", { text: await laptop.call<string>("sync_invite") });
  await phone.call("sync_now");
  return code;
};
const both = async () => {
  for (const d of [laptop, phone, laptop]) await d.call("sync_now");
};
const event = (d: Bench, text: string, id: number | null = null) => d.call("set_event", { id, day: "2027-02-06", text });
const texts = async (d: Bench) => (await d.call("saved")).events.map((e) => e.text).sort();
const reason = async (d: Bench, name: string, args = {}) =>
  (await d.ask(name, args)).error as { reason: string; detail?: string } | undefined;
const without = ({ sources, ...saved }: any) => saved;

test("the phone gets everything the laptop has", async () => {
  await fill(laptop);
  await laptop.call("set_note", { text: "<p>Likes tea</p>" });
  await pair();
  assert.deepEqual(without(await phone.call("saved")), without(await laptop.call("saved")));
  assert.equal(await phone.call("note"), "<p>Likes tea</p>");
  // With the same PIN, and closed until it is typed.
  assert.equal((await reason(phone, "money_view", { today: "2027-02-04" }))?.reason, "Locked");
  await phone.call("unlock_money", { pin: PIN });
  const view = (d: Bench) => d.call("money_view", { today: "2027-02-04" });
  assert.deepEqual(await view(phone), await view(laptop));
});

test("edits go both ways, and made apart they meet", async () => {
  await pair();
  const entry = (await phone.call("saved")).entries.find((e) => e.title === "A3")!;
  await phone.call("change", { id: entry.id, mark: entry.mark, action: { done: true } });
  await event(laptop, "Volleyball 7 pm");
  await event(phone, "Dentist 2 pm");
  await both();
  assert.deepEqual(await texts(laptop), ["Dentist 2 pm", "Volleyball 7 pm"]);
  assert.deepEqual(without(await phone.call("saved")), without(await laptop.call("saved")));
  assert.equal((await laptop.call("saved")).entries.find((e) => e.title === "A3")!.done, true);
});

test("an item that was changed on both while apart keeps both changes", async () => {
  await pair();
  const entry = async (d: Bench, title: string) => (await d.call("saved")).entries.find((e) => e.title === title)!;
  const change = async (d: Bench, title: string, action: object | string) => {
    const { id, mark } = await entry(d, title);
    await d.call("change", { id, mark, action });
  };
  const moved = { date: { when: { day: "2027-02-11", time: "17:00", until: null }, settle: true } };
  await change(phone, "A3", moved);
  await change(laptop, "A3", { done: true });
  // One that was ticked by accident takes nothing with it.
  await change(phone, "Lab 2", moved);
  await change(laptop, "Lab 2", { done: true });
  await change(laptop, "Lab 2", { done: false });
  await change(phone, "Quiz 4", "delete");
  await change(laptop, "Quiz 4", { done: true });
  await both();
  for (const d of [laptop, phone]) {
    assert.equal((await entry(d, "Quiz 4")).gone, true);
    for (const [title, done] of [
      ["A3", true],
      ["Lab 2", false],
    ] as const) {
      const e = await entry(d, title);
      assert.deepEqual([title, e.when!.day, e.done], [title, "2027-02-11", done]);
    }
  }
});

test("a check on the laptop reaches the phone", async () => {
  await pair();
  const sites = semester();
  sites.items.push({ source: "LearnDropbox", course: "CS 241", title: "A4", when: { day: "2027-02-20", time: "23:59" } });
  await laptop.call("bench_sites", sites);
  await laptop.call("check", { missing: false, only: null });
  await both();
  assert.ok((await phone.call("saved")).entries.some((e) => e.title === "A4"));
  assert.deepEqual((await phone.call("saved")).updates, (await laptop.call("saved")).updates);
});

test("the cloud holds nothing that can be read", async () => {
  await fill(laptop);
  await laptop.call("set_note", { text: "<p>Likes tea</p>" });
  await event(laptop, "Volleyball 7 pm");
  const code = await pair();
  const saved = await cloud.saved();
  assert.ok(saved.length > 10_000);
  const all = saved + Buffer.from(saved.match(/[A-Za-z0-9+/=]{200,}/g)!.join(""), "base64").toString("latin1");
  // Long ones only, since random text has any short word sooner or later.
  for (const word of [
    "Volleyball",
    "Likes tea",
    "STAT 231",
    "Midterm",
    "ZEHRS WATERLOO",
    "Chequing",
    "2027-02",
    "argon2",
    code,
    code.replaceAll("-", ""),
  ])
    assert.ok(!all.includes(word), word);
});

test("the recovery code brings everything back", async () => {
  await event(laptop, "Volleyball 7 pm");
  const code = await start();
  await laptop.call("sync_now");
  const wrong = await reason(phone, "sync_recover", { url: cloud.url, code: "AAAA-AAAA-AAAA-AAAA-AAAA-AAAA" });
  assert.deepEqual(wrong, { reason: "Sync", detail: "Code" });
  await phone.call("sync_recover", { url: cloud.url, code: code.toLowerCase() });
  await phone.call("sync_now");
  assert.deepEqual(await texts(phone), ["Volleyball 7 pm"]);
});

test("set up again, it sends also what another device once wrote", async () => {
  await pair();
  await event(phone, "Dentist 2 pm");
  await event(laptop, "Volleyball 7 pm");
  await both();
  await laptop.call("sync_leave", { all: true });
  // A new phone.
  await phone.call("bench_reset");
  await pair();
  assert.deepEqual(await texts(phone), ["Dentist 2 pm", "Volleyball 7 pm"]);
});

test("saved data that can't be read comes back with the recovery code", async () => {
  await event(laptop, "Volleyball 7 pm");
  const code = await start();
  await laptop.call("sync_now");
  await laptop.call("bench_damage");
  const { page } = await laptop.open();
  const press = (name: string) => page.getByRole("button", { name, exact: true }).click();
  await page.getByText("Saved data can't be read").waitFor();
  await press("Try again");
  await press("Recovery code");
  await page.getByLabel("Address").fill(cloud.url);
  await page.getByLabel("Recovery code").fill("AAAA-AAAA-AAAA-AAAA-AAAA-AAAA");
  await press("Restore");
  await page.getByText("Wrong code").waitFor();
  assert.deepEqual(await laptop.call("bench_files"), ["planner.db"], "nothing is touched before it has worked");
  await page.getByLabel("Recovery code").fill(code);
  await press("Restore");
  await page.getByRole("region", { name: "To do" }).waitFor();
  assert.deepEqual(await texts(laptop), ["Volleyball 7 pm"]);
  assert.deepEqual(await laptop.call("bench_files"), ["planner 2027-02-04.db", "planner.db"]);
  // It goes on with the others.
  await event(laptop, "Dentist 2 pm");
  await laptop.call("sync_now");
  await page.context().close();
});

test("without a recovery code it starts over, and the old file stays", async () => {
  await laptop.call("bench_damage");
  const { page } = await laptop.open();
  const press = (name: string) => page.getByRole("button", { name, exact: true }).click();
  await press("Start over");
  await press("Cancel");
  await press("Start over");
  await page.getByRole("dialog").getByRole("button", { name: "Start over" }).click();
  await page.getByText("Sign in").first().waitFor();
  assert.deepEqual(await laptop.call("bench_files"), ["planner 2027-02-04.db", "planner.db"]);
  // What can be read is never put aside.
  assert.deepEqual(await reason(laptop, "start_over"), { reason: "Changed" });
  await page.context().close();
});

test("a QR code works once", async () => {
  await start();
  const text = await laptop.call<string>("sync_invite");
  await phone.call("sync_join", { text });
  await phone.call("sync_leave", { all: false });
  assert.deepEqual(await reason(phone, "sync_join", { text }), { reason: "Sync", detail: "Invitation" });
  assert.deepEqual(await reason(phone, "sync_join", { text: "https://example.com" }), { reason: "Sync", detail: "Invitation" });
});

test("a lost phone is shut out, and the old code with it", async () => {
  const old = await pair();
  await event(phone, "Before it was lost");
  await phone.call("sync_now");
  const code = await laptop.call<string>("sync_remove");
  assert.notEqual(code, old);
  await event(laptop, "After");
  await laptop.call("sync_now");
  assert.deepEqual(await reason(phone, "sync_now"), { reason: "Sync", detail: "Removed" });
  assert.equal((await phone.call<any>("sync_state")).trouble, "Removed");
  assert.deepEqual(await texts(phone), ["Before it was lost"]);
  assert.deepEqual(await texts(laptop), ["After", "Before it was lost"]);
  const names = async () => (await laptop.call<any[]>("sync_devices")).map((d) => d.me);
  assert.deepEqual(await names(), [true]);

  // The new phone, and the one that was found again.
  await phone.call("sync_leave", { all: false });
  assert.deepEqual(await reason(phone, "sync_recover", { url: cloud.url, code: old }), { reason: "Sync", detail: "Code" });
  await phone.call("sync_recover", { url: cloud.url, code });
  await phone.call("sync_now");
  assert.deepEqual(await texts(phone), ["After", "Before it was lost"]);
});

test("forgetting the PIN is no way into Money", async () => {
  await fill(laptop);
  await pair();
  await phone.call("forget_money");
  assert.equal((await phone.call<any>("sync_state")).on, false);
  await phone.call("sync_now");
  assert.deepEqual(await phone.call("money_lock"), { pin: false, open: false, wait: 0 });
  await phone.call("set_pin", { old: null, new: "0000" });
  assert.deepEqual((await phone.call<any>("money_view", { today: "2027-02-04" })).entries, []);
  // And the laptop keeps all of it.
  await laptop.call("sync_now");
  assert.ok((await laptop.call<any>("money_view", { today: "2027-02-04" })).entries.length > 20);
  // Joining again takes the laptop's PIN.
  await laptop.call("unlock_money", { pin: PIN });
  await phone.call("sync_join", { text: await laptop.call<string>("sync_invite") });
  await phone.call("sync_now");
  await phone.call("shut_money");
  assert.equal((await reason(phone, "unlock_money", { pin: "0000" }))?.reason, "WrongPin");
});

test("another device is let in only with the PIN", async () => {
  await fill(laptop);
  await start();
  await laptop.call("shut_money");
  for (const name of ["sync_invite", "sync_remove"]) assert.equal((await reason(laptop, name))?.reason, "Locked", name);
});

test("without a network nothing is lost", async () => {
  await pair();
  await cloud.stop();
  await event(laptop, "Offline");
  assert.deepEqual(await reason(laptop, "sync_now"), { reason: "Sync", detail: "Offline" });
  assert.deepEqual(await texts(laptop), ["Offline"]);
  assert.equal((await laptop.call<any>("sync_state")).trouble, "Offline");
  cloud = await startCloud();
});

test("sync that has stopped is said on Today", async () => {
  await pair();
  await cloud.stop();
  for (const d of [laptop, phone]) {
    const { page } = await d.open({ now: "2027-02-06T18:00:00Z", phone: d === phone });
    const row = page.getByRole("region", { name: "To do" }).locator("div", { hasText: /^Not synced since/ });
    await page.getByText("Add", { exact: true }).first().waitFor();
    assert.equal(await row.count(), 0, "not two days yet");
    await d.call("bench_now", "2027-02-07T19:10:00Z" as any);
    await reason(d, "sync_now");
    await page.evaluate(() => (window as any).fake.tell("synced"));
    await page.getByText("Not synced since Thu 4").waitFor();
    await page.getByText("No connection", { exact: true }).waitFor();
    // The phone's dates are old for the same reason.
    assert.equal(await page.getByText("last checked").count(), d === phone ? 0 : 1);
    await page.context().close();
  }
});

test("one service is for one person, and it can be emptied", async () => {
  await start();
  assert.deepEqual(await reason(phone, "sync_start", { url: cloud.url }), { reason: "Sync", detail: "InUse" });
  await laptop.call("sync_leave", { all: true });
  assert.ok(!(await cloud.saved()).includes("Laptop"));
  await phone.call("sync_start", { url: cloud.url });
  assert.equal((await phone.call<any>("sync_state")).on, true);
});

test("an address that is something else is refused", async () => {
  for (const url of ["planner", "http://example.com", ""]) {
    assert.deepEqual(await reason(phone, "sync_start", { url }), { reason: "Sync", detail: "Address" });
  }
});

const settings = async (d: Bench, name = "Settings") => {
  const { page, wrong } = await d.open();
  await page.getByRole("navigation").getByRole("button", { name }).click();
  return { page, wrong, devices: page.getByRole("region", { name: "Devices" }), dialog: page.getByRole("dialog") };
};

test("setting it up in Settings, and adding a phone", async () => {
  await fill(laptop);
  await laptop.call("shut_money");
  const { page, wrong, devices, dialog } = await settings(laptop);
  await devices.getByRole("button", { name: "Set up" }).click();
  await dialog.getByLabel("Address").fill("nowhere");
  await dialog.getByRole("button", { name: "Start" }).click();
  // The recovery code opens Money too.
  await dialog.getByLabel("PIN").fill(PIN);
  await page.keyboard.press("Enter");
  await dialog.getByText("No planner at that address").waitFor();
  await dialog.getByLabel("Address").fill(cloud.url);
  await page.keyboard.press("Enter");
  const code = await dialog.getByTestId("code").innerText();
  assert.match(code.replaceAll(/\s+/g, "-"), /^([0-9A-Z]{4}-){5}[0-9A-Z]{4}$/);
  // It isn't closed by accident.
  await page.keyboard.press("Escape");
  await dialog.getByRole("button", { name: "Written down" }).click();
  await devices.getByText("Synced").waitFor();
  await devices.getByText("Laptop, this one").waitFor();

  await devices.getByRole("button", { name: "Add phone" }).click();
  await dialog.getByRole("img", { name: "QR code" }).waitFor();
  const text = await page.evaluate(() => (window as any).fake.calls.filter((c: any[]) => c[0] === "sync_invite").length);
  assert.equal(text, 1);
  await phone.call("sync_join", { text: await laptop.call<string>("sync_invite") });
  await page.getByText("Phone added").waitFor({ timeout: 8000 });
  await devices.getByText("Phone", { exact: true }).waitFor();

  await devices.getByRole("button", { name: "Remove phone" }).click();
  await dialog.getByRole("button", { name: "Remove" }).click();
  assert.notEqual(await dialog.getByTestId("code").innerText(), code);
  await dialog.getByRole("button", { name: "Written down" }).click();
  await devices.getByText("Phone", { exact: true }).waitFor({ state: "detached" });

  await devices.getByRole("button", { name: "Turn off" }).click();
  await dialog.getByRole("button", { name: "This laptop only" }).click();
  await devices.getByRole("button", { name: "Set up" }).waitFor();
  assert.deepEqual(wrong, []);
});

test("a new laptop is filled from the recovery code", async () => {
  await event(laptop, "Volleyball 7 pm");
  const code = await start();
  await laptop.call("sync_now");
  const { page } = await phone.open();
  await page.getByRole("button", { name: "Recovery code" }).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel("Address").fill(cloud.url);
  await dialog.getByLabel("Recovery code").fill("AAAA AAAA AAAA AAAA AAAA AAAA");
  await dialog.getByRole("button", { name: "Restore" }).click();
  await dialog.getByText("Wrong code").waitFor();
  await dialog.getByLabel("Recovery code").fill(code);
  await dialog.getByRole("button", { name: "Restore" }).click();
  await page.getByRole("heading", { name: "Alerts" }).waitFor();
  await page.getByRole("button", { name: "Done" }).click();
  await page.getByRole("navigation").waitFor();
  assert.deepEqual(await texts(phone), ["Volleyball 7 pm"]);
});

test("a removed device says so", async () => {
  await pair();
  await laptop.call("sync_remove");
  await phone.ask("sync_now");
  const { devices } = await settings(phone);
  await devices.getByText("Removed on another device").waitFor();
});

test("an open screen follows what another device writes, and typing stays", async () => {
  await fill(laptop);
  await laptop.call("set_note", { text: "<p>Likes tea</p>" });
  await pair();
  const tell = (p: any) => p.evaluate(() => (window as any).fake.tell("changed", null));
  const { page } = await settings(laptop, "Relationship");
  const notes = page.getByRole("textbox", { name: "Notes", exact: true });
  await notes.getByText("Likes tea").waitFor();
  await phone.call("set_note", { text: "<p>Likes coffee</p>" });
  await both();
  await tell(page);
  await notes.getByText("Likes coffee").waitFor();
  // Only looking at it changed nothing.
  await notes.click();
  await page.getByRole("navigation").getByRole("button", { name: "Today" }).click();
  assert.equal(await laptop.call("note"), "<p>Likes coffee</p>");

  await page.getByRole("navigation").getByRole("button", { name: "Relationship" }).click();
  await page.getByRole("button", { name: "Older" }).click();
  await page.getByRole("dialog").getByText("Likes tea").waitFor();
  await page.getByRole("dialog").getByRole("button", { name: "Restore" }).first().click();
  await notes.getByText("Likes tea").waitFor();
  assert.equal(await laptop.call("note"), "<p>Likes tea</p>");
});

test("Money follows too", async () => {
  await fill(laptop);
  await pair();
  const { page } = await laptop.open();
  await page.getByRole("navigation").getByRole("button", { name: "Money" }).click();
  if (await page.getByLabel("PIN").count()) {
    await page.getByLabel("PIN").fill(PIN);
    await page.keyboard.press("Enter");
  }
  await page.getByRole("heading", { name: "Transactions" }).waitFor();
  await phone.call("quick_spend", { cents: 777, category: "Food", today: "2027-02-04" });
  await both();
  await page.evaluate(() => (window as any).fake.tell("changed", null));
  await page.getByText("$7.77").first().waitFor();
});
