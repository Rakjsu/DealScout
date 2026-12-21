import { describe, expect, it } from "vitest";
import { translate } from "../i18n";
import type { CheckSummary } from "./alerts";
import { agoText, failedOutright, priceAge, unpricedItems, whenText } from "./priceAge";

const t = (k: Parameters<typeof translate>[1], p?: Record<string, string | number>) => translate("en", k, p);
const NOW = new Date(2026, 11, 20, 16, 30, 0).getTime();
const secs = (d: Date) => Math.floor(d.getTime() / 1000);
const sum = (over: Partial<CheckSummary> = {}): CheckSummary =>
  ({ at: secs(new Date(2026, 11, 20, 14, 30)), checked: 40, failed: 0, alerts: [], error: null, ...over });

describe("whenText", () => {
  it("shows only the time on the same day", () => {
    const s = whenText(secs(new Date(2026, 11, 20, 14, 30)), NOW, "en");
    expect(s).toMatch(/2:30|14:30/);
    expect(s).not.toMatch(/2026|20\/12|12\/20/);
  });
  it("adds the date when it is another day", () => {
    const s = whenText(secs(new Date(2026, 11, 19, 14, 30)), NOW, "en");
    expect(s).toMatch(/19|12/);
    expect(s.length).toBeGreaterThan(8);
  });
});

describe("agoText", () => {
  const at = secs(new Date(NOW));
  it("rounds down to the unit", () => {
    expect(agoText(at - 10, NOW, t)).toBe("just now");
    expect(agoText(at - 5 * 60 - 30, NOW, t)).toBe("5 min ago");
    expect(agoText(at - 2 * 3600 - 1800, NOW, t)).toBe("2 h ago");
    expect(agoText(at - 3 * 86400, NOW, t)).toBe("3 d ago");
  });
  it("treats the future as just now", () => {
    expect(agoText(at + 500, NOW, t)).toBe("just now");
  });
});

describe("priceAge", () => {
  it("is 'never' without a usable check", () => {
    expect(priceAge(null, NOW, 6)).toEqual({ kind: "never" });
    expect(priceAge(undefined, NOW, 6)).toEqual({ kind: "never" });
    expect(priceAge(sum({ at: 0 }), NOW, 6)).toEqual({ kind: "never" });
    expect(priceAge(sum({ empty: "noAccount" }), NOW, 6)).toEqual({ kind: "never" });
  });
  it("is fresh within twice the interval, stale past it", () => {
    const at = secs(new Date(NOW));
    expect(priceAge(sum({ at: at - 12 * 3600 }), NOW, 6)).toMatchObject({ kind: "known", stale: false });
    expect(priceAge(sum({ at: at - 12 * 3600 - 1 }), NOW, 6)).toMatchObject({ kind: "known", stale: true });
    expect(priceAge(sum({ at: at - 3 * 3600 }), NOW, 1)).toMatchObject({ stale: true });
  });
  it("ignores a check that failed outright and uses the last time prices were fetched", () => {
    const at = secs(new Date(NOW));
    const failed = { checked: 0, error: { code: "network", params: {}, message: "x" } };
    const old = at - 30 * 3600;
    const r = priceAge(sum({ ...failed, at: at - 60, priceAt: old }), NOW, 6);
    expect(r).toEqual({ kind: "known", at: old, stale: true });
  });
  it("is 'never' when the failed check has no earlier priced one", () => {
    const failed = { checked: 0, error: { code: "network", params: {}, message: "x" } };
    expect(priceAge(sum(failed), NOW, 6)).toEqual({ kind: "never" });
  });
  it("prefers priceAt over at when both exist", () => {
    const at = secs(new Date(NOW));
    expect(priceAge(sum({ at, priceAt: at - 600 }), NOW, 6)).toMatchObject({ at: at - 600 });
  });
});

describe("failedOutright", () => {
  it("is true only for an error with nothing priced", () => {
    const e = { code: "network", params: {}, message: "x" };
    expect(failedOutright(sum({ checked: 0, error: e }))).toBe(true);
    expect(failedOutright(sum({ error: e }))).toBe(false);
    expect(failedOutright(sum())).toBe(false);
    expect(failedOutright(null)).toBe(false);
  });
});

describe("unpricedItems", () => {
  it("counts the items of the last check Steam did not return", () => {
    expect(unpricedItems(sum({ failed: 3 }))).toBe(3);
    expect(unpricedItems(sum({ failed: 0, uncheckedLows: 7 }))).toBe(0);
  });
  it("is 0 with no check", () => {
    expect(unpricedItems(null)).toBe(0);
    expect(unpricedItems(sum({ empty: "nothingToWatch" }))).toBe(0);
  });
});
