// The cloud service, on this computer.
import { readFile } from "node:fs/promises";
import { stripTypeScriptTypes } from "node:module";
import { join } from "node:path";
import { convertV4MiniflareOptions, Miniflare } from "miniflare";

/** Lets a test move the clock and see what is saved. */
const TESTED = `
let shift = 0;
const now = Date.now;
Date.now = () => now() + shift;
export class Tested extends Planner {
  async fetch(request) {
    const { pathname } = new URL(request.url);
    if (pathname.startsWith("/test/later/")) return Response.json((shift += Number(pathname.split("/")[3]) * 60_000));
    if (pathname === "/test/saved") {
      const all = (table) => this.ctx.storage.sql.exec("SELECT * FROM " + table).toArray();
      return Response.json(["devices", "changes", "facts"].map(all));
    }
    return super.fetch(request);
  }
}`;

export async function startCloud() {
  const source = await readFile(join(import.meta.dirname, "../cloud/src/index.ts"), "utf8");
  const mf = new Miniflare(
    convertV4MiniflareOptions({
      modules: true,
      script: stripTypeScriptTypes(source) + TESTED,
      compatibilityDate: "2026-12-01",
      durableObjects: { PLANNER: { className: "Tested", useSQLite: true } },
      host: "127.0.0.1",
      port: 0,
    }),
  );
  const url = (await mf.ready).href.replace(/\/$/, "");
  type Answer = { status: number; body: any };
  const ask = async (method: string, path: string, pass?: string, body?: unknown): Promise<Answer> => {
    const reply = await fetch(url + path, {
      method,
      headers: pass ? { authorization: `Bearer ${pass}` } : {},
      body: body === undefined ? undefined : JSON.stringify(body),
    });
    return { status: reply.status, body: await reply.json().catch(() => undefined) };
  };
  /** Everything the service has saved, as text. */
  const saved = async () => JSON.stringify((await ask("GET", "/test/saved")).body);
  const later = (minutes: number) => ask("GET", `/test/later/${minutes}`);
  return { url, ask, saved, later, stop: () => mf.dispose() };
}
