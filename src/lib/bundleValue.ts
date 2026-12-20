import type { GameBundle, MissingDlc } from "./api";

export type BundleValue = {
  /** DLCs of the bundle that you do not own. */
  count: number;
  /** Sum of the current prices of those with a price (cents). */
  separate: number;
  /** Estimated price of getting them through the bundle (cents). Steam computes the exact one at checkout. */
  estimate: number;
  /** separate - estimate: positive when the bundle is cheaper. */
  saving: number;
  currency: string;
  /** Missing DLCs with no comparable price (not in `separate`). */
  unpriced: number;
  /** The comparison can be off: the bundle holds other unowned items or some DLCs have no price. */
  incomplete: boolean;
  otherUnowned: number;
};

/**
 * Steam's "complete the set": unless the bundle is whole-only, you pay the current prices of what
 * you lack minus the bundle discount. `items` are the scan items of the bundle's game (all of
 * them, filters do not matter). Null when none of the bundle's DLCs has a price to compare.
 */
export function bundleValue(b: GameBundle, items: MissingDlc[]): BundleValue | null {
  const byId = new Map(items.filter((m) => m.gameAppid === b.gameAppid).map((m) => [m.dlc.appid, m.dlc]));
  const dlcs = [...new Set(b.missing)].flatMap((id) => byId.get(id) ?? [])
    // Unreleased items are not part of what completing the game costs now (same as completeCost).
    .filter((d) => !d.comingSoon);
  const paid = dlcs.filter((d) => !d.isFree);
  const first = paid.find((d) => d.price)?.price;
  if (!first) return null;
  const priced = paid.filter((d) => d.price?.currency === first.currency);
  const separate = priced.reduce((s, d) => s + (d.price?.final ?? 0), 0);
  const unpriced = paid.length - priced.length;
  const estimate = b.mustPurchaseAsSet ? b.finalPrice : Math.round((separate * (100 - b.bundleDiscountPct)) / 100);
  return {
    count: dlcs.length,
    separate,
    estimate,
    saving: separate - estimate,
    currency: first.currency,
    unpriced,
    incomplete: b.otherUnowned > 0 || unpriced > 0,
    otherUnowned: b.otherUnowned,
  };
}

export const MAX_BUNDLES_SHOWN = 5;

/** Bundles of one game with their values: complete ones first, then best saving (those that cannot be compared are dropped). */
export function gameBundleValues(game: number, bundles: GameBundle[], items: MissingDlc[]): { bundle: GameBundle; value: BundleValue }[] {
  return bundles
    .filter((b) => b.gameAppid === game)
    .flatMap((bundle) => {
      const value = bundleValue(bundle, items);
      return value ? [{ bundle, value }] : [];
    })
    .sort((a, b) => Number(a.value.incomplete) - Number(b.value.incomplete) || b.value.saving - a.value.saving || a.bundle.name.localeCompare(b.bundle.name));
}
