import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, createElement, type ReactElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { I18nProvider } from "../i18n";
import Deals from "./Deals";
import MissingDlcs from "./MissingDlcs";

vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));

const DAY = 86_400;
const T0 = 1_800_000_000; // "now" of the tests, Unix seconds
const price = { currency: "BRL", initial: 5000, final: 2500, discountPercent: 50 };
const app = (appid: number, name: string, kind: string) => ({ appid, name, kind, isFree: false, dlc: [], headerImage: null, price });

let root: Root;
let host: HTMLElement;
let now: number;
let scannedAt: number;
let cheaperPct: number;
let watchGate: Promise<void> | null;
let compared: number[][];
let dealsCalls: number;

const flush = async () => { for (let i = 0; i < 3; i++) await act(async () => { await new Promise((r) => setTimeout(r, 0)); }); };
const text = () => (host.textContent ?? "").replace(/\s+/g, " ");
const strip = () => host.querySelector(".scan-age");
const click = async (re: RegExp) => {
  const b = [...host.querySelectorAll("button")].find((x) => re.test(x.textContent ?? ""));
  expect(b, String(re)).toBeTruthy();
  await act(async () => { b!.click(); });
  await flush();
};
/** Days or hours go by with the app open; the window then gets the focus. */
const later = async (secs: number) => {
  now += secs;
  await act(async () => { window.dispatchEvent(new Event("focus")); });
  await flush();
};
async function mount(el: ReactElement) {
  await act(async () => { root.render(createElement(I18nProvider, null, el)); });
  await flush();
}

beforeEach(() => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  localStorage.clear();
  localStorage.setItem("dealscout_lang", "pt-BR");
  now = T0; scannedAt = T0 - 20 * DAY; cheaperPct = 10; watchGate = null; compared = []; dealsCalls = 0;
  vi.spyOn(Date, "now").mockImplementation(() => now * 1000);
  mockIPC(async (cmd, args) => {
    if (cmd === "get_watch") {
      const w = { intervalHours: 6, notify: true, keepInTray: true, notifySales: true, cheaperPct, minAlertDiscount: 0, minDlcAlertDiscount: null, topPriorityAlways: 0, running: false, last: null, nextDue: 0, scannedAt, scanMaxAge: 14 * DAY };
      if (watchGate) await watchGate;
      return w;
    }
    if (cmd === "is_scanning") return false;
    if (cmd === "last_scan") return { items: [{ gameAppid: 10, gameName: "Some Game", dlc: app(11, "Pack A", "dlc") }], failedGames: 0, failedItems: 0, scannedAt, bundles: [] };
    if (cmd === "best_deals") { dealsCalls++; return { deals: [{ ...app(1, "Alpha", "game"), gameName: null, gameAppid: null }], hasLists: true, buying: [] }; }
    if (cmd === "compare_prices") {
      const ids = (args as { ids: number[] }).ids;
      compared.push(ids);
      const items = Object.fromEntries(ids.map((id) => [id, { gg: { title: "", url: "", currency: "BRL", currentRetail: 2000, currentKeyshops: 1500, historicalRetail: null, historicalKeyshops: null }, itad: null, ggFetchedAt: now, itadFetchedAt: null }]));
      return { items, hasGgdealsKey: true, hasItadKey: false, ggdealsError: null, itadError: null, viaAugmented: false, freshSecs: 6 * 3600 };
    }
    if (cmd === "get_muted" || cmd === "get_only_low") return [];
    if (cmd === "history_lows") return {};
    if (cmd === "get_extra_cost") return 0;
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
  vi.restoreAllMocks();
});

describe("old DLC scan (item 110)", () => {
  it("Best deals says it, offers the way there and hides for 7 days only", async () => {
    const go = vi.fn();
    await mount(createElement(Deals, { onGoTo: go }));
    expect(strip()?.textContent).toContain("A última verificação dos seus jogos foi há 20 dias.");
    expect(strip()?.textContent).toContain("avisos de pacotes de DLC estão parados");
    await click(/^Ir para DLCs que faltam$/);
    expect(go).toHaveBeenCalledWith("missingDlcs");
    await click(/^Lembrar em 7 dias$/);
    expect(strip()).toBeNull();
    await later(6 * DAY);
    expect(strip()).toBeNull();
    await later(DAY + 60);
    expect(strip()?.textContent).toContain("há 27 dias");
  });

  it("shows up by itself when the 14 days pass with the app open, and never mentions bundles with that alert off", async () => {
    scannedAt = T0 - 13 * DAY; cheaperPct = 0;
    await mount(createElement(Deals, { onGoTo: () => {} }));
    expect(strip()).toBeNull();
    await later(DAY); // exactly 14 days: not old yet
    expect(strip()).toBeNull();
    await later(61);
    expect(strip()?.textContent).toContain("há 14 dias");
    expect(strip()?.textContent).not.toContain("pacotes");
  });

  it("a finished scan reloads the deals and takes the notice away", async () => {
    await mount(createElement(Deals, { onGoTo: () => {} }));
    const before = dealsCalls;
    scannedAt = now;
    await act(async () => { await emit("scan-done", {}); });
    await flush();
    expect(dealsCalls).toBe(before + 1);
    expect(strip()).toBeNull();
  });

  it("on the DLC tab it points at the button, ignores the snooze and does not flash back when the scan ends", async () => {
    localStorage.setItem("dealscout_scan_snooze", String((now + DAY) * 1000));
    await mount(createElement(MissingDlcs));
    expect(strip()?.textContent).toContain("clique em “Verificar meus jogos”");
    expect(strip()?.querySelector("button")).toBeNull();
    await click(/^Verificar meus jogos$/);
    expect(strip()).toBeNull(); // scanning
    let open = () => {};
    watchGate = new Promise((r) => { open = r; });
    scannedAt = now;
    await act(async () => { await emit("scan-done", {}); });
    await flush();
    expect(strip()).toBeNull(); // the new time has not arrived: the old age must not show
    await act(async () => { open(); });
    await flush();
    expect(strip()).toBeNull();
  });
});

describe("age of other stores' prices (item 111)", () => {
  it("on the DLC tab: fresh says nothing, old says how old, and 'Compare all' renews only then", async () => {
    localStorage.setItem("dealscout_dlc_expand_all", JSON.stringify({ all: true }));
    await mount(createElement(MissingDlcs));
    await click(/^Comparar todos$/);
    expect(compared).toEqual([[11]]);
    expect(host.querySelector("td.out-w .price-age")).toBeNull();
    await click(/^Comparar todos$/);
    expect(compared.length).toBe(1);
    expect(text()).toContain("Tudo o que está na lista já foi comparado.");
    await later(2 * DAY);
    expect(host.querySelectorAll("td.out-w .price-age").length).toBe(1);
    expect(host.querySelector("td.out-w .price-age")?.textContent).toBe("há 2 d");
    expect(text()).toContain("1 preço de outras lojas tem mais de 6 h.");
    expect(text()).not.toContain("já foi comparado");
    await click(/^Comparar todos$/);
    expect(compared).toEqual([[11], [11]]);
    expect(host.querySelector("td.out-w .price-age")).toBeNull();
    expect(text()).not.toContain("tem mais de 6 h");
  });
});
