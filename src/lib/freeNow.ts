import type { AppDetails } from "./api";

/**
 * A paid item that costs nothing right now: 100% off a base price above zero. Free-to-play items
 * (`isFree`) and items sold for 0 all along (initial 0) are not "free now". Same rule as the
 * backend's `is_free_now` (src-tauri/src/watch.rs).
 */
export function isFreeNow(d: Pick<AppDetails, "isFree" | "price">): boolean {
  const p = d.price;
  return !d.isFree && !!p && p.discountPercent === 100 && p.final === 0 && p.initial > 0;
}
