import { useEffect, useRef, useState } from "react";
import { lowDetail, type Comparison } from "./compare";
import { formatDay, formatPrice, lowAtText } from "./format";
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
  // Augmented Steam (temporary, remove when the ITAD key exists — item 66): the all-time low it knows (store + date), marked on the chart when in the Steam currency.
  const aug = c?.itad?.via === "augmented" ? lowDetail(c.itad) : null;
  const augDate = aug?.at != null ? new Date(aug.at * 1000).toLocaleDateString(lang, { dateStyle: "short" }) : null;
  const augMark = aug && augDate && aug.low.currency === cur ? aug.low.amount : null;
  const g = chartGeometry(points, W, H, PAD, augMark);
  // Lowest known to the price sources (never mixed with the Steam history's currency).
  const sourceLows: string[] = [];
  if (c?.gg?.historicalRetail != null) sourceLows.push(formatPrice(c.gg.historicalRetail, c.gg.currency, lang));
  else if (c?.itad?.historyLow && !aug) sourceLows.push(formatPrice(c.itad.historyLow.amount, c.itad.historyLow.currency, lang));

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
          {/* Augmented Steam (temporary, remove when the ITAD key exists — item 66) */}
          {g.refY != null && augDate && (
            <>
              <line x1={PAD} x2={W - PAD} y1={g.refY} y2={g.refY} stroke="var(--accent)" strokeDasharray="2 4" strokeWidth={1} vectorEffect="non-scaling-stroke" opacity={0.7} />
              <text x={W - PAD} y={Math.max(g.refY - 3, 10)} textAnchor="end" fontSize={10} fill="var(--muted)">{t("history.lowLine", { date: augDate })}</text>
            </>
          )}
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
      {/* Augmented Steam (temporary, remove when the ITAD key exists — item 66): shown even with no chart yet (fewer than 2 local days). */}
      {aug && <p className="help">{lowAtText(t, lang, aug)}</p>}
    </div>
  );
}
