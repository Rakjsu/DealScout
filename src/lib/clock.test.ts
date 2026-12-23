import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { CLOCK_MS, clockStore } from "./clock";

describe("shared clock", () => {
  beforeEach(() => { vi.useFakeTimers(); vi.setSystemTime(new Date("2026-12-22T10:00:00Z")); });
  afterEach(() => { vi.useRealTimers(); });

  it("keeps ONE interval for any number of listeners, and stops it with the last", () => {
    const spy = vi.spyOn(globalThis, "setInterval");
    const a = vi.fn(); const b = vi.fn();
    const offA = clockStore.subscribe(a);
    const offB = clockStore.subscribe(b);
    expect(spy).toHaveBeenCalledTimes(1);
    vi.advanceTimersByTime(CLOCK_MS);
    expect(a).toHaveBeenCalledTimes(1);
    expect(b).toHaveBeenCalledTimes(1);
    offA();
    vi.advanceTimersByTime(CLOCK_MS);
    expect(a).toHaveBeenCalledTimes(1);
    expect(b).toHaveBeenCalledTimes(2);
    offB();
    expect(vi.getTimerCount()).toBe(0);
  });
  it("shows the right time again when the window comes back after days", () => {
    const l = vi.fn();
    const off = clockStore.subscribe(l);
    const before = clockStore.snapshot();
    vi.setSystemTime(Date.now() + 3 * 86_400_000);
    window.dispatchEvent(new Event("focus"));
    expect(l).toHaveBeenCalled();
    expect(clockStore.snapshot()).toBeGreaterThanOrEqual(before + 3 * 86_400_000);
    off();
  });
  it("does not redraw when the window gets the focus again right away", () => {
    const l = vi.fn();
    const off = clockStore.subscribe(l);
    vi.setSystemTime(Date.now() + 30_000);
    window.dispatchEvent(new Event("focus"));
    document.dispatchEvent(new Event("visibilitychange"));
    expect(l).not.toHaveBeenCalled();
    vi.setSystemTime(Date.now() + 40_000);
    window.dispatchEvent(new Event("focus"));
    expect(l).toHaveBeenCalledTimes(1);
    off();
  });
  it("gives the current time on the first read after days with nobody subscribed", () => {
    const off = clockStore.subscribe(() => {});
    off();
    const before = clockStore.snapshot();
    vi.setSystemTime(Date.now() + 13 * 86_400_000);
    const first = clockStore.snapshot();
    expect(first).toBeGreaterThanOrEqual(before + 13 * 86_400_000);
    expect(clockStore.snapshot()).toBe(first);
  });
});
