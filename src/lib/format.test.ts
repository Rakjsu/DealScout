import { describe, it, expect } from "vitest";
import { formatDay, formatPrice, formatWhenShort, lowAtText, releaseText } from "./format";
import { translate } from "../i18n";
it("formats cents in the given currency", () => {
  expect(formatPrice(2599, "BRL", "pt-BR")).toBe("R$\u00a025,99");
  expect(formatPrice(999, "USD", "en")).toBe("$9.99");
});
it("formats a Unix day as a date", () => {
  expect(formatDay(20453, "en")).toBe("12/31/25");
});
describe("releaseText", () => {
  const en = (k: Parameters<typeof translate>[1], p?: Record<string, string | number>) => translate("en", k, p);
  const pt = (k: Parameters<typeof translate>[1], p?: Record<string, string | number>) => translate("pt-BR", k, p);
  it("words the release date by how exact Steam knows it", () => {
    expect(releaseText({ date: 1797778800, precision: "day" }, "pt-BR", pt)).toBe("Lança em 20/12/2026");
    expect(releaseText({ date: 1798704000, precision: "month" }, "en", en)).toBe("Releases December 2026");
    expect(releaseText({ date: 1806476400, precision: "quarter" }, "en", en)).toBe("Releases Q1 2027");
    expect(releaseText({ date: 1806476400, precision: "quarter" }, "pt-BR", pt)).toBe("Lança em 1º tri de 2027");
    expect(releaseText({ date: 1830240000, precision: "year" }, "en", en)).toBe("Releases 2027");
  });
  it("falls back to Steam's own text, or nothing", () => {
    expect(releaseText({ text: " Coming soon ", precision: "text" }, "en", en)).toBe("Coming soon");
    expect(releaseText(null, "en", en)).toBe("");
    expect(releaseText({}, "en", en)).toBe("");
  });
});

// Augmented Steam (temporary, remove when the ITAD key exists — item 66)
describe("lowAtText", () => {
  const en = (k: Parameters<typeof translate>[1], p?: Record<string, string | number>) => translate("en", k, p);
  const pt = (k: Parameters<typeof translate>[1], p?: Record<string, string | number>) => translate("pt-BR", k, p);
  // 2024-06-27T17:30:27Z
  const d = { low: { amount: 1299, currency: "BRL" }, shop: "Steam", at: 1_719_509_427 };
  it("gives price, store and date", () => {
    expect(lowAtText(pt, "pt-BR", d)).toBe("Menor preço da história: R$\u00a012,99 (loja: Steam) em 27/06/2024");
    expect(lowAtText(en, "en", d)).toBe("Lowest ever: R$12.99 at Steam on 6/27/24");
  });
  it("shows the real instant in the user's zone, not a UTC day", () => {
    const late = 1_719_532_800 + 80_000; // 2024-06-28 22:13Z, a different UTC day than the local one in UTC-3
    const local = new Date(late * 1000).toLocaleDateString("en", { dateStyle: "short" });
    expect(lowAtText(en, "en", { ...d, at: late })).toBe(`Lowest ever: R$12.99 at Steam on ${local}`);
  });
  it("falls back to the plain line without store or date", () => {
    expect(lowAtText(en, "en", { ...d, at: null })).toBe("Lowest ever in any store: R$12.99");
    expect(lowAtText(en, "en", { ...d, shop: null })).toBe("Lowest ever in any store: R$12.99");
  });
});


import { formatMegabytes } from "./format";
describe("formatMegabytes", () => {
  it("shows megabytes with one decimal in the language's format", () => {
    expect(formatMegabytes(4_404_019, "en")).toMatch(/4\.2\s?MB/);
    expect(formatMegabytes(4_404_019, "pt-BR")).toMatch(/4,2\s?MB/);
    expect(formatMegabytes(0, "en")).toMatch(/^0\s?MB$/);
  });
});

describe("formatWhenShort", () => {
  const now = new Date(2026, 11, 21, 21, 0).getTime();
  const at = (y: number, m: number, d: number, h: number, min: number) => new Date(y, m, d, h, min).getTime() / 1000;
  it("says today and yesterday in words, on one line", () => {
    expect(formatWhenShort(at(2026, 11, 21, 20, 13), "pt-BR", now)).toBe("hoje 20:13");
    expect(formatWhenShort(at(2026, 11, 20, 9, 40), "pt-BR", now)).toBe("ontem 09:40");
    expect(formatWhenShort(at(2026, 11, 21, 20, 13), "en", now)).toMatch(/^today 8:13\sPM$/);
  });
  it("uses the date for older moments, with the year only when it is not this one", () => {
    expect(formatWhenShort(at(2026, 11, 18, 18, 5), "pt-BR", now)).toBe("18/12 18:05");
    expect(formatWhenShort(at(2025, 11, 18, 18, 5), "pt-BR", now)).toBe("18/12/2025 18:05");
  });
});
