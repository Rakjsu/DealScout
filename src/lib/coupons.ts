import { invoke } from "@tauri-apps/api/core";

export type Coupon = {
  id: number | null;
  /** Store name as shown in Compare ("Steam", "GOG"…), matched ignoring case. */
  store: string;
  kind: "percent" | "fixed";
  /** Percent (1–100) or cents of `currency`. */
  value: number;
  currency: string | null;
  /** Cents of `currency`. */
  minPurchase: number | null;
  /** Last valid day, YYYY-MM-DD. */
  expires: string | null;
  code: string;
  note: string;
};

export const couponsApi = {
  list: () => invoke<Coupon[]>("list_coupons"),
  save: (coupon: Coupon) => invoke<number>("save_coupon", { coupon }),
  remove: (id: number) => invoke<void>("delete_coupon", { id }),
};

/** Today as YYYY-MM-DD in local time (coupon expiry is a local calendar day). */
export function today(d = new Date()): string {
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`;
}

const norm = (s: string) => s.trim().toLowerCase();

/** Price after one coupon, or null when it does not apply (store, currency, minimum, expiry). */
export function applyCoupon(amount: number, currency: string, store: string, c: Coupon, day: string): number | null {
  if (norm(c.store) !== norm(store)) return null;
  if (c.expires && c.expires < day) return null;
  if ((c.kind === "fixed" || c.minPurchase != null) && c.currency !== currency) return null;
  if (c.minPurchase != null && amount < c.minPurchase) return null;
  const off = c.kind === "percent" ? Math.round((amount * c.value) / 100) : c.value;
  return Math.max(0, amount - off);
}

/** The coupon that gives the lowest price for this offer, if any applies and lowers it. */
export function bestCoupon(amount: number, currency: string, store: string, coupons: Coupon[], day = today()):
  { final: number; coupon: Coupon } | null {
  let best: { final: number; coupon: Coupon } | null = null;
  for (const c of coupons) {
    const f = applyCoupon(amount, currency, store, c, day);
    if (f != null && f < amount && (!best || f < best.final)) best = { final: f, coupon: c };
  }
  return best;
}
