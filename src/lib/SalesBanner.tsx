import { useEffect, useId, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { useI18n } from "../i18n";
import {
  STEAM_SALES, calendarExhausted, currentSales, daysUntil, isRunning, saleEnd, saleStart, upcomingSales, type SteamSale,
} from "./steamSales";

const HOUR_MS = 3_600_000;

/** The sales strip of Best deals: running or next seasonal sale, and the year's calendar. */
export function SalesBanner({ events = STEAM_SALES }: { events?: SteamSale[] }) {
  const { t, lang } = useI18n();
  const [now, setNow] = useState(() => Date.now());
  const [open, setOpen] = useState(false);
  const panel = useId();
  useEffect(() => {
    const id = setInterval(() => setNow(Date.now()), HOUR_MS);
    return () => clearInterval(id);
  }, []);
  const date = (ms: number) => new Intl.DateTimeFormat(lang, { dateStyle: "medium", timeZone: "America/Los_Angeles" }).format(ms);
  const name = (s: SteamSale) => t(s.nameKey);
  const mark = (s: SteamSale) => (s.confirmed ? "" : ` (${t("sales.unconfirmed")})`);

  const exhausted = calendarExhausted(events, now);
  // The strip is about seasonal sales; fests and Next Fest are in the calendar below.
  const running = currentSales(events, now, "seasonal_sale");
  const next = upcomingSales(events, now, 2, "seasonal_sale");
  const lines: string[] = [];
  for (const s of running) lines.push(t("sales.running", { name: name(s) + mark(s), date: date(saleEnd(s)) }));
  if (running.length === 0 && next[0]) {
    const n = daysUntil(next[0], now);
    const when = date(saleStart(next[0]));
    lines.push(n === 1 ? t("sales.nextDay", { name: name(next[0]) + mark(next[0]), date: when }) : t("sales.nextDays", { name: name(next[0]) + mark(next[0]), n, date: when }));
  }
  const after = running.length === 0 ? next[1] : next[0];
  if (after) lines.push(t("sales.then", { name: name(after) + mark(after), date: date(saleStart(after)) }));

  const statusOf = (s: SteamSale) =>
    isRunning(s, now)
      ? t("sales.status.running", { date: date(saleEnd(s)) })
      : saleEnd(s) <= now ? t("sales.status.ended") : t("sales.status.upcoming", { from: date(saleStart(s)), to: date(saleEnd(s)) });

  return (
    <div className="sales-banner">
      {/* One flowing line (running or next sale, then the one after) plus the calendar toggle. */}
      <p className="help sales-line">
        {lines.map((l, i) => <span key={i}>{l}</span>)}
        {exhausted && <span>{t("sales.exhausted")}</span>}
        <button className="link" aria-expanded={open} aria-controls={panel} onClick={() => setOpen((o) => !o)}>
          {open ? t("sales.hide") : t("sales.show")}
        </button>
      </p>
      {open && (
        <div id={panel} role="region" aria-label={t("sales.calendar")}>
          <p className="help">{t("sales.calendarHelp")}</p>
          <ul>
            {[...events].sort((a, b) => saleStart(a) - saleStart(b)).map((s) => (
              <li key={s.id}>
                {name(s)}{!s.confirmed && <span className="badge warn">{t("sales.unconfirmed")}</span>}
                {" "}<span className="help">{t(`sales.kind.${s.kind}`)} · {statusOf(s)}</span>
              </li>
            ))}
          </ul>
          {events[0] && <p className="help">{t("sales.source")}: <button className="link" onClick={() => openUrl(events[0].source)}>partner.steamgames.com</button></p>}
        </div>
      )}
    </div>
  );
}
