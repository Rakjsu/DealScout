import { useEffect, useRef, useState } from "react";
import { type Comparison } from "./compare";
import { formatDay, formatPrice } from "./format";
import { chartGeometry, lowestPoint, priceHistory, type PriceHistory } from "./history";
import { useI18n } from "../i18n";

const DEFAULT_W = 600;
const H = 120;
const PAD = 8;

/** Steam price over time, from what the app stored at each check (loaded when the panel opens). */
export function PriceHistoryChart({ appid, c }: { appid: number; c: Comparison | undefined }) {
  const { t, lang } = useI18n();
  const [h, setH] = useState<PriceHistory | null>(null);
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    let alive = true;
    setH(null); setFailed(false);
    priceHistory(appid).then((r) => alive && setH(r)).catch(() => alive && setFailed(true));
    return () => { alive = false; };
  }, [appid]);
  // The chart is drawn at the real width (1 unit = 1 px), so the dots stay round at any panel size.
  const box = useRef<HTMLDivElement>(null);
  const [W, setW] = useState(DEFAULT_W);
  useEffect(() => {
    const el = box.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(() => { const w = Math.round(el.clientWidth); if (w >= 120) setW(w); });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const money = (cents: number, cur: string) => formatPrice(cents, cur, lang);
  const points = h?.points ?? [];
  const cur = h?.currency ?? "";
  const low = lowestPoint(points);
  const now = points[points.length - 1];
  const g = chartGeometry(points, W, H, PAD);
  // Lowest known to the price sources (never mixed with the Steam history's currency).
  const sourceLows: string[] = [];
  if (c?.gg?.historicalRetail != null) sourceLows.push(formatPrice(c.gg.historicalRetail, c.gg.currency, lang));
  else if (c?.itad?.historyLow) sourceLows.push(formatPrice(c.itad.historyLow.amount, c.itad.historyLow.currency, lang));

  let body;
  if (failed) body = <p className="error" role="alert">{t("history.failed")}</p>;
  else if (!h) body = <p className="help">{t("history.loading")}</p>;
  else if (!g || !low || !now) {
    body = (
      <p className="help">
        {t("history.empty")}{now && <> {t("history.current", { price: money(now.final, cur) })}</>}
      </p>
    );
  }
  else {
    const label = t("history.aria", { low: money(low.final, cur), current: money(now.final, cur), days: points.length });
    body = (
      <>
        <svg className="price-history" viewBox={`0 0 ${W} ${H}`} width="100%" height={H} role="img" aria-label={label}>
          <title>{label}</title>
          <line x1={PAD} x2={W - PAD} y1={g.minY} y2={g.minY} stroke="var(--muted)" strokeDasharray="4 4" strokeWidth={1} vectorEffect="non-scaling-stroke" />
          <path d={g.path} fill="none" stroke="var(--accent)" strokeWidth={2} vectorEffect="non-scaling-stroke" />
          {g.dots.map((d) => (
            <circle key={d.point.day} cx={d.x} cy={d.y} r={3} fill="var(--accent)">
              <title>{t("history.point", {
                date: formatDay(d.point.day, lang), price: money(d.point.final, cur),
                discount: d.point.discount > 0 ? ` (-${d.point.discount}%)` : "",
              })}</title>
            </circle>
          ))}
        </svg>
        <p className="help">
          {t("history.lowest", { price: money(low.final, cur), date: formatDay(low.day, lang) })} · {t("history.current", { price: money(now.final, cur) })}
        </p>
      </>
    );
  }
  return (
    <div className="compare-src" ref={box}>
      <h4 className="compare-title">{t("history.title")}</h4>
      {body}
      {sourceLows.length > 0 && <p className="help">{t("history.sourceLow", { price: sourceLows[0] })}</p>}
    </div>
  );
}
