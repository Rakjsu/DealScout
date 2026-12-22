import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, createElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import { I18nProvider } from "../i18n";
import { NAMES_SHOWN, WishBundles } from "./WishBundles";
import type { WishBundle } from "./api";

const bundle = (id: number): WishBundle => ({
  bundleid: id, name: `Bundle ${id}`, wanted: [1, 2], topAppid: 1, separate: 8000, paid: 6000, saving: 2000,
  savingPct: 25, extra: 0, wholeOnly: false, currency: "BRL", discountPct: 25,
});

let root: Root;
let host: HTMLElement;

beforeEach(() => {
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
  Element.prototype.scrollIntoView = vi.fn();
});
afterEach(() => { act(() => root.unmount()); host.remove(); });

const render = (focus: { id: number; n: number } | null) =>
  act(async () => {
    root.render(createElement(I18nProvider, null, createElement(WishBundles, {
      bundles: [bundle(5)], open: true, onToggle: () => {}, nameOf: (id: number) => `Item ${id}`, focus,
    })));
  });

describe("WishBundles", () => {
  it("scrolls to the bundle again when a second badge of the same bundle is clicked", async () => {
    await render({ id: 5, n: 1 });
    const scroll = Element.prototype.scrollIntoView as ReturnType<typeof vi.fn>;
    expect(scroll).toHaveBeenCalledTimes(1);
    await render({ id: 5, n: 2 });
    expect(scroll).toHaveBeenCalledTimes(2);
  });

  it("shows a few item names and the rest on request", async () => {
    const big = { ...bundle(7), wanted: Array.from({ length: NAMES_SHOWN + 3 }, (_, i) => i + 1) };
    await act(async () => {
      root.render(createElement(I18nProvider, null, createElement(WishBundles, {
        bundles: [big], open: true, onToggle: () => {}, nameOf: (id: number) => `Item ${id}`, focus: null,
      })));
    });
    const names = () => host.querySelector(".wb-items")!.textContent!.split(", ").length;
    expect(names()).toBe(NAMES_SHOWN);
    const more = [...host.querySelectorAll("button")].find((b) => b.getAttribute("aria-label")?.endsWith(": Bundle 7") && /3/.test(b.textContent ?? ""))!;
    await act(async () => { more.click(); });
    expect(names()).toBe(NAMES_SHOWN + 3);
  });

  it("draws nothing without bundles", async () => {
    await act(async () => {
      root.render(createElement(I18nProvider, null, createElement(WishBundles, {
        bundles: [], open: false, onToggle: () => {}, nameOf: () => "", focus: null,
      })));
    });
    expect(host.querySelector(".wish-bundles")).toBeNull();
  });
});
