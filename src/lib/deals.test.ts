import { describe, expect, it } from "vitest";
import { DEFAULT_DEAL_FILTERS, viewDeals, type BestDeal } from "./deals";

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

describe("DEFAULT_DEAL_FILTERS", () => {
  it("hides muted items by default", () => {
    expect(DEFAULT_DEAL_FILTERS.hideMuted).toBe(true);
  });
});
