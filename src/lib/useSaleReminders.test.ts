import { describe, expect, it, vi } from "vitest";
import { en } from "../i18n/en";
import type { SteamSale } from "./steamSales";

vi.mock("@tauri-apps/plugin-notification", () => ({ sendNotification: vi.fn() }));
vi.mock("./api", () => ({ api: {} }));

import { reminderNotification } from "./useSaleReminders";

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
