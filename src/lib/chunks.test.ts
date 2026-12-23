import { describe, expect, it } from "vitest";
import { advance, afterChunk, chunk, pendingIds } from "./chunks";
import { isRateLimit, type ErrorInfo } from "./errors";
import type { CompareResult } from "./compare";

const res = (over: Partial<CompareResult> = {}): CompareResult => ({
  items: {}, hasGgdealsKey: true, hasItadKey: false, ggdealsError: null, itadError: null, ...over,
});

describe("chunks", () => {
  it("splits in order, with a short last piece", () => {
    expect(chunk([1, 2, 3, 4, 5], 2)).toEqual([[1, 2], [3, 4], [5]]);
    expect(chunk([], 3)).toEqual([]);
    expect(chunk([1, 2], 0)).toEqual([[1], [2]]);
  });
  it("skips ids that already have a clean answer, dedupes, keeps ids with source errors", () => {
    const m = new Map<number, CompareResult>([[1, res()], [2, res({ ggdealsError: { code: "network" } })], [3, res({ itadError: { code: "timeout" } })]]);
    expect(pendingIds([1, 2, 3, 4, 4], m)).toEqual([2, 3, 4]);
  });
  it("recognises the rate limit message", () => {
    expect(isRateLimit({ code: "rateLimited" })).toBe(true);
    expect(isRateLimit({ code: "status", params: { status: 500 } })).toBe(false);
    expect(isRateLimit(null)).toBe(false);
  });
  it("stops on rate limit or rejection, continues on other source errors", () => {
    const text = (e: ErrorInfo) => `limit:${e.code}`;
    expect(afterChunk(res(), null, text).stop).toBe(false);
    expect(afterChunk(res({ ggdealsError: { code: "status", params: { status: 500 } } }), null, text).stop).toBe(false);
    expect(afterChunk(res({ ggdealsError: { code: "rateLimited" } }), null, text))
      .toEqual({ stop: true, message: "limit:rateLimited" });
    expect(afterChunk(null, "invalid input", text)).toEqual({ stop: true, message: "invalid input" });
  });
  it("advances progress up to the total", () => {
    expect(advance(0, 20, 45)).toEqual({ done: 20, total: 45 });
    expect(advance(40, 20, 45)).toEqual({ done: 45, total: 45 });
  });
});

describe("pendingIds with old answers (item 111)", () => {
  const now = 1_800_000_000_000;
  const at = (ageSecs: number) => now / 1000 - ageSecs;
  const cmp = (gg: number | null, itad: number | null) => ({ gg: null, itad: null, ggFetchedAt: gg, itadFetchedAt: itad });
  const withAge = (id: number, c: ReturnType<typeof cmp>, freshSecs?: number) => res({ items: { [id]: c }, freshSecs });
  it("asks again for an answer older than the freshness window, by the oldest source", () => {
    const m = new Map<number, CompareResult>([
      [1, withAge(1, cmp(at(60), at(60)), 21600)],
      [2, withAge(2, cmp(at(60), at(21601)), 21600)],
      [3, withAge(3, cmp(at(21600), null), 21600)],
    ]);
    expect(pendingIds([1, 2, 3], m, now)).toEqual([2]);
  });
  it("does not treat an unknown date as old", () => {
    const m = new Map<number, CompareResult>([[1, withAge(1, cmp(null, null), 21600)], [2, res()]]);
    expect(pendingIds([1, 2], m, now)).toEqual([]);
  });
  it("uses 6 hours when the answer carries no number", () => {
    const m = new Map<number, CompareResult>([[1, withAge(1, cmp(at(6 * 3600 + 5), null))], [2, withAge(2, cmp(at(5 * 3600), null))]]);
    expect(pendingIds([1, 2], m, now)).toEqual([1]);
  });
});
