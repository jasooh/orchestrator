// Two devices and the cloud service between them, all on this computer.
import assert from "node:assert/strict";
import { after, before, beforeEach, afterEach, test } from "node:test";
import { semester, startBench, type Bench } from "./bench.ts";
import { startCloud } from "./cloud.ts";
import { fill, PIN } from "./purse.ts";

let laptop: Bench, phone: Bench, cloud: Awaited<ReturnType<typeof startCloud>>;
before(async () => void ([laptop, phone] = await Promise.all([startBench(), startBench()])));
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
const reason = async (d: Bench, name: string, args = {}) => (await d.ask(name, args)).error as { reason: string; detail?: string } | undefined;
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
  for (const word of ["Volleyball", "tea", "STAT", "Midterm", "ZEHRS", "Chequing", "2027-02", "argon2", code, code.replaceAll("-", "")])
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
