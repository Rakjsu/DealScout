import type { LoggedAlert } from "./api";
import { searchByName } from "./listFilter";

export type OfferKind = LoggedAlert["kind"];
/** Alert types in the order the filter lists them. */
export const OFFER_KINDS: readonly OfferKind[] = ["sale", "low", "free", "cheaper", "bundle", "released"];
export type OfferKindFilter = OfferKind | "all";

export type OfferFilters = { query: string; kind: OfferKindFilter; hideMuted: boolean };
/** Nothing is hidden by default: the history only shrinks when the user asks. */
export const DEFAULT_OFFER_FILTERS: OfferFilters = { query: "", kind: "all", hideMuted: false };

export function isOfferKind(v: unknown): v is OfferKind {
  return typeof v === "string" && (OFFER_KINDS as readonly string[]).includes(v);
}

/** True when any filter narrows the list. */
export function offersFiltered(f: OfferFilters): boolean {
  return f.query.trim() !== "" || f.kind !== "all" || f.hideMuted;
}

/** Rows matching the name and muted filters, whatever their type (what the type counts are based on). */
export function offersBeforeKind(log: LoggedAlert[], f: Pick<OfferFilters, "query" | "hideMuted">, isMuted: (appid: number) => boolean): LoggedAlert[] {
  const named = searchByName(log, f.query, (a) => a.name);
  return f.hideMuted ? named.filter((a) => !isMuted(a.appid)) : named;
}

/** Rows that pass every filter, keeping the log's order. */
export function filterOffers(log: LoggedAlert[], f: OfferFilters, isMuted: (appid: number) => boolean): LoggedAlert[] {
  const rows = offersBeforeKind(log, f, isMuted);
  return f.kind === "all" ? rows : rows.filter((a) => a.kind === f.kind);
}

/** How many rows each type has among the rows that pass the other filters; `all` is their total. */
export function offerKindCounts(log: LoggedAlert[], f: Pick<OfferFilters, "query" | "hideMuted">, isMuted: (appid: number) => boolean): Record<OfferKindFilter, number> {
  const rows = offersBeforeKind(log, f, isMuted);
  const out = { all: rows.length, sale: 0, low: 0, free: 0, cheaper: 0, bundle: 0, released: 0 } as Record<OfferKindFilter, number>;
  for (const a of rows) if (isOfferKind(a.kind)) out[a.kind]++;
  return out;
}

/** How many rows are out of view: `muted` only by "hide muted", `filtered` by the search or the type. */
export function offersHidden(log: LoggedAlert[], f: OfferFilters, isMuted: (appid: number) => boolean): { filtered: number; muted: number } {
  const withMuted = filterOffers(log, { ...f, hideMuted: false }, isMuted);
  return { filtered: log.length - withMuted.length, muted: withMuted.length - filterOffers(log, f, isMuted).length };
}

/** A notification click only matters for this long: a request left behind (the Offers tab was never opened) must not act on a later visit. */
export const FOCUS_TTL_MS = 60_000;

/** True when a focus request made at `n` (ms) is too old to act on at `now`. A request stamped in the future is not expired. */
export function focusExpired(n: number, now: number, ttlMs = FOCUS_TTL_MS): boolean {
  return now - n > ttlMs;
}
