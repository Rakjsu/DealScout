import { describe, expect, it } from "vitest";
import type { WishBundle } from "./api";
import { bundleByItem, bundleUrl, maxSaving } from "./wishBundleList";

const b = (bundleid: number, wanted: number[], saving: number): WishBundle => ({
  bundleid, name: "Pack " + bundleid, wanted, topAppid: wanted[0], separate: saving + 1000, paid: 1000, saving, savingPct: 20,
  extra: 0, wholeOnly: false, currency: "BRL", discountPct: 0,
});

describe("wishlist bundle helpers", () => {
  it("takes the biggest saving, 0 without bundles", () => {
    expect(maxSaving([])).toBe(0);
    expect(maxSaving([b(1, [1], 500), b(2, [2], 2000), b(3, [3], 900)])).toBe(2000);
  });
  it("points each item to the bundle that saves the most", () => {
    const m = bundleByItem([b(2, [1, 2], 2000), b(1, [2, 3], 500)]);
    expect(m.get(1)).toBe(2);
    expect(m.get(2)).toBe(2);
    expect(m.get(3)).toBe(1);
    expect(m.get(9)).toBeUndefined();
  });
  it("builds the store address", () => {
    expect(bundleUrl(7)).toBe("https://store.steampowered.com/bundle/7/");
  });
});
