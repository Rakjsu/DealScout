import type { CompareResult } from "./compare";
import { isRateLimit, type ErrorInfo } from "./errors";
import { staleAnswer } from "./priceFresh";

/** Splits `items` into consecutive pieces of at most `size` (size < 1 is treated as 1). */
export function chunk<T>(items: T[], size: number): T[][] {
  const n = Math.max(1, Math.floor(size));
  const out: T[][] = [];
  for (let i = 0; i < items.length; i += n) out.push(items.slice(i, i + n));
  return out;
}

/**
 * Ids still worth fetching: no answer yet, the answer carried a source error, or it grew old
 * (item 111). Deduped, in order. The backend still decides what it reads again and what it reuses.
 */
export function pendingIds(ids: number[], results: Map<number, CompareResult>, nowMs: number = Date.now()): number[] {
  const seen = new Set<number>();
  return ids.filter((id) => {
    if (seen.has(id)) return false;
    seen.add(id);
    const r = results.get(id);
    return !r || !!r.ggdealsError || !!r.itadError || staleAnswer(r, id, nowMs);
  });
}

/**
 * What to do after one chunk: a rejected call or a GG.deals rate limit stops the run (the
 * message says why); any other source error is kept for the retry and the run goes on.
 */
export function afterChunk(
  result: CompareResult | null, rejected: string | null, rateLimitText: (e: ErrorInfo) => string,
): { stop: boolean; message: string } {
  if (rejected) return { stop: true, message: rejected };
  if (result && isRateLimit(result.ggdealsError)) return { stop: true, message: rateLimitText(result.ggdealsError!) };
  return { stop: false, message: "" };
}

/** Progress after finishing `size` more items, never above `total`. */
export function advance(done: number, size: number, total: number): { done: number; total: number } {
  return { done: Math.min(total, done + size), total };
}
