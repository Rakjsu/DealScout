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
