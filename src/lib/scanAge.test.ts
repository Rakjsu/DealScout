import { describe, expect, it } from "vitest";
import { MAX_SNOOZE_MS, SNOOZE_MS, scanAgeDays, scanIsOld, snoozeActive, snoozeValue } from "./scanAge";

const DAY = 86_400;
const MAX = 14 * DAY;
const now = 1_800_000_000_000; // ms

describe("scanIsOld", () => {
  it("is old only past the limit; the exact limit is not old (same as the Rust rule)", () => {
    const at = now / 1000 - MAX;
    expect(scanIsOld(at, MAX, now)).toBe(false);
    expect(scanIsOld(at - 1, MAX, now)).toBe(true);
    expect(scanIsOld(now / 1000 - 3 * DAY, MAX, now)).toBe(false);
  });
  it("says nothing without a scan or without a limit", () => {
    expect(scanIsOld(0, MAX, now)).toBe(false);
    expect(scanIsOld(-5, MAX, now)).toBe(false);
    expect(scanIsOld(now / 1000 - 99 * DAY, 0, now)).toBe(false);
    expect(scanIsOld(undefined, MAX, now)).toBe(false);
  });
});

describe("scanAgeDays", () => {
  it("counts whole days, rounding down", () => {
    expect(scanAgeDays(now / 1000 - 20 * DAY - 3600, now)).toBe(20);
    expect(scanAgeDays(now / 1000 - 20 * DAY + 3600, now)).toBe(19);
    expect(scanAgeDays(now / 1000 + 100, now)).toBe(0);
  });
});

describe("snooze", () => {
  it("hides while the saved time is in the future, within seven days", () => {
    const until = now + 3 * 86_400_000;
    expect(snoozeActive(snoozeValue(String(until), now), now)).toBe(true);
    expect(snoozeActive(snoozeValue(String(now + SNOOZE_MS), now), now)).toBe(true);
  });
  it("ignores a past time, a time beyond seven days and anything that is not a number", () => {
    for (const raw of [String(now - 1), String(now), String(now + MAX_SNOOZE_MS + 1), "abc", "", "NaN", "1e99", "-5", "12.5", null, "Infinity"]) {
      expect(snoozeActive(snoozeValue(raw, now), now)).toBe(false);
    }
  });
});
