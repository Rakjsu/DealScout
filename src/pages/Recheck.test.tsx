import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Fragment, act, createElement, type FunctionComponent } from "react";
import { createRoot, type Root } from "react-dom/client";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { I18nProvider } from "../i18n";
import type { MissingDlc, RecheckResult } from "../lib/api";
import MissingDlcs from "./MissingDlcs";
import Wishlist from "./Wishlist";

vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));

const price = { currency: "BRL", initial: 4000, final: 2000, discountPercent: 50 };
const app = (appid: number, name: string, kind = "dlc") => ({ appid, name, kind, isFree: false, dlc: [], headerImage: null, price });
const PACKS = [1, 2, 3, 4, 5, 6, 7, 8].map((n) => app(n, `Pack ${n}`));
const missing = (d: ReturnType<typeof app>): MissingDlc => ({ gameAppid: 100, gameName: "Game A", dlc: d });

let root: Root;
let host: HTMLElement;
let hasScan: boolean;
let ownedNow: number[];
let left: ReturnType<typeof app>[];
let asked: number;
let answer: () => Promise<RecheckResult>;

const flush = () => act(async () => { await new Promise((r) => setTimeout(r, 0)); });
const settle = async () => { for (let i = 0; i < 4; i++) await flush(); };
const button = (re: RegExp) => [...host.querySelectorAll("button")].find((b) => re.test(b.textContent ?? ""));
const check = () => button(/^(Conferir compras|Conferindo…)$/);
const click = async (el: HTMLElement | undefined) => { expect(el).toBeTruthy(); await act(async () => { el!.click(); }); await settle(); };
const names = () => [...host.querySelectorAll("tbody .item-name")].map((n) => n.firstChild?.textContent);
const said = () => [...host.querySelectorAll('[role="status"]')].map((n) => n.textContent).filter(Boolean);
const NONE = "A Steam confirmou: nenhuma DLC nova. Se você tem uma DLC que a Steam não registra, use “Já tenho” nela.";

/** Like the backend: the owned ones leave the saved lists, the event goes out, then the answer. */
async function backend(): Promise<RecheckResult> {
  const owned = left.filter((d) => ownedNow.includes(d.appid)).map((d) => ({ appid: d.appid, name: d.name, gameName: "Game A" }));
  const n = left.length;
  left = left.filter((d) => !ownedNow.includes(d.appid));
  if (owned.length) await emit("owned-changed");
  return { asked: n, owned };
}

async function mount(...pages: FunctionComponent<any>[]) {
  await act(async () => { root.render(createElement(I18nProvider, null, createElement(Fragment, null, ...pages.map((p, i) => createElement(p, { key: i }))))); });
  await settle();
}

beforeEach(() => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  localStorage.clear();
  localStorage.setItem("dealscout_lang", "pt-BR");
  localStorage.setItem("dealscout_dlc_sort", JSON.stringify({ sort: "name" }));
  localStorage.setItem("dealscout_dlc_expand_all", JSON.stringify({ all: true }));
  hasScan = true; ownedNow = []; left = PACKS; asked = 0; answer = backend;
  mockIPC(async (cmd) => {
    if (cmd === "recheck_owned") { asked++; return answer(); }
    if (cmd === "last_scan") return hasScan ? { items: left.map(missing), failedGames: 0, failedItems: 0, scannedAt: 1_700_000_000, bundles: [] } : null;
    if (cmd === "last_wishlist" || cmd === "get_wishlist") return { items: left, entries: [], failed: 0, savedAt: 1_700_000_000 };
    if (cmd === "is_scanning") return false;
    if (cmd === "scan_missing_dlcs") return new Promise(() => {}); // a scan that is still running
    if (cmd === "get_owned_marks" || cmd === "get_muted" || cmd === "get_only_low" || cmd === "wishlist_bundles") return [];
    if (cmd === "history_lows") return {};
    if (cmd === "get_extra_cost") return 0;
    if (cmd === "get_watch") return { intervalHours: 6, running: false, last: null };
    return null;
  }, { shouldMockEvents: true });
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
});
afterEach(async () => {
  await act(async () => { root.unmount(); });
  host.remove();
  clearMocks();
});

describe("check purchases", () => {
  it("is there only with a loaded scan", async () => {
    hasScan = false;
    await mount(MissingDlcs);
    expect(check()).toBeUndefined();
    hasScan = true;
    await act(async () => { await emit("scan-done", {}); });
    await settle();
    expect(check()!.title).toContain("sem refazer o scan");
  });

  it("takes the bought DLCs out of the list and names them", async () => {
    await mount(MissingDlcs);
    ownedNow = [2];
    await click(check());
    expect(names()).toEqual([1, 3, 4, 5, 6, 7, 8].map((n) => `Pack ${n}`));
    expect(said()).toContain("1 DLC já é sua e saiu das listas: Pack 2.");
    ownedNow = [1, 3];
    await click(check());
    expect(said()).toContain("2 DLCs já são suas e saíram das listas: Pack 1, Pack 3.");
    expect(host.querySelector('[role="alert"]')).toBeNull();
  });

  it("names five and counts the rest", async () => {
    await mount(MissingDlcs);
    ownedNow = [1, 2, 3, 4, 5, 6, 7];
    await click(check());
    expect(said()).toContain("7 DLCs já são suas e saíram das listas: Pack 1, Pack 2, Pack 3, Pack 4, Pack 5 e mais 2.");
  });

  it("says when there is nothing new, and when there was nothing to ask", async () => {
    await mount(MissingDlcs);
    await click(check());
    expect(said()).toContain(NONE);
    expect(names().length).toBe(8);
    answer = async () => ({ asked: 0, owned: [] });
    await click(check());
    expect(said()).toContain("Não há DLCs para conferir. Verifique seus jogos primeiro.");
    expect(said()).not.toContain(NONE);
  });

  it("an error is explained and keeps the list; the next check clears it", async () => {
    await mount(MissingDlcs);
    answer = async () => { throw { kind: "steamNotRunning", code: "steamNotRunning" }; };
    await click(check());
    expect(host.querySelector('[role="alert"]')!.textContent).toBe("Abra o cliente Steam para conferir quais DLCs você tem.");
    expect(names().length).toBe(8);
    expect(check()!.disabled).toBe(false);
    answer = backend;
    await click(check());
    expect(host.querySelector('[role="alert"]')).toBeNull();
    expect(said()).toContain(NONE);
  });

  it("asks once for a double click and is disabled while it runs", async () => {
    await mount(MissingDlcs);
    let done = (_: RecheckResult) => {};
    answer = () => new Promise((r) => { done = r; });
    // Both clicks land before React draws the disabled button.
    await act(async () => { const b = check()!; b.click(); b.click(); });
    await settle();
    expect(asked).toBe(1);
    expect(check()!.textContent).toBe("Conferindo…");
    expect(check()!.disabled).toBe(true);
    await act(async () => { done({ asked: 8, owned: [] }); });
    await settle();
    expect(check()!.textContent).toBe("Conferir compras");
    // The second click of a double click, when the answer was faster than it; a held Enter.
    await act(async () => { check()!.dispatchEvent(new MouseEvent("click", { bubbles: true, detail: 2 })); });
    const held = new KeyboardEvent("keydown", { key: "Enter", repeat: true, bubbles: true, cancelable: true });
    await act(async () => { check()!.dispatchEvent(held); });
    expect(held.defaultPrevented).toBe(true);
    expect(asked).toBe(1);
  });

  it("a scan disables it and clears its message, also one that answers later", async () => {
    await mount(MissingDlcs);
    await click(check());
    expect(said()).toContain(NONE);
    let done = (_: RecheckResult) => {};
    answer = () => new Promise((r) => { done = r; });
    await click(check());
    expect(said()).not.toContain(NONE);
    await click(button(/^Verificar meus jogos$/));
    await act(async () => { done({ asked: 8, owned: [] }); });
    await settle();
    expect(said()).not.toContain(NONE);
    expect(check()!.disabled).toBe(true);
  });

  it("the wishlist page loses them too, though its list is not newer", async () => {
    await mount(Wishlist);
    expect(names()).toContain("Pack 2");
    ownedNow = [2];
    await act(async () => { await backend(); });
    await settle();
    expect(names()).not.toContain("Pack 2");
    expect(names()).toContain("Pack 3");
  });
});
