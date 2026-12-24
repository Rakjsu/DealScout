import type { AppDetails, MissingDlc } from "./api";
import { passValue, type PassValue } from "./passValue";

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
  /** Show games/demos/other apps that a game lists among its DLCs (not real DLCs). */
  showApps: boolean;
  /** Show season passes/upgrades already covered by DLCs you own. */
  showCovered: boolean;
  /** Hide items not released yet ("coming soon"); shown by default. */
  hideComingSoon: boolean;
};
export const DEFAULT_FILTERS: Filters = {
  showMusic: false, showNoPrice: false, minDiscount: 0, maxPrice: 0, showApps: false, showCovered: false, hideComingSoon: false,
};

/** A game, demo or other app listed among a game's DLCs: not a DLC you can add to the game. */
export function isExtraApp(d: AppDetails): boolean {
  // Only kinds known not to be DLC: an unknown or missing kind stays visible.
  return d.kind === "game" || d.kind === "demo" || d.kind === "edition";
}

/**
 * Bought at a store that does not activate on Steam, is it useless for the game the user has there?
 * Yes for a DLC and for what a scan lists among a game's DLCs (`fromScan`), unknown kinds and editions
 * included; not for a game, demo or soundtrack, which work without that game.
 */
export function needsSteamGame(d: AppDetails, fromScan: boolean): boolean {
  return d.kind === "dlc" || (fromScan && d.kind !== "game" && d.kind !== "demo" && d.kind !== "music");
}

export function discountOf(d: AppDetails): number {
  return d.price?.discountPercent ?? 0;
}
export function savingsOf(d: AppDetails): number {
  return d.price ? Math.max(0, d.price.initial - d.price.final) : 0;
}
export function isComingSoon(d: AppDetails): boolean {
  return d.comingSoon === true;
}
/** Not for sale and not simply unreleased: those have their own "coming soon" badge. */
export function isNoPrice(d: AppDetails): boolean {
  return !d.isFree && !d.price && !isComingSoon(d);
}

/**
 * The "max price" and "hide coming soon" rules shared by every list that offers them (DLCs, wishlist).
 * Free items always pass the price limit; an item with no price never does when a limit is set.
 */
export function passesLimits(d: AppDetails, f: Pick<Filters, "maxPrice" | "hideComingSoon">): boolean {
  if (f.hideComingSoon && isComingSoon(d)) return false;
  if (f.maxPrice > 0 && !d.isFree && (!d.price || d.price.final > f.maxPrice)) return false;
  return true;
}

/** A saved price limit in cents: anything but a positive whole number (stale or edited value) means no limit. */
export function sanitizeCents(v: unknown): number {
  return typeof v === "number" && Number.isFinite(v) && v > 0 ? Math.round(v) : 0;
}

/** True when the item passes the filters. */
export function passes(d: AppDetails, f: Filters): boolean {
  if (!f.showMusic && d.kind === "music") return false;
  if (!f.showApps && isExtraApp(d)) return false;
  if (!f.showNoPrice && isNoPrice(d)) return false;
  if (f.minDiscount > 0 && discountOf(d) < f.minDiscount) return false;
  return passesLimits(d, f);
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
  /** Owned DLCs covering each item that is an already-covered pass, by DLC appid. */
  coveredBy: Map<number, string[]>;
  /** Price of each shown pass vs its named DLCs bought separately, by pass appid. */
  passValues: Map<number, PassValue>;
  /** Names of the shown passes that include each DLC, by DLC appid. */
  includedIn: Map<number, string[]>;
  /** Items left after filters, deduplicated by DLC appid, sorted. */
  items: AppDetails[];
  /** Sum of final prices of the priced items (cents) and their currency. */
  total: number;
  currency: string | null;
  bestDiscount: number;
  savings: number;
  /** Lowest price among visible items (free = 0); Infinity when none has a price. */
  cheapest: number;
  /** Sum of the savings outside Steam of the shown items (cents); 0 without the outside view. */
  outsideSaving: number;
};

export type DlcView = {
  groups: GameGroup[];
  /** Items hidden by the filters (not counting hidden games). */
  filteredOut: number;
  /** Items belonging to hidden games. */
  inHiddenGames: number;
  /** Part of filteredOut: season passes hidden because DLCs you own seem to cover them. */
  hiddenCovered: number;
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
  /**
   * Saving outside Steam by DLC appid (see outsideSavings). When given, only DLCs in it are
   * shown, ordered by saving (biggest first), and games by their total saving.
   */
  outside: ReadonlyMap<number, number> | null = null,
): DlcView {
  const byGame = new Map<number, { name: string; items: Map<number, AppDetails>; covered: Map<number, string[]> }>();
  // Every scanned item of a visible game, filtered or not: pass sums do not depend on the filters.
  const full = new Map<number, Map<number, MissingDlc>>();
  const hiddenSeen = new Set<number>();
  let filteredOut = 0;
  let hiddenCovered = 0;
  let inHiddenGames = 0;
  const seen = new Set<string>();
  for (const m of list) {
    // The Store can list the same DLC twice under one game; count it once.
    const k = `${m.gameAppid}:${m.dlc.appid}`;
    if (seen.has(k)) continue;
    seen.add(k);
    if (hiddenGames.has(m.gameAppid)) { inHiddenGames++; hiddenSeen.add(m.gameAppid); continue; }
    const all = full.get(m.gameAppid) ?? new Map<number, MissingDlc>();
    all.set(m.dlc.appid, m);
    full.set(m.gameAppid, all);
    const covered = m.coveredBy ?? [];
    if (passes(m.dlc, f) && !f.showCovered && covered.length > 0) { filteredOut++; hiddenCovered++; continue; }
    if (!passes(m.dlc, f) || (outside && !outside.has(m.dlc.appid))) { filteredOut++; continue; }
    const g = byGame.get(m.gameAppid) ?? { name: m.gameName, items: new Map(), covered: new Map() };
    g.items.set(m.dlc.appid, m.dlc);
    if (covered.length > 0) g.covered.set(m.dlc.appid, covered);
    byGame.set(m.gameAppid, g);
  }
  const groups: GameGroup[] = [...byGame.entries()].map(([appid, g]) => {
    const sorted = sortItems([...g.items.values()], sort, locale);
    // Biggest saving outside Steam first; the stable sort keeps the chosen order for ties.
    const items = outside ? sorted.sort((a, b) => (outside.get(b.appid) ?? 0) - (outside.get(a.appid) ?? 0)) : sorted;
    // Totals and sorting count only what you would buy: a shown covered pass is not.
    const passValues = new Map<number, PassValue>();
    const includedIn = new Map<number, string[]>();
    const all = full.get(appid);
    for (const d of items) {
      const inc = all?.get(d.appid)?.includes ?? [];
      if (g.covered.has(d.appid) || inc.length === 0) continue;
      const parts = inc.flatMap((id) => all?.get(id)?.dlc ?? []);
      const v = passValue(d, parts);
      if (!v) continue;
      passValues.set(d.appid, v);
      for (const id of inc) includedIn.set(id, [...(includedIn.get(id) ?? []), d.name]);
    }
    // An unreleased item (even a pre-order) is not part of what it costs to complete the game now.
    const counted = items.filter((d) => !g.covered.has(d.appid) && !isComingSoon(d));
    const priced = counted.filter((d) => d.price && !d.isFree);
    return {
      appid,
      name: g.name,
      coveredBy: g.covered,
      passValues,
      includedIn,
      items,
      total: priced.reduce((s, d) => s + (d.price?.final ?? 0), 0),
      currency: priced[0]?.price?.currency ?? null,
      bestDiscount: Math.max(0, ...counted.map(discountOf)),
      savings: counted.reduce((s, d) => s + savingsOf(d), 0),
      cheapest: Math.min(...counted.map(priceKey)),
      outsideSaving: outside ? items.reduce((s, d) => s + (outside.get(d.appid) ?? 0), 0) : 0,
    };
  });
  const groupCmp: Record<SortKey, (a: GameGroup, b: GameGroup) => number> = {
    name: () => 0,
    discount: (a, b) => b.bestDiscount - a.bestDiscount,
    savings: (a, b) => b.savings - a.savings,
    // Cheapest item first; games with no priced item go last (explicit compare: Infinity - Infinity is NaN).
    price: (a, b) => (a.cheapest === b.cheapest ? 0 : a.cheapest < b.cheapest ? -1 : 1),
  };
  const cmpGroups = outside ? (a: GameGroup, b: GameGroup) => b.outsideSaving - a.outsideSaving : groupCmp[sort];
  groups.sort((a, b) => cmpGroups(a, b) || a.name.localeCompare(b.name, locale));
  return { groups, filteredOut, hiddenCovered, inHiddenGames, hiddenPresent: hiddenSeen.size, shown: groups.reduce((s, g) => s + g.items.length, 0) };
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
