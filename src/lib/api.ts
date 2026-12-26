import { invoke } from "@tauri-apps/api/core";
import type { TranslationKey } from "../i18n/en";
import type { Alert, CheckSummary, WatchInfo } from "./alerts";
import { errorInfoText, type ErrorInfo } from "./errors";

export type Price = { currency: string; initial: number; final: number; discountPercent: number };
/** An official Steam bundle that saves money on wishlist items (item 95); money in cents of `currency`. */
export type WishBundle = { bundleid: number; name: string; wanted: number[]; topAppid: number; separate: number; paid: number; saving: number; savingPct: number; extra: number; wholeOnly: boolean; currency: string; discountPct: number };
export type AppDetails = { appid: number; name: string; kind: string; isFree: boolean; dlc: number[]; price: Price | null; headerImage: string | null; parent?: number | null; regionLocked?: boolean; comingSoon?: boolean; release?: ReleaseInfo | null };
/** precision: how exact `date` is (Unix seconds); text: Steam's own message when there is no date; preorder: coming soon but already for sale. */
export type ReleaseInfo = { date?: number | null; precision?: "day" | "month" | "quarter" | "year" | "text" | null; text?: string | null; preorder?: boolean };
/** A game or item whose background alerts are silenced (muting a base game covers its DLCs). */
export type BackupNotice = { kind: "restored"; at: number } | { kind: "resetFresh" } | { kind: "restoredByUser"; at: number } | { kind: "restoreFailed" };
/** The second backup folder: `dir` is the one the owner chose (shown only on the card), `folder` this PC's subfolder in it. */
export type MirrorStatus = { dir: string | null; folder: string; failedAt: number | null; lastOk: number | null };
export type BackupStatus = { lastBackup: number | null; count: number; failed: boolean; notice: BackupNotice | null; mirror: MirrorStatus };
export type MirrorReject = "missing" | "notFolder" | "sameAsBackups" | "insideData" | "notWritable";
export type MirrorPick = { result: "chosen" | "cancelled" | "rejected"; reason: MirrorReject | null; status: BackupStatus };
/** A backup that can be restored. `id` is opaque (no path ever reaches this side). */
export type RestoreItem = { id: string; at: number; kind: "auto" | "manual" | "update"; origin: "here" | "mirror" | "other"; pc: string | null; bytes: number; state: "ok" | "damaged" | "newer" };
export type RestoreList = { items: RestoreItem[]; mirrorUnavailable: boolean };
export type RestoreOutcome = "started" | "busy" | "scanRunning" | "checkRunning" | "notFound" | "damaged" | "newer" | "backupFailed" | "failed";
export type BackupNow = { made: boolean; cleaning: boolean; status: BackupStatus };
export type CacheStatus = { dbBytes: number; lastCleaned: number | null; lastRemoved: number };
export type CleanNow = { ran: boolean; removed: number; status: CacheStatus };
export type Muted = { appid: number; name: string };
/** A DLC the user says they have (item 120); `game` is its base game when the screen knew it. */
export type OwnedMark = { appid: number; name: string; game: string | null };
/** An item the user marked "I will buy". dlc: marked from the missing DLCs (false = wishlist). auto: picked by the budget (false = by hand). */
export type Buying = { appid: number; name: string; dlc: boolean; auto: boolean };
/** onSale: priced and on sale now; offSale: still on the user's list but not on sale; gone: no longer on the list it came from (bought or removed). */
export type BuyState = "onSale" | "offSale" | "gone";
export type BuyingEntry = Buying & { state: BuyState };
export type KeyService = "steam" | "ggdeals" | "itad";
/** tested: false when there was no way to test (no SteamID yet, or IsThereAnyDeal). */
export type KeyCheck = { tested: boolean; error: ErrorInfo | null };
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
/** "Check purchases" (item 121). asked: 0 = no saved list to check. owned: the DLCs that just left the lists. */
export type RecheckResult = { asked: number; owned: { appid: number; name: string; gameName: string | null }[] };
/** The user's Steam order (1 = first, 0 = none) and when the item was added (Unix seconds, 0 = unknown). */
export type WishlistEntry = { appid: number; priority: number; dateAdded: number };
/** entries: absent in lists saved before the Steam order was kept. */
export type WishlistResult = { items: AppDetails[]; entries?: WishlistEntry[]; failed: number; savedAt: number };
/** How one item alerts: global rules, only the lowest price ever, or nothing (the mute list). */
export type AlertMode = "any" | "onlyLow" | "muted";
export type Settings = { steamId: string | null; region: string | null; hasSteamKey: boolean; hasGgdealsKey: boolean; hasItadKey: boolean;
  // Augmented Steam (temporary, remove when the ITAD key exists — item 66)
  augmentedSteam?: boolean };
/** What a rejected command carries: `kind` is the coarse family, `code` the stable reason the UI translates. */
export type AppError = ErrorInfo & { kind: string };

/** The closed set of update steps the log accepts (mirrors diag::UpdateStep). */
export type UpdateLogStep = "found" | "click" | "backupSkipped" | "installing" | "checkFailed" | "backupFailed" | "installFailed";

export const api = {
  /** The target of the last notification click, once (the click may come before the UI listens). */
  takePendingOpen: () => invoke<unknown>("take_pending_open"),
  getSettings: () => invoke<Settings>("get_settings"),
  saveSettings: (steamId: string, region: string) => invoke<void>("save_settings", { steamId, region }),
  /** Saves a key in the system keychain, then tests it when possible (the key is kept either way). */
  saveApiKey: (service: KeyService, key: string) => invoke<KeyCheck>("save_api_key", { service, key }),
  // Augmented Steam (temporary, remove when the ITAD key exists — item 66)
  setAugmentedSteam: (enabled: boolean) => invoke<void>("set_augmented_steam", { enabled }),
  deleteApiKey: (service: KeyService) => invoke<void>("delete_api_key", { service }),
  getWishlist: (lang: string, fresh = false) => invoke<WishlistResult>("get_wishlist", { lang, fresh }),
  isScanning: () => invoke<boolean>("is_scanning"),
  cancelScan: () => invoke<boolean>("cancel_scan"),
  scanMissingDlcs: (lang: string, fresh = false) => invoke<void>("scan_missing_dlcs", { lang, fresh }),
  /** Asks Steam which DLCs of the saved lists are owned now (no full scan); emits "owned-changed" when a list changed. */
  recheckOwned: () => invoke<RecheckResult>("recheck_owned"),
  lastScan: () => invoke<ScanResult | null>("last_scan"),
  getAlertLog: () => invoke<LoggedAlert[]>("get_alert_log"),
  /** Replaces the whole "I will buy" list in one write. */
  saveBuying: (items: Buying[]) => invoke<void>("save_buying", { items }),
  getOwnedMarks: () => invoke<OwnedMark[]>("get_owned_marks"),
  /** Marks a DLC as owned, or takes the mark back; answers the new list and emits "owned-changed". */
  setOwnedMark: (appid: number, name: string, game: string | null, owned: boolean) => invoke<OwnedMark[]>("set_owned_mark", { appid, name, game, owned }),
  getMuted: () => invoke<Muted[]>("get_muted"),
  setMuted: (appid: number, name: string, muted: boolean) => invoke<Muted[]>("set_muted", { appid, name, muted }),
  getOnlyLow: () => invoke<number[]>("get_only_low"),
  setAlertMode: (appid: number, name: string, mode: AlertMode) => invoke<void>("set_alert_mode", { appid, name, mode }),
  saveAlertRules: (minDiscount: number, topPriority: number, minDlcDiscount: number | null) => invoke<void>("save_alert_rules", { minDiscount, topPriority, minDlcDiscount }),
  setMutedMany: (items: Muted[], muted: boolean) => invoke<Muted[]>("set_muted_many", { items, muted }),
  /** Opens the folder of the app log. */
  openLogDir: () => invoke<void>("open_log_dir"),
  getBackupStatus: () => invoke<BackupStatus>("get_backup_status"),
  /** Makes a backup now (the button); `made` is false when another backup was already running. */
  backupNow: () => invoke<BackupNow>("backup_now"),
  /** Makes sure a recent backup exists before an update is installed (rejects when it cannot). */
  ensureUpdateBackup: () => invoke<void>("ensure_update_backup"),
  openBackupDir: () => invoke<void>("open_backup_dir"),
  dismissBackupNotice: () => invoke<void>("dismiss_backup_notice"),
  /** Opens the native folder picker and sets the second backup folder (the newest backup is copied at once). */
  chooseBackupMirror: () => invoke<MirrorPick>("choose_backup_mirror"),
  /** Stops copying to the second folder; nothing is deleted there. */
  stopBackupMirror: () => invoke<BackupStatus>("stop_backup_mirror"),
  listRestorePoints: () => invoke<RestoreList>("list_restore_points"),
  /** Prepares the restore and restarts the app (`started`); any other answer means nothing changed. */
  restoreBackup: (id: string) => invoke<RestoreOutcome>("restore_backup", { id }),
  updaterEnabled: () => invoke<boolean>("updater_enabled"),
  getCacheStatus: () => invoke<CacheStatus>("get_cache_status"),
  /** Cleans old cache entries now; `ran` is false when a backup was running. */
  cleanCacheNow: () => invoke<CleanNow>("clean_cache_now"),
  /** The text to paste into a bug report (no keys, no SteamID). */
  getDiagnostics: () => invoke<string>("get_diagnostics"),
  /** Writes one update step to the app log (item 98). The detail is cleaned and cut on the Rust side. */
  logUpdateStep: (step: UpdateLogStep, current?: string, newVersion?: string, detail?: string) =>
    invoke<void>("log_update_step", { step, current, newVersion, detail }),
  clearAlertLog: () => invoke<void>("clear_alert_log"),
  wishlistBundles: () => invoke<WishBundle[]>("wishlist_bundles"),
  lastWishlist: () => invoke<WishlistResult | null>("last_wishlist"),
  scanProgress: () => invoke<ScanProgress | null>("scan_progress"),
  getWatch: () => invoke<WatchInfo>("get_watch"),
  saveWatch: (intervalHours: number, notify: boolean, keepInTray: boolean, cheaperPct: number) =>
    invoke<void>("save_watch", { intervalHours, notify, keepInTray, cheaperPct }),
  /** Start (Unix seconds) of the confirmed seasonal sales: the backend runs one extra price check soon after each. */
  setSaleStarts: (starts: number[]) => invoke<void>("set_sale_starts", { starts }),
  saveNotifySales: (on: boolean) => invoke<void>("save_notify_sales", { on }),
  checkNow: (fresh = false) => invoke<CheckSummary>("check_now", { fresh }),
  setTrayLabels: (open: string, offers: string, check: string, quit: string) => invoke<void>("set_tray_labels", { open, offers, check, quit }),
  setTrayTooltip: (text: string) => invoke<void>("set_tray_tooltip", { text }),
};
export const REGIONS = ["br", "us", "gb", "de", "fr", "es", "pt", "ar", "mx", "ca", "au", "jp"] as const;

/** Maps a backend error to a translated message. Never includes secrets (the key is never sent back). */
export function errorText(e: unknown, t: (k: TranslationKey, p?: Record<string, string | number>) => string): string {
  const err = e as Partial<AppError> | null;
  const code = err?.code ?? err?.kind;
  if (typeof code === "string") return errorInfoText({ code, params: err?.params, message: err?.message }, t);
  return t("error.unknown", { detail: typeof e === "string" ? e : "?" });
}
