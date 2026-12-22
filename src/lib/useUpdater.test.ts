import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createElement, act } from "react";
import { createRoot, type Root } from "react-dom/client";

const calls: string[] = [];
const ensureUpdateBackup = vi.fn<() => Promise<void>>();
const downloadAndInstall = vi.fn(async () => { calls.push("install"); });
const logUpdateStep = vi.fn<(step: string, current?: string, newVersion?: string, detail?: string) => Promise<void>>();
const checkUpdate = vi.fn<() => Promise<unknown>>();
const steps = () => logUpdateStep.mock.calls.map((c) => c[0]);

vi.mock("@tauri-apps/api/app", () => ({ getVersion: async () => "0.2.7" }));
vi.mock("@tauri-apps/plugin-notification", () => ({ sendNotification: vi.fn() }));
vi.mock("@tauri-apps/plugin-process", () => ({ relaunch: vi.fn(async () => { calls.push("relaunch"); }) }));
vi.mock("@tauri-apps/plugin-updater", () => ({
  check: () => checkUpdate(),
}));
vi.mock("./api", () => ({
  api: {
    updaterEnabled: async () => true,
    getWatch: async () => ({ notify: false }),
    ensureUpdateBackup: () => ensureUpdateBackup(),
    logUpdateStep: (...a: [string, string?, string?, string?]) => logUpdateStep(...a),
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
  logUpdateStep.mockReset();
  logUpdateStep.mockImplementation(async (step) => { calls.push("log:" + step); });
  checkUpdate.mockReset();
  checkUpdate.mockImplementation(async () => ({ version: "9.9.9", body: "notes", downloadAndInstall }));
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
    expect(calls.filter((c) => !c.startsWith("log:"))).toEqual(["backup", "install", "relaunch"]);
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
    expect(calls.filter((c) => !c.startsWith("log:"))).toEqual(["install", "relaunch"]);
  });

  it("a click event given to install does not skip the backup", async () => {
    ensureUpdateBackup.mockImplementation(async () => { calls.push("backup"); });
    const click = new MouseEvent("click");
    await act(async () => { await (state.install as unknown as (e: unknown) => Promise<void>)(click); });
    expect(calls.filter((c) => !c.startsWith("log:"))).toEqual(["backup", "install", "relaunch"]);
  });
});

describe("useUpdater log (item 98)", () => {
  it("logs the found version once, with the current one", async () => {
    expect(logUpdateStep).toHaveBeenCalledWith("found", "0.2.7", "9.9.9", undefined);
    await act(async () => { await state.checkNow(); });
    expect(steps().filter((s) => s === "found")).toHaveLength(1);
  });

  it("writes click, backup, then 'installing' before the download starts", async () => {
    logUpdateStep.mockClear();
    calls.length = 0;
    ensureUpdateBackup.mockImplementation(async () => { calls.push("backup"); });
    await act(async () => { await state.install(); });
    expect(calls).toEqual(["log:click", "backup", "log:installing", "install", "relaunch"]);
    expect(logUpdateStep).toHaveBeenCalledWith("click", "0.2.7", "9.9.9", undefined);
  });

  it("'update anyway' logs that the backup was skipped, then installing, then installs", async () => {
    calls.length = 0;
    await act(async () => { await state.installAnyway(); });
    expect(calls).toEqual(["log:click", "log:backupSkipped", "log:installing", "install", "relaunch"]);
  });

  it("logs a backup failure with the reason and does not install", async () => {
    ensureUpdateBackup.mockRejectedValue(new Error("disk full"));
    await act(async () => { await state.install(); });
    expect(logUpdateStep).toHaveBeenCalledWith("backupFailed", "0.2.7", "9.9.9", "disk full");
    expect(steps()).not.toContain("installing");
    expect(downloadAndInstall).not.toHaveBeenCalled();
  });

  it("logs a download/install failure with the reason", async () => {
    ensureUpdateBackup.mockResolvedValue(undefined);
    downloadAndInstall.mockRejectedValueOnce("signature mismatch");
    await act(async () => { await state.install(); });
    expect(logUpdateStep).toHaveBeenCalledWith("installFailed", "0.2.7", "9.9.9", "signature mismatch");
    expect(state.error).toBe("install");
  });

  it("a failing log does not stop the update", async () => {
    logUpdateStep.mockRejectedValue(new Error("log down"));
    calls.length = 0;
    ensureUpdateBackup.mockImplementation(async () => { calls.push("backup"); });
    await act(async () => { await state.install(); });
    expect(calls).toEqual(["backup", "install", "relaunch"]);
    expect(state.error).toBeNull();
  });

  it("a log that never answers does not hang the update for long", async () => {
    logUpdateStep.mockImplementation(() => new Promise<void>(() => {}));
    ensureUpdateBackup.mockResolvedValue(undefined);
    await act(async () => { await state.install(); });
    expect(downloadAndInstall).toHaveBeenCalledTimes(1);
  }, 10_000);

  it("a check that finds nothing logs nothing", async () => {
    checkUpdate.mockResolvedValue(null);
    logUpdateStep.mockClear();
    await act(async () => { await state.checkNow(); });
    expect(state.upToDate).toBe(true);
    expect(logUpdateStep).not.toHaveBeenCalled();
  });

  it("logs a check failure once, repeats are silent, and a change or a success starts over", async () => {
    logUpdateStep.mockClear();
    checkUpdate.mockRejectedValue("network down");
    await act(async () => { await state.checkNow(); });
    await act(async () => { await state.checkNow(); });
    expect(logUpdateStep.mock.calls.filter((c) => c[0] === "checkFailed")).toEqual([["checkFailed", "0.2.7", undefined, "network down"]]);
    checkUpdate.mockRejectedValue(new Error("timeout"));
    await act(async () => { await state.checkNow(); });
    expect(logUpdateStep.mock.calls.filter((c) => c[0] === "checkFailed")).toHaveLength(2);
    checkUpdate.mockResolvedValue(null);
    await act(async () => { await state.checkNow(); });
    checkUpdate.mockRejectedValue(new Error("timeout"));
    await act(async () => { await state.checkNow(); });
    expect(logUpdateStep.mock.calls.filter((c) => c[0] === "checkFailed")).toHaveLength(3);
  });
});
