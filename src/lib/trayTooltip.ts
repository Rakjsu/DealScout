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
    : t("tray.tip.counts", { sale: last.onSale, low: last.atLow ?? 0, when });
  return truncateTooltip(last.error ? `${base} · ${t("tray.tip.partial")}` : base);
}
