import type { Buying, BuyingEntry, BuyState } from "./api";
import { lowMark, type HistoryLow } from "./compare";
import type { BestDeal } from "./deals";

/** The most items the backend keeps in the "I will buy" list. */
export const MAX_BUYING = 2000;

/** What a mark remembers about an item (the rest comes from the deal itself). */
export type MarkItem = Pick<Buying, "appid" | "name" | "dlc">;

export function markOf(d: Pick<BestDeal, "appid" | "name" | "gameName">): MarkItem {
  return { appid: d.appid, name: d.name, dlc: d.gameName !== null };
}

/** Marks an item by hand (keeps its place when it is already in the list), or takes it out. */
export function setMark(list: readonly Buying[], item: MarkItem, on: boolean): Buying[] {
  if (!on) return list.filter((m) => m.appid !== item.appid);
  const entry: Buying = { appid: item.appid, name: item.name, dlc: item.dlc, auto: false };
  return list.some((m) => m.appid === item.appid) ? list.map((m) => (m.appid === item.appid ? entry : m)) : [...list, entry];
}

/** "Mark all shown": every item becomes a mark made by hand; marks of other items stay. */
export function markAll(list: readonly Buying[], items: readonly MarkItem[]): Buying[] {
  let out: Buying[] = [...list];
  for (const it of items) out = setMark(out, it, true);
  return out;
}

export function removeMark(list: readonly Buying[], appid: number): Buying[] {
  return list.filter((m) => m.appid !== appid);
}

/** The picks of "choose for me" replace the automatic marks that are on sale; marks by hand and marks off sale stay. */
export function replaceAuto(list: readonly Buying[], picked: readonly MarkItem[], isOnSale: (appid: number) => boolean): Buying[] {
  const keep = list.filter((m) => !(m.auto && isOnSale(m.appid)));
  const have = new Set(keep.map((m) => m.appid));
  const added: Buying[] = [];
  for (const p of picked) {
    if (have.has(p.appid)) continue;
    have.add(p.appid);
    added.push({ appid: p.appid, name: p.name, dlc: p.dlc, auto: true });
  }
  return [...keep, ...added];
}

/** Where a mark stands. The backend's word counts while it agrees on the list the mark came from; a mark made since then is on sale because it is in the deals. */
export function stateOf(m: Buying, onSale: ReadonlySet<number>, server: ReadonlyMap<number, BuyingEntry>): BuyState {
  const s = server.get(m.appid);
  if (s && s.dlc === m.dlc) return s.state === "onSale" && !onSale.has(m.appid) ? "offSale" : s.state;
  return onSale.has(m.appid) ? "onSale" : "offSale";
}

/** The currency most items are priced in (ties: the first one in the list); null when nothing is priced. */
export function dominantCurrency(items: readonly Pick<BestDeal, "price">[]): string | null {
  const count = new Map<string, number>();
  for (const d of items) if (d.price) count.set(d.price.currency, (count.get(d.price.currency) ?? 0) + 1);
  let best: string | null = null;
  for (const [c, n] of count) if (best === null || n > (count.get(best) ?? 0)) best = c;
  return best;
}

export type BuyTotals = {
  /** Currency of the total (the most common one); null when nothing is priced. */
  currency: string | null;
  /** What the counted items cost now and what they save against their price before the sale, in cents. */
  total: number; saving: number;
  /** Items in the total, and the ones left out (another currency or no price). */
  counted: number; leftOut: number;
};

/** The total of a list of deals, in the most common currency. */
export function buyTotals(items: readonly Pick<BestDeal, "price">[]): BuyTotals {
  const currency = dominantCurrency(items);
  let total = 0, saving = 0, counted = 0, leftOut = 0;
  for (const d of items) {
    if (!d.price || d.price.currency !== currency) { leftOut++; continue; }
    total += d.price.final;
    saving += Math.max(0, d.price.initial - d.price.final);
    counted++;
  }
  return { currency, total, saving, counted, leftOut };
}

export type BudgetInput = {
  /** The items to choose from (the ones shown, already limited to the wished source). */
  pool: readonly BestDeal[];
  /** Marks by hand that are on sale: they stay and count in the amount. */
  kept: readonly BestDeal[];
  /** What the user has, in cents of `currency`. */
  cents: number;
  currency: string;
  lows: ReadonlyMap<number, HistoryLow>;
  /** Items the user took out after they were chosen for him: not chosen again. */
  skipped: ReadonlySet<number>;
  isMuted: (d: BestDeal) => boolean;
};

export type BudgetResult = {
  picked: BestDeal[];
  /** Cents the picks and the marks by hand cost together. */
  spent: number;
  /** Cents the marks by hand cost alone; keptOver: they already pass what the user has (nothing is chosen). */
  keptSpent: number; keptOver: boolean;
  /** Picks at their lowest price ever. */
  atLow: number;
  /** Left out: DLC with no base game found in the library / would repeat a pass (or what a pass names) already chosen / taken out by the user / did not fit what is left. */
  noBase: number; overlap: number; skipped: number; tooExpensive: number;
  /** Items looked at (the pool). */
  considered: number;
};

/** Cents of an item in the budget's currency; null when it has no price or another currency. */
const centsIn = (d: BestDeal, currency: string): number | null => (d.price && d.price.currency === currency ? d.price.final : null);

/**
 * Chooses what fits in `cents`. Order (so the user can follow it): 1) at the lowest price ever; 2) with a Steam
 * wishlist order, first position first; 3) bigger discount in percent; 4) bigger saving in money; 5) cheaper;
 * 6) lower id. It walks the list once and takes every item that still fits. It does not look for the best
 * combination. Never picks a pass together with a DLC the pass names (either way, counting the marks by hand).
 * Left out before anything else: already marked by hand, no price, another currency, not out yet, locked in the
 * region, free, covered passes and muted items.
 */
export function pickWithinBudget(inp: BudgetInput): BudgetResult {
  const { pool, kept, cents, currency, lows, skipped, isMuted } = inp;
  const keptIds = new Set(kept.map((d) => d.appid));
  const keptSpent = kept.reduce((s, d) => s + (centsIn(d, currency) ?? 0), 0);
  const res: BudgetResult = { picked: [], spent: keptSpent, keptSpent, keptOver: keptSpent > cents, atLow: 0, noBase: 0, overlap: 0, skipped: 0, tooExpensive: 0, considered: pool.length };
  if (res.keptOver) return res;

  const rows: { d: BestDeal; low: boolean; price: number }[] = [];
  for (const d of pool) {
    if (keptIds.has(d.appid) || d.isFree || d.comingSoon || d.regionLocked || d.covered || isMuted(d)) continue;
    const price = centsIn(d, currency);
    if (price === null) continue;
    if (d.needsBase) { res.noBase++; continue; }
    if (skipped.has(d.appid)) { res.skipped++; continue; }
    rows.push({ d, low: lowMark(d, lows.get(d.appid)) === "low", price });
  }
  const prio = (d: BestDeal) => (d.priority && d.priority > 0 ? d.priority : 0);
  const save = (d: BestDeal) => (d.price ? d.price.initial - d.price.final : 0);
  rows.sort((a, b) =>
    Number(b.low) - Number(a.low)
    || (prio(a.d) > 0 ? 0 : 1) - (prio(b.d) > 0 ? 0 : 1)
    || (prio(a.d) > 0 && prio(b.d) > 0 ? prio(a.d) - prio(b.d) : 0)
    || (b.d.price?.discountPercent ?? 0) - (a.d.price?.discountPercent ?? 0)
    || save(b.d) - save(a.d)
    || a.price - b.price
    || a.d.appid - b.d.appid);

  // Everything already chosen (marks by hand first): its id and the DLCs it names.
  const chosen = new Set<number>(keptIds);
  const named = new Set<number>();
  for (const d of kept) for (const id of d.includes ?? []) named.add(id);
  let left = cents - keptSpent;
  for (const { d, low, price } of rows) {
    const repeats = named.has(d.appid) || (d.includes ?? []).some((id) => chosen.has(id));
    if (repeats) { res.overlap++; continue; }
    if (price > left) { res.tooExpensive++; continue; }
    left -= price;
    chosen.add(d.appid);
    for (const id of d.includes ?? []) named.add(id);
    res.picked.push(d);
    if (low) res.atLow++;
  }
  res.spent = cents - left;
  return res;
}
