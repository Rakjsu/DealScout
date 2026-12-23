import { formatDayTime, formatPrice } from "./format";
import type { TranslationKey } from "../i18n/en";
import { errorInfoText, type ErrorInfo } from "./errors";

export type Alert = { appid: number; name: string; kind: "sale" | "low" | "free" | "cheaper" | "bundle" | "released"; discount: number; price: number; currency: string;
  /** Cheaper alerts: the Steam price it is compared with (cents of `currency`) and the GG.deals page. */
  steamPrice?: number | null; url?: string | null;
  /** Bundle alerts: `name` is the game it completes, `price` the cost through the bundle, `steamPrice` the separate cost, `discount` the saving %. */
  bundleName?: string | null;
  /** Sale alerts: the lowest price ever (cents of `currency`), when known and below `price` (item 88). */
  lowPrice?: number | null;
  /** Wishlist bundle alerts (item 95): how many wishlist items the bundle holds; `name` is then the dearest of them. */
  bundleItems?: number | null;
  /** Cheaper alerts (item 111): Unix seconds when that GG.deals price was fetched; absent in older alerts. */
  outsideAt?: number | null;
};
export type CheckSummary = {
  at: number; checked: number; failed: number; alerts: Alert[]; error: ErrorInfo | null;
  /** Failures besides `error` (a second source that also failed). */
  moreErrors?: number;
  /** On-sale items whose lowest price was not looked up this round (over the GG.deals budget). */
  uncheckedLows?: number;
  /** Wishlist items waiting for the comparison with other stores (they take turns); null without a GG.deals key or with the alert off, absent in old saves. */
  uncheckedWishes?: number | null;
  /** Why nothing was checked: no SteamID saved, or an empty wishlist and no scan yet. */
  empty?: "noAccount" | "nothingToWatch" | null;
  /** Priced, non-muted items on sale in this check, and how many of them are at their lowest price ever (absent in old saves). */
  onSale?: number | null; atLow?: number | null;
  /** On-sale items with no known lowest price (never looked up): `atLow` is then "at least"; absent in old saves. */
  lowUnknown?: number | null;
  /** When prices were last fetched (a failed attempt does not move it); absent in old saves. */
  priceAt?: number | null;
  /** Non-muted wishlist items on sale in this check (not missing DLCs); null when the wishlist was not read, absent in old saves. */
  wishlistOnSale?: number | null;
  /** Of those, the ones at their lowest price ever and the ones with no known lowest price; null when the wishlist was not read, absent in old saves. */
  wishlistAtLow?: number | null; wishlistLowUnknown?: number | null;
};
export type WatchInfo = {
  intervalHours: number; notify: boolean; keepInTray: boolean; notifySales: boolean; cheaperPct: number; minAlertDiscount: number; minDlcAlertDiscount: number | null; topPriorityAlways: number; running: boolean;
  last: CheckSummary | null; nextDue: number;
  /** Unix seconds of the last saved DLC scan (0 = none or unknown) and the age (seconds) after which it counts as old (item 110). */
  scannedAt: number; scanMaxAge: number;
};
type T = (k: TranslationKey, p?: Record<string, string | number>) => string;

/** The check's error sentence, with "(+N more)" when other sources failed too. */
export function summaryErrorText(s: CheckSummary, t: T): string {
  if (!s.error) return "";
  const base = errorInfoText(s.error, t);
  return s.moreErrors ? `${base} ${t("watch.moreErrors", { n: s.moreErrors })}` : base;
}

/** One line saying how a check went (for "Check now", in Settings or the tray). */
export function checkResultText(s: CheckSummary, t: T): string {
  if (s.error) return summaryErrorText(s, t);
  if (s.empty) return t(s.empty === "noAccount" ? "watch.emptyNoAccount" : "watch.emptyNothing");
  return s.alerts.length ? t("watch.foundAlerts", { n: s.alerts.length }) : t("watch.noAlerts");
}

/** "R$ 5,00 above the lowest price" for a sale alert that carries the lowest price; "" otherwise. */
export function lowGapText(a: Alert, t: T, lang: string): string {
  if (a.kind !== "sale" || a.lowPrice == null || !(a.lowPrice > 0) || a.lowPrice >= a.price) return "";
  return t("alert.aboveLow", { gap: formatPrice(a.price - a.lowPrice, a.currency, lang) });
}

/** How many items a grouped notification names before "and N more". */
const LISTED = 4;

/** A list line says how old a price is only past this many seconds (the notice is read soon after the check). */
const OUTSIDE_AGE_NOTE = 3600;

/** One notification for a whole check: a single item is named, several are listed. `nowMs` is when it goes out. */
export function alertNotification(alerts: Alert[], t: T, lang: string, nowMs: number = Date.now()): { title: string; body: string } | null {
  if (alerts.length === 0) return null;
  const fmt = (cents: number, a: Alert) => formatPrice(cents, a.currency, lang);
  const detail = (a: Alert) =>
    a.kind === "free" ? t("alert.freeBody")
    : a.kind === "released" ? (a.currency ? fmt(a.price, a) : t("alert.releasedNoPrice"))
    : a.kind === "bundle" ? t("alert.bundleBody", { price: fmt(a.price, a), pct: a.discount })
    : a.kind !== "cheaper" ? [`-${a.discount}% · ${fmt(a.price, a)}`, lowGapText(a, t, lang)].filter(Boolean).join(" · ")
      : a.steamPrice != null
        ? t("alert.cheaperBody", { price: fmt(a.price, a), steamPrice: fmt(a.steamPrice, a) })
        : t("alert.cheaperNoSteam", { pct: a.discount, price: fmt(a.price, a) });
  // The notice may be read the next day, so the moment is absolute ("22/12 14:30"), never "2 h ago".
  const priceTime = (a: Alert, always: boolean) =>
    a.kind === "cheaper" && a.outsideAt && a.outsideAt > 0 && (always || Math.floor(nowMs / 1000) - a.outsideAt > OUTSIDE_AGE_NOTE)
      ? ` · ${t("alert.outsideAt", { when: formatDayTime(a.outsideAt, lang) })}` : "";
  const mark = (a: Alert) => (a.kind === "low" ? "★ " : a.kind === "free" ? "🎁 " : a.kind === "cheaper" ? "↓ " : a.kind === "bundle" ? "▣ " : a.kind === "released" ? "✦ " : "");
  if (alerts.length === 1) {
    const a = alerts[0];
    const title = a.kind === "bundle" && a.bundleItems ? t(a.bundleItems === 1 ? "alert.wishBundleOne1" : "alert.wishBundleOne", { bundle: a.bundleName ?? "", n: a.bundleItems })
      : a.kind === "bundle" ? t("alert.bundleOne", { bundle: a.bundleName ?? "", game: a.name })
      : a.kind === "cheaper" ? t("alert.cheaperOne", { name: a.name, pct: a.discount })
      : a.kind === "free" ? t("alert.freeOne", { name: a.name })
      : a.kind === "released" ? t("alert.releasedOne", { name: a.name })
      : t(a.kind === "low" ? "alert.lowOne" : "alert.saleOne", { name: a.name });
    return { title, body: detail(a) + priceTime(a, true) };
  }
  const lows = alerts.filter((a) => a.kind === "low").length;
  const lines = alerts.slice(0, LISTED).map((a) =>
    a.kind === "bundle" && a.bundleItems ? `${mark(a)}${t(a.bundleItems === 1 ? "alert.wishBundleLine1" : "alert.wishBundleLine", { bundle: a.bundleName ?? "", n: a.bundleItems, price: fmt(a.price, a), pct: a.discount })}`
    : a.kind === "bundle" ? `${mark(a)}${t("alert.bundleLine", { game: a.name, bundle: a.bundleName ?? "", price: fmt(a.price, a), pct: a.discount })}`
    : a.kind === "cheaper" ? `${mark(a)}${a.name}: ${detail(a)}${priceTime(a, false)}`
    : a.kind === "free" ? `${mark(a)}${t("alert.freeLine", { name: a.name })}`
    : a.kind === "released" ? `${mark(a)}${t("alert.releasedLine", { name: a.name, price: detail(a) })}` : `${mark(a)}${a.name} (${detail(a)})`);
  if (alerts.length > LISTED) lines.push(t("alert.more", { n: alerts.length - LISTED }));
  return {
    title: lows > 0 ? t("alert.manyWithLow", { n: alerts.length, lows }) : t("alert.many", { n: alerts.length }),
    body: lines.join("\n"),
  };
}
