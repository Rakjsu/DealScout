import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, createElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { I18nProvider } from "../i18n";
import type { AppDetails } from "./api";
import type { CompareResult } from "./compare";
import { CompleteCostLine } from "./CompleteCostLine";

vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));

const item = (appid: number): AppDetails => ({
  appid, name: "Game " + appid, kind: "game", isFree: false, dlc: [], headerImage: null,
  price: { currency: "USD", initial: 1000, final: 500, discountPercent: 50 },
});
const list = (n: number) => Array.from({ length: n }, (_, i) => item(i + 1));

let root: Root;
let host: HTMLElement;

function render(items: AppDetails[], compared: boolean, sourceNote?: string) {
  return act(async () => {
    root.render(createElement(I18nProvider, null, createElement(CompleteCostLine<AppDetails>, { scope: "list", items, steamOnly: () => false, results: new Map(), compared, sourceNote })));
  });
}

beforeEach(() => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  mockIPC(async (cmd) => (cmd === "get_extra_cost" ? 0 : null));
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
});
afterEach(async () => {
  await act(async () => { root.unmount(); });
  host.remove();
  clearMocks();
});

describe("total of a list", () => {
  it("says it covers only the first 1,000 items, before and after comparing", async () => {
    await render(list(1200), false);
    expect(host.textContent).toContain("Total of the first 1,000 items");
    await render(list(1200), true);
    expect(host.textContent).toContain("Total of the first 1,000 items");
  });

  it("does not talk about a limit when the total covers everything", async () => {
    await render(list(3), false);
    expect(host.textContent).toContain("Total of the 3 items shown");
    expect(host.textContent).not.toContain("first");
    await render(list(3), true);
    expect(host.textContent).toContain("Total of the 3 items shown");
    expect(host.textContent).not.toContain("first");
  });
});

describe("credit of the data source", () => {
  it("goes inside the details after comparing, and no empty line is drawn without one", async () => {
    await render(list(3), true, "CREDIT-LINE");
    expect(host.querySelector(".cost-details")?.textContent).toContain("CREDIT-LINE");
    await render(list(3), true);
    expect(host.querySelector(".cost-details p:empty")).toBeNull();
  });
});

describe("items only cheaper where they do not activate on Steam (item 119)", () => {
  const epicOnly = (ids: number[]): Map<number, CompareResult> => new Map(ids.map((id) => [id, {
    items: { [id]: { gg: null, itad: { historyLow: null, deals: [{ shopId: 16, shop: "Epic Game Store", price: { amount: 100, currency: "USD" }, regular: { amount: 900, currency: "USD" }, cut: 0, voucher: null, storeLow: null, url: "", drm: ["Epic"] }] } } },
    hasGgdealsKey: false, hasItadKey: true, ggdealsError: null, itadError: null,
  }]));
  const draw = (n: number, scope: "list" | "dlc") => act(async () => {
    const items = list(n);
    root.render(createElement(I18nProvider, null, createElement(CompleteCostLine<AppDetails>, { scope, items, steamOnly: () => true, results: epicOnly(items.map((d) => d.appid)) })));
  });

  it("says it inside the details of a list, in singular and plural", async () => {
    await draw(1, "list");
    expect(host.querySelector(".cost-details")?.textContent).toContain("1 item is cheaper, among official stores, only in one that does not activate on Steam");
    await draw(2, "list");
    expect(host.querySelector(".cost-details")?.textContent).toContain("2 items are cheaper, among official stores, only in ones that do not activate on Steam");
    expect(host.textContent).not.toContain("No price outside Steam");
  });
  it("is a line of its own for a game", async () => {
    await draw(2, "dlc");
    expect([...host.querySelectorAll("p")].map((p) => p.textContent)).toContain("2 items are cheaper, among official stores, only in ones that do not activate on Steam, counted at the Steam price.");
  });
});
