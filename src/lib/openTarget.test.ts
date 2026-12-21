import { describe, expect, it } from "vitest";
import { alertsExtra, sanitizeOpenTarget } from "./openTarget";

const none = { tab: null, appid: null };

describe("sanitizeOpenTarget", () => {
  it("accepts the allowed tabs", () => {
    for (const tab of ["deals", "wishlist", "missingDlcs", "offers"] as const) {
      expect(sanitizeOpenTarget({ tab, appid: null })).toEqual({ tab, appid: null });
    }
  });
  it("keeps a valid appid", () => {
    expect(sanitizeOpenTarget({ tab: "offers", appid: 220 })).toEqual({ tab: "offers", appid: 220 });
    expect(sanitizeOpenTarget({ tab: "offers", appid: 4294967295 })).toEqual({ tab: "offers", appid: 4294967295 });
  });
  it.each([
    ["Settings"], ["Offers"], [""], [3], [null], [undefined], [["offers"]],
  ])("rejects the tab %j", (tab) => {
    expect(sanitizeOpenTarget({ tab, appid: 220 })).toEqual(none);
  });
  it.each([
    [-1], [0], [1.5], [4294967296], [Number.NaN], [Infinity], ["220"], [null], [undefined], [[220]],
  ])("drops the appid %j but keeps the tab", (appid) => {
    expect(sanitizeOpenTarget({ tab: "offers", appid })).toEqual({ tab: "offers", appid: null });
  });
  it.each([[null], [undefined], ["offers"], [7], [[]], [{}]])("rejects the payload %j", (v) => {
    expect(sanitizeOpenTarget(v)).toEqual(none);
  });
  it("ignores an appid without a tab", () => {
    expect(sanitizeOpenTarget({ appid: 220 })).toEqual(none);
  });
});

describe("alertsExtra", () => {
  const a = (appid: number) => ({ appid }) as never;
  it("points one alert at its item", () => {
    expect(alertsExtra([a(220)])).toEqual({ tab: "offers", appid: 220 });
  });
  it("points several alerts at the list", () => {
    expect(alertsExtra([a(1), a(2)])).toEqual({ tab: "offers" });
  });
  it("points nowhere without alerts", () => {
    expect(alertsExtra([])).toEqual({});
  });
});
