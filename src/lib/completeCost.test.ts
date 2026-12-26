import { describe, expect, it } from "vitest";
import { comparedItems, completeCost, MAX_COMPARE_IDS } from "./completeCost";
import type { AppDetails } from "./api";
import type { CompareResult, Comparison } from "./compare";

const dlc = (appid: number, final: number | null, currency = "BRL", isFree = false): AppDetails => ({
  appid, name: "d" + appid, kind: "dlc", isFree, dlc: [],
  price: final == null ? null : { currency, initial: final, final, discountPercent: 0 }, headerImage: null,
});
const gg = (retail: number | null, keys: number | null, currency = "BRL") => ({
  title: "", url: "", currency, currentRetail: retail, currentKeyshops: keys, historicalRetail: null, historicalKeyshops: null,
});
const res = (entries: Record<number, Comparison>): Map<number, CompareResult> => {
  const r: CompareResult = { items: Object.fromEntries(Object.entries(entries).map(([k, v]) => [k, v])), hasGgdealsKey: true, hasItadKey: false, ggdealsError: null, itadError: null };
  return new Map(Object.keys(entries).map((k) => [Number(k), r]));
};

// Everything listed here is a DLC unless a test says otherwise.
const dlcs = () => true;

describe("completeCost", () => {
  it("skips items in another currency", () => {
    const r = completeCost([dlc(1, 1000), dlc(2, 500, "USD")], new Map(), dlcs);
    expect(r).toMatchObject({ currency: "BRL", counted: 1, steamTotal: 1000, skipped: 1 });
  });
  it("has no saving when Steam is cheapest everywhere", () => {
    const r = completeCost([dlc(1, 1000), dlc(2, 500)], res({ 1: { gg: gg(1200, null), itad: null }, 2: { gg: gg(500, null), itad: null } }), dlcs);
    expect(r).toMatchObject({ steamTotal: 1500, bestTotal: 1500, saving: 0, cheaperElsewhere: 0, noData: 0, keyshopTotal: null });
  });
  it("counts items cheaper elsewhere", () => {
    const r = completeCost([dlc(1, 1000), dlc(2, 500)], res({ 1: { gg: gg(700, null), itad: null }, 2: { gg: gg(600, null), itad: null } }), dlcs);
    expect(r).toMatchObject({ steamTotal: 1500, bestTotal: 1200, saving: 300, cheaperElsewhere: 1 });
  });
  it("counts items without comparison data at the Steam price", () => {
    const r = completeCost([dlc(1, 1000), dlc(2, 500)], res({ 1: { gg: gg(700, null), itad: null } }), dlcs);
    expect(r).toMatchObject({ steamTotal: 1500, bestTotal: 1200, noData: 0, notCompared: 1 });
  });
  it("excludes free and unpriced items", () => {
    const r = completeCost([dlc(1, 1000), dlc(2, 0, "BRL", true), dlc(3, null)], new Map(), dlcs);
    expect(r).toMatchObject({ counted: 1, steamTotal: 1000, noPrice: 2 });
  });
  it("ignores a comparison price in another currency", () => {
    const r = completeCost([dlc(1, 1000)], res({ 1: { gg: gg(100, 50, "USD"), itad: null } }), dlcs);
    expect(r).toMatchObject({ bestTotal: 1000, saving: 0, noData: 1, keyshopTotal: null });
  });
  it("uses ITAD deals", () => {
    const itad = { deals: [{ shop: "X", url: "", price: { amount: 800, currency: "BRL" }, regular: null, cut: 0 }], historyLow: null } as unknown as Comparison["itad"];
    const r = completeCost([dlc(1, 1000)], res({ 1: { gg: null, itad } }), dlcs);
    expect(r).toMatchObject({ bestTotal: 800, saving: 200, cheaperElsewhere: 1 });
  });
  it("leaves keyshopTotal null when the key price is above the official one", () => {
    const r = completeCost([dlc(1, 1000)], res({ 1: { gg: gg(700, 900), itad: null } }), dlcs);
    expect(r).toMatchObject({ bestTotal: 700, keyshopTotal: null });
  });
  it("handles empty and all-skipped input", () => {
    expect(completeCost([], new Map(), dlcs)).toMatchObject({ counted: 0, steamTotal: 0, currency: null });
    expect(completeCost([dlc(1, null), dlc(2, 0, "BRL", true)], new Map(), dlcs)).toMatchObject({ counted: 0, noPrice: 2 });
  });
  it("tells never-compared items apart from compared ones without data", () => {
    const r = completeCost([dlc(1, 1000), dlc(2, 500)], res({ 1: { gg: gg(null, null), itad: null } }), dlcs);
    expect(r).toMatchObject({ noData: 1, notCompared: 1, steamTotal: 1500, bestTotal: 1500 });
  });
  it("compares only the first MAX_COMPARE_IDS items", () => {
    const many = Array.from({ length: MAX_COMPARE_IDS + 5 }, (_, i) => i);
    const out = comparedItems(many);
    expect(out).toHaveLength(MAX_COMPARE_IDS);
    expect(out[0]).toBe(0);
  });
  it("totals key resellers separately", () => {
    const r = completeCost([dlc(1, 1000), dlc(2, 500)], res({ 1: { gg: gg(800, 300), itad: null }, 2: { gg: gg(null, 450), itad: null } }), dlcs);
    expect(r).toMatchObject({ bestTotal: 1300, keyshopTotal: 750 });
  });
});

describe("completeCost and unreleased items", () => {
  it("leaves unreleased items (even pre-orders) out of the totals", () => {
    const soon = { ...dlc(2, 4800), comingSoon: true };
    const r = completeCost([dlc(1, 1000), soon, { ...dlc(3, null), comingSoon: true }], new Map(), dlcs);
    expect([r.counted, r.steamTotal, r.noPrice]).toEqual([1, 1000, 2]);
  });
});

describe("completeCost with an extra cost outside Steam", () => {
  const app = (appid: number, final: number): AppDetails => ({
    appid, name: "x", kind: "dlc", isFree: false, dlc: [], headerImage: null,
    price: { currency: "BRL", initial: final, final, discountPercent: 0 },
  });
  const cmp = (appid: number, retail: number, keys: number | null = null): Map<number, CompareResult> => new Map([[appid, {
    items: { [appid]: { gg: { title: "", url: "", currency: "BRL", currentRetail: retail, currentKeyshops: keys, historicalRetail: null, historicalKeyshops: null }, itad: null } },
    hasGgdealsKey: true, hasItadKey: false, ggdealsError: null, itadError: null,
  }]]);
  it("counts the store at its effective price", () => {
    const r0 = completeCost([app(1, 10000)], cmp(1, 9700), dlcs);
    expect(r0.bestTotal).toBe(9700);
    const r4 = completeCost([app(1, 10000)], cmp(1, 9700), dlcs, 4);
    expect(r4.bestTotal).toBe(10000);
    expect(r4.cheaperElsewhere).toBe(0);
    const k = completeCost([app(1, 10000)], cmp(1, 9700, 8000), dlcs, 4);
    expect(k.keyshopTotal).toBe(8320);
  });
});

describe("completeCost and stores that do not activate on Steam (item 119)", () => {
  const epic = (amount: number) => ({ deals: [{ shopId: 16, shop: "Epic Game Store", url: "", price: { amount, currency: "BRL" }, regular: null, cut: 0, drm: ["Epic"] }], historyLow: null }) as unknown as Comparison["itad"];

  it("counts an item only cheaper there at the Steam price, apart from the ones without data", () => {
    // 1: GG.deals has the same price (same offer). 2: only the store has one. 3: it is not even cheaper.
    const results = res({ 1: { gg: gg(700, null), itad: epic(700) }, 2: { gg: null, itad: epic(400) }, 3: { gg: null, itad: epic(900) } });
    const r = completeCost([dlc(1, 1000), dlc(2, 500), dlc(3, 800)], results, dlcs);
    expect(r).toMatchObject({ steamTotal: 2300, bestTotal: 2300, saving: 0, cheaperElsewhere: 0, elsewhereOnly: 2, noData: 0 });
  });
  it("does not count it when a usable price is cheaper than Steam", () => {
    const r = completeCost([dlc(1, 1000)], res({ 1: { gg: gg(800, null), itad: epic(400) } }), dlcs);
    expect(r).toMatchObject({ bestTotal: 800, cheaperElsewhere: 1, elsewhereOnly: 0 });
  });
  it("leaves a full game as it was", () => {
    const r = completeCost([dlc(1, 1000)], res({ 1: { gg: gg(700, null), itad: epic(700) } }), () => false);
    expect(r).toMatchObject({ bestTotal: 700, saving: 300, cheaperElsewhere: 1, elsewhereOnly: 0 });
  });
  it("needs the left-out offer to beat Steam with the extra cost", () => {
    const r = completeCost([dlc(1, 1000)], res({ 1: { gg: null, itad: epic(970) } }), dlcs, 4);
    expect(r).toMatchObject({ elsewhereOnly: 0, noData: 0, bestTotal: 1000 });
  });
  it("still allows the key resellers total", () => {
    const r = completeCost([dlc(1, 1000)], res({ 1: { gg: gg(null, 300), itad: epic(400) } }), dlcs);
    expect(r).toMatchObject({ bestTotal: 1000, elsewhereOnly: 1, keyshopTotal: 300 });
  });
});
