import { describe, it, expect } from "vitest";
import { en } from "./en";
import { ptBR } from "./pt-BR";
import { translate } from "./index";

describe("i18n", () => {
  it("pt-BR has every English key, non-empty", () => {
    for (const k of Object.keys(en)) {
      expect((ptBR as Record<string, string>)[k], k).toBeTruthy();
    }
  });
  it("en and pt-BR have exactly the same keys", () => {
    expect(Object.keys(ptBR).sort()).toEqual(Object.keys(en).sort());
  });
  it("interpolates params", () => {
    expect(translate("en", "scan.progress", { done: 3, total: 10 })).toBe("Scanning 3 of 10 games…");
  });
});
