/**
 * Steam sales calendar (item 76). Kept BY HAND: nothing is fetched at run time.
 *
 * Official source: https://partner.steamgames.com/doc/marketing/upcoming_events (Valve's list of
 * upcoming events). To update, open it, and for each event add or edit an entry in `STEAM_SALES`:
 *  - `start` / `end`: YYYY-MM-DD as the page lists them. Valve opens and closes events at
 *    10:00 Pacific Time; `saleStart` / `saleEnd` turn the date into that instant (DST included).
 *  - `confirmed`: true when the page lists the event as announced. A date only reported by the press
 *    goes in with `confirmed: false` (the screen shows "to be confirmed"). Events that are not
 *    announced (TBD) or are cancelled are left out.
 *  - `nameKey`: add the name to `src/i18n/en.ts` and `pt-BR.ts` (`sales.name.<id>`).
 *  - `kind`: `seasonal_sale` is shown in the banner; fests and Next Fest only in the full calendar.
 * Last checked against the page on 2026-12-20. Remove entries that are long past when convenient.
 * When every event has ended the screen says the calendar needs an update; before that,
 * `scripts/calendarReminder.mjs` (a GitHub job) opens an issue. That script runs this file with plain
 * Node, so keep it free of enums and of imports that are not `import type`.
 */
import type { TranslationKey } from "../i18n/en";

export type SaleKind = "seasonal_sale" | "fest" | "next_fest";

export interface SteamSale {
  id: string;
  nameKey: TranslationKey;
  /** First day, YYYY-MM-DD (starts 10:00 Pacific). */
  start: string;
  /** Last day, YYYY-MM-DD (ends 10:00 Pacific). */
  end: string;
  kind: SaleKind;
  confirmed: boolean;
  source: string;
}

const SOURCE = "https://partner.steamgames.com/doc/marketing/upcoming_events";
const sale = (id: string, nameKey: TranslationKey, start: string, end: string, kind: SaleKind): SteamSale =>
  ({ id, nameKey, start, end, kind, confirmed: true, source: SOURCE });

export const STEAM_SALES: SteamSale[] = [
  sale("winter-2026", "sales.name.winter2026", "2026-12-17", "2027-01-04", "seasonal_sale"),
  sale("desktop-companion-fest", "sales.name.desktopCompanionFest", "2027-01-14", "2027-01-18", "fest"),
  sale("shop-keeper-fest", "sales.name.shopKeeperFest", "2027-01-25", "2027-02-01", "fest"),
  sale("sheep-fest", "sales.name.sheepFest", "2027-02-04", "2027-02-08", "fest"),
  sale("couch-co-op-fest", "sales.name.couchCoOpFest", "2027-02-08", "2027-02-15", "fest"),
  sale("rhythm-fest", "sales.name.rhythmFest", "2027-03-08", "2027-03-15", "fest"),
  sale("spring-2027", "sales.name.spring2027", "2027-03-18", "2027-03-25", "seasonal_sale"),
  sale("dinos-vs-robots-fest", "sales.name.dinosVsRobotsFest", "2027-03-29", "2027-04-05", "fest"),
  sale("racing-fest", "sales.name.racingFest", "2027-04-12", "2027-04-19", "fest"),
  sale("witch-fest", "sales.name.witchFest", "2027-04-22", "2027-04-26", "fest"),
  sale("fighting-fest", "sales.name.fightingFest", "2027-04-26", "2027-05-03", "fest"),
  sale("rts-fest", "sales.name.rtsFest", "2027-05-10", "2027-05-17", "fest"),
  sale("mountaineering-fest", "sales.name.mountaineeringFest", "2027-05-31", "2027-06-03", "fest"),
  sale("next-fest-june-2027", "sales.name.nextFestJune2027", "2027-06-14", "2027-06-21", "next_fest"),
  sale("summer-2027", "sales.name.summer2027", "2027-06-24", "2027-07-08", "seasonal_sale"),
];

const HOUR_MS = 3_600_000;
const DAY_MS = 24 * HOUR_MS;

function parseDay(day: string): [number, number, number] {
  const [y, m, d] = day.split("-").map(Number);
  return [y, m, d];
}

/** Day of the month of the n-th Sunday (1-based) of a month. */
function nthSunday(year: number, month: number, n: number): number {
  const firstDow = new Date(Date.UTC(year, month - 1, 1)).getUTCDay();
  return 1 + ((7 - firstDow) % 7) + (n - 1) * 7;
}

/**
 * Hours Pacific time is behind UTC at 10:00 local on that day: 7 in daylight time (second Sunday of
 * March to the first Sunday of November, US rule), 8 otherwise. Both changes happen at 02:00, before
 * 10:00, so the whole date can be decided at 10:00 by the date alone.
 */
export function pacificOffsetHours(day: string): 7 | 8 {
  const [y, m, d] = parseDay(day);
  const dstStart = nthSunday(y, 3, 2);
  const dstEnd = nthSunday(y, 11, 1);
  const dst = (m > 3 && m < 11) || (m === 3 && d >= dstStart) || (m === 11 && d < dstEnd);
  return dst ? 7 : 8;
}

/** The instant (ms since epoch) of 10:00 Pacific Time on a YYYY-MM-DD date. */
export function pacificTenAm(day: string): number {
  const [y, m, d] = parseDay(day);
  return Date.UTC(y, m - 1, d, 10 + pacificOffsetHours(day));
}

export const saleStart = (s: SteamSale): number => pacificTenAm(s.start);
export const saleEnd = (s: SteamSale): number => pacificTenAm(s.end);

/** Running at `now` (ms): from the start instant, up to but not including the end instant. */
export function isRunning(s: SteamSale, now: number): boolean {
  return saleStart(s) <= now && now < saleEnd(s);
}

const byStart = (a: SteamSale, b: SteamSale) => saleStart(a) - saleStart(b);

/** Events running now, earliest start first. */
export function currentSales(events: SteamSale[], now: number, kind?: SaleKind): SteamSale[] {
  return events.filter((s) => (!kind || s.kind === kind) && isRunning(s, now)).sort(byStart);
}

/** Events that have not started, soonest first (at most `limit`). */
export function upcomingSales(events: SteamSale[], now: number, limit = Infinity, kind?: SaleKind): SteamSale[] {
  return events
    .filter((s) => (!kind || s.kind === kind) && saleStart(s) > now)
    .sort(byStart)
    .slice(0, limit);
}

/** Whole days until the start, rounded up (a start in 3 hours is "1 day"); 0 when already started. */
export function daysUntil(s: SteamSale, now: number): number {
  return Math.max(0, Math.ceil((saleStart(s) - now) / DAY_MS));
}

/** True when no event is running or still to come (an empty list counts): time to update the file. */
export function calendarExhausted(events: SteamSale[], now: number): boolean {
  return !events.some((s) => saleEnd(s) > now);
}
