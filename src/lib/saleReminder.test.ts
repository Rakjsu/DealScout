import { describe, expect, it } from "vitest";
import { dueReminders, loadNotified, markNotified, saleStartSeconds, saveNotified } from "./saleReminder";
import { saleEnd, saleStart, type SteamSale } from "./steamSales";

const mk = (id: string, start: string, end: string, over: Partial<SteamSale> = {}): SteamSale =>
  ({ id, nameKey: "sales.name.winter2026", start, end, kind: "seasonal_sale", confirmed: true, source: "x", ...over });
const winter = mk("w", "2026-12-17", "2027-01-04");
const H = 3_600_000;
const start = saleStart(winter);
const end = saleEnd(winter);

describe("dueReminders", () => {
  it("announces the eve within 24 h of the start", () => {
    const r = dueReminders([winter], start - 23 * H, [], true);
    expect(r).toHaveLength(1);
    expect(r[0]).toMatchObject({ kind: "tomorrow", key: "w:tomorrow" });
  });
  it("says nothing earlier than a day before", () => {
    expect(dueReminders([winter], start - 25 * H, [], true)).toEqual([]);
  });
  it("announces the start", () => {
    const r = dueReminders([winter], start + H, [], true);
    expect(r[0]).toMatchObject({ kind: "started", key: "w:start" });
  });
  it("a start missed by more than a day becomes one 'ongoing' notice", () => {
    expect(dueReminders([winter], start + 25 * H, [], true)[0].kind).toBe("ongoing");
    expect(dueReminders([winter], end - 25 * H, [], true)[0].kind).toBe("ongoing");
  });
  it("the last 24 h send only 'ending', once, instead of started/ongoing", () => {
    for (const now of [end - H, end - 24 * H, end - 24 * H + 1]) {
      const r = dueReminders([winter], now, [], true);
      expect(r).toHaveLength(1);
      expect(r[0]).toMatchObject({ kind: "ending", key: "w:end" });
    }
    expect(dueReminders([winter], end - H, ["w:end"], true)).toEqual([]);
    // Even if "started" was never recorded, nothing "ongoing" follows the last call.
    expect(dueReminders([winter], end - H, ["w:end"], true)).toEqual([]);
    expect(dueReminders([winter], end - H, [], false)).toEqual([]);
  });
  it("'ending' is not sent before the start (a sale shorter than a day)", () => {
    const short = mk("s", "2026-12-17", "2026-12-18");
    const ss = saleStart(short);
    expect(dueReminders([short], ss - H, [], true)[0].kind).toBe("tomorrow");
    expect(dueReminders([short], ss + H, [], true)[0].kind).toBe("ending");
  });
  it("announces nothing once it has ended", () => {
    expect(dueReminders([winter], end, [], true)).toEqual([]);
    expect(dueReminders([winter], end + 10 * H, [], true)).toEqual([]);
  });
  it("does not repeat what was already announced", () => {
    expect(dueReminders([winter], start - H, ["w:tomorrow"], true)).toEqual([]);
    expect(dueReminders([winter], start + H, ["w:start"], true)).toEqual([]);
    expect(dueReminders([winter], start + 5 * 24 * H, new Set(["w:start"]), true)).toEqual([]);
  });
  it("the eve notice does not block the start notice", () => {
    expect(dueReminders([winter], start + H, ["w:tomorrow"], true)[0].kind).toBe("started");
  });
  it("is silent when switched off", () => {
    expect(dueReminders([winter], start + H, [], false)).toEqual([]);
  });
  it("ignores fests, Next Fest and unconfirmed dates", () => {
    const evs = [mk("f", "2026-12-17", "2027-01-04", { kind: "fest" }), mk("n", "2026-12-17", "2027-01-04", { kind: "next_fest" }),
      mk("u", "2026-12-17", "2027-01-04", { confirmed: false })];
    expect(dueReminders(evs, start + H, [], true)).toEqual([]);
  });
});

describe("markNotified", () => {
  it("adds sent keys; a start also covers the eve", () => {
    const sent = dueReminders([winter], start + H, [], true);
    expect(markNotified([], sent, [winter])).toEqual(["w:start", "w:tomorrow"]);
  });
  it("an 'ending' marks the start and the eve too", () => {
    const sent = dueReminders([winter], end - H, [], true);
    expect(markNotified([], sent, [winter])).toEqual(["w:end", "w:start", "w:tomorrow"]);
  });
  it("keeps the eve alone for an eve notice", () => {
    const sent = dueReminders([winter], start - H, [], true);
    expect(markNotified([], sent, [winter])).toEqual(["w:tomorrow"]);
  });
  it("drops keys of sales that left the calendar", () => {
    expect(markNotified(["old:start", "w:start"], [], [winter])).toEqual(["w:start"]);
  });
  it("after marking, the same moment announces nothing", () => {
    const sent = dueReminders([winter], start + H, [], true);
    const keys = markNotified([], sent, [winter]);
    expect(dueReminders([winter], start + 2 * H, keys, true)).toEqual([]);
  });
});

describe("saleStartSeconds", () => {
  it("lists confirmed seasonal sales that have not ended, in Unix seconds", () => {
    const evs = [winter, mk("f", "2026-12-17", "2027-01-04", { kind: "fest" }), mk("u", "2026-12-17", "2027-01-04", { confirmed: false }),
      mk("old", "2020-01-01", "2020-01-08")];
    expect(saleStartSeconds(evs, start)).toEqual([Math.floor(start / 1000)]);
    expect(saleStartSeconds(evs, end + 1)).toEqual([]);
    expect(saleStartSeconds([], start)).toEqual([]);
  });
});

describe("storage", () => {
  it("round-trips and survives garbage", () => {
    const mem: Record<string, string> = {};
    const store = { getItem: (k: string) => mem[k] ?? null, setItem: (k: string, v: string) => { mem[k] = v; } };
    saveNotified(["a:start"], store);
    expect(loadNotified(store)).toEqual(["a:start"]);
    mem["dealscout.saleReminders"] = "{oops";
    expect(loadNotified(store)).toEqual([]);
    mem["dealscout.saleReminders"] = JSON.stringify([1, "x:start", null]);
    expect(loadNotified(store)).toEqual(["x:start"]);
  });
});
