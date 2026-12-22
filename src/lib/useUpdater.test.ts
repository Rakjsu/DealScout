import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createElement, act } from "react";
import { createRoot, type Root } from "react-dom/client";

const calls: string[] = [];
const ensureUpdateBackup = vi.fn<() => Promise<void>>();
const downloadAndInstall = vi.fn(async () => { calls.push("install"); });

vi.mock("@tauri-apps/api/app", () => ({ getVersion: async () => "0.2.7" }));
vi.mock("@tauri-apps/plugin-notification", () => ({ sendNotification: vi.fn() }));
vi.mock("@tauri-apps/plugin-process", () => ({ relaunch: vi.fn(async () => { calls.push("relaunch"); }) }));
vi.mock("@tauri-apps/plugin-updater", () => ({
  check: async () => ({ version: "9.9.9", body: "notes", downloadAndInstall }),
}));
vi.mock("./api", () => ({
  api: {
    updaterEnabled: async () => true,
    getWatch: async () => ({ notify: false }),
    ensureUpdateBackup: () => ensureUpdateBackup(),
  },
}));

import { useUpdater, type UpdaterState } from "./useUpdater";

let root: Root;
let host: HTMLElement;
let state: UpdaterState;
function Probe() {
  state = useUpdater({ title: () => "t", body: () => "b" });
  return null;
}
const flush = () => act(async () => { await new Promise((r) => setTimeout(r, 0)); });

beforeEach(async () => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  calls.length = 0;
  ensureUpdateBackup.mockReset();
  downloadAndInstall.mockClear();
  host = document.createElement("div");
  root = createRoot(host);
  await act(async () => { root.render(createElement(Probe)); });
  await flush();
  await act(async () => { await state.checkNow(); });
  expect(state.available?.version).toBe("9.9.9");
});
afterEach(async () => { await act(async () => { root.unmount(); }); });

describe("useUpdater install", () => {
  it("installs only after the backup finished", async () => {
    ensureUpdateBackup.mockImplementation(async () => { calls.push("backup"); });
    await act(async () => { await state.install(); });
    expect(calls).toEqual(["backup", "install", "relaunch"]);
  });

  it("a failed backup stops the install and leaves the error 'backup'", async () => {
    ensureUpdateBackup.mockRejectedValue(new Error("disk full"));
    await act(async () => { await state.install(); });
    expect(downloadAndInstall).not.toHaveBeenCalled();
    expect(state.error).toBe("backup");
    expect(state.installing).toBe(false);
    expect(state.backingUp).toBe(false);
  });

  it("'update anyway' installs without asking for a backup, and a retry is possible after the error", async () => {
    ensureUpdateBackup.mockRejectedValue(new Error("disk full"));
    await act(async () => { await state.install(); });
    expect(state.error).toBe("backup");
    ensureUpdateBackup.mockClear();
    await act(async () => { await state.installAnyway(); });
    expect(ensureUpdateBackup).not.toHaveBeenCalled();
    expect(calls).toEqual(["install", "relaunch"]);
  });

  it("a click event given to install does not skip the backup", async () => {
    ensureUpdateBackup.mockImplementation(async () => { calls.push("backup"); });
    const click = new MouseEvent("click");
    await act(async () => { await (state.install as unknown as (e: unknown) => Promise<void>)(click); });
    expect(calls).toEqual(["backup", "install", "relaunch"]);
  });
});
