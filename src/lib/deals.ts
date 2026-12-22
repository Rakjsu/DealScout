import { invoke } from "@tauri-apps/api/core";
import type { AppDetails, BuyingEntry } from "./api";
import { discountOf, sortItems, type SortKey } from "./dlcView";
import { lowMark, type HistoryLow } from "./compare";

/**
 * An item on sale: from the wishlist (gameName null) or a missing DLC of gameName.
 * includes: the DLCs a pass names; covered: a pass the user's DLCs already cover; needsBase: a wishlist DLC whose
 * base game the user may not own; priority: Steam's wishlist order (0 = none). All absent in older answers.
 */
export type BestDeal = AppDetails & { gameName: string | null; gameAppid: number | null; includes?: number[]; covered?: boolean; needsBase?: boolean; priority?: number };
/** hasLists: a wishlist or scan was saved, so an empty list means nothing is on sale now. buying: the "I will buy" list and where each item stands. */
export type BestDealsAnswer = { deals: BestDeal[]; hasLists: boolean; buying?: BuyingEntry[] };
export const bestDeals = () => invoke<BestDealsAnswer>("best_deals");

export type DealSource = "all" | "wishlist" | "dlc";
export const DEAL_SOURCES: DealSource[] = ["all", "wishlist", "dlc"];
export type DealFilters = {
  sort: SortKey; source: DealSource; minDiscount: number; maxPrice: number; onlyLow: boolean; showMusic: boolean;
  /** Take muted items out of the list (shown with a badge when off). */
  hideMuted: boolean;
  /** Needs "Compare all": only items an official store outside Steam sells for less than Steam now. */
  onlyOutside: boolean;
  /** Needs "Compare all": biggest saving outside Steam first. */
  byOutside: boolean;
};
export const DEFAULT_DEAL_FILTERS: DealFilters = {
  sort: "discount", source: "all", minDiscount: 0, maxPrice: 0, onlyLow: false, showMusic: false, hideMuted: true, onlyOutside: false, byOutside: false,
};

/**
 * The deals that pass the filters, sorted. `outside` = saving outside Steam by appid (see
 * outsideSavings); null before any comparison, when the two outside options do nothing.
 */
export function viewDeals(
  deals: BestDeal[], f: DealFilters, lows: Map<number, HistoryLow>, locale: string,
  outside: ReadonlyMap<number, number> | null = null,
): BestDeal[] {
  const list = sortItems(
    deals.filter((d) =>
      (f.source === "all" || (f.source === "wishlist") === (d.gameName === null)) &&
      (f.showMusic || d.kind !== "music") &&
      discountOf(d) >= f.minDiscount &&
      (f.maxPrice === 0 || (d.price?.final ?? 0) <= f.maxPrice) &&
      (!f.onlyLow || lowMark(d, lows.get(d.appid)) !== null) &&
      (!outside || !f.onlyOutside || outside.has(d.appid))),
    f.sort, locale,
  );
  // Stable: items with the same saving (or none) keep the chosen order.
  return outside && f.byOutside ? [...list].sort((a, b) => (outside.get(b.appid) ?? 0) - (outside.get(a.appid) ?? 0)) : list;
}

/** Appids to compare in one run: what is on screen first, in that order, then the rest, once each and at most `max`. */
export function compareOrder(shown: readonly { appid: number }[], all: readonly { appid: number }[], max: number): number[] {
  return [...new Set([...shown, ...all].map((d) => d.appid))].slice(0, max);
}
