import { describe, it, expect } from "vitest";
import { DEFAULT_OFFER_FILTERS, FOCUS_TTL_MS, filterOffers, focusExpired, offerKindCounts, offersFiltered, offersHidden } from "./offersFilter";
import type { LoggedAlert } from "./api";

const row = (appid: number, name: string, kind: LoggedAlert["kind"]) =>
  ({ appid, name, kind, discount: 10, price: 100, currency: "USD", at: appid }) as unknown as LoggedAlert;
const log = [row(1, "Pokémon Sword", "sale"), row(2, "Dark Souls", "low"), row(3, "Dark Void", "sale"), row(4, "Portal", "free")];
const muted = (id: number) => id === 2;

describe("filterOffers", () => {
  it("shows everything by default, even muted items", () => {
    expect(filterOffers(log, DEFAULT_OFFER_FILTERS, muted)).toEqual(log);
  });
  it("filters by name ignoring case and accents", () => {
    expect(filterOffers(log, { ...DEFAULT_OFFER_FILTERS, query: "POKEMON" }, muted).map((a) => a.appid)).toEqual([1]);
  });
  it("filters by type", () => {
    expect(filterOffers(log, { ...DEFAULT_OFFER_FILTERS, kind: "sale" }, muted).map((a) => a.appid)).toEqual([1, 3]);
  });
  it("hides muted only when asked", () => {
    expect(filterOffers(log, { ...DEFAULT_OFFER_FILTERS, hideMuted: true }, muted).map((a) => a.appid)).toEqual([1, 3, 4]);
  });
  it("combines the filters", () => {
    expect(filterOffers(log, { query: "dark", kind: "sale", hideMuted: true }, muted).map((a) => a.appid)).toEqual([3]);
    expect(filterOffers(log, { query: "dark", kind: "free", hideMuted: false }, muted)).toEqual([]);
  });
});

describe("offerKindCounts", () => {
  it("counts each type and the total", () => {
    expect(offerKindCounts(log, DEFAULT_OFFER_FILTERS, muted)).toEqual({ all: 4, sale: 2, low: 1, free: 1, cheaper: 0, bundle: 0, released: 0 });
  });
  it("respects the name and muted filters but not the type", () => {
    const c = offerKindCounts(log, { query: "dark", hideMuted: true }, muted);
    expect(c).toMatchObject({ all: 1, sale: 1, low: 0 });
  });
});

describe("offersFiltered", () => {
  it("is false for the defaults and true when any filter is set", () => {
    expect(offersFiltered(DEFAULT_OFFER_FILTERS)).toBe(false);
    expect(offersFiltered({ ...DEFAULT_OFFER_FILTERS, query: " " })).toBe(false);
    expect(offersFiltered({ ...DEFAULT_OFFER_FILTERS, query: "a" })).toBe(true);
    expect(offersFiltered({ ...DEFAULT_OFFER_FILTERS, kind: "low" })).toBe(true);
    expect(offersFiltered({ ...DEFAULT_OFFER_FILTERS, hideMuted: true })).toBe(true);
  });
});

describe("offersHidden", () => {
  it("is zero with the defaults", () => {
    expect(offersHidden(log, DEFAULT_OFFER_FILTERS, muted)).toEqual({ filtered: 0, muted: 0 });
  });
  it("counts muted rows only when they would otherwise show", () => {
    expect(offersHidden(log, { query: "dark", kind: "all", hideMuted: true }, muted)).toEqual({ filtered: 2, muted: 1 });
    expect(offersHidden(log, { query: "", kind: "sale", hideMuted: true }, muted)).toEqual({ filtered: 2, muted: 0 });
  });
});

describe("focusExpired", () => {
  it("holds for 60 s, then lapses", () => {
    expect(focusExpired(1_000, 1_000)).toBe(false);
    expect(focusExpired(1_000, 1_000 + FOCUS_TTL_MS)).toBe(false);
    expect(focusExpired(1_000, 1_000 + FOCUS_TTL_MS + 1)).toBe(true);
  });
  it("a stamp in the future is not expired", () => {
    expect(focusExpired(5_000, 1_000)).toBe(false);
  });
});
