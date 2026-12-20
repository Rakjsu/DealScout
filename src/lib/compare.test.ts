import { describe, expect, it } from "vitest";
import { bestKeyshop, bestOfficial, type Comparison, type Deal } from "./compare";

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
