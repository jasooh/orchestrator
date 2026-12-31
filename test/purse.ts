// Made-up money, to test and to look at.
import type { Bench } from "./bench.ts";

export const PIN = "4826";
const today = "2027-02-04";
const file = (text: string) => Buffer.from(text).toString("base64");

/** Four months at a bank, as its own file. */
export const chequing = () => {
  const rows: string[] = [];
  const put = (day: string, name: string, dollars: number) => rows.push(`Chequing,00000-0000000,${day},,"${name}",,${dollars.toFixed(2)},`);
  for (const [i, month] of ["10/2026", "11/2026", "12/2026", "1/2027"].entries()) {
    const [m, y] = month.split("/");
    put(`${m}/1/${y}`, "PHONE PLAN", i < 3 ? -40 : -45);
    put(`${m}/8/${y}`, "SPOTIFY", -12);
    for (const [d, cents] of [
      [4, 41.2],
      [11, 63.75],
      [18, 58.1],
      [26, 71.35],
    ])
      put(`${m}/${d}/${y}`, "ZEHRS WATERLOO", -cents - i * 1.37);
    put(`${m}/17/${y}`, "CLOUD STORAGE", -3.99);
    put(`${m}/14/${y}`, "BAO SANDWICH BAR", i === 3 ? -96 : -52);
    put(`${m}/21/${y}`, "GRT PRESTO", i === 3 ? -38 : -30);
  }
  put("1/29/2027", "KISMET CAFE", -18.4);
  put("2/2/2027", "SHOPPERS 1144", -23.6);
  return `"Account Type","Account Number","Transaction Date","Cheque Number","Description 1","Description 2","CAD$","USD$"\n${rows.join("\n")}\n`;
};
export const statement = (text: string) => ({ name: "statement.csv", mimeType: "text/csv", buffer: Buffer.from(text) });

export const fill = async (bench: Bench) => {
  const act = (act: object) => bench.call("money_act", { act, today }) as Promise<any>;
  await bench.call("set_pin", { old: null, new: PIN });
  const account = (name: string, kind: string, balance: number, rest = {}) =>
    act({ account: { id: null, name, kind, balance, rate: 0, minimum: 0, due: 1, ...rest } });
  await account("Chequing", "chequing", 124_000);
  await account("Savings", "savings", 260_000);
  await account("Card A", "card", 412_000, { rate: 2099, minimum: 9_500, due: 12 });
  await account("Card B", "card", 288_000, { rate: 1999, minimum: 6_500, due: 20 });
  await act({ basics: { payday: "2027-02-12", emergency: 40_000, emergency_goal: 100_000 } });
  for (const text of ["Phone plan $45 14th", "Spotify $12 8th", "Gym $25 16th", "Video free trial until Feb 9 then $17"])
    await act({ bill: { id: null, text } });
  const { view } = await act({ bill: { id: null, text: "Domain $20 yearly Mar 3" } });
  for (const line of view.lines) {
    const monthly = { Food: 30_000, Dates: 12_000, Transport: 6_000, Other: 8_000 }[line.name as string];
    await act({ line: { id: line.id, name: line.name, monthly } });
  }
  const term = (id: number, doing: string, rest: object) =>
    act({
      term: {
        id,
        doing,
        tuition: 0,
        tuition_paid: false,
        osap: 0,
        osap_sure: false,
        pay: 0,
        pay_sure: false,
        rent: 80_000,
        rent_mine: false,
        ...rest,
      },
    });
  await term(1271, "work", { pay: 150_000, pay_sure: true });
  await term(1275, "study", { tuition: 480_000, osap: 200_000, osap_sure: true });
  await act({ payments: { work: 90_000, study: 25_000 } });
  const goal = await act({ goal: { id: null, text: "Film camera $400 by Aug 20" } });
  await act({ saved: [goal.view.goals[0].id, 9_000] });
  await act({ goal: { id: null, text: "Trip $900 by Dec 15" } });
  const at = file(chequing());
  await bench.call("save_statement", { file: at, n: 0, account: view.accounts[0].id, decided: {}, today });
  const named: Record<string, string> = { ZEHRS: "Food", BAO: "Dates", GRT: "Transport", PHONE: "Bills", SPOTIFY: "Bills", CLOUD: "Bills" };
  for (let i = 0; i < 10; i++) {
    const now = (await bench.call("money_view", { today })) as any;
    const e = now.entries.find((e: any) => !e.category && Object.keys(named).some((n) => e.name.toUpperCase().startsWith(n)));
    if (!e) break;
    await act({ category: [e.id, named[Object.keys(named).find((n) => e.name.toUpperCase().startsWith(n))!]] });
  }
};
export const unlock = async (page: import("playwright").Page) => {
  await page.getByRole("navigation").getByRole("button", { name: "Money" }).click();
  await page.getByLabel("PIN", { exact: true }).fill(PIN);
  await page.getByRole("button", { name: "Unlock" }).click();
  await page.getByRole("heading", { name: "Chequing balance" }).waitFor();
};

export const box = (page: import("playwright").Page, name: string) => page.getByRole("region", { name, exact: true });
export const flat = async (l: { innerText(): Promise<string> }) => (await l.innerText()).replace(/\s+/g, " ");
/** Money, with made-up accounts, bills and terms, and the PIN typed. */
export const opened = async (bench: Bench, now?: string, first = true) => {
  if (first) await fill(bench);
  await bench.call("shut_money");
  const { page, wrong } = await bench.open(now ? { now } : {});
  await unlock(page);
  return { page, wrong };
};
