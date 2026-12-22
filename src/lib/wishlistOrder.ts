import type { WishlistEntry } from "./api";
import { SORT_KEYS, sortItems, type SortKey } from "./dlcView";
import type { AppDetails } from "./api";

/** The wishlist adds two orders that come from Steam's own list. */
export type WishSortKey = SortKey | "steamOrder" | "oldest";
export const WISH_SORT_KEYS: WishSortKey[] = [...SORT_KEYS, "steamOrder", "oldest"];

export function isWishSortKey(v: unknown): v is WishSortKey {
  return typeof v === "string" && (WISH_SORT_KEYS as string[]).includes(v);
}

/** Entries by appid. A list saved before the order was kept has none: every item reads 0 / 0. */
export function entryMap(entries: readonly WishlistEntry[] | undefined): Map<number, WishlistEntry> {
  return new Map((entries ?? []).map((e) => [e.appid, e]));
}

/** Ascending, with 0 ("not set" / unknown) after every real value. */
function zeroLast(a: number, b: number): number {
  if (a === b) return 0;
  if (a === 0) return 1;
  if (b === 0) return -1;
  return a - b;
}

/** Orders the wishlist; the Steam-order keys fall back to name so the order is stable. */
export function sortWishlist<T extends AppDetails>(items: T[], entries: ReadonlyMap<number, WishlistEntry>, key: WishSortKey, locale: string): T[] {
  if (key !== "steamOrder" && key !== "oldest") return sortItems(items, key, locale);
  const field = key === "steamOrder" ? "priority" : "dateAdded";
  return [...items].sort((a, b) =>
    zeroLast(entries.get(a.appid)?.[field] ?? 0, entries.get(b.appid)?.[field] ?? 0) || a.name.localeCompare(b.name, locale));
}

/** Whether the saved wishlist (re-read after a price check, item 109) should replace the one on
 * screen: it exists, is newer than the shown one and no load is running (that one will bring a
 * list of its own). */
export function newerSavedList(
  saved: { savedAt: number } | null | undefined,
  shown: { loading: boolean; savedAt: number },
): boolean {
  return !!saved && !shown.loading && saved.savedAt > shown.savedAt;
}
