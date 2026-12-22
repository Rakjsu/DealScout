import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, createElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { I18nProvider } from "../i18n";
import type { AppDetails } from "./api";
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
    root.render(createElement(I18nProvider, null, createElement(CompleteCostLine, { scope: "list", items, results: new Map(), compared, sourceNote })));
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
