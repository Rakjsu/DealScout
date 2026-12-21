import type { Alert } from "./alerts";

export type OpenTab = "deals" | "wishlist" | "missingDlcs" | "offers" | "settings";
export type OpenTarget = { tab: OpenTab | null; appid: number | null };

const TABS: readonly string[] = ["deals", "wishlist", "missingDlcs", "offers", "settings"];
const MAX_APPID = 4294967295;

/** The `extra` a notification carries; the Rust side validates it again when the click comes back. */
export type NotifyExtra = { tab?: OpenTab; appid?: number };

/** Checks the target the backend reports for a notification click (same rules as the Rust side). */
export function sanitizeOpenTarget(v: unknown): OpenTarget {
  const none: OpenTarget = { tab: null, appid: null };
  if (typeof v !== "object" || v === null || Array.isArray(v)) return none;
  const o = v as Record<string, unknown>;
  if (typeof o.tab !== "string" || !TABS.includes(o.tab)) return none;
  const n = o.appid;
  const appid = typeof n === "number" && Number.isInteger(n) && n > 0 && n <= MAX_APPID ? n : null;
  return { tab: o.tab as OpenTab, appid };
}

/** Where a price-alert notification goes: its item when it names just one, else the offers list. */
export function alertsExtra(alerts: Pick<Alert, "appid">[]): NotifyExtra {
  if (alerts.length === 0) return {};
  return alerts.length === 1 ? { tab: "offers", appid: alerts[0].appid } : { tab: "offers" };
}
