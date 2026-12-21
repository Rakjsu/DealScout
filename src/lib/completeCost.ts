import type { AppDetails } from "./api";
import { bestKeyshop, bestOfficial, type CompareResult } from "./compare";

/** The most ids one comparison call accepts (the backend's MAX_COMPARE). */
export const MAX_COMPARE_IDS = 1000;

export type CompleteCost = {
  /** Currency of every amount below: the Steam currency of the first priced item. */
  currency: string | null;
  /** Items counted (priced, same currency). */
  counted: number;
  /** Sum of the Steam prices (cents). */
  steamTotal: number;
  /** Sum buying each item where it is cheapest among Steam and the official stores. */
  bestTotal: number;
  saving: number;
  /** Items where another official store beats Steam. */
  cheaperElsewhere: number;
  /** Same as bestTotal but also allowing key resellers; null when they would not lower it. */
  keyshopTotal: number | null;
  /** Free, not sold on Steam or not released yet: left out of the totals. */
  noPrice: number;
  /** Priced items in another currency than the first one: left out of the totals. */
  skipped: number;
  /** Counted items with no comparison data: they count at the Steam price. */
  noData: number;
  /** Counted items never sent to the comparison (no entry in the results): counted at the Steam price. */
  notCompared: number;
};

/** The items one comparison call covers: the first MAX_COMPARE_IDS, in the given order. */
export function comparedItems<T>(items: T[]): T[] {
  return items.slice(0, MAX_COMPARE_IDS);
}

/**
 * What it costs to complete a list of DLCs: the Steam total, the total buying each one where it is
 * cheapest (official stores only), and, separately, with key resellers. Amounts of different
 * currencies are never mixed.
 */
export function completeCost(items: AppDetails[], results: Map<number, CompareResult>, extraPct = 0): CompleteCost {
  const out: CompleteCost = {
    currency: null, counted: 0, steamTotal: 0, bestTotal: 0, saving: 0,
    cheaperElsewhere: 0, keyshopTotal: null, noPrice: 0, skipped: 0, noData: 0, notCompared: 0,
  };
  let keyTotal = 0;
  for (const d of items) {
    if (!d.price || d.isFree || d.comingSoon) { out.noPrice++; continue; }
    out.currency ??= d.price.currency;
    if (d.price.currency !== out.currency) { out.skipped++; continue; }
    const steam = d.price.final;
    const c = results.get(d.appid)?.items[String(d.appid)];
    const official = bestOfficial(c, extraPct);
    const key = bestKeyshop(c, extraPct);
    const offAmount = official && official.currency === out.currency ? official.amount : null;
    const keyAmount = key && key.currency === out.currency ? key.amount : null;
    if (!results.has(d.appid)) out.notCompared++;
    else if (offAmount == null && keyAmount == null) out.noData++;
    const best = Math.min(steam, offAmount ?? steam);
    if (best < steam) out.cheaperElsewhere++;
    out.counted++;
    out.steamTotal += steam;
    out.bestTotal += best;
    keyTotal += Math.min(best, keyAmount ?? best);
  }
  out.saving = out.steamTotal - out.bestTotal;
  if (keyTotal < out.bestTotal) out.keyshopTotal = keyTotal;
  return out;
}
