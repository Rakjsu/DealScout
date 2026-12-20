import { describe, expect, it } from "vitest";
import { announceWaitMs, nextAnnounceStep, shouldAnnounce, type Announced } from "./liveAnnounce";

const prev = (text: string, key: string, at: number): Announced => ({ text, key, at });

describe("shouldAnnounce", () => {
  it("announces the first message", () => {
    expect(shouldAnnounce(null, { text: "1 of 10", key: "scan" }, 0)).toBe(true);
  });
  it("does not repeat the same text", () => {
    expect(shouldAnnounce(prev("a", "scan", 0), { text: "a", key: "scan" }, 99999)).toBe(false);
    expect(shouldAnnounce(null, { text: "", key: "scan" }, 0)).toBe(false);
  });
  it("throttles ticks of the same phase", () => {
    expect(shouldAnnounce(prev("1 of 10", "scan", 1000), { text: "2 of 10", key: "scan" }, 2000)).toBe(false);
    expect(shouldAnnounce(prev("1 of 10", "scan", 1000), { text: "9 of 10", key: "scan" }, 6000)).toBe(true);
  });
  it("announces a phase change at once", () => {
    expect(shouldAnnounce(prev("1 of 10", "dlcs", 1000), { text: "1 of 5", key: "bundles" }, 1001)).toBe(true);
  });
  it("clears the region at once, and the next message after a clear is announced", () => {
    expect(shouldAnnounce(prev("1 of 10", "scan", 1000), { text: "", key: "scan" }, 1001)).toBe(true);
    expect(shouldAnnounce(prev("", "scan", 1000), { text: "1 of 10", key: "scan" }, 1001)).toBe(true);
  });
});

describe("announceWaitMs", () => {
  it("is zero with no previous announcement", () => expect(announceWaitMs(null, 5)).toBe(0));
  it("counts down to the end of the gap", () => {
    expect(announceWaitMs(prev("a", "k", 1000), 2000)).toBe(4000);
    expect(announceWaitMs(prev("a", "k", 1000), 9000)).toBe(0);
  });
});

describe("nextAnnounceStep", () => {
  const last = prev("1 of 9", "progress", 1000);
  it("says the first message and phase changes now", () => {
    expect(nextAnnounceStep(null, { text: "a", key: "k" }, 0)).toEqual({ do: "now" });
    expect(nextAnnounceStep(last, { text: "x", key: "other" }, 1100)).toEqual({ do: "now" });
  });
  it("waits for the gap on a progress tick, then says it", () => {
    expect(nextAnnounceStep(last, { text: "2 of 9", key: "progress" }, 2000)).toEqual({ do: "wait", ms: 4000 });
    expect(nextAnnounceStep(last, { text: "5 of 9", key: "progress" }, 6000)).toEqual({ do: "now" });
  });
  it("does nothing when the text is unchanged", () => {
    expect(nextAnnounceStep(last, { text: "1 of 9", key: "progress" }, 2000)).toEqual({ do: "none" });
  });
});
