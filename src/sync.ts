import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { over, phone } from "./phone.ts";

export type Trouble = "Offline" | "Address" | "InUse" | "Invitation" | "Code" | "Removed" | "Damaged" | "Newer" | "TooBig";
export type State = {
  on: boolean;
  url: string | null;
  last: string | null;
  trouble: Trouble | null;
  /** When it last worked, if that is more than two days ago. */
  stopped: string | null;
};
export type Device = { name: string; seen: number; me: boolean };

export const thisOne = phone ? "phone" : "laptop";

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
  /** What the camera reads from the laptop's screen. `null` if you left it. */
  scan: async () => {
    const { camera } = await invoke<{ camera: string }>("plugin:barcode-scanner|request_permissions");
    if (camera !== "granted") throw { reason: "Camera" };
    let left = false;
    over.leave = () => {
      left = true;
      void invoke("plugin:barcode-scanner|cancel");
    };
    try {
      return (await invoke<{ content: string }>("plugin:barcode-scanner|scan", { formats: ["QR_CODE"], windowed: false })).content;
    } catch (e) {
      if (left) return null;
      throw e;
    } finally {
      over.leave = null;
    }
  },
  recover: (url: string, code: string) => invoke("sync_recover", { url, code }),
  now: () => invoke<boolean>("sync_now"),
  devices: () => invoke<Device[]>("sync_devices"),
  /** Gives a new recovery code. */
  removeOthers: () => invoke<string>("sync_remove"),
  leave: (all: boolean) => invoke("sync_leave", { all }),
  onSynced: (f: () => void) => listen("synced", f),
};
