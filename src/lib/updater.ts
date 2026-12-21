/** Pure rules for the self-update check (item 74). */

/** How often the check repeats while the app runs in the tray. */
export const CHECK_INTERVAL_MS = 24 * 60 * 60 * 1000;
/** How often the hook wakes up to ask shouldCheck (so a laptop that slept still checks on time). */
export const TICK_MS = 60 * 60 * 1000;
/** Wait after start so the window is never delayed by the check. */
export const FIRST_CHECK_DELAY_MS = 20_000;
/** The value kept in tauri.conf.json until the real public key exists (same as in updater.rs). */
export const PUBKEY_PLACEHOLDER = "REPLACE_WITH_DEALSCOUT_UPDATER_PUBKEY";
const MAX_NOTES = 280;

/** True when `pubkey` is a real key: not missing, blank or the placeholder. */
export function isRealPubkey(pubkey: string | null | undefined): boolean {
  const k = (pubkey ?? "").trim();
  return k !== "" && k !== PUBKEY_PLACEHOLDER;
}

/** Whether the periodic check is due: updater on, and none yet or at least a day since the last. */
export function shouldCheck(enabled: boolean, lastCheckAt: number | null, now: number, intervalMs = CHECK_INTERVAL_MS): boolean {
  if (!enabled) return false;
  if (lastCheckAt === null) return true;
  return now - lastCheckAt >= intervalMs;
}

/** Download progress in whole percent, or null while the total size is unknown. */
export function progressPercent(downloaded: number, total: number | null | undefined): number | null {
  if (!total || total <= 0 || !Number.isFinite(total)) return null;
  const p = Math.floor((Math.max(0, downloaded) / total) * 100);
  return Math.min(100, p);
}

/** Release notes as a short plain text: markdown marks dropped, whitespace collapsed, cut with an ellipsis. */
export function shortNotes(body: string | null | undefined, max = MAX_NOTES): string {
  const plain = (body ?? "")
    .replace(/```[\s\S]*?```/g, " ")
    .replace(/!?\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/^[#>\-*\s]+/gm, "")
    .replace(/[*_`]/g, "")
    .replace(/\s+/g, " ")
    .trim();
  if (plain.length <= max) return plain;
  return plain.slice(0, max - 1).trimEnd() + "…";
}

/** A system notification is sent once per version found. */
export function shouldNotifyVersion(version: string, lastNotified: string | null): boolean {
  return version !== "" && version !== lastNotified;
}

const NOTIFIED_KEY = "dealscout_update_notified";

/** The last version a notification was sent for; kept across restarts (the app starts with Windows). */
export function readLastNotified(storage: Pick<Storage, "getItem"> = localStorage): string | null {
  try { return storage.getItem(NOTIFIED_KEY); } catch { return null; }
}

export function saveLastNotified(version: string, storage: Pick<Storage, "setItem"> = localStorage): void {
  try { storage.setItem(NOTIFIED_KEY, version); } catch { /* worst case: one repeated notification */ }
}
