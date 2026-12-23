/** Where "remind me in 7 days" is kept (a time in ms; only Best deals reads it). */
export const SNOOZE_KEY = "dealscout_scan_snooze";
export const SNOOZE_MS = 7 * 86_400_000;
/** A saved time further away than the snooze itself is not ours (or the clock was changed): ignored. */
export const MAX_SNOOZE_MS = SNOOZE_MS;

/**
 * Whether the saved DLC scan is too old to trust. The same rule as `scan_fresh_for_bundles` in
 * Rust: only past the limit (the exact limit is not old); no scan (0) says nothing.
 */
export function scanIsOld(scannedAt: number | undefined, maxAgeSecs: number | undefined, nowMs: number): boolean {
  if (!scannedAt || scannedAt <= 0 || !maxAgeSecs || maxAgeSecs <= 0) return false;
  return Math.floor(nowMs / 1000) - scannedAt > maxAgeSecs;
}

/** Whole days since the scan (rounded down, never negative). */
export function scanAgeDays(scannedAt: number, nowMs: number): number {
  return Math.max(0, Math.floor((Math.floor(nowMs / 1000) - scannedAt) / 86_400));
}

/** The snooze end (ms) from what was stored; 0 when missing, damaged, in the past or too far ahead. */
export function snoozeValue(raw: string | null, nowMs: number): number {
  if (raw === null || !/^\d{1,16}$/.test(raw)) return 0;
  const until = Number(raw);
  return Number.isSafeInteger(until) && until > nowMs && until <= nowMs + MAX_SNOOZE_MS ? until : 0;
}

export function snoozeActive(until: number, nowMs: number): boolean {
  return until > nowMs;
}

export function readSnooze(nowMs: number): number {
  try { return snoozeValue(localStorage.getItem(SNOOZE_KEY), nowMs); } catch { return 0; }
}

/** Saves a snooze of seven days from now and returns its end. */
export function saveSnooze(nowMs: number): number {
  const until = nowMs + SNOOZE_MS;
  try { localStorage.setItem(SNOOZE_KEY, String(until)); } catch { /* not saved: it hides until the page reloads */ }
  return until;
}
