import { describe, expect, it } from "vitest";
import { translate } from "../i18n";
import type { CheckSummary } from "./alerts";
import { TOOLTIP_MAX, trayTooltip, truncateTooltip } from "./trayTooltip";

const NOW = new Date(2026, 11, 20, 16, 30, 0).getTime();
const at = Math.floor(new Date(2026, 11, 20, 14, 30).getTime() / 1000);
const sum = (over: Partial<CheckSummary> = {}): CheckSummary =>
  ({ at, checked: 40, failed: 0, alerts: [], error: null, onSale: 12, atLow: 3, ...over });
const en = (k: Parameters<typeof translate>[1], p?: Record<string, string | number>) => translate("en", k, p);
const pt = (k: Parameters<typeof translate>[1], p?: Record<string, string | number>) => translate("pt-BR", k, p);

describe("trayTooltip", () => {
  it("shows the counts and the time of the last check", () => {
    const s = trayTooltip(sum(), pt, "pt-BR", NOW);
    expect(s).toBe("DealScout — 12 em promoção · 3 no menor preço · checagem: 14:30");
  });
  it("follows the language", () => {
    expect(trayTooltip(sum(), en, "en", NOW)).toMatch(/^DealScout — 12 on sale · 3 at lowest price · checked: /);
  });
  it("says it has not checked yet", () => {
    expect(trayTooltip(null, pt, "pt-BR", NOW)).toBe("DealScout — ainda não checou");
    expect(trayTooltip(sum({ empty: "noAccount" }), pt, "pt-BR", NOW)).toBe("DealScout — ainda não checou");
  });
  it("flags a failed check, and a partial one", () => {
    const err = { code: "network", params: {}, message: "x" };
    expect(trayTooltip(sum({ checked: 0, error: err }), pt, "pt-BR", NOW)).toBe("DealScout — a última checagem falhou (14:30)");
    expect(trayTooltip(sum({ error: err }), pt, "pt-BR", NOW)).toMatch(/· com falhas$/);
  });
  it("copes with a summary whose error is a Steam pause", () => {
    const err = { code: "steamRateLimited", params: { source: "steam", until: at + 600 } };
    expect(trayTooltip(sum({ checked: 0, failed: 9, error: err }), pt, "pt-BR", NOW)).toBe("DealScout — a última checagem falhou (14:30)");
    expect(trayTooltip(sum({ error: err }), pt, "pt-BR", NOW)).toMatch(/· com falhas$/);
  });
  it("leaves the counts out for a summary saved without them", () => {
    expect(trayTooltip(sum({ onSale: undefined, atLow: undefined }), pt, "pt-BR", NOW)).toBe("DealScout — checagem: 14:30");
    expect(trayTooltip(sum({ onSale: 0, atLow: 0 }), pt, "pt-BR", NOW)).toContain("0 em promoção · 0 no menor preço");
  });
});

describe("trayTooltip lowest-price count (item 99)", () => {
  it("says 'at least' when some on-sale items were never looked up", () => {
    expect(trayTooltip(sum({ lowUnknown: 4 }), pt, "pt-BR", NOW)).toBe("DealScout — 12 em promoção · pelo menos 3 no menor preço · checagem: 14:30");
    expect(trayTooltip(sum({ lowUnknown: 4 }), en, "en", NOW)).toMatch(/12 on sale · at least 3 at lowest price/);
  });
  it("keeps the exact count when nothing is unknown", () => {
    expect(trayTooltip(sum({ lowUnknown: 0 }), pt, "pt-BR", NOW)).toContain("12 em promoção · 3 no menor preço");
  });
  it("leaves the lowest-price part out when nothing is known", () => {
    expect(trayTooltip(sum({ atLow: 0, lowUnknown: 12 }), pt, "pt-BR", NOW)).toBe("DealScout — 12 em promoção · checagem: 14:30");
    expect(trayTooltip(sum({ atLow: 0, lowUnknown: 5 }), pt, "pt-BR", NOW)).toBe("DealScout — 12 em promoção · checagem: 14:30");
  });
  it("stays within the tooltip limit", () => {
    expect(trayTooltip(sum({ onSale: 1234, atLow: 567, lowUnknown: 89 }), pt, "pt-BR", NOW).length).toBeLessThanOrEqual(TOOLTIP_MAX);
  });
});

describe("truncateTooltip", () => {
  it("keeps short text", () => expect(truncateTooltip("  DealScout ")).toBe("DealScout"));
  it("cuts to the limit with an ellipsis", () => {
    const s = truncateTooltip("a".repeat(300));
    expect(s.length).toBe(TOOLTIP_MAX);
    expect(s.endsWith("…")).toBe(true);
  });
  it("never splits a surrogate pair", () => {
    const s = truncateTooltip("🎮".repeat(100));
    expect(s.length).toBeLessThanOrEqual(TOOLTIP_MAX);
    expect(s.slice(0, -1)).toMatch(/^(?:🎮)+$/u);
  });
});
