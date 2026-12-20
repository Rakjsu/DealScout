import { invoke } from "@tauri-apps/api/core";

/** Amounts are in cents of `currency`. */
export type Money = { amount: number; currency: string };
export type Deal = {
  shopId: number; shop: string; price: Money; regular: Money; cut: number;
  voucher: string | null; storeLow: Money | null; url: string;
};
export type ItadPrices = { deals: Deal[]; historyLow: Money | null };
export type GgPrices = {
  title: string; url: string; currency: string;
  currentRetail: number | null; currentKeyshops: number | null;
  historicalRetail: number | null; historicalKeyshops: number | null;
};
export type Comparison = { gg: GgPrices | null; itad: ItadPrices | null };
export type CompareResult = {
  items: Record<string, Comparison>;
  hasGgdealsKey: boolean; hasItadKey: boolean;
  ggdealsError: string | null; itadError: string | null;
};

export const comparePrices = (ids: number[]) => invoke<CompareResult>("compare_prices", { ids });

/** Cheapest official-store price from both sources (same currency only: never mixes currencies). */
export function bestOfficial(c: Comparison | undefined): Money | null {
  if (!c) return null;
  const all: Money[] = [];
  if (c.gg && c.gg.currentRetail != null) all.push({ amount: c.gg.currentRetail, currency: c.gg.currency });
  for (const d of c.itad?.deals ?? []) all.push(d.price);
  if (all.length === 0) return null;
  const cur = all[0].currency;
  return all.filter((m) => m.currency === cur).reduce((a, b) => (b.amount < a.amount ? b : a));
}

/** Cheapest key-reseller price (GG.deals only). */
export function bestKeyshop(c: Comparison | undefined): Money | null {
  if (!c?.gg || c.gg.currentKeyshops == null) return null;
  return { amount: c.gg.currentKeyshops, currency: c.gg.currency };
}
