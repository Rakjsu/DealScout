import { invoke } from "@tauri-apps/api/core";
import type { TranslationKey } from "../i18n/en";
import type { Alert, CheckSummary, WatchInfo } from "./alerts";

export type Price = { currency: string; initial: number; final: number; discountPercent: number };
export type AppDetails = { appid: number; name: string; kind: string; isFree: boolean; dlc: number[]; price: Price | null; headerImage: string | null; parent?: number | null; regionLocked?: boolean; comingSoon?: boolean; release?: ReleaseInfo | null };
/** precision: how exact `date` is (Unix seconds); text: Steam's own message when there is no date; preorder: coming soon but already for sale. */
export type ReleaseInfo = { date?: number | null; precision?: "day" | "month" | "quarter" | "year" | "text" | null; text?: string | null; preorder?: boolean };
/** A game or item whose background alerts are silenced (muting a base game covers its DLCs). */
export type Muted = { appid: number; name: string };
export type KeyService = "steam" | "ggdeals" | "itad";
/** tested: false when there was no way to test (no SteamID yet, or IsThereAnyDeal). */
export type KeyCheck = { tested: boolean; error: string | null };
export type ScanProgress = { phase: "games" | "dlcpage" | "dlcs" | "passes" | "bundles"; done: number; total: number };
/** coveredBy: owned DLCs that make this season pass/upgrade redundant (empty = not covered). includes: missing DLCs of the game that the pass names. */
export type MissingDlc = { gameAppid: number; gameName: string; dlc: AppDetails; coveredBy?: string[]; includes?: number[] };
/** failedGames/failedItems: what the scan could not check (network error, Steam rate limit). */
/** scannedAt / savedAt: Unix seconds (0 = unknown). */
/** An alert from the history; at: Unix seconds when the check raised it. */
export type LoggedAlert = Alert & { at: number };
/** A Steam bundle holding at least two DLCs the game is missing. Prices in cents of the scan's currency. */
export type GameBundle = { gameAppid: number; bundleid: number; name: string; missing: number[]; otherUnowned: number; finalPrice: number; bundleDiscountPct: number; mustPurchaseAsSet: boolean };
export type ScanResult = { items: MissingDlc[]; failedGames: number; failedItems: number; scannedAt: number; bundles?: GameBundle[] };
export type WishlistResult = { items: AppDetails[]; failed: number; savedAt: number };
export type Settings = { steamId: string | null; region: string | null; hasSteamKey: boolean; hasGgdealsKey: boolean; hasItadKey: boolean };
export type AppError = { kind: "http" | "db" | "missingKey" | "steamNotRunning" | "parse" | "other" | "scanInProgress" | "invalidSteamId" | "invalidInput" | "checkInProgress" | "cancelled"; message: string };

export const api = {
  getSettings: () => invoke<Settings>("get_settings"),
  saveSettings: (steamId: string, region: string) => invoke<void>("save_settings", { steamId, region }),
  /** Saves a key in the system keychain, then tests it when possible (the key is kept either way). */
  saveApiKey: (service: KeyService, key: string) => invoke<KeyCheck>("save_api_key", { service, key }),
  deleteApiKey: (service: KeyService) => invoke<void>("delete_api_key", { service }),
  getWishlist: (lang: string, fresh = false) => invoke<WishlistResult>("get_wishlist", { lang, fresh }),
  isScanning: () => invoke<boolean>("is_scanning"),
  cancelScan: () => invoke<boolean>("cancel_scan"),
  scanMissingDlcs: (lang: string, fresh = false) => invoke<void>("scan_missing_dlcs", { lang, fresh }),
  lastScan: () => invoke<ScanResult | null>("last_scan"),
  getAlertLog: () => invoke<LoggedAlert[]>("get_alert_log"),
  getMuted: () => invoke<Muted[]>("get_muted"),
  setMuted: (appid: number, name: string, muted: boolean) => invoke<Muted[]>("set_muted", { appid, name, muted }),
  clearAlertLog: () => invoke<void>("clear_alert_log"),
  lastWishlist: () => invoke<WishlistResult | null>("last_wishlist"),
  scanProgress: () => invoke<ScanProgress | null>("scan_progress"),
  getWatch: () => invoke<WatchInfo>("get_watch"),
  saveWatch: (intervalHours: number, notify: boolean, keepInTray: boolean, cheaperPct: number) =>
    invoke<void>("save_watch", { intervalHours, notify, keepInTray, cheaperPct }),
  checkNow: (fresh = false) => invoke<CheckSummary>("check_now", { fresh }),
  setTrayLabels: (open: string, check: string, quit: string) => invoke<void>("set_tray_labels", { open, check, quit }),
};
export const REGIONS = ["br", "us", "gb", "de", "fr", "es", "pt", "ar", "mx", "ca", "au", "jp"] as const;

/** Maps a backend error to a translated message. Never includes secrets (the key is never sent back). */
export function errorText(e: unknown, t: (k: TranslationKey, p?: Record<string, string | number>) => string): string {
  const err = e as Partial<AppError> | null;
  if (err?.kind === "missingKey") return t("error.missingKey");
  if (err?.kind === "steamNotRunning") return t("dlc.needSteam");
  if (err?.kind === "scanInProgress") return t("error.scanInProgress");
  if (err?.kind === "invalidSteamId") return t("error.invalidSteamId");
  if (err?.kind === "invalidInput") return t("error.invalidInput");
  if (err?.kind === "checkInProgress") return t("error.checkInProgress");
  if (err?.kind === "cancelled") return t("scan.cancelled");
  return t("error.generic", { message: err?.message ?? String(e) });
}
