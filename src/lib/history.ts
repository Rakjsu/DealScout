import { invoke } from "@tauri-apps/api/core";

/** One stored Steam price: `day` is the Unix day (seconds / 86400), `final` is in cents. */
export type HistoryPoint = { day: number; final: number; discount: number };
export type PriceHistory = { currency: string; points: HistoryPoint[] };

export const priceHistory = (appid: number) => invoke<PriceHistory>("price_history", { appid });

/** The point with the lowest price; the most recent one when several tie. Null without points. */
export function lowestPoint(points: HistoryPoint[]): HistoryPoint | null {
  let best: HistoryPoint | null = null;
  for (const p of points) if (!best || p.final <= best.final) best = p;
  return best;
}

export type Dot = { x: number; y: number; point: HistoryPoint };
export type ChartGeometry = {
  dots: Dot[];
  /** SVG path of the step line: each price holds until the next change; the last one runs to the right edge. */
  path: string;
  /** y of the lowest recorded price (for the dashed line). */
  minY: number;
  currentY: number;
  /** y of an all-time low from a price source, when one was given (the scale grows to include it). */
  refY: number | null;
};

/**
 * Scales the points into a width x height box with `pad` margins. x is proportional to the day,
 * y to the price (higher price = higher on screen). Null with fewer than two points.
 * `refLow` (same currency, cents): an all-time low to mark; when below every point the scale widens to fit it.
 */
export function chartGeometry(points: HistoryPoint[], width: number, height: number, pad: number, refLow?: number | null): ChartGeometry | null {
  if (points.length < 2) return null;
  const first = points[0].day;
  const span = Math.max(1, points[points.length - 1].day - first);
  const prices = points.map((p) => p.final);
  const dataLo = Math.min(...prices);
  const lo = refLow != null && refLow < dataLo ? refLow : dataLo;
  const hi = Math.max(...prices);
  const innerW = width - 2 * pad;
  const innerH = height - 2 * pad;
  const x = (day: number) => pad + ((day - first) / span) * innerW;
  const y = (v: number) => (hi === lo ? pad + innerH / 2 : pad + (1 - (v - lo) / (hi - lo)) * innerH);
  const dots = points.map((p) => ({ x: x(p.day), y: y(p.final), point: p }));
  const right = width - pad;
  let path = `M${dots[0].x.toFixed(1)} ${dots[0].y.toFixed(1)}`;
  for (let i = 1; i < dots.length; i++) {
    path += ` H${dots[i].x.toFixed(1)} V${dots[i].y.toFixed(1)}`;
  }
  path += ` H${right.toFixed(1)}`;
  return { dots, path, minY: y(dataLo), currentY: dots[dots.length - 1].y, refY: refLow != null && refLow <= hi ? y(refLow) : null };
}
