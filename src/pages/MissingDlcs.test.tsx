import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, createElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { I18nProvider } from "../i18n";
import type { MissingDlc } from "../lib/api";
import MissingDlcs from "./MissingDlcs";

vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));

const GAMES = 30;
/** Game n (1-based) owns one missing DLC; names sort in the same order as n. */
const gameId = (n: number) => n * 1000;
const dlcId = (n: number) => n * 1000 + 1;
const pad = (n: number) => String(n).padStart(2, "0");
const items: MissingDlc[] = Array.from({ length: GAMES }, (_, i) => ({
  gameAppid: gameId(i + 1), gameName: `Game ${pad(i + 1)}`,
  dlc: { appid: dlcId(i + 1), name: `Pack ${pad(i + 1)}`, kind: "dlc", isFree: false, dlc: [], headerImage: null, price: { currency: "USD", initial: 1000, final: 500, discountPercent: 50 } },
}));

let root: Root;
let host: HTMLElement;
let muted: { appid: number; name: string }[];

const flush = () => act(async () => { await new Promise((r) => setTimeout(r, 0)); });
const groups = () => host.querySelectorAll(".group").length;
const head = (n: number) => host.querySelector<HTMLElement>(`[data-group-head="${gameId(n)}"]`);
const clickText = async (re: RegExp, scope: ParentNode = host) => {
  const b = [...scope.querySelectorAll("button")].find((x) => re.test(x.textContent ?? "") || re.test(x.getAttribute("aria-label") ?? ""));
  expect(b, String(re)).toBeTruthy();
  await act(async () => { b!.click(); });
  await flush();
};
async function silence(n: number) {
  const sel = host.querySelector<HTMLSelectElement>(`[data-dlc-mode="${dlcId(n)}"] select`)!;
  await act(async () => { sel.value = "muted"; sel.dispatchEvent(new Event("change", { bubbles: true })); });
  await flush(); await flush();
}

beforeEach(async () => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  localStorage.clear();
  localStorage.setItem("dealscout_dlc_sort", JSON.stringify({ sort: "name" }));
  muted = [];
  mockIPC(async (cmd, args) => {
    if (cmd === "is_scanning") return false;
    if (cmd === "last_scan") return { items, failedGames: 0, failedItems: 0, scannedAt: 1_700_000_000, bundles: [] };
    if (cmd === "get_muted") return muted;
    if (cmd === "get_only_low") return [];
    if (cmd === "set_alert_mode") {
      const a = args as { appid: number; name: string; mode: string };
      if (a.mode === "muted") muted = [...muted, { appid: a.appid, name: a.name }];
      return null;
    }
    return null;
  }, { shouldMockEvents: true });
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
  await act(async () => { root.render(createElement(I18nProvider, null, createElement(MissingDlcs))); });
  await flush(); await flush();
});
afterEach(async () => {
  await act(async () => { root.unmount(); });
  host.remove();
  clearMocks();
});

describe("DLCs: the games drawn", () => {
  it("draws the games in parts and 'show more' draws the next ones", async () => {
    expect(groups()).toBe(25);
    await clickText(/Show 5 more games/);
    expect(groups()).toBe(30);
  });

  it("'show more' hands the focus to the first new game and announces how many came in", async () => {
    await clickText(/Show 5 more games/);
    expect(host.textContent).not.toMatch(/Show .* more games/);
    expect(document.activeElement).toBe(head(26));
    await act(async () => { await new Promise((r) => setTimeout(r, 150)); });
    expect(host.textContent).toMatch(/5 games added/);
  });

  it("hiding a game does not shrink the list back to the first part", async () => {
    await clickText(/Show 5 more games/);
    await clickText(/Hide game: Game 02/);
    expect(groups()).toBe(29);
    expect(head(2)).toBeNull();
  });

  it("a new search starts again from the first games", async () => {
    await clickText(/Show 5 more games/);
    const search = host.querySelector<HTMLInputElement>(".search-input")!;
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(search, "Pack");
      search.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await flush(); await flush();
    expect(groups()).toBe(25);
  });

  it("silencing a DLC keeps the list long and moves focus to the next game when its game leaves", async () => {
    await clickText(/Show 5 more games/);
    await silence(2);
    // The game had only that DLC: it is gone, nothing else shrank, and focus went to the next header.
    expect(groups()).toBe(29);
    expect(head(2)).toBeNull();
    expect(document.activeElement).toBe(head(3));
  });
});
