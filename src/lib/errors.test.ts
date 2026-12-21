import { describe, expect, it } from "vitest";
import { translate } from "../i18n";
import { errorText } from "./api";
import { ERROR_CODES, clockText, errorInfoText, isRateLimit, sourceErrorText } from "./errors";
import { checkResultText, summaryErrorText } from "./alerts";

const en = (k: Parameters<typeof translate>[1], p?: Record<string, string | number>) => translate("en", k, p);
const pt = (k: Parameters<typeof translate>[1], p?: Record<string, string | number>) => translate("pt-BR", k, p);

describe("errorInfoText", () => {
  it("has a sentence for every code in both languages, with no leftover placeholders or raw English", () => {
    for (const code of ERROR_CODES) {
      for (const t of [en, pt]) {
        const text = errorInfoText({ code, params: { source: "ggdeals", status: 503 }, message: "network error: boom" }, t);
        expect(text, code).toBeTruthy();
        expect(text, code).not.toMatch(/[{}]/);
        expect(text, code).not.toContain("boom");
      }
    }
  });
  it("names the source and status", () => {
    const e = { code: "status", params: { source: "itad", status: 503 } };
    expect(errorInfoText(e, en)).toBe("IsThereAnyDeal answered with an error (HTTP 503). Try again later.");
    expect(errorInfoText(e, pt)).toBe("IsThereAnyDeal respondeu com erro (HTTP 503). Tente novamente mais tarde.");
    expect(errorInfoText({ code: "timeout", params: { source: "steam" } }, pt)).toContain("Steam");
    expect(errorInfoText({ code: "connect" }, pt)).toContain("O serviço");
  });
  it("falls back to a generic sentence with the detail as a short suffix", () => {
    expect(errorInfoText({ code: "brandNew", message: "weird" }, pt)).toBe("Erro inesperado (detalhe: weird).");
    expect(errorInfoText({ code: "brandNew" }, en)).toBe("Unexpected error (detail: brandNew).");
  });
  it("fills the source a failed price call did not name", () => {
    expect(sourceErrorText({ code: "unauthorized" }, "ggdeals", en)).toContain("GG.deals");
    expect(sourceErrorText({ code: "unauthorized", params: { source: "steam" } }, "ggdeals", en)).toContain("Steam");
  });
  it("detects the rate limit by code", () => {
    expect(isRateLimit({ code: "rateLimited" })).toBe(true);
    expect(isRateLimit(null)).toBe(false);
  });
});

describe("errorText", () => {
  it("uses the code, falling back to kind", () => {
    expect(errorText({ kind: "http", code: "timeout", params: { source: "steam" }, message: "x" }, pt)).toContain("demorou demais");
    expect(errorText({ kind: "missingKey" }, en)).toBe("Set your Steam Web API key and SteamID in Settings.");
    expect(errorText({ kind: "cancelled", code: "cancelled" }, en)).toBe("Scan cancelled. Showing the previous list.");
  });
  it("never shows raw non-object errors", () => {
    expect(errorText("boom", pt)).toBe("Erro inesperado (detalhe: boom).");
    expect(errorText(null, en)).toBe("Unexpected error (detail: ?).");
  });
});

describe("checkResultText", () => {
  it("translates the summary error", () => {
    const s = { at: 0, checked: 0, failed: 0, alerts: [], error: { code: "rateLimited", params: { source: "ggdeals" } } };
    expect(checkResultText(s, pt)).toContain("GG.deals");
    expect(checkResultText(s, pt)).not.toMatch(/rate limit/i);
  });
});

describe("summaryErrorText", () => {
  const base = { at: 1, checked: 0, failed: 0, alerts: [] };
  it("adds the count of further failures", () => {
    const s = { ...base, error: { code: "timeout", params: { source: "steam" } }, moreErrors: 2 };
    expect(summaryErrorText(s, en)).toMatch(/\(\+2 more failed\)$/);
    expect(summaryErrorText(s, pt)).toMatch(/\(\+2 outra\(s\) falha\(s\)\)$/);
    expect(summaryErrorText({ ...s, moreErrors: 0 }, en)).not.toContain("more failed");
  });
  it("shows a saved legacy error with the generic sentence and its detail", () => {
    expect(summaryErrorText({ ...base, error: { code: "unknown", message: "wishlist: boom" } }, pt)).toBe("Erro inesperado (detalhe: wishlist: boom).");
  });
});

// Augmented Steam (temporary, remove when the ITAD key exists — item 66)
it("names Augmented Steam as a source", () => {
  expect(sourceErrorText({ code: "rateLimited", params: { source: "augmented" } }, "itad", en)).toContain("Augmented Steam");
});


describe("Steam rate-limit pause (item 85)", () => {
  const until = Math.floor(new Date(2026, 11, 20, 9, 5).getTime() / 1000);
  const info = { code: "steamRateLimited", params: { source: "steam", until } };
  it("formats the local clock with two digits", () => {
    expect(clockText(until)).toBe("09:05");
  });
  it("says when Steam calls resume, in both languages", () => {
    expect(errorInfoText(info, pt)).toBe("A Steam limitou as consultas; retomo às 09:05.");
    expect(errorInfoText(info, en)).toBe("Steam limited the requests; resuming at 09:05.");
  });
  it("reaches the user from a thrown backend error and from the check summary", () => {
    expect(errorText({ kind: "steamRateLimited", code: "steamRateLimited", params: info.params }, pt)).toContain("09:05");
    const s = { at: 1, checked: 0, failed: 5, alerts: [], error: info, moreErrors: 0 };
    expect(summaryErrorText(s, pt)).toContain("retomo às 09:05");
  });
  it("does not break without the time", () => {
    expect(errorInfoText({ code: "steamRateLimited" }, en)).toContain("--:--");
  });
});
