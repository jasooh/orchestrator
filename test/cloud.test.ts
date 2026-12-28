import assert from "node:assert/strict";
import { afterEach, beforeEach, test } from "node:test";
import { startCloud } from "./cloud.ts";

let cloud: Awaited<ReturnType<typeof startCloud>>;
beforeEach(async () => void (cloud = await startCloud()));
afterEach(() => cloud.stop());

const LAPTOP = "a".repeat(64),
  PHONE = "b".repeat(64),
  CODE = "c".repeat(64),
  INVITE = "d".repeat(64);
const start = (pass = LAPTOP) =>
  cloud.ask("POST", "/start", undefined, { id: "laptop", name: "Laptop", pass, code: CODE, key: "d3JhcHBlZA==" });
const join = (pass = PHONE) => cloud.ask("POST", "/join", undefined, { id: "phone", name: "Phone", pass, invite: INVITE });
const pair = async () => {
  await start();
  await cloud.ask("POST", "/invite", LAPTOP, { invite: INVITE });
  assert.equal((await join()).status, 200);
};
const add = (pass: string, data: string) => cloud.ask("POST", "/changes", pass, { data });
const read = async (pass: string, after = 0) => (await cloud.ask("GET", `/changes?after=${after}`, pass)).body;

test("it belongs to whoever sets it up first", async () => {
  assert.equal((await start()).status, 200);
  assert.equal((await start("e".repeat(64))).status, 409);
  assert.equal((await add("e".repeat(64), "AAAA")).status, 401);
  assert.equal((await add(LAPTOP, "AAAA")).status, 200);
});

test("nothing is told without a pass", async () => {
  await start();
  for (const [method, path] of [
    ["GET", "/changes?after=0"],
    ["POST", "/changes"],
    ["PUT", "/changes"],
    ["GET", "/devices"],
    ["POST", "/invite"],
    ["DELETE", "/me"],
    ["DELETE", "/all"],
  ])
    for (const pass of [undefined, "", "e".repeat(64), CODE])
      assert.equal((await cloud.ask(method, path, pass, method === "GET" ? undefined : {})).status, 401, `${method} ${path}`);
  assert.equal((await cloud.ask("GET", "/")).status, 404);
});

test("changes come back in order, also from another device", async () => {
  await pair();
  await add(LAPTOP, "AAAA");
  await add(PHONE, "BBBB");
  await add(LAPTOP, "CCCC");
  const all = await read(PHONE);
  assert.deepEqual(
    all.rows.map((r: any) => r.data),
    ["AAAA", "BBBB", "CCCC"],
  );
  assert.equal(all.more, false);
  assert.deepEqual(
    (await read(LAPTOP, all.rows[1].n)).rows.map((r: any) => r.data),
    ["CCCC"],
  );
});

test("much of it comes in parts", async () => {
  await start();
  const big = "A".repeat(1_000_000);
  for (let i = 0; i < 6; i++) await add(LAPTOP, big);
  let after = 0,
    count = 0,
    asked = 0;
  for (;;) {
    const part = await read(LAPTOP, after);
    asked++;
    count += part.rows.length;
    after = part.rows.at(-1).n;
    if (!part.more) break;
  }
  assert.equal(count, 6);
  assert.ok(asked > 1);
  assert.equal((await add(LAPTOP, "A".repeat(1_800_000))).status, 413);
});

test("an invitation works once, and not without one", async () => {
  await start();
  assert.equal((await join()).status, 401);
  await cloud.ask("POST", "/invite", LAPTOP, { invite: INVITE });
  assert.equal((await join()).status, 200);
  assert.equal((await join("e".repeat(64))).status, 401);
});

test("an invitation ends after 10 minutes", async () => {
  await start();
  await cloud.ask("POST", "/invite", LAPTOP, { invite: INVITE });
  await cloud.later(9);
  assert.equal((await join("e".repeat(64))).status, 200);
  await cloud.ask("POST", "/invite", LAPTOP, { invite: INVITE });
  await cloud.later(11);
  assert.equal((await join()).status, 401);
});

test("the recovery code lets a new device in and gives the closed key", async () => {
  await start();
  const recover = (code: string) => cloud.ask("POST", "/recover", undefined, { id: "new", name: "Laptop", pass: PHONE, code });
  assert.equal((await recover("e".repeat(64))).status, 401);
  assert.deepEqual((await recover(CODE)).body, { key: "d3JhcHBlZA==" });
  assert.equal((await add(PHONE, "AAAA")).status, 200);
});

test("removing the others replaces everything", async () => {
  await pair();
  await add(LAPTOP, "AAAA");
  const base = (await add(LAPTOP, "BBBB")).body.n;
  await add(PHONE, "CCCC");
  const replace = (base: number) =>
    cloud.ask("PUT", "/changes", LAPTOP, { base, rows: ["NEW1", "NEW2"], alone: { code: "f".repeat(64), key: "bmV3" } });
  // Something came in that the laptop hasn't seen.
  assert.equal((await replace(base)).status, 409);
  assert.equal((await read(LAPTOP)).rows.length, 3);
  const done = await replace(base + 1);
  assert.equal(done.status, 200);
  const rows = (await read(LAPTOP)).rows;
  assert.deepEqual(
    rows.map((r: any) => r.data),
    ["NEW1", "NEW2"],
  );
  assert.ok(rows[0].n > base + 1);
  assert.equal(done.body.n, rows[1].n);
  assert.equal((await add(PHONE, "DDDD")).status, 401);
  // The old code went with the old key.
  const recover = (code: string) => cloud.ask("POST", "/recover", undefined, { id: "new", name: "Laptop", pass: PHONE, code });
  assert.equal((await recover(CODE)).status, 401);
  assert.equal((await recover("f".repeat(64))).body.key, "bmV3");
});

test("it can be made shorter without anyone leaving", async () => {
  await pair();
  const base = (await add(PHONE, "AAAA")).body.n;
  assert.equal((await cloud.ask("PUT", "/changes", LAPTOP, { base, rows: ["SHORT"] })).status, 200);
  assert.deepEqual(
    (await read(PHONE, base)).rows.map((r: any) => r.data),
    ["SHORT"],
  );
});

test("devices are listed, can leave, and all of it can go", async () => {
  await pair();
  const list = (await cloud.ask("GET", "/devices", PHONE)).body.devices;
  assert.deepEqual(
    list.map((d: any) => [d.name, d.me]),
    [
      ["Laptop", false],
      ["Phone", true],
    ],
  );
  await cloud.ask("DELETE", "/me", PHONE);
  assert.equal((await add(PHONE, "AAAA")).status, 401);
  await cloud.ask("DELETE", "/all", LAPTOP);
  assert.equal((await add(LAPTOP, "AAAA")).status, 401);
  assert.equal((await start("e".repeat(64))).status, 200);
});

test("passes are kept only as hashes", async () => {
  await pair();
  const saved = await cloud.saved();
  assert.ok(saved.includes("Laptop"));
  for (const secret of [LAPTOP, PHONE, CODE, INVITE]) assert.ok(!saved.includes(secret));
});

test("nonsense is refused", async () => {
  await start();
  for (const body of [{}, { data: 5 }, { data: "" }, { data: "not base64!" }, [], null])
    assert.equal((await cloud.ask("POST", "/changes", LAPTOP, body)).status, 400);
  const reply = await fetch(cloud.url + "/changes", { method: "POST", headers: { authorization: `Bearer ${LAPTOP}` }, body: "{" });
  assert.equal(reply.status, 400);
  await reply.text();
  assert.equal((await cloud.ask("GET", "/changes?after=x", LAPTOP)).status, 400);
});
