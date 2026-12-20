import { describe, expect, it } from "vitest";
import { scanCounts, scanDoneNotification } from "./scanNotice";
import { translate } from "../i18n";
import type { MissingDlc, ScanResult } from "./api";

const tEn = (k: Parameters<typeof translate>[1], p?: Record<string, string | number>) => translate("en", k, p);
const tPt = (k: Parameters<typeof translate>[1], p?: Record<string, string | number>) => translate("pt-BR", k, p);
const m = (dlc: number, game: number, over: Partial<MissingDlc> = {}): MissingDlc =>
  ({ gameAppid: game, gameName: "G", coveredBy: [], includes: [],
    dlc: { appid: dlc, name: "D", kind: "dlc", isFree: false, dlc: [], price: null, headerImage: null }, ...over }) as MissingDlc;
const res = (items: MissingDlc[]): ScanResult => ({ items, failedGames: 0, failedItems: 0, scannedAt: 1 });

describe("scanCounts", () => {
  it("ignores covered and region-locked, counts distinct games", () => {
    const items = [m(1, 10), m(2, 10), m(3, 11, { coveredBy: ["x"] }),
      m(4, 12, { dlc: { ...m(4, 12).dlc, regionLocked: true } })];
    expect(scanCounts(items)).toEqual({ dlcs: 2, games: 1 });
  });
});

describe("scanDoneNotification", () => {
  it("summarizes in English and Portuguese", () => {
    const r = res([m(1, 10), m(2, 11)]);
    expect(scanDoneNotification({ result: r }, tEn).body).toBe("2 DLCs missing in 2 games");
    const pt = scanDoneNotification({ result: res([m(1, 10)]) }, tPt);
    expect(pt.title).toBe("Scan de DLCs terminado");
    expect(pt.body).toBe("Você ainda não tem 1 DLC em 1 jogo");
  });
  it("reports a failure", () => {
    expect(scanDoneNotification({ result: null, errorMessage: "boom" }, tPt).body).toBe("O scan falhou: boom");
  });
});
