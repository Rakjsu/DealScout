import { describe, expect, it } from "vitest";
import { bestKeyshop, bestOfficial, fetchedAtOf, lowMark, savingVsSteam, type Comparison, type Deal } from "./compare";
import type { AppDetails } from "./api";

const deal = (shop: string, amount: number, currency = "BRL"): Deal => ({
  shopId: 1, shop, price: { amount, currency }, regular: { amount: amount * 2, currency },
  cut: 50, voucher: null, storeLow: null, url: "u",
});
const gg = (retail: number | null, keys: number | null, currency = "BRL") => ({
  title: "", url: "", currency, currentRetail: retail, currentKeyshops: keys, historicalRetail: null, historicalKeyshops: null,
});

describe("compare", () => {
  it("picks the cheapest official price across both sources", () => {
    const c: Comparison = { gg: gg(900, 500), itad: { deals: [deal("GOG", 700), deal("Nuuvem", 800)], historyLow: null } };
    expect(bestOfficial(c)).toEqual({ amount: 700, currency: "BRL" });
    expect(bestKeyshop(c)).toEqual({ amount: 500, currency: "BRL" });
  });
  it("never compares amounts in different currencies", () => {
    const c: Comparison = { gg: gg(900, null, "BRL"), itad: { deals: [deal("Steam", 5, "USD")], historyLow: null } };
    expect(bestOfficial(c)).toEqual({ amount: 900, currency: "BRL" });
    expect(bestKeyshop(c)).toBeNull();
  });
  it("is empty without data", () => {
    expect(bestOfficial(undefined)).toBeNull();
    expect(bestOfficial({ gg: null, itad: null })).toBeNull();
    expect(bestOfficial({ gg: gg(null, null), itad: { deals: [], historyLow: null } })).toBeNull();
  });
});

describe("lowMark", () => {
  const item = (final: number, discountPercent: number, currency = "BRL") =>
    ({ appid: 1, name: "x", kind: "game", isFree: false, dlc: [], headerImage: null,
       price: { currency, initial: 10000, final, discountPercent } }) as AppDetails;
  const low = { amount: 5000, currency: "BRL" };
  it("marks a sale at or under the low, and up to 10% above as near", () => {
    expect(lowMark(item(5000, 50), low)).toBe("low");
    expect(lowMark(item(4900, 51), low)).toBe("low");
    expect(lowMark(item(5500, 45), low)).toBe("near");
    expect(lowMark(item(5501, 45), low)).toBeNull();
  });
  it("never marks full price, other currencies or unknown lows", () => {
    expect(lowMark(item(5000, 0), low)).toBeNull();
    expect(lowMark(item(5000, 50, "USD"), low)).toBeNull();
    expect(lowMark(item(5000, 50), undefined)).toBeNull();
  });
});

describe("savingVsSteam", () => {
  const d = { appid: 1, name: "x", kind: "game", isFree: false, dlc: [], headerImage: null,
    price: { currency: "BRL", initial: 10000, final: 8000, discountPercent: 20 } } as AppDetails;
  it("is the difference when another official store is cheaper", () => {
    expect(savingVsSteam(d, { amount: 6000, currency: "BRL" })).toEqual({ amount: 2000, percent: 25 });
  });
  it("is null when not cheaper, other currency or unknown", () => {
    expect(savingVsSteam(d, { amount: 8000, currency: "BRL" })).toBeNull();
    expect(savingVsSteam(d, { amount: 10, currency: "USD" })).toBeNull();
    expect(savingVsSteam(d, null)).toBeNull();
  });
  it("reports the oldest fetch time among the sources", () => {
    expect(fetchedAtOf(undefined)).toBeNull();
    expect(fetchedAtOf({ gg: null, itad: null })).toBeNull();
    expect(fetchedAtOf({ gg: null, itad: null, ggFetchedAt: 200 })).toBe(200);
    expect(fetchedAtOf({ gg: null, itad: null, ggFetchedAt: 200, itadFetchedAt: 100 })).toBe(100);
  });
});
