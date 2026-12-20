import { describe, expect, it } from "vitest";
import { advance, afterChunk, chunk, isRateLimit, pendingIds } from "./chunks";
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
    const m = new Map<number, CompareResult>([[1, res()], [2, res({ ggdealsError: "boom" })], [3, res({ itadError: "x" })]]);
    expect(pendingIds([1, 2, 3, 4, 4], m)).toEqual([2, 3, 4]);
  });
  it("recognises the rate limit message", () => {
    expect(isRateLimit("GG.deals: rate limit reached, try later")).toBe(true);
    expect(isRateLimit("GG.deals HTTP 500")).toBe(false);
    expect(isRateLimit(null)).toBe(false);
  });
  it("stops on rate limit or rejection, continues on other source errors", () => {
    expect(afterChunk(res(), null).stop).toBe(false);
    expect(afterChunk(res({ ggdealsError: "GG.deals HTTP 500" }), null).stop).toBe(false);
    expect(afterChunk(res({ ggdealsError: "GG.deals: rate limit reached, try later" }), null))
      .toEqual({ stop: true, message: "GG.deals: rate limit reached, try later" });
    expect(afterChunk(null, "invalid input")).toEqual({ stop: true, message: "invalid input" });
  });
  it("advances progress up to the total", () => {
    expect(advance(0, 20, 45)).toEqual({ done: 20, total: 45 });
    expect(advance(40, 20, 45)).toEqual({ done: 45, total: 45 });
  });
});
