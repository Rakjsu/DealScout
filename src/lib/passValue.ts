import type { AppDetails } from "./api";

export type PassValue = {
  /** Included items that have a price in the pass's currency. */
  count: number;
  /** Sum of their current prices (cents). */
  separate: number;
  /** The pass's current price (cents). */
  passPrice: number;
  /** separate - passPrice: positive when the pass is cheaper than buying them one by one. */
  saving: number;
  currency: string;
  /** Included paid items with no comparable price: the real sum is higher than `separate`. */
  unpriced: number;
};

/**
 * Pass price next to the sum of the DLCs it names that you do not own, bought separately.
 * Null unless at least two of them are priced in the pass's own currency (nothing to compare).
 */
export function passValue(pass: AppDetails, included: AppDetails[]): PassValue | null {
  const p = pass.price;
  if (!p || pass.isFree) return null;
  // Unreleased items are not bought separately yet: they stay out of both sums.
  const owned = included.filter((d) => d.appid !== pass.appid && !d.comingSoon);
  const priced = owned.filter((d) => !d.isFree && d.price && d.price.currency === p.currency);
  if (priced.length < 2) return null;
  const unpriced = owned.filter((d) => !d.isFree && !priced.includes(d)).length;
  const separate = priced.reduce((s, d) => s + (d.price?.final ?? 0), 0);
  return { count: priced.length, separate, passPrice: p.final, saving: separate - p.final, currency: p.currency, unpriced };
}
