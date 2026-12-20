import { describe, it, expect } from "vitest";
import type { AppDetails } from "./api";
import { passValue } from "./passValue";

const item = (appid: number, final: number | null, currency = "BRL", o: Partial<AppDetails> = {}): AppDetails => ({
  appid, name: "n" + appid, kind: "dlc", isFree: false, dlc: [], headerImage: null,
  price: final === null ? null : { currency, initial: final, final, discountPercent: 0 }, ...o,
});

describe("passValue", () => {
  it("sums the included items and computes the saving", () => {
    const v = passValue(item(1, 8000), [item(2, 4000), item(3, 5000), item(4, 1000)]);
    expect(v).toEqual({ count: 3, separate: 10000, passPrice: 8000, saving: 2000, currency: "BRL", unpriced: 0 });
  });
  it("gives a negative saving when the pass costs more", () => {
    expect(passValue(item(1, 9000), [item(2, 2000), item(3, 3000)])?.saving).toBe(-4000);
  });
  it("needs at least two priced items", () => {
    expect(passValue(item(1, 8000), [item(2, 4000)])).toBeNull();
    expect(passValue(item(1, 8000), [item(2, 4000), item(3, null)])).toBeNull();
  });
  it("ignores items in another currency and free ones", () => {
    expect(passValue(item(1, 8000), [item(2, 4000), item(3, 5000, "USD")])).toBeNull();
    expect(passValue(item(1, 8000), [item(2, 4000), item(3, 0, "BRL", { isFree: true })])).toBeNull();
    expect(passValue(item(1, 8000), [item(2, 4000), item(3, 5000), item(4, 100, "USD")])?.count).toBe(2);
  });
  it("gives a zero saving on a tie", () => {
    expect(passValue(item(1, 5000), [item(2, 2000), item(3, 3000)])?.saving).toBe(0);
  });
  it("counts included paid items it cannot price", () => {
    expect(passValue(item(1, 8000), [item(2, 4000), item(3, 5000), item(4, null), item(5, 100, "USD")])?.unpriced).toBe(2);
    expect(passValue(item(1, 8000), [item(2, 4000), item(3, 5000), item(4, 0, "BRL", { isFree: true })])?.unpriced).toBe(0);
  });
  it("leaves unreleased items out of both sums", () => {
    const v = passValue(item(1, 8000), [item(2, 4000), item(3, 5000), item(4, 4800, "BRL", { comingSoon: true }), item(5, null, "BRL", { comingSoon: true })]);
    expect(v).toEqual({ count: 2, separate: 9000, passPrice: 8000, saving: 1000, currency: "BRL", unpriced: 0 });
  });
  it("needs a priced pass", () => {
    expect(passValue(item(1, null), [item(2, 4000), item(3, 5000)])).toBeNull();
  });
});
