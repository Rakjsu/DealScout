import { describe, expect, it } from "vitest";
import { addAll, selectedOf, toggleId, withoutMuted } from "./selection";
import { completeCost } from "./completeCost";
import type { AppDetails } from "./api";

const it1 = (appid: number, final: number | null, currency = "BRL"): AppDetails => ({
  appid, name: "d" + appid, kind: "game", isFree: false, dlc: [],
  price: final == null ? null : { currency, initial: final, final, discountPercent: 0 }, headerImage: null,
});

describe("selection", () => {
  it("toggles without changing the original set", () => {
    const a = new Set([1]);
    const b = toggleId(a, 2);
    expect([...b]).toEqual([1, 2]);
    expect([...toggleId(b, 1)]).toEqual([2]);
    expect([...a]).toEqual([1]);
  });
  it("adds all ids keeping the previous selection", () => {
    expect([...addAll(new Set([9]), [1, 2, 9])].sort()).toEqual([1, 2, 9]);
  });
  it("only counts selected items that are in view, in view order", () => {
    const view = [it1(3, 100), it1(1, 200)];
    expect(selectedOf(view, new Set([1, 3, 7])).map((d) => d.appid)).toEqual([3, 1]);
    expect(selectedOf(view, new Set())).toEqual([]);
  });
  it("totals only the selection, leaving out other currencies and unpriced items", () => {
    const view = [it1(1, 1000), it1(2, 500, "USD"), it1(3, null), it1(4, 300)];
    const r = completeCost(selectedOf(view, new Set([1, 2, 3])), new Map());
    expect(r).toMatchObject({ counted: 1, steamTotal: 1000, skipped: 1, noPrice: 1 });
  });
  it("totals the visible items without any comparison as the Steam sum", () => {
    const r = completeCost([it1(1, 1000), it1(4, 300)], new Map());
    expect(r).toMatchObject({ counted: 2, steamTotal: 1300, saving: 0, notCompared: 2 });
  });
});

describe("withoutMuted", () => {
  it("drops muted items, so they are neither fetched nor summed", () => {
    const items = [it1(1, 1000), it1(2, 2000), it1(3, 3000)];
    const kept = withoutMuted(items, (id) => id === 2);
    expect(kept.map((d) => d.appid)).toEqual([1, 3]);
    expect(completeCost(kept, new Map(), 0).steamTotal).toBe(4000);
  });
  it("leaves nothing to count when every item is muted", () => {
    const kept = withoutMuted([it1(1, 1000)], () => true);
    expect(kept).toEqual([]);
    const r = completeCost(kept, new Map(), 0);
    expect(r.counted + r.noPrice + r.skipped).toBe(0);
  });
});
