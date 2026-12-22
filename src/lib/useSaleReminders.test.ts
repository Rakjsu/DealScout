import { describe, expect, it, vi } from "vitest";
import { en } from "../i18n/en";
import { ptBR } from "../i18n/pt-BR";
import type { CheckSummary } from "./alerts";
import type { SteamSale } from "./steamSales";

vi.mock("@tauri-apps/plugin-notification", () => ({ sendNotification: vi.fn() }));
vi.mock("./api", () => ({ api: {} }));

import { endingWishlistOnSale, reminderNotification } from "./useSaleReminders";

const sale: SteamSale = { id: "w", nameKey: "sales.name.winter2026", start: "2026-12-17", end: "2027-01-04", kind: "seasonal_sale", confirmed: true, source: "x" };
const t = (k: keyof typeof en, p?: Record<string, string | number>) =>
  String(en[k]).replace(/\{(\w+)\}/g, (_, n) => String(p?.[n] ?? `{${n}}`));

describe("reminderNotification", () => {
  it("eve: names the sale, no date", () => {
    const n = reminderNotification({ key: "w:tomorrow", kind: "tomorrow", sale }, t, "en");
    expect(n.title).toBe("DealScout");
    expect(n.body).toBe(`${en["sales.name.winter2026"]} starts tomorrow.`);
  });
  it("started/ongoing: the end date is the Pacific calendar day, like the banner", () => {
    const started = reminderNotification({ key: "w:start", kind: "started", sale }, t, "en").body;
    const ongoing = reminderNotification({ key: "w:ongoing", kind: "ongoing", sale }, t, "en").body;
    expect(started).toContain("Jan 4, 2027");
    expect(started).toContain("has started");
    expect(ongoing).toContain("Jan 4, 2027");
    expect(ongoing).toContain("is on");
  });
});

describe("ending reminder text", () => {
  const ending = { key: "w:end", kind: "ending" as const, sale };
  const tp = (k: keyof typeof en, p?: Record<string, string | number>) =>
    String(ptBR[k]).replace(/\{(\w+)\}/g, (_, n) => String(p?.[n] ?? `{${n}}`));
  it("names the sale and the local end date and time, no numbers without data", () => {
    const b = reminderNotification(ending, t, "en").body;
    expect(b).toContain(en["sales.name.winter2026"]);
    expect(b).toMatch(/Last call: .* ends .*2027/);
    expect(b).not.toContain("wishlist");
    expect(b).not.toContain("{");
  });
  it("adds the wishlist count, singular and plural", () => {
    expect(reminderNotification(ending, t, "en", 1).body).toContain("1 wishlist item is on sale.");
    expect(reminderNotification(ending, t, "en", 7).body).toContain("7 wishlist items are on sale.");
  });
  it("speaks pt-BR", () => {
    expect(reminderNotification(ending, tp, "pt-BR").body).toContain("Última chamada");
    expect(reminderNotification(ending, tp, "pt-BR", 1).body).toContain("1 item da lista de desejos está em promoção.");
    expect(reminderNotification(ending, tp, "pt-BR", 3).body).toContain("3 itens da lista de desejos estão em promoção.");
  });
});

describe("endingWishlistOnSale", () => {
  const NOW = 1_800_000_000_000;
  const sum = (over: Partial<CheckSummary> = {}): CheckSummary =>
    ({ at: NOW / 1000 - 3600, checked: 20, failed: 0, alerts: [], error: null, wishlistOnSale: 4, ...over });
  it("uses a good check from the last 24 h", () => {
    expect(endingWishlistOnSale(sum(), NOW)).toBe(4);
  });
  it("is left out without data, when old, with nothing checked or at zero", () => {
    expect(endingWishlistOnSale(null, NOW)).toBeNull();
    expect(endingWishlistOnSale(sum({ wishlistOnSale: null }), NOW)).toBeNull();
    expect(endingWishlistOnSale(sum({ wishlistOnSale: undefined }), NOW)).toBeNull();
    expect(endingWishlistOnSale(sum({ wishlistOnSale: 0 }), NOW)).toBeNull();
    expect(endingWishlistOnSale(sum({ at: NOW / 1000 - 25 * 3600 }), NOW)).toBeNull();
    expect(endingWishlistOnSale(sum({ checked: 0 }), NOW)).toBeNull();
  });
  it("is left out after a partial check (failures or an error): the count would be too low", () => {
    expect(endingWishlistOnSale(sum({ failed: 3 }), NOW)).toBeNull();
    expect(endingWishlistOnSale(sum({ error: { code: "RATE_LIMITED" } as CheckSummary["error"] }), NOW)).toBeNull();
  });
});
