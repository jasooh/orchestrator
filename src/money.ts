import { invoke } from "@tauri-apps/api/core";

/** Money is in whole cents. */
export type Kind = "chequing" | "savings" | "card" | "loan";
export type Doing = "study" | "work" | "off";
export type Account = {
  id: number;
  name: string;
  kind: Kind;
  balance: number;
  rate: number;
  minimum: number;
  due: number;
  imported: string | null;
  /** The last day that its balance is certain for. */
  known: string;
};
/** `what` is there once it can be ticked off. */
export type Coming = { what: string | null; name: string; day: string; cents: number; late: boolean };
export type Transaction = {
  id: number;
  account: number | null;
  day: string;
  name: string;
  cents: number;
  category: string | null;
  bank: boolean;
};
export type Plan = {
  id: number;
  doing: Doing;
  tuition: number;
  tuition_due: string | null;
  tuition_paid: boolean;
  /** What has to be paid back, and what hasn't. */
  osap: number;
  grant: number;
  osap_sure: boolean;
  /** Each payday. */
  pay: number;
  pay_sure: boolean;
  /** The first one of a new job. */
  payday: string | null;
  rent: number;
  rent_mine: boolean;
};
export type TermView = {
  code: string;
  name: string;
  plan: Plan;
  planned: boolean;
  savings: number;
  debt: number;
  loans: number;
  short: number;
  /** The first term from here on that money is missing in. `unsure` if only until its pay or OSAP is confirmed. */
  ahead: { term: string; cents: number; unsure: boolean } | null;
};
export type Payoff = { curve: [string, number][]; free: string | null; months: number; interest: number };
export type Every = "once" | "month" | "year";
export type Goal = { id: number; text: string; title: string; cents: number | null; by: string | null; saved: number; each: number | null };
export type View = {
  accounts: Account[];
  payday: string;
  payday_known: boolean;
  /** What is left has to last until then. */
  until: string;
  chequing: number;
  known: string | null;
  due: number;
  aside: number;
  /** What is set aside, and for what. */
  set: [name: string, cents: number][];
  left: number;
  forecast: [string, number][];
  coming: Coming[];
  spending: { category: string | null; cents: number; average: number | null }[];
  entries: Transaction[];
  uncategorized: number;
  categories: string[];
  bills: { id: number; text: string; title: string; cents: number | null; every: Every; next: string | null }[];
  trials: { id: number; title: string; ends: string; cents: number; every: Every; cancel: boolean }[];
  repeats: { key: string; cents: number; text: string }[];
  monthly_bills: number;
  minimums: number;
  lines: { id: number; name: string; monthly: number; spent: number }[];
  savings: number;
  terms: TermView[];
  curve: { day: string; savings: number; debt: number }[];
  /** Where the money goes on the next payday. */
  each: Record<"chequing" | "pay" | "from_savings" | "bills" | "next_term" | "cards" | "emergency" | "goals" | "later" | "left", number>;
  next_study: {
    name: string;
    by: string;
    total: number;
    saved: number;
    paydays: number;
    each: number;
    parts: [name: string, saved: number, needed: number][];
    /** A term that no tuition was typed for. */
    unset: string | null;
  } | null;
  goals: Goal[];
  goals_fit: boolean;
  basics: { payday: string | null; emergency: number; emergency_goal: number };
  debt: {
    now: number;
    most: number;
    work: number;
    study: number;
    /** Otherwise the plan decides, for work and for study terms. */
    chosen: [boolean, boolean];
    can: number | null;
    graduation: { code: string; name: string; owed: number; needed: number | null } | null;
    planned: Payoff;
    minimum: Payoff;
    month: string;
    cards: { id: number; first: boolean; spent: number; interest: number; paid: number; known: boolean }[];
  };
  waits: { id: number; cents: number; until: string }[];
  new_term: string | null;
  /** The week that is still to be looked back at, by its Sunday. */
  check_in: { day: string; spent: number; budget: number; on_cards: number } | null;
  tax: { year: number; by: string } | null;
};
export type Found = { bank: string; kind: string | null; count: number; from: string; to: string; account: number | null };
export type Seen = {
  n: number;
  day: string;
  name: string;
  cents: number;
  category: string | null;
  logged: number | null;
  /** How much was written by hand, if it isn't the same amount. */
  wrote: number | null;
  unsure: boolean;
};
export type Preview = {
  rows: Seen[];
  again: number;
  /** Written by hand, and not in the file. */
  missing: Transaction[];
  /** What would be typed for the account after that. */
  after: number;
};
export type Decided = {
  rows: Record<number, { category?: string; separate?: boolean }>;
  gone: number[];
  balance: number | null;
};
export type Changed = { view: View; undo: number };
export type LockState = { pin: boolean; open: boolean; wait: number };
export type Act =
  | { account: { id: number | null; name: string; kind: Kind; balance: number | null; rate: number; minimum: number; due: number } }
  | { remove_account: number }
  | { bill: { id: number | null; text: string } }
  | { every: [number, Every] }
  | { trial: [number, "keep" | "cancel"] }
  | { not_a_bill: string }
  | { goal: { id: number | null; text: string } }
  | { saved: [number, number] }
  | { bought: { goal: number; cents: number; account: number | null } }
  | { line: { id: number | null; name: string; monthly: number } }
  | { term: Plan }
  | { basics: { payday: string | null; emergency: number; emergency_goal: number } }
  | { payments: { work: number | null; study: number | null } }
  | { graduation: number | null }
  | "checked_in"
  | { filed: number }
  | { spend: { name: string; cents: number; category: string; day: string; account: number | null } }
  | { receive: { name: string; cents: number; day: string; account: number | null } }
  | { move: { from: number; to: number; cents: number; day: string } }
  | { category: [number, string] }
  | { remove_entry: number }
  | { pay: { what: string; due: string; cents: number } }
  | { wait: number }
  | { decided: number };

/** What Today may know: no amounts. */
export type QuickButton = { name: string; cents: number; category: string };
export type Quick = {
  buttons: QuickButton[];
  lines: string[];
  week: [day: string, known: boolean][];
};
export const quick = {
  look: (today: string) => invoke<Quick>("quick", { today }),
  spend: (name: string, cents: number, category: string, today: string) => invoke<number>("quick_spend", { name, cents, category, today }),
  setButtons: (buttons: QuickButton[]) => invoke("set_buttons", { buttons }),
  back: (id: number) => invoke("unspend", { id }),
  none: (day: string, on: boolean) => invoke("none_on", { day, on }),
};

export const money = {
  lock: () => invoke<LockState>("money_lock"),
  setPin: (old: string | null, pin: string) => invoke("set_pin", { old, new: pin }),
  unlock: (pin: string) => invoke("unlock_money", { pin }),
  /** Whether a finger can open it on this device. */
  finger: () => invoke<boolean>("finger"),
  unlockWithFinger: () => invoke("unlock_with_finger"),
  shut: () => invoke("shut_money"),
  stay: () => invoke("stay_open"),
  forget: () => invoke("forget_money"),
  view: (today: string) => invoke<View>("money_view", { today }),
  act: (act: Act, today: string) => invoke<Changed>("money_act", { act, today }),
  undo: (step: number, today: string) => invoke<View>("money_undo", { step, today }),
  sooner: (cents: number, today: string) => invoke<number | null>("money_sooner", { cents, today }),
  read: (file: string) => invoke<Found[]>("read_statement", { file }),
  preview: (file: string, n: number, account: number, decided: Decided, today: string) =>
    invoke<Preview>("preview_statement", { file, n, account, decided, today }),
  save: (file: string, n: number, account: number, decided: Decided, today: string) =>
    invoke<Changed>("save_statement", { file, n, account, decided, today }),
};

const sign = (cents: number, text: string) => (cents < 0 ? `−${text}` : text);
const group = (n: number) => String(n).replace(/\B(?=(\d{3})+$)/g, ",");
/** "$43.18", and "$45" without cents. */
export const exact = (cents: number) => {
  const c = Math.abs(cents) % 100;
  return sign(cents, `$${group(Math.floor(Math.abs(cents) / 100))}${c ? `.${String(c).padStart(2, "0")}` : ""}`);
};
/** Whole dollars, for what is worked out ahead. */
export const about = (cents: number) => {
  const dollars = Math.round(Math.abs(cents) / 100);
  return dollars ? sign(cents, `$${group(dollars)}`) : "$0";
};
/** What was typed as an amount, or `null`. Only a balance can be below zero. */
export const amount = (text: string, signed = false) => {
  const t = text.replace(/[$,\s]/g, "").replace("−", "-");
  if (!t) return 0;
  const below = signed && t.startsWith("-"),
    digits = below ? t.slice(1) : t;
  if (!/^\d{0,7}(\.\d{0,2})?$/.test(digits) || !digits || digits === ".") return null;
  return Math.round(+digits * 100) * (below ? -1 : 1);
};
export const plain = (cents: number) => exact(Math.abs(cents)).slice(1);
/** What isn't spending. */
export const moves = ["Card payment", "Transfer", "Income"];
/** The first day of a term, by its code: 1271 starts in January 2027. */
export const firstDay = (code: string) => `${1900 + Math.floor(+code / 10)}-0${+code % 10}-01`;
const seasons: Record<string, string> = { 1: "Winter", 5: "Spring", 9: "Fall" };
export const termName = (code: string) => `${seasons[code.at(-1)!]} ${firstDay(code).slice(0, 4)}`;
export const termAfter = (code: string) => String(+code + (code.endsWith("9") ? 2 : 4));
export const kinds: Record<Kind, string> = { chequing: "Chequing", savings: "Savings", card: "Credit card", loan: "Loan" };
