import { useEffect, useRef } from "react";
import { sendNotification } from "@tauri-apps/plugin-notification";
import { api } from "./api";
import { dueReminders, loadNotified, markNotified, saveNotified, type Reminder } from "./saleReminder";
import { STEAM_SALES, saleEnd } from "./steamSales";
import type { TranslationKey } from "../i18n/en";

/** Look every 30 minutes (and at start): a 1-day window is never missed by more than that. */
export const REMINDER_TICK_MS = 30 * 60_000;

type T = (k: TranslationKey, p?: Record<string, string | number>) => string;

/** The notification of one reminder; dates are shown like the sales banner (Pacific calendar day). */
export function reminderNotification(r: Reminder, t: T, lang: string): { title: string; body: string } {
  const name = t(r.sale.nameKey);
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
    let busy = false;
    const tick = async () => {
      if (busy) return;
      busy = true;
      try {
        const w = await api.getWatch();
        const due = dueReminders(STEAM_SALES, Date.now(), loadNotified(), w.notify && w.notifySales);
        if (due.length === 0) return;
        for (const r of due) {
          const n = reminderNotification(r, tr.current.t, tr.current.lang);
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
