import { describe, expect, it } from "vitest";
import type { CompareResult, Comparison } from "./compare";
import { DEFAULT_FRESH_SECS, freshHours, freshSecsOf, rowAge, staleCount } from "./priceFresh";

const now = 1_800_000_000_000;
const at = (ageSecs: number) => now / 1000 - ageSecs;
const H = 3600;
const gg = (retail: number | null, keyshop: number | null = null) => ({ title: "g", url: "u", currency: "USD", currentRetail: retail, currentKeyshops: keyshop, historicalRetail: null, historicalKeyshops: null });
const itad = (price: number) => ({ deals: [{ shopId: 1, shop: "S", price: { amount: price, currency: "USD" }, regular: { amount: price, currency: "USD" }, cut: 0, voucher: null, storeLow: null, url: "u" }], historyLow: null });
const res = (items: Record<string, Comparison>, freshSecs?: number): CompareResult => ({ items, hasGgdealsKey: true, hasItadKey: true, ggdealsError: null, itadError: null, freshSecs });

describe("freshSecsOf", () => {
  it("uses the answer's number, else 6 hours", () => {
    expect(freshSecsOf(res({}, 7200))).toBe(7200);
    expect(freshSecsOf(res({}))).toBe(DEFAULT_FRESH_SECS);
    expect(freshSecsOf(res({}, 0))).toBe(DEFAULT_FRESH_SECS);
    expect(freshSecsOf(undefined)).toBe(DEFAULT_FRESH_SECS);
    expect(DEFAULT_FRESH_SECS).toBe(6 * H);
  });
  it("words the limit in whole hours, at least one", () => {
    expect(freshHours(6 * H)).toBe(6);
    expect(freshHours(900)).toBe(1);
  });
});

describe("rowAge: the age of the price that is SHOWN", () => {
  const fresh = 6 * H;
  it("is nothing while the price is within the window or its date is unknown", () => {
    expect(rowAge({ gg: gg(1000), itad: null, ggFetchedAt: at(H), itadFetchedAt: null }, false, fresh, now)).toBeNull();
    expect(rowAge({ gg: gg(1000), itad: null, ggFetchedAt: at(6 * H), itadFetchedAt: null }, false, fresh, now)).toBeNull();
    expect(rowAge({ gg: gg(1000), itad: null }, false, fresh, now)).toBeNull();
    expect(rowAge(undefined, false, fresh, now)).toBeNull();
  });
  it("takes the age of the source the shown price came from, not the oldest of all", () => {
    // ITAD is cheaper and old; GG.deals is newer: the shown (ITAD) price is the old one.
    const c: Comparison = { gg: gg(2000), itad: itad(1500), ggFetchedAt: at(H), itadFetchedAt: at(3 * 86400) };
    expect(rowAge(c, false, fresh, now)).toEqual({ cell: "official", at: at(3 * 86400) });
    // GG.deals is cheaper and fresh although ITAD is old: nothing to say.
    const d: Comparison = { gg: gg(1000), itad: itad(1500), ggFetchedAt: at(H), itadFetchedAt: at(3 * 86400) };
    expect(rowAge(d, false, fresh, now)).toBeNull();
  });
  it("on a price tie takes the newer source", () => {
    const c: Comparison = { gg: gg(1500), itad: itad(1500), ggFetchedAt: at(H), itadFetchedAt: at(3 * 86400) };
    expect(rowAge(c, false, fresh, now)).toBeNull();
    const e: Comparison = { gg: gg(1500), itad: itad(1500), ggFetchedAt: at(3 * 86400), itadFetchedAt: at(H) };
    expect(rowAge(e, false, fresh, now)).toBeNull();
  });
  it("goes under the keyshop only when there is no official price, never both", () => {
    const k: Comparison = { gg: gg(null, 900), itad: null, ggFetchedAt: at(2 * 86400), itadFetchedAt: null };
    expect(rowAge(k, false, fresh, now)).toEqual({ cell: "keyshop", at: at(2 * 86400) });
    const both: Comparison = { gg: gg(1200, 900), itad: null, ggFetchedAt: at(2 * 86400), itadFetchedAt: null };
    expect(rowAge(both, false, fresh, now)).toEqual({ cell: "official", at: at(2 * 86400) });
  });
  it("follows the price shown for an item that needs the Steam game (item 119)", () => {
    const epic = { deals: [{ ...itad(1500).deals[0], shopId: 16 }], historyLow: null };
    const c: Comparison = { gg: gg(2000), itad: epic, ggFetchedAt: at(H), itadFetchedAt: at(3 * 86400) };
    expect(rowAge(c, false, fresh, now)).toEqual({ cell: "official", at: at(3 * 86400) });
    expect(rowAge(c, true, fresh, now)).toBeNull();
  });
  it("has nothing to age without any price", () => {
    expect(rowAge({ gg: gg(null, null), itad: null, ggFetchedAt: at(9 * 86400) }, false, fresh, now)).toBeNull();
  });
});

describe("staleCount", () => {
  it("counts the listed items whose answer is older than the window, once each", () => {
    const old: Comparison = { gg: gg(1), itad: null, ggFetchedAt: at(7 * H) };
    const young: Comparison = { gg: gg(1), itad: null, ggFetchedAt: at(H) };
    const r = res({ 1: old, 2: young, 3: old }, 6 * H);
    const m = new Map<number, CompareResult>([[1, r], [2, r], [3, r], [5, res({ 5: old }, 6 * H)]]);
    expect(staleCount([1, 2, 3, 3, 4], m, now)).toBe(2);
    expect(staleCount([], m, now)).toBe(0);
  });
});
