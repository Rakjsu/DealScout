import { openUrl } from "@tauri-apps/plugin-opener";
import type { CompareResult, Money } from "./compare";
import { formatPrice } from "./format";
import { useI18n } from "../i18n";
import { useEffect, useState } from "react";
import { bestCoupon, couponsApi, type Coupon } from "./coupons";
import type { Price } from "./api";

/** One expanded row under an item: prices outside Steam, with each source credited and linked. */
export function ComparePanel({ appid, result, loading, error, cols, steamPrice }: {
  appid: number; result: CompareResult | null; loading: boolean; error: string; cols: number; steamPrice?: Price | null;
}) {
  const { t, lang } = useI18n();
  const [coupons, setCoupons] = useState<Coupon[]>([]);
  useEffect(() => { couponsApi.list().then(setCoupons).catch(() => {}); }, []);
  const steamCoupon = steamPrice ? bestCoupon(steamPrice.final, steamPrice.currency, "Steam", coupons) : null;
  const couponCell = (m: Money, shop: string) => {
    const b = bestCoupon(m.amount, m.currency, shop, coupons);
    return b ? <>{formatPrice(b.final, m.currency, lang)}{b.coupon.code && <span className="badge">{b.coupon.code}</span>}</> : "—";
  };
  const money = (m: Money | null) => (m ? formatPrice(m.amount, m.currency, lang) : "—");
  const cents = (n: number | null, currency: string) => (n == null ? "—" : formatPrice(n, currency, lang));
  const c = result?.items[appid];
  let body;
  if (loading) body = <p className="help">{t("compare.loading")}</p>;
  else if (error) body = <p className="error">{error}</p>;
  else if (result && !result.hasGgdealsKey && !result.hasItadKey) body = <p className="help">{t("compare.noKeys")}</p>;
  else if (result) body = (
    <>
      {steamCoupon && steamPrice && (
        <p className="ok">
          {t("compare.steamWithCoupon", { price: formatPrice(steamCoupon.final, steamPrice.currency, lang) })}
          {steamCoupon.coupon.code && <span className="badge">{steamCoupon.coupon.code}</span>}
        </p>
      )}
      {result.hasGgdealsKey && (
        <div className="compare-src">
          {result.ggdealsError && <p className="error">{t("compare.sourceError", { source: "GG.deals", message: result.ggdealsError })}</p>}
          {!result.ggdealsError && !c?.gg && <p className="help">{t("compare.notFound", { source: "GG.deals" })}</p>}
          {c?.gg && (
            <table>
              <thead><tr><th /><th>{t("compare.now")}</th><th>{t("compare.historicalLow")}</th></tr></thead>
              <tbody>
                <tr>
                  <td>{t("compare.officialStores")}</td>
                  <td>{cents(c.gg.currentRetail, c.gg.currency)}</td>
                  <td>{cents(c.gg.historicalRetail, c.gg.currency)}</td>
                </tr>
                <tr>
                  <td>{t("compare.keyshops")} <span className="badge warn" title={t("compare.keyshopWarning")}>{t("compare.keyshopBadge")}</span></td>
                  <td>{cents(c.gg.currentKeyshops, c.gg.currency)}</td>
                  <td>{cents(c.gg.historicalKeyshops, c.gg.currency)}</td>
                </tr>
              </tbody>
            </table>
          )}
          <p className="help">
            {c?.gg?.url && <><button className="link" onClick={() => openUrl(c.gg!.url)}>{t("compare.openGgdeals")}</button> · </>}
            {t("compare.dataFrom")} <button className="link" onClick={() => openUrl("https://gg.deals/")}>GG.deals</button>
          </p>
        </div>
      )}
      {result.hasItadKey ? (
        <div className="compare-src">
          {result.itadError && <p className="error">{t("compare.sourceError", { source: "IsThereAnyDeal", message: result.itadError })}</p>}
          {!result.itadError && !c?.itad?.deals.length && <p className="help">{t("compare.notFound", { source: "IsThereAnyDeal" })}</p>}
          {!!c?.itad?.deals.length && (
            <table>
              <thead><tr><th>{t("compare.store")}</th><th>{t("col.price")}</th><th>{t("col.discount")}</th><th>{t("compare.storeLow")}</th><th>{t("compare.withCoupon")}</th><th /></tr></thead>
              <tbody>
                {c.itad.deals.map((d) => (
                  <tr key={d.shopId}>
                    <td>{d.shop}{d.voucher && <span className="badge">{t("compare.voucher", { code: d.voucher })}</span>}</td>
                    <td>{money(d.price)}</td>
                    <td>{d.cut > 0 ? `-${d.cut}%` : ""}</td>
                    <td>{money(d.storeLow)}</td>
                    <td>{couponCell(d.price, d.shop)}</td>
                    <td>{d.url && <button onClick={() => openUrl(d.url)}>{t("compare.open")}</button>}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
          {c?.itad?.historyLow && <p className="help">{t("compare.allTimeLow", { price: money(c.itad.historyLow) })}</p>}
          <p className="help">{t("compare.dataFrom")} <button className="link" onClick={() => openUrl("https://isthereanydeal.com/")}>IsThereAnyDeal</button></p>
        </div>
      ) : (
        <p className="help">{t("compare.noItadKey")}</p>
      )}
    </>
  );
  return <tr className="compare-row"><td colSpan={cols}>{body}</td></tr>;
}
