import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { act, createElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { I18nProvider } from "../i18n";
import { BackupExtras } from "./BackupExtras";
import type { BackupStatus, RestoreItem } from "./api";

const NOW = Math.floor(Date.now() / 1000);
const status = (dir: string | null, failedAt: number | null = null): BackupStatus => ({
  lastBackup: NOW, count: 3, failed: false, notice: null,
  mirror: { dir, folder: "DealScout - TEST-PC", failedAt, lastOk: null },
});
const item = (id: string, o: Partial<RestoreItem> = {}): RestoreItem => ({ id, at: NOW - 3600, kind: "auto", origin: "here", pc: null, bytes: 2_000_000, state: "ok", ...o });

let root: Root;
let host: HTMLElement;
let calls: { cmd: string; args: unknown }[];
let outcome: string;
let statuses: BackupStatus[];

const flush = () => act(async () => { await new Promise((r) => setTimeout(r, 0)); });
const button = (label: RegExp) => [...host.querySelectorAll("button")].find((b) => label.test(b.textContent ?? ""));
const click = async (label: RegExp) => { await act(async () => { button(label)!.click(); }); await flush(); };

async function mount(s: BackupStatus) {
  statuses = [];
  await act(async () => {
    root.render(createElement(I18nProvider, null, createElement(BackupExtras, { backup: s, onStatus: (n: BackupStatus) => statuses.push(n) })));
  });
  await flush();
}

beforeEach(() => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  localStorage.clear();
  localStorage.setItem("dealscout_lang", "en");
  calls = [];
  outcome = "busy";
  mockIPC((cmd, args) => {
    calls.push({ cmd, args });
    if (cmd === "list_restore_points") {
      return { mirrorUnavailable: true, items: [
        item("r1-0", { at: NOW - 600, kind: "update" }),
        item("r1-1", { origin: "other", pc: "DealScout - OTHER-PC", kind: "manual" }),
        item("r1-2", { state: "damaged" }),
        item("r1-3", { state: "newer", origin: "mirror" }),
        item("r1-4", { at: NOW - 3 * 86_400 }),
      ] };
    }
    if (cmd === "restore_backup") return outcome;
    if (cmd === "choose_backup_mirror") return { result: "rejected", reason: "insideData", status: status(null) };
    if (cmd === "stop_backup_mirror") return status(null);
    return null;
  });
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
});
afterEach(async () => {
  await act(async () => { root.unmount(); });
  host.remove();
  clearMocks();
});

describe("second backup folder", () => {
  it("is off by default and says where each PC writes", async () => {
    await mount(status(null));
    expect(host.textContent).toContain("No second folder chosen.");
    expect(host.textContent).toContain("DealScout - TEST-PC");
    expect(button(/Choose folder/)).toBeTruthy();
    expect(button(/Stop copying/)).toBeUndefined();
  });

  it("shows the chosen folder, a failure with its time, and can stop", async () => {
    await mount(status("D:\\Sync", NOW - 60));
    expect(host.textContent).toContain("D:\\Sync");
    expect(host.querySelector("p.error")?.textContent).toContain("The last copy to the second folder failed");
    await click(/Stop copying/);
    expect(calls.some((c) => c.cmd === "stop_backup_mirror")).toBe(true);
    expect(statuses[statuses.length - 1]?.mirror.dir).toBeNull();
    expect(host.textContent).toContain("Nothing was deleted there");
  });

  it("explains why a folder was refused", async () => {
    await mount(status(null));
    await click(/Choose folder/);
    expect(host.querySelector("p.error")?.textContent).toContain("inside DealScout's data folder");
  });
});

describe("restore list", () => {
  it("lists newest first with where each one is, marks the unusable and disables them", async () => {
    await mount(status(null));
    await click(/Restore a backup/);
    const rows = [...host.querySelectorAll(".restore-list li")];
    expect(rows).toHaveLength(5);
    expect(rows[0].textContent).toContain("before an update");
    expect(rows[0].textContent).toContain("this PC");
    expect(rows[1].textContent).toContain("another PC: OTHER-PC");
    expect(rows[2].textContent).toContain("damaged");
    expect(rows[3].textContent).toContain("newer version");
    expect(rows[3].textContent).toContain("second folder");
    const disabled = rows.map((r) => r.querySelector("button")!.disabled);
    expect(disabled).toEqual([false, false, true, true, false]);
    expect(host.textContent).toContain("only the backups on this PC are listed");
    // Nothing that looks like a path or a file name is in the page.
    expect(host.textContent).not.toMatch(/dealscout-\d{8}/);
  });

  it("asks for confirmation, saying what is replaced, before anything happens", async () => {
    await mount(status(null));
    await click(/Restore a backup/);
    await act(async () => { host.querySelectorAll<HTMLButtonElement>(".restore-list li button")[0].click(); });
    const box = host.querySelector(".restore-confirm")!;
    for (const word of ["muted items", "alert history", "price history", "settings", "saved as a backup first", "restarts", "credential vault"]) expect(box.textContent).toContain(word);
    expect(box.textContent).not.toContain("more than a day old");
    expect(calls.some((c) => c.cmd === "restore_backup")).toBe(false);
    await click(/^Cancel$/);
    expect(host.querySelector(".restore-confirm")).toBeNull();
    // An old backup also says the first check will be quiet.
    await act(async () => { host.querySelectorAll<HTMLButtonElement>(".restore-list li button")[4].click(); });
    expect(host.querySelector(".restore-confirm")!.textContent).toContain("more than a day old");
  });

  it("names each restore button by its backup and moves the focus to the confirmation", async () => {
    await mount(status(null));
    await click(/Restore a backup/);
    const buttons = host.querySelectorAll<HTMLButtonElement>(".restore-list li button");
    expect(new Set([...buttons].map((b) => b.getAttribute("aria-label"))).size).toBe(buttons.length);
    expect(buttons[0].getAttribute("aria-label")).toMatch(/^Restore the .* backup from .*\(.*\)$/);
    await act(async () => { buttons[0].click(); });
    expect(document.activeElement?.id).toBe("restore-confirm-title");
    await click(/^Cancel$/);
    expect(document.activeElement).toBe(buttons[0]);
  });

  it("sends the id and shows a clear message when nothing changed", async () => {
    await mount(status(null));
    await click(/Restore a backup/);
    await act(async () => { host.querySelectorAll<HTMLButtonElement>(".restore-list li button")[1].click(); });
    await click(/Restore and restart/);
    expect(calls.find((c) => c.cmd === "restore_backup")?.args).toEqual({ id: "r1-1" });
    expect(host.querySelector("p.error")?.textContent).toContain("backup or a cache cleanup is running");
    expect(host.querySelector(".restore-confirm")).toBeNull();
  });

  it("tells the user the app is about to restart when the restore started", async () => {
    outcome = "started";
    await mount(status(null));
    await click(/Restore a backup/);
    await act(async () => { host.querySelectorAll<HTMLButtonElement>(".restore-list li button")[0].click(); });
    await click(/Restore and restart/);
    expect(host.textContent).toContain("DealScout will restart in a moment");
  });
});
