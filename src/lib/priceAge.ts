import type { TranslationKey } from "../i18n/en";
import type { CheckSummary } from "./alerts";

type T = (k: TranslationKey, p?: Record<string, string | number>) => string;

/** A check older than this many times the configured interval counts as outdated. */
export const STALE_FACTOR = 2;

/** Local clock time of a Unix-seconds instant when it is on the same day as `nowMs`, else short date and time. */
export function whenText(secs: number, nowMs: number, locale: string): string {
  const d = new Date(secs * 1000);
  const n = new Date(nowMs);
  const sameDay = d.getFullYear() === n.getFullYear() && d.getMonth() === n.getMonth() && d.getDate() === n.getDate();
  return sameDay
    ? d.toLocaleTimeString(locale, { timeStyle: "short" })
    : d.toLocaleString(locale, { dateStyle: "short", timeStyle: "short" });
}

/** "just now", "5 min ago", "2 h ago", "3 d ago" (a time in the future counts as just now). */
export function agoText(secs: number, nowMs: number, t: T): string {
  const age = Math.max(0, Math.floor(nowMs / 1000) - secs);
  if (age < 60) return t("deals.ago.now");
  if (age < 3600) return t("deals.ago.min", { n: Math.floor(age / 60) });
  if (age < 86400) return t("deals.ago.hour", { n: Math.floor(age / 3600) });
  return t("deals.ago.day", { n: Math.floor(age / 86400) });
}

export type PriceAge = { kind: "never" } | { kind: "known"; at: number; stale: boolean };

/** True when the check failed outright: nothing was priced, so the prices shown are older than it. */
export function failedOutright(last: CheckSummary | null | undefined): boolean {
  return !!last && !!last.error && last.checked === 0;
}

/**
 * When prices were last fetched, and whether that is older than twice the check interval. A check that
 * failed outright does not count: the time comes from `priceAt` (carried over by the backend), or from
 * `at` of an older save that priced something.
 */
export function priceAge(last: CheckSummary | null | undefined, nowMs: number, intervalHours: number): PriceAge {
  if (!last || !(last.at > 0) || last.empty) return { kind: "never" };
  const at = last.priceAt ?? (last.checked > 0 ? last.at : 0);
  if (!(at > 0)) return { kind: "never" };
  const ageSecs = Math.floor(nowMs / 1000) - at;
  return { kind: "known", at, stale: ageSecs > STALE_FACTOR * Math.max(1, intervalHours) * 3600 };
}

/**
 * How many items of the last check kept an old price because Steam did not return them (whole
 * wishlist and missing DLCs, not only the listed deals). Items whose lowest-price lookup was skipped
 * (`uncheckedLows`) have a fresh price and are not counted. 0 when there is no check to judge by.
 */
export function unpricedItems(last: CheckSummary | null | undefined): number {
  if (!last || !(last.at > 0) || last.empty) return 0;
  return last.failed;
}
