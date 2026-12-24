import { describe, it, expect, beforeEach, afterEach, vi } from "vitest";
import { createElement } from "react";
import { createRoot } from "react-dom/client";
import { act } from "react";
import { en } from "./en";
import { ptBR } from "./pt-BR";
import { translate, initialLang, isLangCode, applyHtmlLang, I18nProvider, useI18n } from "./index";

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
  it("keeps the value as it is, $ signs included", () => {
    for (const code of ["SAVE$$20", "A$&B"]) expect(translate("en", "shop.voucher", { code })).toBe(`coupon ${code}`);
  });
  const placeholders = (v: string) => [...v.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();
  it("placeholders match per key between en and pt-BR", () => {
    for (const k of Object.keys(en)) {
      expect(placeholders((ptBR as Record<string, string>)[k]), k).toEqual(placeholders((en as Record<string, string>)[k]));
    }
  });
  it("no blank strings in either language", () => {
    for (const [k, v] of Object.entries(en)) expect(v.trim(), `en ${k}`).not.toBe("");
    for (const [k, v] of Object.entries(ptBR)) expect(v.trim(), `pt-BR ${k}`).not.toBe("");
  });
});

describe("language persistence", () => {
  const setNav = (l: string) => vi.spyOn(navigator, "language", "get").mockReturnValue(l);
  beforeEach(() => localStorage.clear());
  afterEach(() => vi.restoreAllMocks());

  it("isLangCode only accepts supported codes", () => {
    expect(isLangCode("en")).toBe(true);
    expect(isLangCode("pt-BR")).toBe(true);
    for (const bad of ["fr", "", "toString", "__proto__", null, undefined, 3]) expect(isLangCode(bad)).toBe(false);
  });
  it("uses a valid saved language", () => {
    setNav("en-US");
    localStorage.setItem("dealscout_lang", "pt-BR");
    expect(initialLang()).toBe("pt-BR");
  });
  it("ignores garbage and falls back to the browser language", () => {
    setNav("pt-PT");
    localStorage.setItem("dealscout_lang", "klingon");
    expect(initialLang()).toBe("pt-BR");
    localStorage.setItem("dealscout_lang", "constructor");
    setNav("en-GB");
    expect(initialLang()).toBe("en");
  });
  it("survives blocked storage on read and write", () => {
    setNav("pt-BR");
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => { throw new DOMException("blocked", "SecurityError"); });
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => { throw new DOMException("blocked", "SecurityError"); });
    expect(initialLang()).toBe("pt-BR");
    let setter: ((l: "en" | "pt-BR") => void) | undefined;
    function Probe() { setter = useI18n().setLang; return null; }
    const root = createRoot(document.createElement("div"));
    act(() => root.render(createElement(I18nProvider, null, createElement(Probe))));
    expect(() => act(() => setter!("en"))).not.toThrow();
    act(() => root.unmount());
  });
});

describe("<html lang>", () => {
  beforeEach(() => localStorage.clear());
  it("applyHtmlLang sets the attribute", () => {
    applyHtmlLang("pt-BR");
    expect(document.documentElement.lang).toBe("pt-BR");
    applyHtmlLang("en");
    expect(document.documentElement.lang).toBe("en");
  });
  it("provider sets it on load and on change", () => {
    localStorage.setItem("dealscout_lang", "pt-BR");
    let setter: ((l: "en" | "pt-BR") => void) | undefined;
    function Probe() { setter = useI18n().setLang; return null; }
    const root = createRoot(document.createElement("div"));
    act(() => root.render(createElement(I18nProvider, null, createElement(Probe))));
    expect(document.documentElement.lang).toBe("pt-BR");
    act(() => setter!("en"));
    expect(document.documentElement.lang).toBe("en");
    expect(localStorage.getItem("dealscout_lang")).toBe("en");
    act(() => root.unmount());
  });
});
