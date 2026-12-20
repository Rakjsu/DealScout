import { formatPrice } from "./format";
import type { TranslationKey } from "../i18n/en";

export type Alert = { appid: number; name: string; kind: "sale" | "low"; discount: number; price: number; currency: string };
export type CheckSummary = { at: number; checked: number; failed: number; alerts: Alert[]; error: string | null };
export type WatchInfo = {
  intervalHours: number; notify: boolean; keepInTray: boolean; running: boolean;
  last: CheckSummary | null; nextDue: number;
};
type T = (k: TranslationKey, p?: Record<string, string | number>) => string;

/** How many items a grouped notification names before "and N more". */
const LISTED = 4;

/** One notification for a whole check: a single item is named, several are listed. */
export function alertNotification(alerts: Alert[], t: T, lang: string): { title: string; body: string } | null {
  if (alerts.length === 0) return null;
  const detail = (a: Alert) => `-${a.discount}% · ${formatPrice(a.price, a.currency, lang)}`;
  if (alerts.length === 1) {
    const a = alerts[0];
    return { title: t(a.kind === "low" ? "alert.lowOne" : "alert.saleOne", { name: a.name }), body: detail(a) };
  }
  const lows = alerts.filter((a) => a.kind === "low").length;
  const lines = alerts.slice(0, LISTED).map((a) => `${a.kind === "low" ? "★ " : ""}${a.name} (${detail(a)})`);
  if (alerts.length > LISTED) lines.push(t("alert.more", { n: alerts.length - LISTED }));
  return {
    title: lows > 0 ? t("alert.manyWithLow", { n: alerts.length, lows }) : t("alert.many", { n: alerts.length }),
    body: lines.join("\n"),
  };
}
