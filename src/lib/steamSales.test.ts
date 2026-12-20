import { describe, expect, it } from "vitest";
import {
  STEAM_SALES, calendarExhausted, currentSales, daysUntil, isRunning, pacificOffsetHours, pacificTenAm,
  saleEnd, saleStart, upcomingSales, type SteamSale,
} from "./steamSales";
import { en } from "../i18n/en";
import { ptBR } from "../i18n/pt-BR";

const mk = (id: string, start: string, end: string, kind: SteamSale["kind"] = "seasonal_sale"): SteamSale =>
  ({ id, nameKey: "sales.name.winter2026", start, end, kind, confirmed: true, source: "x" });
const utc = (s: string) => Date.parse(s);

describe("pacificTenAm", () => {
  it("uses UTC-8 in winter and UTC-7 in summer", () => {
    expect(pacificTenAm("2026-12-17")).toBe(utc("2026-12-17T18:00:00Z"));
    expect(pacificTenAm("2027-06-24")).toBe(utc("2027-06-24T17:00:00Z"));
  });
  it("switches on the right day (second Sunday of March, first Sunday of November)", () => {
    // 2027: DST starts Sunday 14 March, ends Sunday 7 November.
    expect(pacificOffsetHours("2027-03-13")).toBe(8);
    expect(pacificOffsetHours("2027-03-14")).toBe(7);
    expect(pacificOffsetHours("2027-11-06")).toBe(7);
    expect(pacificOffsetHours("2027-11-07")).toBe(8);
    // 2026: DST starts 8 March, ends 1 November.
    expect(pacificOffsetHours("2026-03-07")).toBe(8);
    expect(pacificOffsetHours("2026-03-08")).toBe(7);
    expect(pacificOffsetHours("2026-10-31")).toBe(7);
    expect(pacificOffsetHours("2026-11-01")).toBe(8);
  });
  it("matches Intl for the calendar dates", () => {
    const hourInLA = (ms: number) =>
      new Intl.DateTimeFormat("en-US", { timeZone: "America/Los_Angeles", hour: "numeric", hourCycle: "h23" }).format(ms);
    for (const s of STEAM_SALES) {
      expect(hourInLA(saleStart(s)), s.id).toBe("10");
      expect(hourInLA(saleEnd(s)), s.id).toBe("10");
    }
  });
  it("a sale crossing the March change keeps both ends at 10:00 Pacific", () => {
    // Spring Sale 18-25 March 2027 starts after DST began: UTC-7.
    const spring = STEAM_SALES.find((s) => s.id === "spring-2027")!;
    expect(saleStart(spring)).toBe(utc("2027-03-18T17:00:00Z"));
  });
});

describe("running and exact boundaries", () => {
  const s = mk("a", "2026-12-17", "2027-01-04");
  it("starts at 10:00 Pacific on the first day", () => {
    const start = utc("2026-12-17T18:00:00Z");
    expect(isRunning(s, start - 1)).toBe(false);
    expect(isRunning(s, start)).toBe(true);
  });
  it("ends at 10:00 Pacific on the last day (that instant is already over)", () => {
    const end = utc("2027-01-04T18:00:00Z");
    expect(isRunning(s, end - 1)).toBe(true);
    expect(isRunning(s, end)).toBe(false);
  });
});

describe("current and upcoming", () => {
  const a = mk("a", "2026-12-17", "2027-01-04");
  const b = mk("b", "2027-03-18", "2027-03-25");
  const c = mk("c", "2027-06-24", "2027-07-08");
  const f = mk("f", "2027-01-14", "2027-01-18", "fest");
  const all = [c, f, a, b];
  it("finds what runs now", () => {
    expect(currentSales(all, utc("2026-12-25T00:00:00Z")).map((s) => s.id)).toEqual(["a"]);
    expect(currentSales(all, utc("2027-02-01T00:00:00Z"))).toEqual([]);
  });
  it("lists the next ones in date order, optionally one kind", () => {
    const now = utc("2026-12-25T00:00:00Z");
    expect(upcomingSales(all, now).map((s) => s.id)).toEqual(["f", "b", "c"]);
    expect(upcomingSales(all, now, 2, "seasonal_sale").map((s) => s.id)).toEqual(["b", "c"]);
    expect(upcomingSales(all, now, 1).map((s) => s.id)).toEqual(["f"]);
  });
  it("an event that starts exactly now is current, not upcoming", () => {
    const now = saleStart(b);
    expect(currentSales(all, now).map((s) => s.id)).toEqual(["b"]);
    expect(upcomingSales(all, now).map((s) => s.id)).toEqual(["c"]);
  });
  it("counts days rounded up", () => {
    const now = saleStart(b);
    expect(daysUntil(b, now - 3 * 24 * 3_600_000)).toBe(3);
    expect(daysUntil(b, now - 3_600_000)).toBe(1);
    expect(daysUntil(b, now - 2.5 * 24 * 3_600_000)).toBe(3);
    expect(daysUntil(b, now)).toBe(0);
    expect(daysUntil(b, now + 1000)).toBe(0);
  });
});

describe("exhausted calendar", () => {
  it("an empty list is exhausted and has nothing current or upcoming", () => {
    expect(calendarExhausted([], 0)).toBe(true);
    expect(currentSales([], 0)).toEqual([]);
    expect(upcomingSales([], 0)).toEqual([]);
  });
  it("is exhausted only after the last end", () => {
    const a = mk("a", "2026-12-17", "2027-01-04");
    expect(calendarExhausted([a], utc("2027-01-04T17:59:59Z"))).toBe(false);
    expect(calendarExhausted([a], utc("2027-01-04T18:00:00Z"))).toBe(true);
  });
});

describe("the shipped calendar", () => {
  it("has 15 events, ids unique, start before end, all with names in both languages", () => {
    expect(STEAM_SALES).toHaveLength(15);
    expect(new Set(STEAM_SALES.map((s) => s.id)).size).toBe(15);
    for (const s of STEAM_SALES) {
      expect(saleStart(s), s.id).toBeLessThan(saleEnd(s));
      expect(en[s.nameKey], s.id).toBeTruthy();
      expect((ptBR as Record<string, string>)[s.nameKey], s.id).toBeTruthy();
    }
  });
  it("the winter sale is running on 2026-12-20", () => {
    const now = utc("2026-12-20T12:00:00Z");
    expect(currentSales(STEAM_SALES, now, "seasonal_sale").map((s) => s.id)).toEqual(["winter-2026"]);
    expect(upcomingSales(STEAM_SALES, now, 1, "seasonal_sale").map((s) => s.id)).toEqual(["spring-2027"]);
  });
});
