import type { WishBundle } from "./api";

/** The biggest saving among the bundles, in cents (0 without bundles): "save up to X". */
export function maxSaving(bundles: WishBundle[]): number {
  return bundles.reduce((m, b) => Math.max(m, b.saving), 0);
}

/** The bundle each wishlist item points to: the one that saves the most (the list comes in that order). */
export function bundleByItem(bundles: WishBundle[]): Map<number, number> {
  const m = new Map<number, number>();
  for (const b of bundles) for (const id of b.wanted) if (!m.has(id)) m.set(id, b.bundleid);
  return m;
}

export const bundleUrl = (bundleid: number) => "https://store.steampowered.com/bundle/" + bundleid + "/";
