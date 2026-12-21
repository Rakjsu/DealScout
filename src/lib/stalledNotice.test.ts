import { describe, expect, it } from "vitest";
import { translate } from "../i18n";
import { stalledNotification } from "./stalledNotice";
import { formatWhen } from "./format";

const en = (k: Parameters<typeof translate>[1], p?: Record<string, string | number>) => translate("en", k, p);
const pt = (k: Parameters<typeof translate>[1], p?: Record<string, string | number>) => translate("pt-BR", k, p);

describe("stalledNotification", () => {
  const since = 1_700_000_000;
  it("says since when and opens Settings", () => {
    const n = stalledNotification(since, en, "en")!;
    expect(n.body).toBe(`DealScout cannot check prices since ${formatWhen(since, "en")}`);
    expect(n.extra).toEqual({ tab: "settings" });
  });
  it("has the text in pt-BR", () => {
    expect(stalledNotification(since, pt, "pt-BR")!.body).toBe(`DealScout não consegue checar preços desde ${formatWhen(since, "pt-BR")}`);
  });
  it("ignores a bad payload", () => {
    for (const v of [null, undefined, "x", 0, -1, NaN]) expect(stalledNotification(v, en, "en")).toBeNull();
  });
});
