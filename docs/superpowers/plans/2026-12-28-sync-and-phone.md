# Sync and Phone Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans. Steps use checkbox syntax.

**Goal:** The laptop and the phone show the same thing, each works offline, and the cloud can read none of it.

**Architecture:** The record of changes is the truth that travels. `core/sync` compares the tables with the record, writes down what is missing, seals changes, and rebuilds an item from its changes, latest field first. `cloud` (a Cloudflare Worker with one Durable Object) keeps sealed rows in order. The app's `sync` module moves rows between the two. The phone runs the same app with a phone layout.

**Tech Stack:** XChaCha20-Poly1305 and HKDF-SHA256 (RustCrypto), Cloudflare Worker in TypeScript with SQLite storage, Miniflare for tests, Tauri Android.

**Spec:** `docs/superpowers/specs/2026-12-27-planner-design.md`, sections 4, 5, 6, 8, 9 and 12.

## Global Constraints

- Never leaves the device: PINs, sign-ins, the student number, which alerts were shown, bank files
- Keys never reach the cloud, logs or error texts
- Device names sent to the cloud are only "Laptop" and "Phone"
- Tests never contact a real site: the cloud service runs on this computer
- Labels short, no sentences

## Order

The spec puts the throwaway phone test first. It needs a real phone and Android's tools. Sync stays whichever way that test goes, so it is built first.

## Review Focus

1. An item deleted on one device and edited later on the other: it comes back whole, not with one field (Task 1)
2. The answer to an upload is lost and it is sent again: nothing doubles (Task 1)
3. A clock that is an hour ahead: later edits on the other device still win (Task 1)
4. "Forgot PIN" on a synced device must not be a way around the PIN (Task 3)
5. A removed phone keeps trying: refused, and it says so (Tasks 2, 3)

### Task 1: Changes that travel
**Files:** `crates/core/src/{changes,sync,seal}.rs`
**Interfaces:** `sync::note(db, now)`, `sync::outgoing(db, after) -> Vec<Change>`, `sync::take(db, &[Change], now)`, `Secret::seal/open`, `Recovery`
- [ ] Two databases, edits in both orders end the same; fields merge; delete against edit; resend; clocks; private settings stay; note history kept; a newer version is refused

### Task 2: The cloud service
**Files:** `cloud/`
**Interfaces:** `POST /start /invite /join /recover /changes`, `GET /changes /devices`, `PUT /changes` (replaces all), `DELETE /me /all`
- [ ] One owner; tokens only as hashes; an invitation works once and for 10 minutes; replace fails if something arrived meanwhile; removed devices are refused

### Task 3: The app's side
**Files:** `src-tauri/src/sync.rs`, `src/screens/settings/Devices.tsx`
- [ ] Set up, add by QR, recovery code, remove (new key, new cloud copy), leave, seconds after an edit; no readable text in the cloud; offline

### Task 4: Phone layouts
**Files:** `src/`
- [ ] Every screen at 360 and 412 wide: no sideways scroll, targets at least 44 px, bottom icons, typing stays in view; quick spending editable

### Task 5: The Android app
**Files:** `src-tauri/gen/android`, `src-tauri/`
- [ ] Builds an APK; key in the Android Keystore; fingerprint; alerts scheduled ahead; background updates; hidden in recent apps
