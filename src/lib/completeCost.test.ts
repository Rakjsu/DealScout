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

describe("completeCost", () => {
  it("skips items in another currency", () => {
    const r = completeCost([dlc(1, 1000), dlc(2, 500, "USD")], new Map());
    expect(r).toMatchObject({ currency: "BRL", counted: 1, steamTotal: 1000, skipped: 1 });
  });
  it("has no saving when Steam is cheapest everywhere", () => {
    const r = completeCost([dlc(1, 1000), dlc(2, 500)], res({ 1: { gg: gg(1200, null), itad: null }, 2: { gg: gg(500, null), itad: null } }));
    expect(r).toMatchObject({ steamTotal: 1500, bestTotal: 1500, saving: 0, cheaperElsewhere: 0, noData: 0, keyshopTotal: null });
  });
  it("counts items cheaper elsewhere", () => {
    const r = completeCost([dlc(1, 1000), dlc(2, 500)], res({ 1: { gg: gg(700, null), itad: null }, 2: { gg: gg(600, null), itad: null } }));
    expect(r).toMatchObject({ steamTotal: 1500, bestTotal: 1200, saving: 300, cheaperElsewhere: 1 });
  });
  it("counts items without comparison data at the Steam price", () => {
    const r = completeCost([dlc(1, 1000), dlc(2, 500)], res({ 1: { gg: gg(700, null), itad: null } }));
    expect(r).toMatchObject({ steamTotal: 1500, bestTotal: 1200, noData: 0, notCompared: 1 });
  });
  it("excludes free and unpriced items", () => {
    const r = completeCost([dlc(1, 1000), dlc(2, 0, "BRL", true), dlc(3, null)], new Map());
    expect(r).toMatchObject({ counted: 1, steamTotal: 1000, noPrice: 2 });
  });
  it("ignores a comparison price in another currency", () => {
    const r = completeCost([dlc(1, 1000)], res({ 1: { gg: gg(100, 50, "USD"), itad: null } }));
    expect(r).toMatchObject({ bestTotal: 1000, saving: 0, noData: 1, keyshopTotal: null });
  });
  it("uses ITAD deals", () => {
    const itad = { deals: [{ shop: "X", url: "", price: { amount: 800, currency: "BRL" }, regular: null, cut: 0 }], historyLow: null } as unknown as Comparison["itad"];
    const r = completeCost([dlc(1, 1000)], res({ 1: { gg: null, itad } }));
    expect(r).toMatchObject({ bestTotal: 800, saving: 200, cheaperElsewhere: 1 });
  });
  it("leaves keyshopTotal null when the key price is above the official one", () => {
    const r = completeCost([dlc(1, 1000)], res({ 1: { gg: gg(700, 900), itad: null } }));
    expect(r).toMatchObject({ bestTotal: 700, keyshopTotal: null });
  });
  it("handles empty and all-skipped input", () => {
    expect(completeCost([], new Map())).toMatchObject({ counted: 0, steamTotal: 0, currency: null });
    expect(completeCost([dlc(1, null), dlc(2, 0, "BRL", true)], new Map())).toMatchObject({ counted: 0, noPrice: 2 });
  });
  it("tells never-compared items apart from compared ones without data", () => {
    const r = completeCost([dlc(1, 1000), dlc(2, 500)], res({ 1: { gg: gg(null, null), itad: null } }));
    expect(r).toMatchObject({ noData: 1, notCompared: 1, steamTotal: 1500, bestTotal: 1500 });
  });
  it("compares only the first MAX_COMPARE_IDS items", () => {
    const many = Array.from({ length: MAX_COMPARE_IDS + 5 }, (_, i) => i);
    const out = comparedItems(many);
    expect(out).toHaveLength(MAX_COMPARE_IDS);
    expect(out[0]).toBe(0);
  });
  it("totals key resellers separately", () => {
    const r = completeCost([dlc(1, 1000), dlc(2, 500)], res({ 1: { gg: gg(800, 300), itad: null }, 2: { gg: gg(null, 450), itad: null } }));
    expect(r).toMatchObject({ bestTotal: 1300, keyshopTotal: 750 });
  });
});

describe("completeCost and unreleased items", () => {
  it("leaves unreleased items (even pre-orders) out of the totals", () => {
    const soon = { ...dlc(2, 4800), comingSoon: true };
    const r = completeCost([dlc(1, 1000), soon, { ...dlc(3, null), comingSoon: true }], new Map());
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
    const r0 = completeCost([app(1, 10000)], cmp(1, 9700));
    expect(r0.bestTotal).toBe(9700);
    const r4 = completeCost([app(1, 10000)], cmp(1, 9700), 4);
    expect(r4.bestTotal).toBe(10000);
    expect(r4.cheaperElsewhere).toBe(0);
    const k = completeCost([app(1, 10000)], cmp(1, 9700, 8000), 4);
    expect(k.keyshopTotal).toBe(8320);
  });
});
