import { bestKeyshop, fetchedAtOf, officialFetchedAt, type CompareResult, type Comparison } from "./compare";

/** Matches the backend's cache time (PRICE_TTL); used when an answer carries no number. */
export const DEFAULT_FRESH_SECS = 6 * 3600;

/** How long answers count as fresh, in seconds (item 111). */
export function freshSecsOf(r: Pick<CompareResult, "freshSecs"> | null | undefined): number {
  const n = r?.freshSecs;
  return typeof n === "number" && n > 0 ? n : DEFAULT_FRESH_SECS;
}

/** The window in whole hours for the page note (at least 1). */
export function freshHours(freshSecs: number): number {
  return Math.max(1, Math.round(freshSecs / 3600));
}

/** An unknown date (null) is never old. */
function isOld(at: number | null | undefined, freshSecs: number, nowMs: number): at is number {
  return typeof at === "number" && Math.floor(nowMs / 1000) - at > freshSecs;
}

/** An item's answer is old when the oldest source that answered passed the window. */
export function staleAnswer(r: CompareResult | undefined, id: number, nowMs: number): boolean {
  return !!r && isOld(fetchedAtOf(r.items[id]), freshSecsOf(r), nowMs);
}

/** How many of the listed items (once each) have an old answer: what "Compare all" would fetch again for age. */
export function staleCount(ids: number[], results: ReadonlyMap<number, CompareResult>, nowMs: number): number {
  return [...new Set(ids)].filter((id) => staleAnswer(results.get(id), id, nowMs)).length;
}

/**
 * Which cell of a row carries the age, and of what moment: only when the price SHOWN passed the
 * window. The official price wins; with none, the keyshop price; never both.
 */
export function rowAge(c: Comparison | undefined, freshSecs: number, nowMs: number): { cell: "official" | "keyshop"; at: number } | null {
  const official = officialFetchedAt(c);
  if (official !== undefined) return isOld(official, freshSecs, nowMs) ? { cell: "official", at: official } : null;
  if (bestKeyshop(c) === null) return null;
  const at = c?.ggFetchedAt;
  return isOld(at, freshSecs, nowMs) ? { cell: "keyshop", at } : null;
}
