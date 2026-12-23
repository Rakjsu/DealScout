/** How often the shared clock ticks (the ages it feeds are in hours and days). */
export const CLOCK_MS = 5 * 60_000;
/** A window coming back only ticks after this long: a tick redraws every list that shows an age. */
const BACK_MS = 60_000;

let now = Date.now();
const listeners = new Set<() => void>();
let timer: ReturnType<typeof setInterval> | undefined;

function tick() {
  now = Date.now();
  listeners.forEach((l) => l());
}
/** The window is in use again. A clock set back (negative gap) also ticks. */
function onBack() {
  const gap = Date.now() - now;
  if (document.visibilityState === "visible" && (gap > BACK_MS || gap < 0)) tick();
}

/**
 * One clock for every row and notice: a single interval however many are on screen. A window that
 * comes back (visibility or focus) after more than a minute ticks at once, so the ages shown are right.
 */
export const clockStore = {
  subscribe(listener: () => void): () => void {
    listeners.add(listener);
    if (listeners.size === 1) {
      now = Date.now();
      timer = setInterval(tick, CLOCK_MS);
      document.addEventListener("visibilitychange", onBack);
      window.addEventListener("focus", onBack);
    }
    return () => {
      listeners.delete(listener);
      if (listeners.size === 0) {
        clearInterval(timer);
        timer = undefined;
        document.removeEventListener("visibilitychange", onBack);
        window.removeEventListener("focus", onBack);
      }
    };
  },
  snapshot: () => {
    // Nobody subscribed means no ticks: after a long gap the stored time is stale for the first paint.
    // Refresh only past one period so repeated reads in one render stay identical.
    if (listeners.size === 0 && Date.now() - now > CLOCK_MS) now = Date.now();
    return now;
  },
};
