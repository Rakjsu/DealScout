import type { TranslationKey } from "../i18n/en";
import type { CheckSummary } from "./alerts";
import { whenText } from "./priceAge";

type T = (k: TranslationKey, p?: Record<string, string | number>) => string;

/** Windows shows 127 UTF-16 units of a tray tooltip; stay a little under it. */
export const TOOLTIP_MAX = 120;

/** Cuts to `max` UTF-16 units with an ellipsis, never splitting a surrogate pair. */
export function truncateTooltip(text: string, max = TOOLTIP_MAX): string {
  const s = text.trim();
  if (s.length <= max) return s;
  let end = max - 1;
  const code = s.charCodeAt(end - 1);
  if (code >= 0xd800 && code <= 0xdbff) end -= 1; // would cut a pair in half
  return s.slice(0, end).trimEnd() + "…";
}

/**
 * "N on sale · [at least] M at lowest price". The low count uses every lowest price the app knows;
 * items never looked up (`lowUnknown`) make it "at least", and when none is known to be at its low (a
 * "at least 0" would only be awkward) the part is left out instead of showing a misleading 0. A summary from
 * before `lowUnknown` existed keeps the plain count.
 */
function lowPart(last: CheckSummary, t: T, when: string): string {
  const sale = last.onSale ?? 0, low = last.atLow ?? 0, unknown = last.lowUnknown ?? 0;
  if (unknown > 0 && low === 0) return t("tray.tip.countsNoLow", { sale, when });
  return t(unknown > 0 ? "tray.tip.countsAtLeast" : "tray.tip.counts", { sale, low, when });
}

/**
 * The tray icon's tooltip from the last check: counts and time of the last check, "not checked yet"
 * when there is none, and a discreet note when it failed. Counts are left out for a summary saved
 * before they existed.
 */
export function trayTooltip(last: CheckSummary | null | undefined, t: T, locale: string, nowMs: number): string {
  if (!last || !(last.at > 0) || last.empty) return truncateTooltip(t("tray.tip.never"));
  const when = whenText(last.at, nowMs, locale);
  if (last.error && last.checked === 0) return truncateTooltip(t("tray.tip.failed", { when }));
  const base = last.onSale == null
    ? t("tray.tip.time", { when })
    : lowPart(last, t, when);
  return truncateTooltip(last.error ? `${base} · ${t("tray.tip.partial")}` : base);
}
