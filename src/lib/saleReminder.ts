import { saleEnd, saleStart, STEAM_SALES, type SteamSale } from "./steamSales";

/**
 * Reminders for seasonal Steam sales (item 80), pure logic. The window runs hidden in the tray, so
 * the front (which already owns the calendar in steamSales.ts) decides on a timer and sends the
 * notification; nothing is fetched. Which reminders were already shown is kept by the caller.
 *
 * Per seasonal sale at most two reminders ever: "tomorrow" (up to 24 h before the start) and
 * "started" (from the start on). A start missed by more than a day (computer off) gets one
 * "ongoing" notice instead of "started", and only while the sale still runs. Past events and
 * unconfirmed dates are never announced.
 */
export type ReminderKind = "tomorrow" | "started" | "ongoing";
export type Reminder = { key: string; kind: ReminderKind; sale: SteamSale };

const DAY_MS = 86_400_000;
const keyOf = (s: SteamSale, part: "tomorrow" | "start") => `${s.id}:${part}`;

export function dueReminders(
  events: SteamSale[], now: number, notified: ReadonlySet<string> | readonly string[], enabled: boolean,
): Reminder[] {
  if (!enabled) return [];
  const seen = notified instanceof Set ? notified : new Set(notified);
  const out: Reminder[] = [];
  for (const s of events) {
    if (s.kind !== "seasonal_sale" || !s.confirmed || now >= saleEnd(s)) continue;
    const start = saleStart(s);
    if (now < start) {
      const key = keyOf(s, "tomorrow");
      if (start - now <= DAY_MS && !seen.has(key)) out.push({ key, kind: "tomorrow", sale: s });
      continue;
    }
    const key = keyOf(s, "start");
    if (!seen.has(key)) out.push({ key, kind: now - start <= DAY_MS ? "started" : "ongoing", sale: s });
  }
  return out;
}

/**
 * The new "already announced" list: the given keys plus the reminders just sent. A "start" key also
 * covers "tomorrow" (it is pointless after the start). Keys of sales no longer in the calendar drop.
 */
export function markNotified(
  prev: readonly string[], sent: readonly Reminder[], events: SteamSale[] = STEAM_SALES,
): string[] {
  const keys = new Set(prev);
  for (const r of sent) {
    keys.add(r.key);
    if (r.kind !== "tomorrow") keys.add(keyOf(r.sale, "tomorrow"));
  }
  const ids = new Set(events.map((e) => e.id));
  return [...keys].filter((k) => ids.has(k.slice(0, k.lastIndexOf(":")))).sort();
}

const STORAGE_KEY = "dealscout.saleReminders";

export function loadNotified(store: Pick<Storage, "getItem"> = localStorage): string[] {
  try {
    const v: unknown = JSON.parse(store.getItem(STORAGE_KEY) ?? "[]");
    return Array.isArray(v) ? v.filter((x): x is string => typeof x === "string") : [];
  } catch { return []; }
}

export function saveNotified(keys: string[], store: Pick<Storage, "setItem"> = localStorage): void {
  try { store.setItem(STORAGE_KEY, JSON.stringify(keys)); } catch { /* no storage: it may repeat after a restart, never worse */ }
}
