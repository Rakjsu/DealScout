import { describe, expect, it } from "vitest";
import { applyCoupon, bestCoupon, today, type Coupon } from "./coupons";

const c = (p: Partial<Coupon>): Coupon => ({
  id: 1, store: "GOG", kind: "percent", value: 10, currency: null, minPurchase: null, expires: null, code: "X", note: "", ...p,
});
const DAY = "2027-01-15";

describe("coupons", () => {
  it("applies percent and fixed coupons to the matching store only", () => {
    expect(applyCoupon(10000, "BRL", " gog ", c({}), DAY)).toBe(9000);
    expect(applyCoupon(10000, "BRL", "Steam", c({}), DAY)).toBeNull();
    expect(applyCoupon(10000, "BRL", "GOG", c({ kind: "fixed", value: 1500, currency: "BRL" }), DAY)).toBe(8500);
    expect(applyCoupon(1000, "BRL", "GOG", c({ kind: "fixed", value: 1500, currency: "BRL" }), DAY)).toBe(0);
  });
  it("respects currency, minimum purchase and expiry (last day included)", () => {
    expect(applyCoupon(10000, "USD", "GOG", c({ kind: "fixed", value: 500, currency: "BRL" }), DAY)).toBeNull();
    expect(applyCoupon(4000, "BRL", "GOG", c({ minPurchase: 5000, currency: "BRL" }), DAY)).toBeNull();
    expect(applyCoupon(5000, "BRL", "GOG", c({ minPurchase: 5000, currency: "BRL" }), DAY)).toBe(4500);
    expect(applyCoupon(5000, "BRL", "GOG", c({ expires: "2027-01-15" }), DAY)).toBe(4500);
    expect(applyCoupon(5000, "BRL", "GOG", c({ expires: "2027-01-14" }), DAY)).toBeNull();
  });
  it("picks the cheapest coupon", () => {
    const list = [c({ id: 1, value: 10 }), c({ id: 2, value: 25 }), c({ id: 3, store: "Steam", value: 90 })];
    expect(bestCoupon(10000, "BRL", "GOG", list, DAY)).toEqual({ final: 7500, coupon: list[1] });
    expect(bestCoupon(10000, "BRL", "Nuuvem", list, DAY)).toBeNull();
  });
  it("formats today locally", () => {
    expect(today(new Date(2027, 0, 5))).toBe("2027-01-05");
  });
});
