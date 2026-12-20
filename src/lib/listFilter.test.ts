import { describe, it, expect } from "vitest";
import { matchesQuery, normalizeText, searchByName, mutedHiddenCount, searchMissing, splitMuted } from "./listFilter";
import type { MissingDlc } from "./api";

const dlc = (gameAppid: number, gameName: string, appid: number, name: string) =>
  ({ gameAppid, gameName, dlc: { appid, name } }) as unknown as MissingDlc;

describe("normalizeText", () => {
  it("drops accents and case, collapses spaces", () => {
    expect(normalizeText("  Pokémon   AÇÃO\tÜber ")).toBe("pokemon acao uber");
  });
  it("is stable for empty text", () => {
    expect(normalizeText("   ")).toBe("");
  });
});

describe("matchesQuery", () => {
  it("ignores accents and case in both sides", () => {
    expect(matchesQuery("Pokémon Sword", "pokemon")).toBe(true);
    expect(matchesQuery("Pokemon Sword", "POKÉMON")).toBe(true);
    expect(matchesQuery("Ação Total", "acao")).toBe(true);
  });
  it("ignores extra spaces", () => {
    expect(matchesQuery("Dark  Souls III", "  dark souls ")).toBe(true);
  });
  it("empty or blank text matches everything", () => {
    expect(matchesQuery("Anything", "")).toBe(true);
    expect(matchesQuery("Anything", "   ")).toBe(true);
  });
  it("no match", () => {
    expect(matchesQuery("Hades", "zelda")).toBe(false);
  });
});

describe("searchByName", () => {
  const items = [{ name: "Café Mania" }, { name: "Hades" }];
  it("filters and keeps all on empty", () => {
    expect(searchByName(items, "cafe", (i) => i.name)).toEqual([items[0]]);
    expect(searchByName(items, "", (i) => i.name)).toBe(items);
  });
});

describe("searchMissing", () => {
  const list = [
    dlc(1, "Pokémon Quest", 10, "Season Pass"),
    dlc(1, "Pokémon Quest", 11, "Skin Azul"),
    dlc(2, "Hades", 20, "Skin Pokémon"),
    dlc(2, "Hades", 21, "Trilha"),
  ];
  it("a game match keeps all its DLCs, a DLC match only that DLC", () => {
    expect(searchMissing(list, "pokemon").map((m) => m.dlc.appid)).toEqual([10, 11, 20]);
    expect(searchMissing(list, "trilha").map((m) => m.dlc.appid)).toEqual([21]);
    expect(searchMissing(list, "zzz")).toEqual([]);
  });
  it("empty text keeps the list", () => {
    expect(searchMissing(list, " ")).toBe(list);
  });
});

describe("splitMuted", () => {
  const isMuted = (n: number) => n % 2 === 0;
  it("hides and counts when on", () => {
    expect(splitMuted([1, 2, 3, 4], isMuted, true)).toEqual({ kept: [1, 3], hidden: 2 });
  });
  it("keeps everything when off", () => {
    expect(splitMuted([1, 2], isMuted, false)).toEqual({ kept: [1, 2], hidden: 0 });
  });
});

describe("mutedHiddenCount", () => {
  const count = (l: number[]) => l.filter((n) => n > 1).length;
  it("is 0 when nothing was split off, without counting", () => {
    const all = [1, 2];
    expect(mutedHiddenCount(all, all, () => { throw new Error("no count"); })).toBe(0);
  });
  it("counts only what the view would have shown", () => {
    expect(mutedHiddenCount([1, 2, 3, 4], [1, 4], count)).toBe(2);
  });
  it("never goes negative", () => {
    expect(mutedHiddenCount([1, 2], [2], () => 0)).toBe(0);
  });
});
