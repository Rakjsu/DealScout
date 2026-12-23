/** Unix seconds as a short local date and time ("19/12/2026 14:05"). */
export function formatWhen(secs: number, locale: string): string {
  return new Date(secs * 1000).toLocaleString(locale, { dateStyle: "short", timeStyle: "short" });
}

/** Unix seconds as day and time without the year ("22/12 14:30"): for text read later, so no "today". */
export function formatDayTime(secs: number, locale: string): string {
  const d = new Date(secs * 1000);
  return `${d.toLocaleDateString(locale, { day: "2-digit", month: "2-digit" })} ${d.toLocaleTimeString(locale, { hour: "2-digit", minute: "2-digit" })}`;
}

/**
 * A short, one-line moment for list rows: "today 20:13", "yesterday 09:40", "20/12 18:05", and with
 * the year when it is not this one. Words come from the locale (Intl), so no extra strings.
 */
export function formatWhenShort(secs: number, locale: string, nowMs: number = Date.now()): string {
  const d = new Date(secs * 1000);
  const now = new Date(nowMs);
  const day = (x: Date) => Math.floor(Date.UTC(x.getFullYear(), x.getMonth(), x.getDate()) / 86_400_000);
  const ago = day(now) - day(d);
  const time = d.toLocaleTimeString(locale, { timeStyle: "short" });
  if (ago === 0 || ago === 1) return `${new Intl.RelativeTimeFormat(locale, { numeric: "auto" }).format(-ago, "day")} ${time}`;
  const date = d.toLocaleDateString(locale, d.getFullYear() === now.getFullYear() ? { day: "2-digit", month: "2-digit" } : { dateStyle: "short" });
  return `${date} ${time}`;
}

/** A byte count in megabytes ("4,2 MB"), in the language's number format. */
export function formatMegabytes(bytes: number, locale: string): string {
  const mb = bytes / 1_048_576;
  try {
    return new Intl.NumberFormat(locale, { style: "unit", unit: "megabyte", maximumFractionDigits: 1 }).format(mb);
  } catch {
    return `${mb.toFixed(1)} MB`;
  }
}

export function formatPrice(cents: number, currency: string, locale: string): string {
  try {
    return new Intl.NumberFormat(locale, { style: "currency", currency }).format(cents / 100);
  } catch {
    return `${(cents / 100).toFixed(2)} ${currency}`;
  }
}

/** A Unix day (seconds / 86400) as a short date ("19/12/2026"), the same calendar day everywhere. */
export function formatDay(day: number, locale: string): string {
  return new Date(day * 86_400_000).toLocaleDateString(locale, { dateStyle: "short", timeZone: "UTC" });
}

type Tr0 = (k: import("../i18n/en").TranslationKey, p?: Record<string, string | number>) => string;
/**
 * "Lowest ever: R$ 12,99 at Steam on 27/06/2024"; without the store or date (the official ITAD
 * source does not send them) just "Lowest ever in any store: R$ 12,99".
 */
export function lowAtText(t: Tr0, locale: string, d: { low: { amount: number; currency: string }; shop: string | null; at: number | null }): string {
  const price = formatPrice(d.low.amount, d.low.currency, locale);
  if (!d.shop || d.at == null) return t("compare.allTimeLow", { price });
  return t("compare.allTimeLowAt", { price, shop: d.shop, date: new Date(d.at * 1000).toLocaleDateString(locale, { dateStyle: "short" }) });
}

type Tr = (k: import("../i18n/en").TranslationKey, p?: Record<string, string | number>) => string;
type Release = { date?: number | null; precision?: string | null; text?: string | null } | null | undefined;

/**
 * Release text of an unreleased item: "Releases 12/03/2027" for an exact day, month, quarter or
 * year as far as Steam knows it, else Steam's own message ("Coming soon"). Empty when unknown.
 * Every precision uses UTC so the shown date does not slip across a boundary with the time zone.
 */
export function releaseText(r: Release, locale: string, t: Tr): string {
  const date = r?.date;
  if (date && r?.precision !== "text") {
    const d = new Date(date * 1000);
    switch (r?.precision) {
      case "year":
        return t("release.on", { date: String(d.getUTCFullYear()) });
      case "quarter":
        return t("release.on", { date: t("release.quarter", { q: Math.floor(d.getUTCMonth() / 3) + 1, year: d.getUTCFullYear() }) });
      case "month":
        return t("release.on", { date: d.toLocaleDateString(locale, { month: "long", year: "numeric", timeZone: "UTC" }) });
      default:
        return t("release.on", { date: d.toLocaleDateString(locale, { dateStyle: "short", timeZone: "UTC" }) });
    }
  }
  return r?.text?.trim() ?? "";
}
