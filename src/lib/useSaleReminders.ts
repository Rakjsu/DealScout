import { useEffect, useRef } from "react";
import { sendNotification } from "@tauri-apps/plugin-notification";
import { api } from "./api";
import type { CheckSummary } from "./alerts";
import { dueReminders, loadNotified, markNotified, saleStartSeconds, saveNotified, type Reminder } from "./saleReminder";
import { STEAM_SALES, saleEnd } from "./steamSales";
import type { TranslationKey } from "../i18n/en";

/** Look every 30 minutes (and at start): a 1-day window is never missed by more than that. */
export const REMINDER_TICK_MS = 30 * 60_000;

type T = (k: TranslationKey, p?: Record<string, string | number>) => string;

const DAY_MS = 86_400_000;

/**
 * Wishlist items on sale for the "ending" notice, from the last check: only when that check read the
 * list, priced something less than 24 h ago, finished without failures or an error (a partial check
 * counts only the items it priced, so the number would be too low) and the count is above zero (else the line is left out).
 * There is no "at lowest price" number on purpose: the history is only looked up for items that have
 * not alerted it yet, so such a count would be wrong.
 */
export function endingWishlistOnSale(last: CheckSummary | null | undefined, now: number): number | null {
  if (!last || last.checked <= 0 || last.failed > 0 || last.error != null || !(last.at > 0) || now - last.at * 1000 > DAY_MS) return null;
  const n = last.wishlistOnSale;
  return typeof n === "number" && n > 0 ? n : null;
}

/**
 * The notification of one reminder. Start/ongoing show the end as the Pacific calendar day, like the
 * sales banner; "ending" shows the local date and time (the sale ends at 10:00 Pacific), plus how many
 * wishlist items are on sale when `wishlistOnSale` is given.
 */
export function reminderNotification(
  r: Reminder, t: T, lang: string, wishlistOnSale: number | null = null,
): { title: string; body: string } {
  const name = t(r.sale.nameKey);
  if (r.kind === "ending") {
    const when = new Intl.DateTimeFormat(lang, { dateStyle: "medium", timeStyle: "short" }).format(saleEnd(r.sale));
    const base = t("saleReminder.ending", { name, when });
    const extra = wishlistOnSale == null ? ""
      : ` ${t(wishlistOnSale === 1 ? "saleReminder.endingWishlistOne" : "saleReminder.endingWishlistMany", { n: wishlistOnSale })}`;
    return { title: "DealScout", body: base + extra };
  }
  const date = new Intl.DateTimeFormat(lang, { dateStyle: "medium", timeZone: "America/Los_Angeles" }).format(saleEnd(r.sale));
  const body = r.kind === "tomorrow" ? t("saleReminder.tomorrow", { name })
    : r.kind === "started" ? t("saleReminder.started", { name, date })
    : t("saleReminder.ongoing", { name, date });
  return { title: "DealScout", body };
}

/**
 * Seasonal-sale reminders from the (possibly hidden) window: a timer decides with the pure logic in
 * saleReminder.ts and sends the Windows notification. Respects the master notifications switch and
 * "notifySales" (both read from the database at each tick, so a change applies at once). Clicking
 * the notification opens Best deals.
 */
export function useSaleReminders(t: T, lang: string) {
  const tr = useRef({ t, lang });
  tr.current = { t, lang };
  useEffect(() => {
    // The backend's check loop runs one extra price check soon after each confirmed seasonal sale
    // starts (item 94); it is price freshness, so it does not depend on the notification switches.
    api.setSaleStarts(saleStartSeconds(STEAM_SALES, Date.now())).catch(() => { /* the usual schedule applies */ });
    let busy = false;
    const tick = async () => {
      if (busy) return;
      busy = true;
      try {
        const w = await api.getWatch();
        const due = dueReminders(STEAM_SALES, Date.now(), loadNotified(), w.notify && w.notifySales);
        if (due.length === 0) return;
        for (const r of due) {
          const wl = r.kind === "ending" ? endingWishlistOnSale(w.last, Date.now()) : null;
          const n = reminderNotification(r, tr.current.t, tr.current.lang, wl);
          sendNotification({ ...n, extra: { tab: "deals" } });
        }
        saveNotified(markNotified(loadNotified(), due));
      } catch { /* retried at the next tick */ } finally { busy = false; }
    };
    const first = setTimeout(tick, 5_000);
    const id = setInterval(tick, REMINDER_TICK_MS);
    return () => { clearTimeout(first); clearInterval(id); };
  }, []);
}
