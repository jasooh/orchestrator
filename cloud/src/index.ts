// Keeps closed changes in order, for the devices of one person. It never gets
// the key, so it can read none of them.
import { DurableObject } from "cloudflare:workers";

type Env = { PLANNER: DurableObjectNamespace<Planner> };

export default {
  fetch: (request: Request, env: Env) => env.PLANNER.get(env.PLANNER.idFromName("planner")).fetch(request),
};

const INVITED = 10 * 60_000;
/** A row can hold 2 MB. */
const LONGEST = 1_700_000;
const PART = 3_000_000;
const BODY = 40_000_000;

class Refused extends Error {
  status: number;
  constructor(status: number, reason: string) {
    super(reason);
    this.status = status;
  }
}

/** A field of what was sent, if it looks as it should. */
function text(from: any, name: string, looks: RegExp, longest = 200): string {
  const value = from?.[name];
  if (typeof value === "string" && value.length > longest) throw new Refused(413, "too long");
  if (typeof value !== "string" || !looks.test(value)) throw new Refused(400, name);
  return value;
}
const PASS = /^[0-9a-f]{64}$/,
  ID = /^[\w-]{1,64}$/,
  NAME = /^[\w ]{1,20}$/,
  BASE64 = /^[A-Za-z0-9+/]+={0,2}$/;

const whole = (value: unknown): number => {
  if (typeof value !== "number" || !Number.isSafeInteger(value) || value < 0) throw new Refused(400, "number");
  return value;
};

/** Passes are long and random, so a plain hash is enough. */
async function hash(pass: string): Promise<string> {
  const bytes = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(pass));
  return [...new Uint8Array(bytes)].map((b) => b.toString(16).padStart(2, "0")).join("");
}

export class Planner extends DurableObject<Env> {
  sql: SqlStorage;

  constructor(ctx: DurableObjectState, env: Env) {
    super(ctx, env);
    this.sql = ctx.storage.sql;
    this.tables();
  }

  tables() {
    this.sql.exec(`
      CREATE TABLE IF NOT EXISTS devices (id TEXT PRIMARY KEY, name TEXT NOT NULL, pass TEXT NOT NULL UNIQUE, added INTEGER NOT NULL, seen INTEGER NOT NULL);
      CREATE TABLE IF NOT EXISTS changes (n INTEGER PRIMARY KEY AUTOINCREMENT, device TEXT NOT NULL, data TEXT NOT NULL);
      -- code: hash of what the recovery code is known by. key: the closed key.
      -- invite: hash of an open invitation. until: when it ends.
      CREATE TABLE IF NOT EXISTS facts (name TEXT PRIMARY KEY, value TEXT NOT NULL);`);
  }

  async fetch(request: Request): Promise<Response> {
    try {
      return Response.json(await this.answer(request));
    } catch (e) {
      if (e instanceof Refused) return Response.json({ error: e.message }, { status: e.status });
      throw e;
    }
  }

  async answer(request: Request): Promise<unknown> {
    const url = new URL(request.url);
    const what = `${request.method} ${url.pathname}`;
    const pass = /^Bearer ([0-9a-f]{64})$/.exec(request.headers.get("authorization") ?? "")?.[1];
    const known = pass && (await hash(pass));
    if (Number(request.headers.get("content-length")) > BODY) throw new Refused(413, "too long");
    const body = async () =>
      request.json<any>().catch(() => {
        throw new Refused(400, "not JSON");
      });

    if (what === "POST /start") return this.start(await body());
    if (what === "POST /join") return this.join(await body());
    if (what === "POST /recover") return this.recover(await body());

    const me = known && this.sql.exec<{ id: string; seen: number }>("SELECT id, seen FROM devices WHERE pass = ?", known).toArray()[0];
    const acts: Record<string, (me: string) => unknown> = {
      "POST /invite": async () => this.invite(await body()),
      "GET /changes": () => this.since(url.searchParams.get("after") ?? ""),
      "POST /changes": async (me) => this.add(me, await body()),
      "PUT /changes": async (me) => this.replace(me, await body()),
      "GET /devices": (me) => this.devices(me),
      "DELETE /me": (me) => this.leave(me),
      "DELETE /all": () => this.clear(),
    };
    const act = Object.hasOwn(acts, what) ? acts[what] : undefined;
    if (!act) throw new Refused(404, "nothing here");
    if (!me) throw new Refused(401, "unknown device");
    if (Date.now() - me.seen > 60_000) this.sql.exec("UPDATE devices SET seen = ? WHERE id = ?", Date.now(), me.id);
    return act(me.id);
  }

  fact(name: string): string | undefined {
    return this.sql.exec<{ value: string }>("SELECT value FROM facts WHERE name = ?", name).toArray()[0]?.value;
  }
  set(name: string, value: string) {
    this.sql.exec("INSERT OR REPLACE INTO facts VALUES (?, ?)", name, value);
  }

  async device(body: any) {
    return { id: text(body, "id", ID), name: text(body, "name", NAME), pass: await hash(text(body, "pass", PASS)) };
  }
  admit(d: { id: string; name: string; pass: string }) {
    this.sql.exec("INSERT OR REPLACE INTO devices VALUES (?, ?, ?, ?, ?)", d.id, d.name, d.pass, Date.now(), Date.now());
  }

  async start(body: any) {
    const device = await this.device(body);
    const code = await hash(text(body, "code", PASS));
    const key = text(body, "key", BASE64);
    if (this.fact("code")) throw new Refused(409, "in use");
    this.set("code", code);
    this.set("key", key);
    this.admit(device);
    return {};
  }

  async invite(body: any) {
    this.set("invite", await hash(text(body, "invite", PASS)));
    this.set("until", String(Date.now() + INVITED));
    return {};
  }

  async join(body: any) {
    const device = await this.device(body);
    const invite = await hash(text(body, "invite", PASS));
    if (invite !== this.fact("invite") || Date.now() > Number(this.fact("until"))) throw new Refused(401, "invitation");
    this.sql.exec("DELETE FROM facts WHERE name IN ('invite', 'until')");
    this.admit(device);
    return {};
  }

  async recover(body: any) {
    const device = await this.device(body);
    if ((await hash(text(body, "code", PASS))) !== this.fact("code")) throw new Refused(401, "code");
    this.admit(device);
    return { key: this.fact("key") };
  }

  since(after: string) {
    if (!/^\d{1,15}$/.test(after)) throw new Refused(400, "after");
    const rows: { n: number; data: string }[] = [];
    let size = 0;
    for (const row of this.sql.exec<{ n: number; data: string }>("SELECT n, data FROM changes WHERE n > ? ORDER BY n", Number(after))) {
      if (size && size + row.data.length > PART) return { rows, more: true };
      size += row.data.length;
      rows.push(row);
    }
    return { rows, more: false };
  }

  put(device: string, data: string): number {
    return this.sql.exec<{ n: number }>("INSERT INTO changes (device, data) VALUES (?, ?) RETURNING n", device, data).one().n;
  }
  add(device: string, body: any) {
    return { n: this.put(device, text(body, "data", BASE64, LONGEST)) };
  }

  /** Puts a new copy in the place of everything, if nothing came in that it
   * lacks. `alone` also removes all other devices and changes the code. */
  async replace(device: string, body: any) {
    const base = whole(body?.base);
    if (!Array.isArray(body.rows)) throw new Refused(400, "rows");
    const rows: string[] = body.rows.map((data: unknown) => text({ data }, "data", BASE64, LONGEST));
    const alone = body.alone && { code: await hash(text(body.alone, "code", PASS)), key: text(body.alone, "key", BASE64) };
    return this.ctx.storage.transactionSync(() => {
      const last = this.sql.exec<{ n: number | null }>("SELECT max(n) AS n FROM changes").one().n ?? 0;
      if (last > base) throw new Refused(409, "something came in");
      this.sql.exec("DELETE FROM changes");
      let n = base;
      for (const data of rows) n = this.put(device, data);
      if (alone) {
        this.set("code", alone.code);
        this.set("key", alone.key);
        this.sql.exec("DELETE FROM facts WHERE name IN ('invite', 'until')");
        this.sql.exec("DELETE FROM devices WHERE id <> ?", device);
      }
      return { n };
    });
  }

  devices(me: string) {
    const all = this.sql
      .exec<{ id: string; name: string; seen: number }>("SELECT id, name, seen FROM devices ORDER BY added, rowid")
      .toArray();
    return { devices: all.map(({ id, ...d }) => ({ ...d, me: id === me })) };
  }

  leave(me: string) {
    this.sql.exec("DELETE FROM devices WHERE id = ?", me);
    return {};
  }

  async clear() {
    await this.ctx.storage.deleteAll();
    this.tables();
    return {};
  }
}
