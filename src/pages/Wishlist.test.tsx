import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, createElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { I18nProvider } from "../i18n";
import Wishlist from "./Wishlist";

const openUrl = vi.fn();
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: (u: string) => openUrl(u) }));

const price = (final: number) => ({ currency: "BRL", initial: final, final, discountPercent: 0 });
const item = (appid: number, name: string, final: number) => ({ appid, name, kind: "game", isFree: false, dlc: [], headerImage: null, price: price(final) });
const ITEMS = [item(1, "Alpha", 5000), item(2, "Beta", 3000), item(3, "Gamma", 2000)];
const BUNDLE = { bundleid: 77, name: "Duo Pack", wanted: [1, 2], topAppid: 1, separate: 8000, paid: 6000, saving: 2000, savingPct: 25, extra: 1, wholeOnly: true, currency: "BRL", discountPct: 25 };

let root: Root;
let host: HTMLElement;
let bundles: unknown[];

const flush = () => act(async () => { await new Promise((r) => setTimeout(r, 0)); });
const strip = () => host.querySelector<HTMLButtonElement>(".wb-strip");

beforeEach(async () => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  localStorage.clear();
  localStorage.setItem("dealscout_lang", "en");
  openUrl.mockClear();
  Element.prototype.scrollIntoView = vi.fn() as unknown as Element["scrollIntoView"];
  bundles = [BUNDLE];
  mockIPC((cmd) => {
    if (cmd === "last_wishlist" || cmd === "get_wishlist") return { items: ITEMS, entries: [], failed: 0, savedAt: 1_700_000_000 };
    if (cmd === "wishlist_bundles") return bundles;
    if (cmd === "get_muted" || cmd === "get_only_low") return [];
    return null;
  }, { shouldMockEvents: true });
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
  await act(async () => { root.render(createElement(I18nProvider, null, createElement(Wishlist, {}))); });
  await flush(); await flush();
});
afterEach(async () => {
  await act(async () => { root.unmount(); });
  host.remove();
  clearMocks();
});

describe("wishlist bundles strip", () => {
  it("is closed by default, says how many and how much, and opens with the details", async () => {
    expect(strip()?.textContent).toContain("1 bundle cheaper than buying separately");
    expect(strip()?.getAttribute("aria-expanded")).toBe("false");
    expect(host.querySelector("#wish-bundles-list")).toBeNull();
    await act(async () => { strip()!.click(); });
    const list = host.querySelector("#wish-bundles-list")!;
    expect(list.textContent).toContain("Duo Pack");
    expect(list.textContent).toContain("Alpha, Beta");
    expect(list.textContent).toContain("you save");
    expect(list.textContent).toContain("comes with 1 other item");
    expect(list.textContent).toContain("sold only as a whole");
    expect(list.textContent).toContain("Steam works out the exact price at checkout");
    await act(async () => { list.querySelector<HTMLButtonElement>("button.link")!.click(); });
    expect(openUrl).toHaveBeenCalledWith("https://store.steampowered.com/bundle/77/");
    // The open state is remembered.
    expect(JSON.parse(localStorage.getItem("dealscout_wishlist_bundles")!)).toEqual({ open: true });
  });

  it("is not drawn when no bundle saves", async () => {
    await act(async () => { root.unmount(); });
    bundles = [];
    root = createRoot(host);
    await act(async () => { root.render(createElement(I18nProvider, null, createElement(Wishlist, {}))); });
    await flush(); await flush();
    expect(strip()).toBeNull();
    expect(host.querySelector(".wb-badge")).toBeNull();
  });

  it("marks only the items of a bundle, and the badge opens the list on that bundle", async () => {
    const badges = [...host.querySelectorAll<HTMLButtonElement>(".wb-badge")];
    expect(badges).toHaveLength(2);
    expect(badges[0].textContent).toBe("in a bundle");
    expect(badges[0].title).toContain("Steam bundle");
    expect(host.textContent).toContain("Gamma");
    await act(async () => { badges[0].click(); });
    expect(strip()?.getAttribute("aria-expanded")).toBe("true");
    expect(document.activeElement?.id).toBe("wish-bundle-77");
  });

  it("is not touched by the search", async () => {
    const input = host.querySelector<HTMLInputElement>("input[type=search], .search-input")!;
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, "Gamma");
      input.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await flush();
    expect(strip()?.textContent).toContain("1 bundle cheaper than buying separately");
  });
});
