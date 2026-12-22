import { describe, it, expect } from "vitest";
import { entryMap, isWishSortKey, newerSavedList, sortWishlist } from "./wishlistOrder";
import type { AppDetails, WishlistEntry } from "./api";

const item = (appid: number, name: string) => ({ appid, name, price: null }) as unknown as AppDetails;
const items = [item(1, "Alpha"), item(2, "Bravo"), item(3, "Charlie"), item(4, "Delta")];
const entries: WishlistEntry[] = [
  { appid: 1, priority: 3, dateAdded: 300 },
  { appid: 2, priority: 1, dateAdded: 0 },
  { appid: 3, priority: 0, dateAdded: 100 },
  // 4 has no entry (an item the saved list did not carry).
];
const names = (l: AppDetails[]) => l.map((d) => d.name);

describe("sortWishlist", () => {
  it("Steam order: priority ascending, unordered last by name", () => {
    expect(names(sortWishlist(items, entryMap(entries), "steamOrder", "en"))).toEqual(["Bravo", "Alpha", "Charlie", "Delta"]);
  });
  it("waiting longest: oldest date first, unknown date last", () => {
    expect(names(sortWishlist(items, entryMap(entries), "oldest", "en"))).toEqual(["Charlie", "Alpha", "Bravo", "Delta"]);
  });
  it("a list saved before the order existed keeps a stable name order", () => {
    expect(names(sortWishlist(items, entryMap(undefined), "steamOrder", "en"))).toEqual(["Alpha", "Bravo", "Charlie", "Delta"]);
    expect(names(sortWishlist(items, entryMap(undefined), "oldest", "en"))).toEqual(["Alpha", "Bravo", "Charlie", "Delta"]);
  });
  it("the other keys still work and do not touch the input", () => {
    const copy = [...items];
    expect(names(sortWishlist(items, entryMap(entries), "name", "en"))).toEqual(["Alpha", "Bravo", "Charlie", "Delta"]);
    expect(items).toEqual(copy);
  });
  it("knows its keys", () => {
    expect(isWishSortKey("steamOrder") && isWishSortKey("oldest") && isWishSortKey("price")).toBe(true);
    expect(isWishSortKey("nope")).toBe(false);
  });
});

describe("newerSavedList", () => {
  it("takes only a newer copy while nothing is loading", () => {
    expect(newerSavedList({ savedAt: 10 }, { loading: false, savedAt: 5 })).toBe(true);
    expect(newerSavedList({ savedAt: 5 }, { loading: false, savedAt: 5 })).toBe(false);
    expect(newerSavedList({ savedAt: 3 }, { loading: false, savedAt: 5 })).toBe(false);
    expect(newerSavedList({ savedAt: 10 }, { loading: true, savedAt: 5 })).toBe(false);
    expect(newerSavedList(null, { loading: false, savedAt: 5 })).toBe(false);
  });
});
