import type { AppDetails, MissingDlc } from "./api";

/** How lists are ordered. "savings" = initial minus final price. */
export type SortKey = "name" | "discount" | "savings" | "price";
export const SORT_KEYS: SortKey[] = ["name", "discount", "savings", "price"];

export type Filters = {
  /** Show soundtracks (Store type "music"). */
  showMusic: boolean;
  /** Show items with no price that are not free (delisted, bundle-only, unreleased). */
  showNoPrice: boolean;
  /** Only items with an active discount of at least this many percent (0 = no limit). */
  minDiscount: number;
  /** Only items with a final price up to this many cents (0 = no limit). Free items always pass. */
  maxPrice: number;
};
export const DEFAULT_FILTERS: Filters = { showMusic: false, showNoPrice: false, minDiscount: 0, maxPrice: 0 };

/** Groups with more items than this start collapsed. */
export const COLLAPSE_OVER = 20;

export function discountOf(d: AppDetails): number {
  return d.price?.discountPercent ?? 0;
}
export function savingsOf(d: AppDetails): number {
  return d.price ? Math.max(0, d.price.initial - d.price.final) : 0;
}
export function isNoPrice(d: AppDetails): boolean {
  return !d.isFree && !d.price;
}

/** True when the item passes the filters. */
export function passes(d: AppDetails, f: Filters): boolean {
  if (!f.showMusic && d.kind === "music") return false;
  if (!f.showNoPrice && isNoPrice(d)) return false;
  if (f.minDiscount > 0 && discountOf(d) < f.minDiscount) return false;
  if (f.maxPrice > 0 && !d.isFree && (!d.price || d.price.final > f.maxPrice)) return false;
  return true;
}

function byName(a: AppDetails, b: AppDetails, locale: string): number {
  return a.name.localeCompare(b.name, locale);
}

/** Price used for ordering: free = 0, no price = Infinity (goes last). */
export function priceKey(d: AppDetails): number {
  return d.isFree ? 0 : d.price ? d.price.final : Number.POSITIVE_INFINITY;
}

/** Parses a user-typed amount ("12", "0,50", "1.99") into cents; empty or invalid gives 0 (no limit). */
export function parseAmount(text: string): number {
  const v = Number(text.trim().replace(",", "."));
  return Number.isFinite(v) && v > 0 ? Math.round(v * 100) : 0;
}

/** Orders items; ties fall back to name so the order is stable. */
export function sortItems<T extends AppDetails>(items: T[], key: SortKey, locale: string): T[] {
  const price = priceKey;
  const cmp: Record<SortKey, (a: T, b: T) => number> = {
    name: () => 0,
    discount: (a, b) => discountOf(b) - discountOf(a),
    savings: (a, b) => savingsOf(b) - savingsOf(a),
    // Unpriced items go last; Infinity - Infinity is NaN, so compare explicitly.
    price: (a, b) => (price(a) === price(b) ? 0 : price(a) < price(b) ? -1 : 1),
  };
  return [...items].sort((a, b) => cmp[key](a, b) || byName(a, b, locale));
}

export type GameGroup = {
  appid: number;
  name: string;
  /** Items left after filters, deduplicated by DLC appid, sorted. */
  items: AppDetails[];
  /** Sum of final prices of the priced items (cents) and their currency. */
  total: number;
  currency: string | null;
  bestDiscount: number;
  savings: number;
  /** Lowest price among visible items (free = 0); Infinity when none has a price. */
  cheapest: number;
  /** Items of this game before filters (deduplicated): a stable size for the collapse default. */
  size: number;
};

export type DlcView = {
  groups: GameGroup[];
  /** Items hidden by the filters (not counting hidden games). */
  filteredOut: number;
  /** Items belonging to hidden games. */
  inHiddenGames: number;
  /** Hidden games that are present in this list (stale ids from older scans are not counted). */
  hiddenPresent: number;
  /** Visible item count. */
  shown: number;
};

/** Builds the grouped, filtered and sorted view of a scan result. */
export function buildDlcView(
  list: MissingDlc[],
  f: Filters,
  sort: SortKey,
  hiddenGames: ReadonlySet<number>,
  locale: string,
): DlcView {
  const byGame = new Map<number, { name: string; items: Map<number, AppDetails> }>();
  const sizes = new Map<number, number>();
  const hiddenSeen = new Set<number>();
  let filteredOut = 0;
  let inHiddenGames = 0;
  const seen = new Set<string>();
  for (const m of list) {
    // The Store can list the same DLC twice under one game; count it once.
    const k = `${m.gameAppid}:${m.dlc.appid}`;
    if (seen.has(k)) continue;
    seen.add(k);
    if (hiddenGames.has(m.gameAppid)) { inHiddenGames++; hiddenSeen.add(m.gameAppid); continue; }
    sizes.set(m.gameAppid, (sizes.get(m.gameAppid) ?? 0) + 1);
    if (!passes(m.dlc, f)) { filteredOut++; continue; }
    const g = byGame.get(m.gameAppid) ?? { name: m.gameName, items: new Map() };
    g.items.set(m.dlc.appid, m.dlc);
    byGame.set(m.gameAppid, g);
  }
  const groups: GameGroup[] = [...byGame.entries()].map(([appid, g]) => {
    const items = sortItems([...g.items.values()], sort, locale);
    const priced = items.filter((d) => d.price && !d.isFree);
    return {
      appid,
      name: g.name,
      items,
      total: priced.reduce((s, d) => s + (d.price?.final ?? 0), 0),
      currency: priced[0]?.price?.currency ?? null,
      bestDiscount: Math.max(0, ...items.map(discountOf)),
      savings: items.reduce((s, d) => s + savingsOf(d), 0),
      cheapest: Math.min(...items.map(priceKey)),
      size: sizes.get(appid) ?? items.length,
    };
  });
  const groupCmp: Record<SortKey, (a: GameGroup, b: GameGroup) => number> = {
    name: () => 0,
    discount: (a, b) => b.bestDiscount - a.bestDiscount,
    savings: (a, b) => b.savings - a.savings,
    // Cheapest item first; games with no priced item go last (explicit compare: Infinity - Infinity is NaN).
    price: (a, b) => (a.cheapest === b.cheapest ? 0 : a.cheapest < b.cheapest ? -1 : 1),
  };
  groups.sort((a, b) => groupCmp[sort](a, b) || a.name.localeCompare(b.name, locale));
  return { groups, filteredOut, inHiddenGames, hiddenPresent: hiddenSeen.size, shown: groups.reduce((s, g) => s + g.items.length, 0) };
}

/** Reads a JSON value from localStorage; any failure (missing, corrupt, storage blocked) gives the fallback. */
export function loadPref<T extends object>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(key);
    const parsed: unknown = raw === null ? null : JSON.parse(raw);
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) return fallback;
    // Only keys the fallback knows, with the same type: a stale or edited value can't break the UI.
    const out = { ...fallback };
    for (const k of Object.keys(fallback) as (keyof T)[]) {
      const v = (parsed as T)[k];
      if (v !== undefined && typeof v === typeof fallback[k]) out[k] = v;
    }
    return out;
  } catch {
    return fallback;
  }
}
export function savePref(key: string, value: unknown): void {
  try { localStorage.setItem(key, JSON.stringify(value)); } catch { /* storage blocked: keep in memory only */ }
}
