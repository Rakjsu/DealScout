import { describe, expect, it } from "vitest";
import { notifyState, notifyStateKey, notifyTestResult } from "./notifyStatus";

describe("notifyStatus", () => {
  it("tells granted, denied and not asked apart", () => {
    expect(notifyState(true, "default")).toBe("granted");
    expect(notifyState(false, "denied")).toBe("denied");
    expect(notifyState(false, "default")).toBe("unasked");
    expect(notifyState(false, undefined)).toBe("unasked");
    expect(notifyStateKey("denied")).toBe("watch.test.state.denied");
  });
  it("maps the test outcome to a message", () => {
    expect(notifyTestResult("granted", false)).toEqual({ key: "watch.test.sent", error: false });
    expect(notifyTestResult("denied", false)).toEqual({ key: "watch.test.denied", error: true });
    expect(notifyTestResult("unasked", false).error).toBe(true);
    expect(notifyTestResult("unasked", true)).toEqual({ key: "watch.test.failed", error: true });
    expect(notifyTestResult("granted", true)).toEqual({ key: "watch.test.failed", error: true });
  });
});
