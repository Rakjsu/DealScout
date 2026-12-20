/** What the screen-reader live region last said. */
export type Announced = { text: string; key: string; at: number };

/** Minimum gap between two announcements of the same phase (progress ticks are not read one by one). */
export const ANNOUNCE_MIN_MS = 5000;

/**
 * Decide whether `next` goes to the live region now. A first message, a phase change, a cleared
 * text or a gap of at least `minMs` since the last announcement are announced at once; anything
 * else waits (the caller schedules a trailing update with `announceWaitMs`).
 */
export function shouldAnnounce(prev: Announced | null, next: { text: string; key: string }, now: number, minMs = ANNOUNCE_MIN_MS): boolean {
  if (next.text === (prev?.text ?? "")) return false;
  if (!prev || next.text === "" || prev.text === "" || prev.key !== next.key) return true;
  return now - prev.at >= minMs;
}

/** Milliseconds left until a throttled message may be announced. */
export function announceWaitMs(prev: Announced | null, now: number, minMs = ANNOUNCE_MIN_MS): number {
  return prev ? Math.max(0, prev.at + minMs - now) : 0;
}

/** What the live region should do with `next`: say it now, say it after `ms`, or nothing. */
export type AnnounceStep = { do: "now" } | { do: "wait"; ms: number } | { do: "none" };

/** The whole decision the LiveStatus effect makes on every text change (pure, so it is tested). */
export function nextAnnounceStep(prev: Announced | null, next: { text: string; key: string }, now: number, minMs = ANNOUNCE_MIN_MS): AnnounceStep {
  if (shouldAnnounce(prev, next, now, minMs)) return { do: "now" };
  if (next.text === (prev?.text ?? "")) return { do: "none" };
  return { do: "wait", ms: announceWaitMs(prev, now, minMs) };
}
