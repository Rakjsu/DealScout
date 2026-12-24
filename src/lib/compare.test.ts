import { describe, expect, it } from "vitest";
import { DEFAULT_FRESH_SECS, bestKeyshop, bestOfficial, fetchedAtOf, lowDetail, lowMark, outsideOffer, outsidePrice, outsideSavings, savingVsSteam, withExtra, type CompareResult, type Comparison, type Deal } from "./compare";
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
  it("ignores Steam's own ITAD offer and never adds the extra cost to it", () => {
    const steam = { ...deal("Steam", 10000), shopId: 61 };
    const c: Comparison = { gg: null, itad: { deals: [steam, deal("GOG", 10200)], historyLow: null } };
    expect(bestOfficial(c, 4)).toEqual({ amount: 10608, currency: "BRL" });
    expect(bestOfficial({ gg: null, itad: { deals: [steam], historyLow: null } }, 4)).toBeNull();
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

describe("outsideSavings", () => {
  const app = (appid: number, final: number, currency = "BRL"): AppDetails => ({
    appid, name: "x", kind: "dlc", isFree: false, dlc: [], headerImage: null,
    price: { currency, initial: final, final, discountPercent: 0 },
  });
  const res = (appid: number, c: Comparison): CompareResult => ({
    items: { [appid]: c }, hasGgdealsKey: true, hasItadKey: false, ggdealsError: null, itadError: null,
  });
  it("lists only compared items whose best official price beats Steam", () => {
    const results = new Map<number, CompareResult>([
      [1, res(1, { gg: gg(700, null), itad: null })],
      [2, res(2, { gg: gg(1200, null), itad: null })],
      [3, res(3, { gg: gg(100, null, "USD"), itad: null })],
    ]);
    const out = outsideSavings([app(1, 1000), app(2, 1000), app(3, 1000), app(4, 1000)], results);
    expect([...out]).toEqual([[1, 300]]);
  });
});

// Augmented Steam (temporary, remove when the ITAD key exists — item 66)
describe("lowDetail", () => {
  it("carries the low with its store and date when known", () => {
    const low = { amount: 1299, currency: "BRL" };
    expect(lowDetail({ deals: [], historyLow: low, via: "augmented", historyLowShop: "Steam", historyLowAt: 5 })).toEqual({ low, shop: "Steam", at: 5 });
    expect(lowDetail({ deals: [], historyLow: low })).toEqual({ low, shop: null, at: null });
    expect(lowDetail({ deals: [], historyLow: null })).toBeNull();
    expect(lowDetail(null)).toBeNull();
  });
  it("an Augmented Steam deal feeds the best-store column like any ITAD deal", () => {
    const c: Comparison = { gg: null, itad: { deals: [deal("Blizzard", 6399)], historyLow: null, via: "augmented" } };
    expect(bestOfficial(c)).toEqual({ amount: 6399, currency: "BRL" });
  });
});


describe("extra cost outside Steam (item 79)", () => {
  const app = (appid: number, final: number): AppDetails => ({
    appid, name: "x", kind: "dlc", isFree: false, dlc: [], headerImage: null,
    price: { currency: "BRL", initial: final, final, discountPercent: 0 },
  });
  const res = (appid: number, c: Comparison): CompareResult => ({
    items: { [appid]: c }, hasGgdealsKey: true, hasItadKey: false, ggdealsError: null, itadError: null,
  });
  it("outsidePrice rounds to the cent like the Rust twin", () => {
    expect(outsidePrice(10000, 0)).toBe(10000);
    expect(outsidePrice(10000, 4)).toBe(10400);
    expect(outsidePrice(10000, 4.5)).toBe(10450);
    expect(outsidePrice(999, 0.5)).toBe(1004);
    expect(outsidePrice(0, 20)).toBe(0);
  });
  it("withExtra leaves null and 0% alone", () => {
    expect(withExtra(null, 4)).toBeNull();
    const m = { amount: 500, currency: "BRL" };
    expect(withExtra(m, 0)).toBe(m);
    expect(withExtra(m, 10)).toEqual({ amount: 550, currency: "BRL" });
  });
  it("bestOfficial and bestKeyshop apply it; 0 changes nothing", () => {
    const c: Comparison = { gg: gg(900, 500), itad: { deals: [deal("GOG", 700)], historyLow: null } };
    expect(bestOfficial(c, 0)).toEqual(bestOfficial(c));
    expect(bestOfficial(c, 4)).toEqual({ amount: 728, currency: "BRL" });
    expect(bestKeyshop(c, 4)).toEqual({ amount: 520, currency: "BRL" });
  });
  it("the saving is computed on the effective price", () => {
    const c: Comparison = { gg: gg(9700, null), itad: null };
    const d = app(1, 10000);
    expect(savingVsSteam(d, bestOfficial(c, 0))).toEqual({ amount: 300, percent: 3 });
    expect(savingVsSteam(d, bestOfficial(c, 4))).toBeNull(); // 100.88 > 100.00
    const c2: Comparison = { gg: gg(7000, null), itad: null };
    expect(savingVsSteam(d, bestOfficial(c2, 4))).toEqual({ amount: 2720, percent: 27 });
  });
  it("outsideSavings drops items the extra cost makes pricier than Steam", () => {
    const results = new Map<number, CompareResult>([
      [1, res(1, { gg: gg(9700, null), itad: null })],
      [2, res(2, { gg: gg(7000, null), itad: null })],
    ]);
    const items = [app(1, 10000), app(2, 10000)];
    expect([...outsideSavings(items, results)]).toEqual([[1, 300], [2, 3000]]);
    expect([...outsideSavings(items, results, 4)]).toEqual([[2, 2720]]);
  });
});

describe("outsideOffer", () => {
  const offer = (shop: string, amount: number, over: Partial<Deal> = {}): Deal =>
    ({ ...deal(shop, amount), url: `https://example.test/${shop}`, drm: ["Steam"], ...over });
  const both = (retail: number | null, deals: Deal[]): Comparison => ({ gg: { ...gg(retail, null), url: "https://gg.deals/game/x/" }, itad: { deals, historyLow: null } });
  const only = (...deals: Deal[]): Comparison => ({ gg: null, itad: { deals, historyLow: null } });

  it("names the cheapest IsThereAnyDeal/Augmented offer, with its link and coupon", () => {
    const c = only(offer("GOG", 900), offer("Nuuvem", 700, { voucher: "ABC10" }));
    expect(outsideOffer(c)).toEqual({ shop: "Nuuvem", url: "https://example.test/Nuuvem", voucher: "ABC10", key: "steam", on: null });
  });
  it("on a price tie prefers the offer that activates on Steam, else the first one", () => {
    const epic = offer("Epic Game Store", 700, { drm: ["Epic"] });
    expect(outsideOffer(only(epic, offer("GameBillet", 700, { drm: ["STEAM"] })))).toMatchObject({ shop: "GameBillet", key: "steam" });
    expect(outsideOffer(only(epic, offer("Microsoft Store", 700, { drm: ["Microsoft Store"] })))).toMatchObject({ shop: "Epic Game Store", key: "other", on: "Epic" });
  });
  it("says only GG.deals when its price is one no offer has", () => {
    expect(outsideOffer(both(500, [offer("Nuuvem", 700)]))).toEqual({ gg: "https://gg.deals/game/x/" });
    expect(outsideOffer({ gg: { ...gg(500, null), url: "https://gg.deals/a" }, itad: null })).toEqual({ gg: "https://gg.deals/a" });
    expect(outsideOffer({ gg: { ...gg(500, null), url: "http://gg.deals/a" }, itad: null })).toEqual({ gg: null });
    expect(outsideOffer({ gg: gg(500, null), itad: null })).toEqual({ gg: null });
  });
  it("names the shop when GG.deals ties with it, whichever answer is newer", () => {
    const c: Comparison = { ...both(700, [offer("Nuuvem", 700)]), ggFetchedAt: 200, itadFetchedAt: 100 };
    expect(outsideOffer(c)).toMatchObject({ shop: "Nuuvem" });
  });
  it("does not name the shop of an old copy that only ties with a new GG.deals answer", () => {
    const now = 1_700_000_000;
    const tie = (gg: number | null, itad: number | null) => outsideOffer({ ...both(700, [offer("Nuuvem", 700, { voucher: "OLD10" })]), ggFetchedAt: gg, itadFetchedAt: itad });
    expect(tie(now, now - 30 * 86400)).toEqual({ gg: "https://gg.deals/game/x/" });
    expect(tie(now, now - DEFAULT_FRESH_SECS - 1)).toEqual({ gg: "https://gg.deals/game/x/" });
    expect(tie(now, now - DEFAULT_FRESH_SECS)).toMatchObject({ shop: "Nuuvem" });
    // Its own price won (the row shows how old it is), or an age is unknown: the shop is named.
    expect(tie(now - 30 * 86400, now)).toMatchObject({ shop: "Nuuvem" });
    expect(tie(now, null)).toMatchObject({ shop: "Nuuvem" });
    expect(tie(null, now)).toMatchObject({ shop: "Nuuvem" });
    const wins: Comparison = { ...both(900, [offer("Nuuvem", 700)]), ggFetchedAt: now, itadFetchedAt: now - 30 * 86400 };
    expect(outsideOffer(wins)).toMatchObject({ shop: "Nuuvem" });
  });
  it("ignores Steam's own offer and other currencies", () => {
    const steam = offer("Steam", 700, { shopId: 61, drm: [] });
    expect(outsideOffer(only(steam))).toBeNull();
    expect(outsideOffer(both(700, [steam]))).toEqual({ gg: "https://gg.deals/game/x/" });
    const usd = offer("Elsewhere", 700, { price: { amount: 700, currency: "USD" } });
    expect(outsideOffer(both(700, [usd]))).toEqual({ gg: "https://gg.deals/game/x/" });
  });
  it("gives no link for a missing or non-https url", () => {
    expect(outsideOffer(only(offer("A", 1, { url: "" })))).toMatchObject({ shop: "A", url: null });
    expect(outsideOffer(only(offer("A", 1, { url: "javascript:alert(1)" })))).toMatchObject({ url: null });
  });
  it("tells where the key activates", () => {
    const key = (drm: string[] | undefined) => outsideOffer(only(offer("A", 1, { drm })));
    expect(key(["Drm Free"])).toMatchObject({ key: "none", on: null });
    expect(key(["DRM FREE"])).toMatchObject({ key: "none", on: null });
    expect(key([])).toMatchObject({ key: null, on: null });
    expect(key(undefined)).toMatchObject({ key: null, on: null });
    expect(key(["Ubisoft Store", "Epic"])).toMatchObject({ key: "other", on: "Ubisoft Store, Epic" });
    expect(key(["Drm Free", "Epic"])).toMatchObject({ key: "other", on: "Epic" });
    expect(key(["Ubisoft Store", "Steam"])).toMatchObject({ key: "steam", on: null });
  });
  it("is null without an official price", () => {
    expect(outsideOffer(undefined)).toBeNull();
    expect(outsideOffer({ gg: null, itad: null })).toBeNull();
    expect(outsideOffer(only())).toBeNull();
    expect(outsideOffer({ gg: gg(null, 100), itad: null })).toBeNull();
  });
});
