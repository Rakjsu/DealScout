import { describe, expect, it } from "vitest";
import type { Buying, BuyingEntry } from "./api";
import { buyTotals, dominantCurrency, markAll, markOf, pickWithinBudget, removeMark, replaceAuto, setMark, stateOf } from "./budget";
import type { BestDeal } from "./deals";
import type { HistoryLow } from "./compare";

/** A deal: `final` and `initial` in cents (BRL unless told). */
function deal(appid: number, final: number, initial: number, over: Partial<BestDeal> = {}): BestDeal {
  return {
    appid, name: `Item ${appid}`, kind: "game", isFree: false, dlc: [], headerImage: null, gameName: null, gameAppid: null,
    price: { currency: "BRL", initial, final, discountPercent: Math.round(((initial - final) * 100) / initial) },
    ...over,
  };
}
const NO_LOWS = new Map<number, HistoryLow>();
const run = (pool: BestDeal[], cents: number, extra: Partial<Parameters<typeof pickWithinBudget>[0]> = {}) =>
  pickWithinBudget({ pool, kept: [], cents, currency: "BRL", lows: NO_LOWS, skipped: new Set(), isMuted: () => false, ...extra });
const ids = (r: { picked: BestDeal[] }) => r.picked.map((d) => d.appid);

describe("marks", () => {
  const a: Buying = { appid: 1, name: "A", dlc: false, auto: true };
  const b: Buying = { appid: 2, name: "B", dlc: true, auto: false };
  it("marks by hand, keeping the place of an item that is already there", () => {
    expect(setMark([a, b], { appid: 1, name: "A", dlc: false }, true)).toEqual([{ ...a, auto: false }, b]);
    expect(setMark([a], { appid: 3, name: "C", dlc: true }, true)).toEqual([a, { appid: 3, name: "C", dlc: true, auto: false }]);
  });
  it("takes a mark out, and does not touch the list it was given", () => {
    const list = [a, b];
    expect(setMark(list, { appid: 1, name: "A", dlc: false }, false)).toEqual([b]);
    expect(removeMark(list, 2)).toEqual([a]);
    expect(list).toEqual([a, b]);
  });
  it("marks all shown by hand and keeps the others", () => {
    const out = markAll([a, b], [{ appid: 1, name: "A", dlc: false }, { appid: 9, name: "Z", dlc: false }]);
    expect(out.map((m) => [m.appid, m.auto])).toEqual([[1, false], [2, false], [9, false]]);
  });
  it("the budget replaces only the automatic marks that are on sale", () => {
    const off: Buying = { appid: 5, name: "Off", dlc: false, auto: true };
    const out = replaceAuto([a, b, off], [{ appid: 7, name: "G", dlc: false }], (id) => id === 1);
    expect(out.map((m) => [m.appid, m.auto])).toEqual([[2, false], [5, true], [7, true]]);
  });
  it("makes the mark of a deal from where it comes from", () => {
    expect(markOf(deal(4, 100, 200))).toEqual({ appid: 4, name: "Item 4", dlc: false });
    expect(markOf(deal(4, 100, 200, { gameName: "G", gameAppid: 1 })).dlc).toBe(true);
  });
  it("says where a mark stands: the backend counts while it agrees on the list, a new mark is on sale if it is a deal", () => {
    const onSale = new Set([1, 2]);
    const server = new Map<number, BuyingEntry>([[1, { ...a, state: "gone" }], [3, { appid: 3, name: "C", dlc: false, auto: false, state: "onSale" }]]);
    expect(stateOf(a, onSale, server)).toBe("gone");
    expect(stateOf({ ...a, dlc: true }, onSale, server)).toBe("onSale"); // marked again from the other list
    expect(stateOf(b, onSale, server)).toBe("onSale");
    expect(stateOf({ appid: 8, name: "x", dlc: false, auto: false }, onSale, server)).toBe("offSale");
    // The backend says on sale but the deals no longer have it: off sale.
    expect(stateOf({ appid: 3, name: "C", dlc: false, auto: false }, onSale, server)).toBe("offSale");
  });
});

describe("buyTotals", () => {
  it("sums the most common currency and the saving, and counts what is left out", () => {
    const t = buyTotals([deal(1, 1000, 2000), deal(2, 500, 500), deal(3, 300, 600, { price: { currency: "USD", initial: 600, final: 300, discountPercent: 50 } }), deal(4, 0, 0, { price: null })]);
    expect(t).toEqual({ currency: "BRL", total: 1500, saving: 1000, counted: 2, leftOut: 2 });
  });
  it("is empty for nothing", () => {
    expect(buyTotals([])).toEqual({ currency: null, total: 0, saving: 0, counted: 0, leftOut: 0 });
    expect(dominantCurrency([])).toBeNull();
  });
});

describe("pickWithinBudget", () => {
  it("takes the lowest price ever first, then the bigger discount", () => {
    const lows = new Map<number, HistoryLow>([[3, { amount: 500, currency: "BRL" }]]);
    const pool = [deal(1, 500, 1000), deal(2, 500, 2000), deal(3, 500, 600)];
    expect(ids(run(pool, 500, { lows }))).toEqual([3]);
    expect(ids(run(pool, 1000, { lows }))).toEqual([3, 2]);
    expect(run(pool, 1000, { lows }).atLow).toBe(1);
  });
  it("puts items with a Steam order before the ones without, first position first", () => {
    const pool = [deal(1, 100, 1000), deal(2, 100, 200, { priority: 5 }), deal(3, 100, 200, { priority: 2 })];
    expect(ids(run(pool, 300))).toEqual([3, 2, 1]);
    expect(ids(run(pool, 200))).toEqual([3, 2]);
  });
  it("breaks ties by discount, then saving in money, then price, then id", () => {
    const pool = [deal(9, 500, 1000), deal(8, 1000, 2000), deal(7, 250, 500), deal(6, 250, 500)];
    // Same 50%: bigger saving first (8), then cheaper; the last two tie in everything but the id.
    expect(ids(run(pool, 10_000))).toEqual([8, 9, 6, 7]);
  });
  it("walks the list once and takes whatever still fits", () => {
    const pool = [deal(1, 800, 1600), deal(2, 700, 1000), deal(3, 150, 200)];
    const r = run(pool, 1000);
    expect(ids(r)).toEqual([1, 3]);
    expect(r.spent).toBe(950);
    expect(r.tooExpensive).toBe(1);
  });
  it("counts the marks by hand in the amount, and does not choose them again", () => {
    const mine = deal(1, 600, 1200);
    const r = run([mine, deal(2, 300, 600), deal(3, 300, 600)], 1000, { kept: [mine] });
    expect(ids(r)).toEqual([2]);
    expect(r.keptSpent).toBe(600);
    expect(r.spent).toBe(900);
  });
  it("chooses nothing when the marks by hand already pass the amount", () => {
    const mine = deal(1, 600, 1200);
    const r = run([deal(2, 100, 200)], 500, { kept: [mine] });
    expect(r.keptOver).toBe(true);
    expect(r.picked).toEqual([]);
  });
  it("leaves out what is not a candidate: no price, other currency, free, coming soon, locked, covered, muted", () => {
    const pool = [
      deal(1, 100, 200, { price: null }),
      deal(2, 100, 200, { price: { currency: "USD", initial: 200, final: 100, discountPercent: 50 } }),
      deal(3, 0, 0, { isFree: true }),
      deal(4, 100, 200, { comingSoon: true }),
      deal(5, 100, 200, { regionLocked: true }),
      deal(6, 100, 200, { covered: true }),
      deal(7, 100, 200),
      deal(8, 100, 200),
    ];
    const r = run(pool, 10_000, { isMuted: (d) => d.appid === 7 });
    expect(ids(r)).toEqual([8]);
    expect(r.considered).toBe(8);
  });
  it("counts the DLCs without a base game, the ones the user took out and the ones that did not fit", () => {
    const pool = [deal(1, 100, 200, { needsBase: true }), deal(2, 100, 200), deal(3, 9000, 10_000), deal(4, 100, 200)];
    const r = run(pool, 500, { skipped: new Set([2]) });
    expect(ids(r)).toEqual([4]);
    expect(r).toMatchObject({ noBase: 1, skipped: 1, tooExpensive: 1 });
  });
  it("never takes a pass together with a DLC it names, either way", () => {
    const pass = deal(10, 500, 1000, { includes: [11, 12] });
    const dlc = deal(11, 300, 400);
    const other = deal(13, 100, 200);
    // The pass has the bigger discount in money: it comes first and the DLC it names is left out.
    const r = run([dlc, pass, other], 10_000);
    expect(ids(r)).toEqual([10, 13]);
    expect(r.overlap).toBe(1);
    // The DLC first (low price ever): then the pass is the one left out.
    const lows = new Map<number, HistoryLow>([[11, { amount: 300, currency: "BRL" }]]);
    const r2 = run([dlc, pass, other], 10_000, { lows });
    expect(ids(r2)).toEqual([11, 13]);
    expect(r2.overlap).toBe(1);
  });
  it("counts a pass or DLC marked by hand in the same rule", () => {
    const pass = deal(10, 500, 1000, { includes: [11] });
    const dlc = deal(11, 300, 400);
    expect(ids(run([dlc], 10_000, { kept: [pass] }))).toEqual([]);
    expect(run([dlc], 10_000, { kept: [pass] }).overlap).toBe(1);
    expect(ids(run([pass], 10_000, { kept: [dlc] }))).toEqual([]);
  });
  it("a 100% discount at price zero always fits, even with no money", () => {
    const gift = deal(1, 0, 1000);
    expect(ids(run([gift], 1))).toEqual([1]);
  });
  it("works in whole cents (no float drift)", () => {
    const pool = Array.from({ length: 10 }, (_, i) => deal(i + 1, 10, 20));
    const r = run(pool, 30);
    expect(r.picked.length).toBe(3);
    expect(r.spent).toBe(30);
  });
});
