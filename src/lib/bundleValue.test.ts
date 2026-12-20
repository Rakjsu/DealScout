import { describe, it, expect } from "vitest";
import type { GameBundle, MissingDlc } from "./api";
import { bundleValue, gameBundleValues } from "./bundleValue";

const m = (game: number, appid: number, final: number | null, currency = "BRL"): MissingDlc => ({
  gameAppid: game, gameName: "G",
  dlc: { appid, name: "n" + appid, kind: "dlc", isFree: false, dlc: [], headerImage: null,
    price: final === null ? null : { currency, initial: final, final, discountPercent: 0 } },
});
const b = (o: Partial<GameBundle> = {}): GameBundle => ({
  gameAppid: 1, bundleid: 9, name: "B", missing: [11, 12], otherUnowned: 0, finalPrice: 9999,
  bundleDiscountPct: 20, mustPurchaseAsSet: false, ...o,
});

describe("bundleValue", () => {
  it("applies the bundle discount to the sum of what you lack", () => {
    const v = bundleValue(b(), [m(1, 11, 4000), m(1, 12, 6000), m(1, 13, 500)]);
    expect(v).toMatchObject({ count: 2, separate: 10000, estimate: 8000, saving: 2000, incomplete: false });
  });
  it("leaves unreleased DLCs out of the sum and the incomplete flag", () => {
    const soon = (appid: number, final: number | null) => {
      const x = m(1, appid, final);
      return { ...x, dlc: { ...x.dlc, comingSoon: true } };
    };
    const v = bundleValue(b({ missing: [11, 12, 13, 14] }), [m(1, 11, 4000), m(1, 12, 6000), soon(13, 4800), soon(14, null)]);
    expect(v).toMatchObject({ count: 2, separate: 10000, estimate: 8000, saving: 2000, unpriced: 0, incomplete: false });
  });
  it("uses the whole bundle price when it is sold only as a set", () => {
    const v = bundleValue(b({ mustPurchaseAsSet: true, finalPrice: 12000 }), [m(1, 11, 4000), m(1, 12, 6000)]);
    expect(v).toMatchObject({ estimate: 12000, saving: -2000 });
  });
  it("is incomplete with other unowned items or unpriced DLCs", () => {
    expect(bundleValue(b({ otherUnowned: 2 }), [m(1, 11, 4000), m(1, 12, 6000)])?.incomplete).toBe(true);
    const v = bundleValue(b(), [m(1, 11, 4000), m(1, 12, null)]);
    expect(v).toMatchObject({ unpriced: 1, incomplete: true, separate: 4000 });
  });
  it("ignores other games' items and returns null with nothing priced", () => {
    expect(bundleValue(b(), [m(2, 11, 4000), m(2, 12, 6000)])).toBeNull();
    expect(bundleValue(b(), [m(1, 11, null), m(1, 12, null)])).toBeNull();
  });
  it("ignores prices in another currency", () => {
    const v = bundleValue(b(), [m(1, 11, 4000), m(1, 12, 6000, "USD")]);
    expect(v).toMatchObject({ separate: 4000, unpriced: 1 });
  });
  it("keeps free DLCs out of the price but in the count, and dedupes ids", () => {
    const free = { ...m(1, 12, 0), dlc: { ...m(1, 12, 0).dlc, isFree: true } };
    const v = bundleValue(b({ missing: [11, 11, 12] }), [m(1, 11, 4000), free]);
    expect(v).toMatchObject({ count: 2, separate: 4000, unpriced: 0 });
  });
  it("reports no saving when the bundle costs more", () => {
    const v = bundleValue(b({ bundleDiscountPct: 0, mustPurchaseAsSet: true, finalPrice: 10000 }), [m(1, 11, 4000), m(1, 12, 5000)]);
    expect(v?.saving).toBeLessThanOrEqual(0);
  });
  it("sorts incomplete bundles after complete ones even with a larger nominal saving", () => {
    const items = [m(1, 11, 4000), m(1, 12, 6000)];
    const out = gameBundleValues(1, [b({ bundleid: 1, bundleDiscountPct: 90, otherUnowned: 3 }), b({ bundleid: 2, bundleDiscountPct: 10 })], items);
    expect(out.map((x) => x.bundle.bundleid)).toEqual([2, 1]);
  });
  it("sorts a game's bundles by saving, best first", () => {
    const items = [m(1, 11, 4000), m(1, 12, 6000)];
    const out = gameBundleValues(1, [b({ bundleid: 1, bundleDiscountPct: 10 }), b({ bundleid: 2, bundleDiscountPct: 50 }), b({ gameAppid: 2, bundleid: 3 })], items);
    expect(out.map((x) => x.bundle.bundleid)).toEqual([2, 1]);
  });
});
