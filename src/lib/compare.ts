import { invoke } from "@tauri-apps/api/core";
import type { AppDetails } from "./api";
import type { ErrorInfo } from "./errors";

/** Amounts are in cents of `currency`. */
export type Money = { amount: number; currency: string };
export type Deal = {
  shopId: number; shop: string; price: Money; regular: Money; cut: number;
  voucher: string | null; storeLow: Money | null; url: string;
  /** Where the key activates, as the source names it ("Steam", "Epic", "Drm Free"…). Absent in answers cached before it was kept. */
  drm?: string[];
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
  /** Seconds a stored answer counts as fresh (the backend's cache time); absent = 6 hours (item 111). */
  freshSecs?: number;
};

/** `fresh`: ignore the caches of GG.deals and IsThereAnyDeal for these ids. */
export const comparePrices = (ids: number[], fresh = false) => invoke<CompareResult>("compare_prices", { ids, fresh });

/** Matches the backend's cache time (PRICE_TTL); used when an answer carries no number. */
export const DEFAULT_FRESH_SECS = 6 * 3600;

/** When the shown prices were fetched: the oldest of the sources that answered (null = unknown). */
export function fetchedAtOf(c: Comparison | undefined): number | null {
  const t = [c?.ggFetchedAt, c?.itadFetchedAt].filter((x): x is number => typeof x === "number");
  return t.length ? Math.min(...t) : null;
}

/** Largest extra cost (percent) of buying outside Steam the setting accepts; step 0.5. */
export const EXTRA_COST_MAX = 20;
export const EXTRA_COST_STEP = 0.5;

/**
 * What an amount (cents) really costs outside Steam: plus the user's extra cost in percent (IOF,
 * card exchange margin), rounded to the cent. The ONE place doing this sum in the front (the Rust
 * twin is `outside_price` in watch.rs, same rounding). Steam prices never go through it.
 */
export function outsidePrice(amount: number, extraPct: number): number {
  return Math.floor((amount * (1000 + Math.round(extraPct * 10)) + 500) / 1000);
}

/** `m` with the extra cost applied (null stays null); extraPct 0 returns it unchanged. */
export function withExtra(m: Money | null, extraPct: number): Money | null {
  return m && extraPct > 0 ? { amount: outsidePrice(m.amount, extraPct), currency: m.currency } : m;
}

/** IsThereAnyDeal's shop id for Steam. */
export const ITAD_STEAM_SHOP_ID = 61;

/**
 * Cheapest official-store price from both sources (same currency only: never mixes currencies),
 * with the extra cost of paying outside Steam applied (`extraPct`, default 0 = the store price).
 * `steamOnly`: the item needs the Steam game (needsSteamGame), so a key for elsewhere is no price for it.
 */
export function bestOfficial(c: Comparison | undefined, steamOnly: boolean, extraPct = 0): Money | null {
  return withExtra(pickOfficial(c, steamOnly)?.price ?? null, extraPct);
}

/** An official price with when its source fetched it (Unix seconds; null = unknown). */
type Offer = { price: Money; at: number | null };

const samePrice = (a: Money, b: Money) => a.amount === b.amount && a.currency === b.currency;

/**
 * The official offers a price may come from: GG.deals' and the named stores'. Steam's own offer (ITAD
 * lists it too) is not "outside": it never gets the extra cost nor wins the column. With `steamOnly`,
 * named stores that do not activate on Steam are out, and so is a GG.deals price that is only theirs.
 */
function officialOffers(c: Comparison, steamOnly: boolean): { gg: Money | null; named: Deal[] } {
  const gg = c.gg && c.gg.currentRetail != null ? { amount: c.gg.currentRetail, currency: c.gg.currency } : null;
  const all = (c.itad?.deals ?? []).filter((d) => d.shopId !== ITAD_STEAM_SHOP_ID);
  if (!steamOnly) return { gg, named: all };
  const named = all.filter((d) => !missesSteam(d));
  // GG.deals names no store: at exactly a left-out price, with no usable store there, it is that same offer.
  const theirs = !!gg && !named.some((d) => samePrice(d.price, gg)) && all.some((d) => samePrice(d.price, gg));
  return { gg: theirs ? null : gg, named };
}

/** The winning official offer (the ONE choice behind both the price shown and its age). On a tie the newer source wins. */
function pickOfficial(c: Comparison | undefined, steamOnly: boolean): Offer | null {
  if (!c) return null;
  // The currency is settled before anything is left out, so leaving offers out never switches it.
  const every = officialOffers(c, false);
  const cur = every.gg?.currency ?? every.named[0]?.price.currency;
  const { gg, named } = officialOffers(c, steamOnly);
  const all: Offer[] = named.map((d) => ({ price: d.price, at: c.itadFetchedAt ?? null }));
  if (gg) all.unshift({ price: gg, at: c.ggFetchedAt ?? null });
  const same = all.filter((o) => o.price.currency === cur);
  if (same.length === 0) return null;
  const newer = (a: Offer, b: Offer) => (b.at ?? -1) > (a.at ?? -1);
  return same.reduce((a, b) => (b.price.amount < a.price.amount || (b.price.amount === a.price.amount && newer(a, b)) ? b : a));
}

/** When the source of the shown official price fetched it: undefined = no official price, null = date unknown. */
export function officialFetchedAt(c: Comparison | undefined, steamOnly: boolean): number | null | undefined {
  const o = pickOfficial(c, steamOnly);
  return o ? o.at : undefined;
}

/** Where a store's key activates: on Steam, somewhere else (`on`), or nowhere in particular (DRM free). */
export type KeyInfo = { key: "steam" | "other" | "none" | null; on: string | null };

/** Reads an offer's `drm` names; `key` null = the source did not say. */
export function keyInfo(drm: readonly string[] | undefined): KeyInfo {
  const names = drm ?? [];
  if (names.length === 0) return { key: null, on: null };
  if (names.some((n) => n.toLowerCase() === "steam")) return { key: "steam", on: null };
  const other = names.filter((n) => n.toLowerCase() !== "drm free");
  return other.length ? { key: "other", on: other.join(", ") } : { key: "none", on: null };
}

/**
 * First-party stores (IsThereAnyDeal shop ids) that only sell for their own platform but sometimes
 * come with no `drm` names: Epic, GOG (DRM free), Microsoft, EA and Ubisoft.
 */
const FIRST_PARTY_DRM: Record<number, string> = { 16: "Epic", 35: "Drm Free", 48: "Microsoft Store", 52: "EA App", 62: "Ubisoft Store" };

/** Where this offer's key activates: what the source names, else what its first-party store sells. Every reader of an offer goes through here. */
export function offerKey(d: Pick<Deal, "shopId" | "drm">): KeyInfo {
  if (d.drm?.length) return keyInfo(d.drm);
  const own = FIRST_PARTY_DRM[d.shopId];
  return keyInfo(own ? [own] : []);
}

/** A key from this store never reaches the game on Steam. Unknown still counts. */
function missesSteam(d: Deal): boolean {
  const { key } = offerKey(d);
  return key === "other" || key === "none";
}

/** Who sells at the shown official price: a named store, or only GG.deals (which does not say which store). Links are https or null. */
export type OutsideOffer = ({ shop: string; url: string | null; voucher: string | null } & KeyInfo) | { gg: string | null };

const httpsUrl = (url: string | undefined) => (url && /^https:\/\//i.test(url) ? url : null);

/**
 * The offer behind the official price shown (the winner of `bestOfficial`, without the extra cost).
 * Any usable non-Steam IsThereAnyDeal offer with that same price and currency names the store, preferring
 * one that activates on Steam. Not when GG.deals has that price too and its answer is newer by more
 * than the cache time: the offer is then an old copy (its source is failing), and its store and
 * coupon may be gone while the row shows a fresh price. Null when there is no official price.
 */
export function outsideOffer(c: Comparison | undefined, steamOnly: boolean): OutsideOffer | null {
  const best = pickOfficial(c, steamOnly)?.price;
  if (!best) return null;
  const same = officialOffers(c!, steamOnly).named.filter((d) => samePrice(d.price, best));
  const d = same.find((x) => offerKey(x).key === "steam") ?? same[0];
  const { gg, ggFetchedAt: ggAt, itadFetchedAt: itadAt } = c!;
  const ggTies = gg?.currentRetail === best.amount && gg.currency === best.currency;
  const oldCopy = ggTies && ggAt != null && itadAt != null && ggAt - itadAt > DEFAULT_FRESH_SECS;
  // No offer has this price: the winner can only be GG.deals.
  if (!d || oldCopy) return { gg: httpsUrl(gg?.url) };
  return { shop: d.shop, url: httpsUrl(d.url), voucher: d.voucher, ...offerKey(d) };
}

/** A store whose price does not count for this item, named so the row can say why there is no saving. */
export type LeftOutOffer = { shop: string; url: string | null; voucher: string | null; price: Money } & KeyInfo;

/**
 * For an item that needs the Steam game: the cheapest offer left out of the price that would have
 * beaten Steam (extra cost counted); null when there is none. The price is the store's own.
 */
export function leftOutOffer(c: Comparison | undefined, item: AppDetails, extraPct: number): LeftOutOffer | null {
  const cheaper = (c?.itad?.deals ?? []).filter((d) =>
    d.shopId !== ITAD_STEAM_SHOP_ID && missesSteam(d) && savingVsSteam(item, withExtra(d.price, extraPct)));
  if (cheaper.length === 0) return null;
  const d = cheaper.reduce((a, b) => (b.price.amount < a.price.amount ? b : a));
  return { shop: d.shop, url: httpsUrl(d.url), voucher: d.voucher, price: d.price, ...offerKey(d) };
}

// Augmented Steam (temporary, remove when the ITAD key exists — item 66)
/** The all-time low an IsThereAnyDeal-shaped answer carries, with its store and date (Unix seconds) when known. */
export function lowDetail(i: ItadPrices | null | undefined): { low: Money; shop: string | null; at: number | null } | null {
  if (!i?.historyLow) return null;
  return { low: i.historyLow, shop: i.historyLowShop ?? null, at: i.historyLowAt ?? null };
}

/** Cheapest key-reseller price (GG.deals only), with the extra cost applied like bestOfficial. */
export function bestKeyshop(c: Comparison | undefined, extraPct = 0): Money | null {
  if (!c?.gg || c.gg.currentKeyshops == null) return null;
  return withExtra({ amount: c.gg.currentKeyshops, currency: c.gg.currency }, extraPct);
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

/** How much cheaper the best official store is than Steam now (same currency only). `best` already carries the extra cost (bestOfficial with extraPct). */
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
 * `steamOnly` says which items need the Steam game (see bestOfficial).
 */
export function outsideSavings<T extends AppDetails>(items: Iterable<T>, results: ReadonlyMap<number, CompareResult>, steamOnly: (d: T) => boolean, extraPct = 0): Map<number, number> {
  const out = new Map<number, number>();
  for (const d of items) {
    const s = savingVsSteam(d, bestOfficial(results.get(d.appid)?.items[d.appid], steamOnly(d), extraPct));
    if (s) out.set(d.appid, s.amount);
  }
  return out;
}
