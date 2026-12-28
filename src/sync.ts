import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type Trouble = "Offline" | "Address" | "InUse" | "Invitation" | "Code" | "Removed" | "Damaged" | "Newer" | "TooBig";
export type State = { on: boolean; url: string | null; last: string | null; trouble: Trouble | null };
export type Device = { name: string; seen: number; me: boolean };

/** The same screens run on both, and the phone lacks what only a laptop can do. */
export const onPhone = /Android/.test(navigator.userAgent);
export const thisOne = onPhone ? "phone" : "laptop";

export const troubles: Record<Trouble, string> = {
  Offline: "No connection",
  Address: "No planner at that address",
  InUse: "In use already",
  Invitation: "Code used or too old",
  Code: "Wrong code",
  Removed: "Removed on another device",
  Damaged: "Couldn't be read",
  Newer: "Update needed",
  TooBig: "Too large to send",
};

export const sync = {
  state: () => invoke<State>("sync_state"),
  /** Gives the recovery code. */
  start: (url: string) => invoke<string>("sync_start", { url }),
  /** Text for a QR code. */
  invite: () => invoke<string>("sync_invite"),
  join: (text: string) => invoke("sync_join", { text }),
  recover: (url: string, code: string) => invoke("sync_recover", { url, code }),
  now: () => invoke<boolean>("sync_now"),
  devices: () => invoke<Device[]>("sync_devices"),
  /** Gives a new recovery code. */
  removeOthers: () => invoke<string>("sync_remove"),
  leave: (all: boolean) => invoke("sync_leave", { all }),
  onSynced: (f: () => void) => listen("synced", f),
};
