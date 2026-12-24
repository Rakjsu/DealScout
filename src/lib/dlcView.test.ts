import { describe, it, expect, beforeEach } from "vitest";
import type { AppDetails, MissingDlc } from "./api";
import { buildDlcView, DEFAULT_FILTERS, loadPref, needsSteamGame, parseAmount, passes, passesLimits, sanitizeCents, savePref, sortItems, type Filters } from "./dlcView";

const item = (appid: number, name: string, o: Partial<AppDetails> = {}): AppDetails => ({
  appid, name, kind: "dlc", isFree: false, dlc: [], price: null, headerImage: null, ...o,
});
const price = (initial: number, final: number, discountPercent: number) => ({ currency: "BRL", initial, final, discountPercent });
const m = (gameAppid: number, gameName: string, dlc: AppDetails): MissingDlc => ({ gameAppid, gameName, dlc });

const paid = item(1, "Paid", { price: price(1000, 1000, 0) });
const sale50 = item(2, "Sale 50", { price: price(2000, 1000, 50) });
const sale80 = item(3, "Sale 80", { price: price(5000, 1000, 80) });
const free = item(4, "Free pack", { isFree: true });
const noPrice = item(5, "Bundle only");
const music = item(6, "Soundtrack", { kind: "music", price: price(500, 500, 0) });
const all: Filters = { showMusic: true, showNoPrice: true, minDiscount: 0, maxPrice: 0, showApps: true, showCovered: true, hideComingSoon: false };

describe("passes", () => {
  it("hides music and no-price items by default, keeps free ones", () => {
    expect(passes(music, DEFAULT_FILTERS)).toBe(false);
    expect(passes(noPrice, DEFAULT_FILTERS)).toBe(false);
    expect(passes(free, DEFAULT_FILTERS)).toBe(true);
    expect(passes(paid, DEFAULT_FILTERS)).toBe(true);
  });
  it("applies minimum discount", () => {
    const f = { ...all, minDiscount: 50 };
    expect([paid, sale50, sale80].map((d) => passes(d, f))).toEqual([false, true, true]);
  });
  it("applies max price, free always passes, no-price never does", () => {
    const f = { ...all, maxPrice: 1000 };
    expect(passes(sale80, f)).toBe(true);
    expect(passes(item(9, "Pricey", { price: price(1001, 1001, 0) }), f)).toBe(false);
    expect(passes(free, f)).toBe(true);
    expect(passes(noPrice, f)).toBe(false);
  });
});

describe("passesLimits (shared by DLCs and the wishlist)", () => {
  const soon = item(7, "Soon", { comingSoon: true });
  it("has no limits by default", () => {
    for (const d of [paid, free, noPrice, soon]) expect(passesLimits(d, { maxPrice: 0, hideComingSoon: false })).toBe(true);
  });
  it("max price: free passes, no price and over the limit do not", () => {
    const f = { maxPrice: 1000, hideComingSoon: false };
    expect([paid, free, noPrice, soon, item(8, "Pricey", { price: price(2000, 1001, 0) })].map((d) => passesLimits(d, f))).toEqual([true, true, false, false, false]);
  });
  it("hides coming soon only when asked", () => {
    expect(passesLimits(soon, { maxPrice: 0, hideComingSoon: true })).toBe(false);
    expect(passesLimits(paid, { maxPrice: 0, hideComingSoon: true })).toBe(true);
  });
  it("sanitizeCents turns invalid saved values into no limit", () => {
    expect([sanitizeCents(1500), sanitizeCents(0), sanitizeCents(-5), sanitizeCents(NaN), sanitizeCents("12"), sanitizeCents(null), sanitizeCents(10.4)]).toEqual([1500, 0, 0, 0, 0, 0, 10]);
  });
});

describe("needsSteamGame", () => {
  const kinds = ["dlc", "other", "edition", "game", "demo", "music"];
  it("from the scan: all but what works without the game", () => {
    expect(kinds.filter((kind) => needsSteamGame(item(1, "x", { kind }), true))).toEqual(["dlc", "other", "edition"]);
  });
  it("from the wishlist: only a DLC", () => {
    expect(kinds.filter((kind) => needsSteamGame(item(1, "x", { kind }), false))).toEqual(["dlc"]);
  });
});

describe("extra apps and covered passes", () => {
  const app = item(20, "Standard Edition", { kind: "other", price: price(1000, 1000, 0) });
  const game = item(21, "Game itself", { kind: "game", price: price(1000, 1000, 0) });
  const pass = item(22, "Season Pass", { price: price(9000, 1800, 80) });
  const list = [m(1, "G", paid), m(1, "G", app), m(1, "G", game), { ...m(1, "G", pass), coveredBy: ["Overrun", "Yetis"] }];

  it("hides games, demos, editions and covered passes by default and counts them", () => {
    const v = buildDlcView(list, DEFAULT_FILTERS, "name", new Set(), "en");
    expect(v.groups[0].items.map((d) => d.appid)).toEqual([1, 20]);
    expect(v.filteredOut).toBe(2);
    expect(v.hiddenCovered).toBe(1);
    const ed = buildDlcView([m(1, "G", item(23, "Standard Edition", { kind: "edition", price: price(100, 100, 0) }))], DEFAULT_FILTERS, "name", new Set(), "en");
    expect(ed.shown).toBe(0);
  });
  it("keeps unknown kinds visible", () => {
    const v = buildDlcView([m(1, "G", item(24, "Odd", { kind: "", price: price(100, 100, 0) }))], DEFAULT_FILTERS, "name", new Set(), "en");
    expect(v.shown).toBe(1);
  });
  it("leaves a shown covered pass out of the group's total, savings and best discount", () => {
    const v = buildDlcView([m(1, "G", paid), { ...m(1, "G", pass), coveredBy: ["A", "B"] }], { ...DEFAULT_FILTERS, showCovered: true }, "name", new Set(), "en");
    expect(v.groups[0].items).toHaveLength(2);
    expect(v.groups[0].total).toBe(1000);
    expect(v.groups[0].savings).toBe(0);
    expect(v.groups[0].bestDiscount).toBe(0);
  });
  it("shows them when asked, with the owned DLCs that cover the pass", () => {
    const v = buildDlcView(list, { ...DEFAULT_FILTERS, showApps: true, showCovered: true }, "name", new Set(), "en");
    expect(v.groups[0].items).toHaveLength(4);
    expect(v.groups[0].coveredBy.get(22)).toEqual(["Overrun", "Yetis"]);
    expect(v.groups[0].coveredBy.has(1)).toBe(false);
  });
  it("treats a missing coveredBy (older scan) as not covered", () => {
    const v = buildDlcView([m(1, "G", pass)], DEFAULT_FILTERS, "name", new Set(), "en");
    expect(v.shown).toBe(1);
  });
});

describe("sortItems", () => {
  it("sorts by discount, savings and price with name as tie-break", () => {
    const list = [paid, sale50, sale80, free, noPrice];
    expect(sortItems(list, "discount", "en").map((d) => d.appid)).toEqual([3, 2, 5, 4, 1]);
    expect(sortItems(list, "savings", "en").map((d) => d.appid)).toEqual([3, 2, 5, 4, 1]);
    // Free first, unpriced last.
    expect(sortItems(list, "price", "en").map((d) => d.appid)).toEqual([4, 1, 2, 3, 5]);
    expect(sortItems(list, "name", "en").map((d) => d.name)).toEqual(["Bundle only", "Free pack", "Paid", "Sale 50", "Sale 80"]);
  });
});

describe("buildDlcView", () => {
  const scan = [
    m(10, "Zeta", paid), m(10, "Zeta", sale80), m(10, "Zeta", sale80), // duplicate inside one game
    m(20, "Alpha", sale50), m(20, "Alpha", music), m(20, "Alpha", noPrice),
    m(30, "Hidden", free),
  ];
  it("groups by game, dedupes, counts filtered and hidden items", () => {
    const v = buildDlcView(scan, DEFAULT_FILTERS, "name", new Set([30]), "en");
    expect(v.groups.map((g) => g.name)).toEqual(["Alpha", "Zeta"]);
    expect(v.groups[1].items.map((d) => d.appid)).toEqual([1, 3]);
    expect(v.filteredOut).toBe(2); // music + no price
    expect(v.inHiddenGames).toBe(1);
    expect(v.shown).toBe(3);
  });
  it("sums totals and savings per group and orders groups by the sort key", () => {
    const v = buildDlcView(scan, DEFAULT_FILTERS, "discount", new Set(), "en");
    const zeta = v.groups.find((g) => g.appid === 10)!;
    expect(zeta.total).toBe(2000);
    expect(zeta.currency).toBe("BRL");
    expect(zeta.savings).toBe(4000);
    expect(zeta.bestDiscount).toBe(80);
    expect(v.groups[0].appid).toBe(10);
  });
  it("drops a game whose items are all filtered out", () => {
    const v = buildDlcView([m(40, "Only music", music)], DEFAULT_FILTERS, "name", new Set(), "en");
    expect(v.groups).toEqual([]);
    expect(v.filteredOut).toBe(1);
  });
});

describe("group details", () => {
  it("sorts groups by cheapest item, unpriced-only groups last", () => {
    const list = [m(1, "Only unpriced", noPrice), m(2, "Cheap", sale80), m(3, "Free", free), m(4, "Big", item(8, "Big", { price: price(500, 500, 0) }))];
    const v = buildDlcView(list, all, "price", new Set(), "en");
    expect(v.groups.map((g) => g.appid)).toEqual([3, 4, 2, 1]);
  });
  it("counts only hidden games present in the list", () => {
    const v = buildDlcView([m(1, "G", paid)], DEFAULT_FILTERS, "name", new Set([1, 999]), "en");
    expect(v.hiddenPresent).toBe(1);
    expect(v.inHiddenGames).toBe(1);
    expect(buildDlcView([m(1, "G", paid)], DEFAULT_FILTERS, "name", new Set([999]), "en").hiddenPresent).toBe(0);
  });
});

describe("parseAmount", () => {
  it("accepts comma or dot and treats empty/invalid/zero as no limit", () => {
    expect(parseAmount("0,50")).toBe(50);
    expect(parseAmount("1.99")).toBe(199);
    expect(parseAmount(" 12 ")).toBe(1200);
    expect(parseAmount("")).toBe(0);
    expect(parseAmount("0")).toBe(0);
    expect(parseAmount("0,")).toBe(0);
    expect(parseAmount("abc")).toBe(0);
    expect(parseAmount("-5")).toBe(0);
  });
});

describe("prefs", () => {
  beforeEach(() => localStorage.clear());
  it("round-trips and ignores unknown or wrongly typed keys", () => {
    savePref("k", { ...DEFAULT_FILTERS, minDiscount: 50, junk: 1 });
    expect(loadPref("k", DEFAULT_FILTERS)).toEqual({ ...DEFAULT_FILTERS, minDiscount: 50 });
    localStorage.setItem("k", JSON.stringify({ showMusic: "yes", maxPrice: 500 }));
    expect(loadPref("k", DEFAULT_FILTERS)).toEqual({ ...DEFAULT_FILTERS, maxPrice: 500 });
  });
  it("falls back on corrupt or non-object values", () => {
    localStorage.setItem("k", "{not json");
    expect(loadPref("k", DEFAULT_FILTERS)).toEqual(DEFAULT_FILTERS);
    localStorage.setItem("k", "[1,2]");
    expect(loadPref("k", DEFAULT_FILTERS)).toEqual(DEFAULT_FILTERS);
  });
});

describe("pass value", () => {
  const pass = item(50, "Season Pass", { price: price(8000, 8000, 0) });
  const a = item(51, "Alpha", { price: price(4000, 4000, 0) });
  const b = item(52, "Beta", { price: price(5000, 5000, 0) });
  const list = [{ ...m(1, "G", pass), includes: [51, 52] }, m(1, "G", a), m(1, "G", b)];
  it("compares the pass with its named DLCs and marks them", () => {
    const g = buildDlcView(list, DEFAULT_FILTERS, "name", new Set(), "en").groups[0];
    expect(g.passValues.get(50)).toMatchObject({ count: 2, separate: 9000, saving: 1000 });
    expect(g.includedIn.get(51)).toEqual(["Season Pass"]);
    expect(g.total).toBe(17000);
  });
  it("counts included items hidden by filters", () => {
    const g = buildDlcView(list, { ...DEFAULT_FILTERS, maxPrice: 4500 }, "name", new Set(), "en").groups[0];
    expect(g.items.map((d) => d.appid)).toEqual([51]);
    expect(g.passValues.size).toBe(0); // the pass itself is hidden
    const g2 = buildDlcView(list, { ...DEFAULT_FILTERS, maxPrice: 8000 }, "name", new Set(), "en").groups[0];
    expect(g2.items.map((d) => d.appid)).toEqual([51, 52, 50]);
    expect(g2.passValues.get(50)?.separate).toBe(9000);
  });
});

describe("buildDlcView outside Steam", () => {
  const list = [
    m(10, "Alpha", paid), m(10, "Alpha", sale50),
    m(20, "Zeta", sale80),
    m(30, "Mid", free),
  ];
  it("keeps only DLCs cheaper outside, biggest saving first, games by total saving", () => {
    const outside = new Map([[1, 100], [2, 400], [3, 450]]);
    const v = buildDlcView(list, all, "name", new Set(), "en", outside);
    expect(v.groups.map((g) => g.name)).toEqual(["Alpha", "Zeta"]);
    expect(v.groups[0].items.map((d) => d.appid)).toEqual([2, 1]);
    expect(v.groups[0].outsideSaving).toBe(500);
    expect(v.filteredOut).toBe(1);
    const small = buildDlcView(list, all, "name", new Set(), "en", new Map([[1, 100], [3, 450]]));
    expect(small.groups.map((g) => g.name)).toEqual(["Zeta", "Alpha"]);
  });
  it("shows nothing when no DLC is cheaper outside, and is unchanged without the map", () => {
    expect(buildDlcView(list, all, "name", new Set(), "en", new Map()).shown).toBe(0);
    expect(buildDlcView(list, all, "name", new Set(), "en").shown).toBe(4);
  });
});

describe("coming soon items", () => {
  const soon = item(7, "Soon", { comingSoon: true, release: { date: 1797778800, precision: "day" } });
  const preorder = item(8, "Preorder", { comingSoon: true, price: price(4800, 4800, 0), release: { date: 1797778800, precision: "day", preorder: true } });
  it("show by default despite having no price, and can be hidden", () => {
    expect(passes(soon, DEFAULT_FILTERS)).toBe(true);
    expect(passes(preorder, DEFAULT_FILTERS)).toBe(true);
    const hide = { ...DEFAULT_FILTERS, hideComingSoon: true };
    expect([soon, preorder, paid].map((d) => passes(d, hide))).toEqual([false, false, true]);
  });
  it("do not count in a game's totals", () => {
    const v = buildDlcView([m(1, "G", paid), m(1, "G", soon), m(1, "G", preorder)], DEFAULT_FILTERS, "name", new Set(), "en");
    expect(v.groups[0].items.map((d) => d.appid).sort()).toEqual([1, 7, 8]);
    expect(v.groups[0].total).toBe(1000);
    expect(v.groups[0].cheapest).toBe(1000);
  });
});
