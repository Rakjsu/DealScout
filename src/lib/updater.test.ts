import { describe, it, expect } from "vitest";
import { CHECK_INTERVAL_MS, PUBKEY_PLACEHOLDER, isRealPubkey, progressPercent, shortNotes, shouldCheck, shouldNotifyVersion } from "./updater";

describe("isRealPubkey", () => {
  it("rejects missing, blank and the placeholder", () => {
    for (const k of [null, undefined, "", "  ", PUBKEY_PLACEHOLDER, ` ${PUBKEY_PLACEHOLDER}\n`]) expect(isRealPubkey(k)).toBe(false);
  });
  it("accepts a key", () => expect(isRealPubkey("dW50cnVzdGVk")).toBe(true));
});

describe("shouldCheck", () => {
  it("never when the updater is off", () => expect(shouldCheck(false, null, 1e12)).toBe(false));
  it("always when no check happened yet", () => expect(shouldCheck(true, null, 5)).toBe(true));
  it("waits a full 24 h", () => {
    const t0 = 1_000_000;
    expect(shouldCheck(true, t0, t0 + CHECK_INTERVAL_MS - 1)).toBe(false);
    expect(shouldCheck(true, t0, t0 + CHECK_INTERVAL_MS)).toBe(true);
  });
});

describe("progressPercent", () => {
  it("is null without a known total", () => {
    for (const t of [null, undefined, 0, -5, NaN]) expect(progressPercent(10, t as number | null)).toBeNull();
  });
  it("floors and caps at 100", () => {
    expect(progressPercent(0, 200)).toBe(0);
    expect(progressPercent(99, 200)).toBe(49);
    expect(progressPercent(200, 200)).toBe(100);
    expect(progressPercent(500, 200)).toBe(100);
    expect(progressPercent(-3, 200)).toBe(0);
  });
});

describe("shortNotes", () => {
  it("handles empty", () => { expect(shortNotes(null)).toBe(""); expect(shortNotes("")).toBe(""); });
  it("strips markdown and collapses whitespace", () => {
    expect(shortNotes("## What's new\n\n- **Faster** scan\n- See [docs](http://x.y)\n")).toBe("What's new Faster scan See docs");
  });
  it("cuts long text with an ellipsis", () => {
    const r = shortNotes("a".repeat(500), 50);
    expect(r.length).toBe(50);
    expect(r.endsWith("…")).toBe(true);
  });
});

describe("shouldNotifyVersion", () => {
  it("notifies once per version", () => {
    expect(shouldNotifyVersion("0.2.0", null)).toBe(true);
    expect(shouldNotifyVersion("0.2.0", "0.2.0")).toBe(false);
    expect(shouldNotifyVersion("0.3.0", "0.2.0")).toBe(true);
    expect(shouldNotifyVersion("", null)).toBe(false);
  });
});

describe("last notified version", () => {
  it("round-trips through a storage and survives a throwing one", async () => {
    const { readLastNotified, saveLastNotified } = await import("./updater");
    const m = new Map<string, string>();
    const store = { getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => void m.set(k, v) };
    expect(readLastNotified(store)).toBeNull();
    saveLastNotified("1.2.3", store);
    expect(readLastNotified(store)).toBe("1.2.3");
    const bad = { getItem: () => { throw new Error("x"); }, setItem: () => { throw new Error("x"); } };
    expect(readLastNotified(bad)).toBeNull();
    expect(() => saveLastNotified("1", bad)).not.toThrow();
  });
});
