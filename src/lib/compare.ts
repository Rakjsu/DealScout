import { invoke } from "@tauri-apps/api/core";
import type { AppDetails } from "./api";
import type { ErrorInfo } from "./errors";

/** Amounts are in cents of `currency`. */
export type Money = { amount: number; currency: string };
export type Deal = {
  shopId: number; shop: string; price: Money; regular: Money; cut: number;
  voucher: string | null; storeLow: Money | null; url: string;
};
export type ItadPrices = {
  deals: Deal[]; historyLow: Money | null;
  // Augmented Steam (temporary, remove when the ITAD key exists — item 66): set only when the data came via that source.
  /** "augmented" when this came via Augmented Steam (unofficial) instead of the ITAD API. */
  via?: string | null;
  /** The game's IsThereAnyDeal page (known via Augmented Steam). */
  infoUrl?: string | null;
  /** Store and date (Unix seconds) of `historyLow` (known via Augmented Steam). */
  historyLowShop?: string | null; historyLowAt?: number | null;
};
export type GgPrices = {
  title: string; url: string; currency: string;
  currentRetail: number | null; currentKeyshops: number | null;
  historicalRetail: number | null; historicalKeyshops: number | null;
};
export type Comparison = {
  gg: GgPrices | null; itad: ItadPrices | null;
  /** Unix seconds when each source's data was fetched; null when unknown. */
  ggFetchedAt?: number | null; itadFetchedAt?: number | null;
};
export type CompareResult = {
  items: Record<string, Comparison>;
  /** True when the IsThereAnyDeal slot is filled: by the owner's key, or by Augmented Steam. */
  hasGgdealsKey: boolean; hasItadKey: boolean;
  ggdealsError: ErrorInfo | null; itadError: ErrorInfo | null;
  // Augmented Steam (temporary, remove when the ITAD key exists — item 66)
  viaAugmented?: boolean;
};

/** `fresh`: ignore the caches of GG.deals and IsThereAnyDeal for these ids. */
export const comparePrices = (ids: number[], fresh = false) => invoke<CompareResult>("compare_prices", { ids, fresh });

/** When the shown prices were fetched: the oldest of the sources that answered (null = unknown). */
export function fetchedAtOf(c: Comparison | undefined): number | null {
  const t = [c?.ggFetchedAt, c?.itadFetchedAt].filter((x): x is number => typeof x === "number");
  return t.length ? Math.min(...t) : null;
}

/** Cheapest official-store price from both sources (same currency only: never mixes currencies). */
export function bestOfficial(c: Comparison | undefined): Money | null {
  if (!c) return null;
  const all: Money[] = [];
  if (c.gg && c.gg.currentRetail != null) all.push({ amount: c.gg.currentRetail, currency: c.gg.currency });
  for (const d of c.itad?.deals ?? []) all.push(d.price);
  if (all.length === 0) return null;
  const cur = all[0].currency;
  return all.filter((m) => m.currency === cur).reduce((a, b) => (b.amount < a.amount ? b : a));
}

// Augmented Steam (temporary, remove when the ITAD key exists — item 66)
/** The all-time low an IsThereAnyDeal-shaped answer carries, with its store and date (Unix seconds) when known. */
export function lowDetail(i: ItadPrices | null | undefined): { low: Money; shop: string | null; at: number | null } | null {
  if (!i?.historyLow) return null;
  return { low: i.historyLow, shop: i.historyLowShop ?? null, at: i.historyLowAt ?? null };
}

/** Cheapest key-reseller price (GG.deals only). */
export function bestKeyshop(c: Comparison | undefined): Money | null {
  if (!c?.gg || c.gg.currentKeyshops == null) return null;
  return { amount: c.gg.currentKeyshops, currency: c.gg.currency };
}

/** Lowest official-store price ever (GG.deals), as already cached: no network call. */
export type HistoryLow = { amount: number; currency: string };
export const historyLows = () => invoke<Record<string, HistoryLow>>("history_lows");

/** "Near the low": up to this fraction above it. */
export const NEAR_LOW = 0.1;
export type LowMark = "low" | "near" | null;

/**
 * Whether a Steam price on sale is at (or near) its lowest ever. Items not on sale are never
 * marked: a game never discounted has its full price as its "lowest", which is no deal.
 */
export function lowMark(d: AppDetails, low: HistoryLow | undefined): LowMark {
  const p = d.price;
  if (!p || !low || p.discountPercent <= 0 || p.currency !== low.currency || low.amount <= 0) return null;
  if (p.final <= low.amount) return "low";
  if (p.final <= low.amount * (1 + NEAR_LOW)) return "near";
  return null;
}

/** How much cheaper the best official store is than Steam now (same currency only). */
export function savingVsSteam(d: AppDetails, best: Money | null): { amount: number; percent: number } | null {
  const p = d.price;
  if (!p || !best || best.currency !== p.currency || p.final <= 0) return null;
  const diff = p.final - best.amount;
  if (diff <= 0) return null;
  return { amount: diff, percent: Math.round((diff * 100) / p.final) };
}

/**
 * Saving (cents) of the best official store over Steam, by item, for the items whose comparison
 * is known and beats Steam. Items not compared, or with no cheaper store, are left out.
 */
export function outsideSavings(items: Iterable<AppDetails>, results: ReadonlyMap<number, CompareResult>): Map<number, number> {
  const out = new Map<number, number>();
  for (const d of items) {
    const s = savingVsSteam(d, bestOfficial(results.get(d.appid)?.items[d.appid]));
    if (s) out.set(d.appid, s.amount);
  }
  return out;
}
