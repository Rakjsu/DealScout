import { describe, expect, it } from "vitest";
import { DEFAULT_FRESH_SECS, bestKeyshop, bestOfficial, fetchedAtOf, leftOutOffer, lowDetail, lowMark, offerKey, officialFetchedAt, outsideOffer, outsidePrice, outsideSavings, savingVsSteam, withExtra, type CompareResult, type Comparison, type Deal } from "./compare";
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
    expect(bestOfficial(c, false)).toEqual({ amount: 700, currency: "BRL" });
    expect(bestKeyshop(c)).toEqual({ amount: 500, currency: "BRL" });
  });
  it("ignores Steam's own ITAD offer and never adds the extra cost to it", () => {
    const steam = { ...deal("Steam", 10000), shopId: 61 };
    const c: Comparison = { gg: null, itad: { deals: [steam, deal("GOG", 10200)], historyLow: null } };
    expect(bestOfficial(c, false, 4)).toEqual({ amount: 10608, currency: "BRL" });
    expect(bestOfficial({ gg: null, itad: { deals: [steam], historyLow: null } }, false, 4)).toBeNull();
  });
  it("never compares amounts in different currencies", () => {
    const c: Comparison = { gg: gg(900, null, "BRL"), itad: { deals: [deal("Steam", 5, "USD")], historyLow: null } };
    expect(bestOfficial(c, false)).toEqual({ amount: 900, currency: "BRL" });
    expect(bestKeyshop(c)).toBeNull();
  });
  it("is empty without data", () => {
    expect(bestOfficial(undefined, false)).toBeNull();
    expect(bestOfficial({ gg: null, itad: null }, false)).toBeNull();
    expect(bestOfficial({ gg: gg(null, null), itad: { deals: [], historyLow: null } }, false)).toBeNull();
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
    const out = outsideSavings([app(1, 1000), app(2, 1000), app(3, 1000), app(4, 1000)], results, () => false);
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
    expect(bestOfficial(c, false)).toEqual({ amount: 6399, currency: "BRL" });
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
    expect(bestOfficial(c, false, 0)).toEqual(bestOfficial(c, false));
    expect(bestOfficial(c, false, 4)).toEqual({ amount: 728, currency: "BRL" });
    expect(bestKeyshop(c, 4)).toEqual({ amount: 520, currency: "BRL" });
  });
  it("the saving is computed on the effective price", () => {
    const c: Comparison = { gg: gg(9700, null), itad: null };
    const d = app(1, 10000);
    expect(savingVsSteam(d, bestOfficial(c, false, 0))).toEqual({ amount: 300, percent: 3 });
    expect(savingVsSteam(d, bestOfficial(c, false, 4))).toBeNull(); // 100.88 > 100.00
    const c2: Comparison = { gg: gg(7000, null), itad: null };
    expect(savingVsSteam(d, bestOfficial(c2, false, 4))).toEqual({ amount: 2720, percent: 27 });
  });
  it("outsideSavings drops items the extra cost makes pricier than Steam", () => {
    const results = new Map<number, CompareResult>([
      [1, res(1, { gg: gg(9700, null), itad: null })],
      [2, res(2, { gg: gg(7000, null), itad: null })],
    ]);
    const items = [app(1, 10000), app(2, 10000)];
    expect([...outsideSavings(items, results, () => false)]).toEqual([[1, 300], [2, 3000]]);
    expect([...outsideSavings(items, results, () => false, 4)]).toEqual([[2, 2720]]);
  });
});

describe("outsideOffer", () => {
  const offer = (shop: string, amount: number, over: Partial<Deal> = {}): Deal =>
    ({ ...deal(shop, amount), url: `https://example.test/${shop}`, drm: ["Steam"], ...over });
  const both = (retail: number | null, deals: Deal[]): Comparison => ({ gg: { ...gg(retail, null), url: "https://gg.deals/game/x/" }, itad: { deals, historyLow: null } });
  const only = (...deals: Deal[]): Comparison => ({ gg: null, itad: { deals, historyLow: null } });

  it("names the cheapest IsThereAnyDeal/Augmented offer, with its link and coupon", () => {
    const c = only(offer("GOG", 900), offer("Nuuvem", 700, { voucher: "ABC10" }));
    expect(outsideOffer(c, false)).toEqual({ shop: "Nuuvem", url: "https://example.test/Nuuvem", voucher: "ABC10", key: "steam", on: null });
  });
  it("on a price tie prefers the offer that activates on Steam, else the first one", () => {
    const epic = offer("Epic Game Store", 700, { drm: ["Epic"] });
    expect(outsideOffer(only(epic, offer("GameBillet", 700, { drm: ["STEAM"] })), false)).toMatchObject({ shop: "GameBillet", key: "steam" });
    expect(outsideOffer(only(epic, offer("Microsoft Store", 700, { drm: ["Microsoft Store"] })), false)).toMatchObject({ shop: "Epic Game Store", key: "other", on: "Epic" });
  });
  it("says only GG.deals when its price is one no offer has", () => {
    expect(outsideOffer(both(500, [offer("Nuuvem", 700)]), false)).toEqual({ gg: "https://gg.deals/game/x/" });
    expect(outsideOffer({ gg: { ...gg(500, null), url: "https://gg.deals/a" }, itad: null }, false)).toEqual({ gg: "https://gg.deals/a" });
    expect(outsideOffer({ gg: { ...gg(500, null), url: "http://gg.deals/a" }, itad: null }, false)).toEqual({ gg: null });
    expect(outsideOffer({ gg: gg(500, null), itad: null }, false)).toEqual({ gg: null });
  });
  it("names the shop when GG.deals ties with it, whichever answer is newer", () => {
    const c: Comparison = { ...both(700, [offer("Nuuvem", 700)]), ggFetchedAt: 200, itadFetchedAt: 100 };
    expect(outsideOffer(c, false)).toMatchObject({ shop: "Nuuvem" });
  });
  it("does not name the shop of an old copy that only ties with a new GG.deals answer", () => {
    const now = 1_700_000_000;
    const tie = (gg: number | null, itad: number | null) => outsideOffer({ ...both(700, [offer("Nuuvem", 700, { voucher: "OLD10" })]), ggFetchedAt: gg, itadFetchedAt: itad }, false);
    expect(tie(now, now - 30 * 86400)).toEqual({ gg: "https://gg.deals/game/x/" });
    expect(tie(now, now - DEFAULT_FRESH_SECS - 1)).toEqual({ gg: "https://gg.deals/game/x/" });
    expect(tie(now, now - DEFAULT_FRESH_SECS)).toMatchObject({ shop: "Nuuvem" });
    // Its own price won (the row shows how old it is), or an age is unknown: the shop is named.
    expect(tie(now - 30 * 86400, now)).toMatchObject({ shop: "Nuuvem" });
    expect(tie(now, null)).toMatchObject({ shop: "Nuuvem" });
    expect(tie(null, now)).toMatchObject({ shop: "Nuuvem" });
    const wins: Comparison = { ...both(900, [offer("Nuuvem", 700)]), ggFetchedAt: now, itadFetchedAt: now - 30 * 86400 };
    expect(outsideOffer(wins, false)).toMatchObject({ shop: "Nuuvem" });
  });
  it("ignores Steam's own offer and other currencies", () => {
    const steam = offer("Steam", 700, { shopId: 61, drm: [] });
    expect(outsideOffer(only(steam), false)).toBeNull();
    expect(outsideOffer(both(700, [steam]), false)).toEqual({ gg: "https://gg.deals/game/x/" });
    const usd = offer("Elsewhere", 700, { price: { amount: 700, currency: "USD" } });
    expect(outsideOffer(both(700, [usd]), false)).toEqual({ gg: "https://gg.deals/game/x/" });
  });
  it("gives no link for a missing or non-https url", () => {
    expect(outsideOffer(only(offer("A", 1, { url: "" })), false)).toMatchObject({ shop: "A", url: null });
    expect(outsideOffer(only(offer("A", 1, { url: "javascript:alert(1)" })), false)).toMatchObject({ url: null });
  });
  it("tells where the key activates", () => {
    const key = (drm: string[] | undefined) => outsideOffer(only(offer("A", 1, { drm })), false);
    expect(key(["Drm Free"])).toMatchObject({ key: "none", on: null });
    expect(key(["DRM FREE"])).toMatchObject({ key: "none", on: null });
    expect(key([])).toMatchObject({ key: null, on: null });
    expect(key(undefined)).toMatchObject({ key: null, on: null });
    expect(key(["Ubisoft Store", "Epic"])).toMatchObject({ key: "other", on: "Ubisoft Store, Epic" });
    expect(key(["Drm Free", "Epic"])).toMatchObject({ key: "other", on: "Epic" });
    expect(key(["Ubisoft Store", "Steam"])).toMatchObject({ key: "steam", on: null });
  });
  it("is null without an official price", () => {
    expect(outsideOffer(undefined, false)).toBeNull();
    expect(outsideOffer({ gg: null, itad: null }, false)).toBeNull();
    expect(outsideOffer(only(), false)).toBeNull();
    expect(outsideOffer({ gg: gg(null, 100), itad: null }, false)).toBeNull();
  });
});

describe("stores that do not activate on Steam, for an item that needs the Steam game (item 119)", () => {
  const offer = (shop: string, amount: number, drm: string[] | undefined, over: Partial<Deal> = {}): Deal =>
    ({ ...deal(shop, amount), url: `https://example.test/${shop}`, drm, ...over });
  const epic = offer("Epic Game Store", 700, ["Epic"], { shopId: 16 });
  const nuuvem = (amount: number) => offer("Nuuvem", amount, ["Steam"]);
  const both = (retail: number | null, deals: Deal[], ggCurrency = "BRL"): Comparison =>
    ({ gg: { ...gg(retail, null, ggCurrency), url: "https://gg.deals/game/x/" }, itad: { deals, historyLow: null } });
  const amount = (c: Comparison, steamOnly = true) => bestOfficial(c, steamOnly)?.amount ?? null;
  const app = (appid: number, final: number, kind = "dlc"): AppDetails => ({
    appid, name: "x", kind, isFree: false, dlc: [], headerImage: null,
    price: { currency: "BRL", initial: final, final, discountPercent: 0 },
  });

  it("reads a first-party store without drm names by its id; names win; anyone else stays unknown", () => {
    for (const drm of [[], undefined]) {
      expect(offerKey({ shopId: 16, drm })).toEqual({ key: "other", on: "Epic" });
      expect(offerKey({ shopId: 48, drm })).toEqual({ key: "other", on: "Microsoft Store" });
      expect(offerKey({ shopId: 52, drm })).toEqual({ key: "other", on: "EA App" });
      expect(offerKey({ shopId: 62, drm })).toEqual({ key: "other", on: "Ubisoft Store" });
      expect(offerKey({ shopId: 35, drm })).toEqual({ key: "none", on: null });
      expect(offerKey({ shopId: 1, drm })).toEqual({ key: null, on: null });
    }
    expect(offerKey({ shopId: 62, drm: ["Steam"] })).toEqual({ key: "steam", on: null });
  });
  it("leaves out other platforms and DRM free; Steam keys and unknown still count", () => {
    const free = offer("GOG", 600, ["Drm Free"]);
    const silent = offer("Ubisoft Store", 650, [], { shopId: 62 });
    const c = both(null, [free, silent, epic, nuuvem(900)]);
    expect(amount(c)).toBe(900);
    expect(amount(c, false)).toBe(600);
    expect(amount(both(null, [epic, offer("Nuuvem", 800, [])]))).toBe(800);
    expect(amount(both(null, [epic, offer("Nuuvem", 800, undefined)]))).toBe(800);
    expect(amount(both(null, [epic, free]))).toBeNull();
    expect(outsideOffer(both(null, [epic, free]), true)).toBeNull();
    expect(outsideOffer(c, true)).toMatchObject({ shop: "Nuuvem" });
  });
  it("leaves out a GG.deals price that is exactly a left-out offer", () => {
    const c = both(700, [epic, nuuvem(900)]);
    expect(amount(c)).toBe(900);
    expect(outsideOffer(c, true)).toMatchObject({ shop: "Nuuvem" });
    expect(amount(both(700, [epic]))).toBeNull();
    expect(outsideOffer(both(700, [epic]), true)).toBeNull();
    expect(amount(both(700, [epic]), false)).toBe(700);
  });
  it("keeps the GG.deals price when a usable store has it too, and names that store", () => {
    const c = both(700, [epic, nuuvem(700)]);
    expect(amount(c)).toBe(700);
    expect(outsideOffer(c, true)).toMatchObject({ shop: "Nuuvem", key: "steam" });
  });
  it("keeps any other GG.deals price: lower, higher or in another currency", () => {
    expect(amount(both(500, [epic]))).toBe(500);
    expect(amount(both(800, [epic]))).toBe(800);
    expect(outsideOffer(both(800, [epic]), true)).toEqual({ gg: "https://gg.deals/game/x/" });
    expect(bestOfficial(both(700, [epic], "USD"), true)).toEqual({ amount: 700, currency: "USD" });
  });
  it("never switches currency by leaving offers out", () => {
    const usd = offer("Elsewhere", 100, ["Steam"], { price: { amount: 100, currency: "USD" } });
    expect(bestOfficial(both(700, [epic, usd]), true)).toBeNull();
  });
  it("dates the price that is shown", () => {
    const c: Comparison = { ...both(900, [epic]), ggFetchedAt: 100, itadFetchedAt: 200 };
    expect(officialFetchedAt(c, false)).toBe(200);
    expect(officialFetchedAt(c, true)).toBe(100);
    expect(officialFetchedAt(both(700, [epic]), true)).toBeUndefined();
  });
  it("names the cheapest left-out offer that would have beaten Steam, extra cost counted", () => {
    const c = both(null, [offer("GOG", 800, ["Drm Free"], { voucher: "ABC" }), epic, nuuvem(600)]);
    expect(leftOutOffer(c, app(1, 1000), 0)).toEqual({
      shop: "Epic Game Store", url: "https://example.test/Epic Game Store", voucher: null,
      price: { amount: 700, currency: "BRL" }, key: "other", on: "Epic",
    });
    expect(leftOutOffer(c, app(1, 700), 0)).toBeNull();
    expect(leftOutOffer(c, app(1, 720), 4)).toBeNull(); // 7,28 against 7,20
    expect(leftOutOffer(both(null, [nuuvem(100)]), app(1, 1000), 0)).toBeNull();
    const usd = offer("Epic Game Store", 1, ["Epic"], { price: { amount: 1, currency: "USD" } });
    expect(leftOutOffer(both(null, [usd]), app(1, 1000), 0)).toBeNull();
    expect(leftOutOffer(undefined, app(1, 1000), 0)).toBeNull();
  });
  it("outsideSavings drops it for a DLC and keeps it for a full game", () => {
    const res = (appid: number): [number, CompareResult] => [appid, {
      items: { [appid]: both(700, [epic]) }, hasGgdealsKey: true, hasItadKey: true, ggdealsError: null, itadError: null,
    }];
    const out = outsideSavings([app(1, 1000), app(2, 1000, "game")], new Map([res(1), res(2)]), (d) => d.kind === "dlc");
    expect([...out]).toEqual([[2, 300]]);
  });
});
