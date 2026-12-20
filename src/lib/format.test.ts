import { describe, it, expect } from "vitest";
import { formatDay, formatPrice, releaseText } from "./format";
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
