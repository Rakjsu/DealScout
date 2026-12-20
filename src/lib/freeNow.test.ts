import { describe, expect, it } from "vitest";
import { isFreeNow } from "./freeNow";

const price = (initial: number, final: number, discountPercent: number) => ({ currency: "BRL", initial, final, discountPercent });

describe("isFreeNow", () => {
  it("is true only for 100% off a paid base price", () => {
    expect(isFreeNow({ isFree: false, price: price(10000, 0, 100) })).toBe(true);
    expect(isFreeNow({ isFree: false, price: price(10000, 100, 99) })).toBe(false);
    expect(isFreeNow({ isFree: false, price: price(10000, 10000, 0) })).toBe(false);
  });
  it("leaves out items that are free by nature or have no price", () => {
    expect(isFreeNow({ isFree: true, price: price(10000, 0, 100) })).toBe(false);
    expect(isFreeNow({ isFree: false, price: price(0, 0, 100) })).toBe(false);
    expect(isFreeNow({ isFree: false, price: null })).toBe(false);
  });
});
