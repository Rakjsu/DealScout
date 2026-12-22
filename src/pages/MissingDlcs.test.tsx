import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, createElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { I18nProvider } from "../i18n";
import type { MissingDlc } from "../lib/api";
import MissingDlcs from "./MissingDlcs";

vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));

const GAMES = 60;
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
const search = async (q: string) => {
  const el = host.querySelector<HTMLInputElement>(".search-input")!;
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(el, q);
    el.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await flush(); await flush();
};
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

describe("DLCs: closed rows and the games drawn", () => {
  it("starts with every game as one closed row, 50 at a time", async () => {
    expect(groups()).toBe(50);
    expect(host.querySelectorAll(".group.closed").length).toBe(50);
    expect(head(1)!.getAttribute("aria-expanded")).toBe("false");
    expect(host.querySelector("table")).toBeNull();
    await clickText(/Show 10 more games/);
    expect(groups()).toBe(60);
  });

  it("'show more' hands the focus to the first new game and announces how many came in", async () => {
    await clickText(/Show 10 more games/);
    expect(host.textContent).not.toMatch(/Show .* more games/);
    expect(document.activeElement).toBe(head(51));
    await act(async () => { await new Promise((r) => setTimeout(r, 150)); });
    expect(host.textContent).toMatch(/10 games added/);
  });

  it("a saved 'expand all' opens everything; an invalid value stays collapsed", async () => {
    await clickText(/^Expand all$/);
    expect(host.querySelectorAll(".group.closed").length).toBe(0);
    expect(JSON.parse(localStorage.getItem("dealscout_dlc_expand_all")!)).toEqual({ all: true });
    await clickText(/^Collapse all$/);
    expect(host.querySelectorAll(".group.closed").length).toBe(50);
    expect(JSON.parse(localStorage.getItem("dealscout_dlc_expand_all")!)).toEqual({ all: false });
  });

  it("opening, closing and expanding all never shrink the list", async () => {
    await clickText(/Show 10 more games/);
    await clickText(/^Expand all$/);
    expect(groups()).toBe(60);
    await clickText(/^Collapse all$/);
    expect(groups()).toBe(60);
    await act(async () => { head(3)!.click(); });
    expect(head(3)!.getAttribute("aria-expanded")).toBe("true");
    expect(groups()).toBe(60);
  });

  it("a click on free space of the row toggles it, a click on a control inside does not", async () => {
    const row = head(1)!.closest(".group")!;
    const bar = row.querySelector<HTMLElement>(".group-head")!;
    await act(async () => { bar.click(); });
    expect(head(1)!.getAttribute("aria-expanded")).toBe("true");
    await act(async () => { bar.click(); });
    expect(head(1)!.getAttribute("aria-expanded")).toBe("false");
    // The "..." button shows the actions strip and leaves the game closed.
    await clickText(/Actions: Game 01/);
    expect(head(1)!.getAttribute("aria-expanded")).toBe("false");
    expect(row.querySelector("table")).toBeNull();
    expect(row.querySelector(".group-actions")).toBeTruthy();
    expect(row.textContent).toMatch(/Hide game/);
    // A select in the strip does not toggle the row either.
    await act(async () => { row.querySelector<HTMLElement>(".group-actions select")!.click(); });
    expect(head(1)!.getAttribute("aria-expanded")).toBe("false");
  });

  it("'Collapse all' during a search closes the matches; 'Expand all' reopens them", async () => {
    await search("Pack 07");
    expect(head(7)!.getAttribute("aria-expanded")).toBe("true");
    await clickText(/^Collapse all$/);
    expect(head(7)!.getAttribute("aria-expanded")).toBe("false");
    await clickText(/^Expand all$/);
    expect(head(7)!.getAttribute("aria-expanded")).toBe("true");
  });

  it("the actions strip opened with the dots does not come back when the game is closed again", async () => {
    const row = head(1)!.closest(".group")!;
    await clickText(/Actions: Game 01/);
    expect(row.querySelector(".group-actions")).toBeTruthy();
    await act(async () => { head(1)!.click(); });
    await act(async () => { head(1)!.click(); });
    expect(head(1)!.getAttribute("aria-expanded")).toBe("false");
    expect(row.querySelector(".group-actions")).toBeNull();
  });

  it("the title button carries the full name for rows that cut it", () => {
    expect(head(1)!.getAttribute("title")).toBe("Game 01");
  });

  it("games found by a search are open; clearing the search goes back", async () => {
    await search("Pack 07");
    expect(groups()).toBe(1);
    expect(head(7)!.getAttribute("aria-expanded")).toBe("true");
    // The user can still close one while searching.
    await act(async () => { head(7)!.click(); });
    expect(head(7)!.getAttribute("aria-expanded")).toBe("false");
    await search("");
    expect(head(7)!.getAttribute("aria-expanded")).toBe("false");
    expect(groups()).toBe(50);
  });

  it("hiding a game does not shrink the list back to the first part and focus moves on", async () => {
    await clickText(/Show 10 more games/);
    await clickText(/Actions: Game 02/);
    await clickText(/Hide game: Game 02/);
    expect(groups()).toBe(59);
    expect(head(2)).toBeNull();
    expect(document.activeElement).toBe(head(3));
  });

  it("a new search starts again from the first games", async () => {
    await clickText(/Show 10 more games/);
    await search("Pack");
    expect(groups()).toBe(25);
  });

  it("silencing a DLC keeps the list long and moves focus to the next game when its game leaves", async () => {
    await clickText(/Show 10 more games/);
    await act(async () => { head(2)!.click(); });
    await silence(2);
    expect(groups()).toBe(59);
    expect(head(2)).toBeNull();
    expect(document.activeElement).toBe(head(3));
  });

  it("reads the saved choice on the next visit; a value that is not true means collapsed", async () => {
    const remount = async (raw: string) => {
      await act(async () => { root.unmount(); });
      localStorage.setItem("dealscout_dlc_expand_all", raw);
      host.innerHTML = "";
      root = createRoot(host);
      await act(async () => { root.render(createElement(I18nProvider, null, createElement(MissingDlcs))); });
      await flush(); await flush();
    };
    await remount(JSON.stringify({ all: true }));
    expect(host.querySelectorAll(".group.closed").length).toBe(0);
    await remount(JSON.stringify({ all: "yes" }));
    expect(host.querySelectorAll(".group.closed").length).toBe(50);
    await remount("not json");
    expect(host.querySelectorAll(".group.closed").length).toBe(50);
  });
});
