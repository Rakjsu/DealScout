import type { CompareResult } from "./compare";

/** Splits `items` into consecutive pieces of at most `size` (size < 1 is treated as 1). */
export function chunk<T>(items: T[], size: number): T[][] {
  const n = Math.max(1, Math.floor(size));
  const out: T[][] = [];
  for (let i = 0; i < items.length; i += n) out.push(items.slice(i, i + n));
  return out;
}

/** GG.deals' quota message (see ggdeals.rs: "rate limit reached"). */
export const isRateLimit = (message: string | null | undefined): boolean => !!message && /rate limit/i.test(message);

/** Ids still worth fetching: no answer yet, or the answer carried a source error. Deduped, in order. */
export function pendingIds(ids: number[], results: Map<number, CompareResult>): number[] {
  const seen = new Set<number>();
  return ids.filter((id) => {
    if (seen.has(id)) return false;
    seen.add(id);
    const r = results.get(id);
    return !r || !!r.ggdealsError || !!r.itadError;
  });
}

/**
 * What to do after one chunk: a rejected call or a GG.deals rate limit stops the run (the
 * message says why); any other source error is kept for the retry and the run goes on.
 */
export function afterChunk(result: CompareResult | null, rejected: string | null): { stop: boolean; message: string } {
  if (rejected) return { stop: true, message: rejected };
  if (result && isRateLimit(result.ggdealsError)) return { stop: true, message: result.ggdealsError! };
  return { stop: false, message: "" };
}

/** Progress after finishing `size` more items, never above `total`. */
export function advance(done: number, size: number, total: number): { done: number; total: number } {
  return { done: Math.min(total, done + size), total };
}
