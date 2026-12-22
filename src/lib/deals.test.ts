import { describe, expect, it } from "vitest";
import { DEFAULT_DEAL_FILTERS, viewDeals, type BestDeal, compareOrder } from "./deals";

const deal = (appid: number, final: number, discountPercent: number, gameName: string | null = null, kind = "game"): BestDeal => ({
  appid, name: `Item ${appid}`, kind, isFree: false, dlc: [], headerImage: null,
  price: { currency: "BRL", initial: 10000, final, discountPercent }, gameName, gameAppid: gameName ? 100 : null,
});
const deals = [deal(1, 5000, 50), deal(2, 2000, 80, "Game", "dlc"), deal(3, 9000, 10, "Game", "music")];
const ids = (d: BestDeal[]) => d.map((x) => x.appid);
const f = DEFAULT_DEAL_FILTERS;

describe("viewDeals", () => {
  it("sorts by discount and hides soundtracks by default", () => {
    expect(ids(viewDeals(deals, f, new Map(), "pt-BR"))).toEqual([2, 1]);
    expect(ids(viewDeals(deals, { ...f, showMusic: true }, new Map(), "pt-BR"))).toEqual([2, 1, 3]);
  });
  it("filters by source, discount, price and lowest price", () => {
    expect(ids(viewDeals(deals, { ...f, source: "wishlist" }, new Map(), "pt-BR"))).toEqual([1]);
    expect(ids(viewDeals(deals, { ...f, source: "dlc" }, new Map(), "pt-BR"))).toEqual([2]);
    expect(ids(viewDeals(deals, { ...f, minDiscount: 75 }, new Map(), "pt-BR"))).toEqual([2]);
    expect(ids(viewDeals(deals, { ...f, maxPrice: 3000 }, new Map(), "pt-BR"))).toEqual([2]);
    const lows = new Map([[1, { amount: 5000, currency: "BRL" }]]);
    expect(ids(viewDeals(deals, { ...f, onlyLow: true }, lows, "pt-BR"))).toEqual([1]);
  });
});

describe("viewDeals outside Steam", () => {
  const outside = new Map([[1, 500], [2, 1500]]);
  it("does nothing before a comparison", () => {
    expect(ids(viewDeals(deals, { ...f, onlyOutside: true, byOutside: true }, new Map(), "pt-BR", null))).toEqual([2, 1]);
  });
  it("keeps only items cheaper outside Steam", () => {
    expect(ids(viewDeals(deals, { ...f, onlyOutside: true }, new Map(), "pt-BR", new Map([[1, 500]])))).toEqual([1]);
  });
  it("puts the biggest saving first, the rest in the chosen order", () => {
    const more = [...deals, deal(4, 3000, 70), deal(5, 4000, 60)];
    expect(ids(viewDeals(more, f, new Map(), "pt-BR", new Map([[1, 500], [5, 900]])))).toEqual([2, 4, 5, 1]);
    expect(ids(viewDeals(more, { ...f, byOutside: true }, new Map(), "pt-BR", new Map([[1, 500], [5, 900]])))).toEqual([5, 1, 2, 4]);
  });
  it("combines with the other filters", () => {
    expect(ids(viewDeals(deals, { ...f, onlyOutside: true, source: "wishlist" }, new Map(), "pt-BR", outside))).toEqual([1]);
  });
});

describe("DEFAULT_DEAL_FILTERS", () => {
  it("hides muted items by default", () => {
    expect(DEFAULT_DEAL_FILTERS.hideMuted).toBe(true);
  });
});

describe("compareOrder", () => {
  const ids = (...n: number[]) => n.map((appid) => ({ appid }));
  it("puts what is on screen first, in its order, then the rest, without repeats", () => {
    expect(compareOrder(ids(9, 3), ids(1, 3, 5, 9), 10)).toEqual([9, 3, 1, 5]);
  });
  it("stops at the limit, keeping the items on screen", () => {
    expect(compareOrder(ids(9, 3), ids(1, 3, 5, 9), 2)).toEqual([9, 3]);
    expect(compareOrder([], ids(1, 2, 3), 2)).toEqual([1, 2]);
  });
});
