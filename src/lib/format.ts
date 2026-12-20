/** Unix seconds as a short local date and time ("19/12/2026 14:05"). */
export function formatWhen(secs: number, locale: string): string {
  return new Date(secs * 1000).toLocaleString(locale, { dateStyle: "short", timeStyle: "short" });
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
