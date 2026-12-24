import { openUrl } from "@tauri-apps/plugin-opener";
import { fetchedAtOf, keyInfo, lowDetail, type CompareResult, type Money } from "./compare";
import { KeyWords } from "./OutsideShop";
import { formatPrice, formatWhen, lowAtText } from "./format";
import { PriceHistoryChart } from "./PriceHistoryChart";
import { useI18n } from "../i18n";
import { sourceErrorText } from "./errors";

/** One expanded row under an item: prices outside Steam, with each source credited and linked. */
export function ComparePanel({ appid, result, loading, error, cols, isDlc = false, onRefresh }: {
  appid: number; result: CompareResult | null; loading: boolean; error: string; cols: number;
  /** Same as in OutsideShop: a key from elsewhere does not work with the Steam game. */
  isDlc?: boolean;
  /** Refetches just this item, ignoring the caches. */
  onRefresh: () => void;
}) {
  const { t, lang } = useI18n();
  const money = (m: Money | null) => (m ? formatPrice(m.amount, m.currency, lang) : "—");
  const cents = (n: number | null, currency: string) => (n == null ? "—" : formatPrice(n, currency, lang));
  const c = result?.items[appid];
  const retry = <> <button className="link" onClick={onRefresh}>{t("action.retry")}</button></>;
  const fetchedAt = fetchedAtOf(c);
  let body;
  if (loading) body = <p className="help">{t("compare.loading")}</p>;
  else if (error) body = <p className="error" role="alert">{error}{retry}</p>;
  else if (result && !result.hasGgdealsKey && !result.hasItadKey) body = <p className="help">{t("compare.noKeys")}</p>;
  else if (result) body = (
    <>
      {result.hasGgdealsKey && (
        <div className="compare-src">
          {result.ggdealsError && <p className="error" role="alert">{sourceErrorText(result.ggdealsError, "ggdeals", t)}{retry}</p>}
          {!result.ggdealsError && !c?.gg && <p className="help">{t("compare.notFound", { source: "GG.deals" })}</p>}
          {c?.gg && (
            <table>
              <thead><tr><th /><th className="num">{t("compare.now")}</th><th className="num">{t("compare.historicalLow")}</th></tr></thead>
              <tbody>
                <tr>
                  <td>{t("compare.officialStores")}</td>
                  <td className="num">{cents(c.gg.currentRetail, c.gg.currency)}</td>
                  <td className="num">{cents(c.gg.historicalRetail, c.gg.currency)}</td>
                </tr>
                <tr>
                  <td>{t("compare.keyshops")} <span className="badge warn" title={t("compare.keyshopWarning")}>{t("compare.keyshopBadge")}</span></td>
                  <td className="num">{cents(c.gg.currentKeyshops, c.gg.currency)}</td>
                  <td className="num">{cents(c.gg.historicalKeyshops, c.gg.currency)}</td>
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
          {result.itadError && <p className="error" role="alert">{sourceErrorText(result.itadError, "itad", t)}{retry}</p>}
          {!result.itadError && !c?.itad?.deals.length && !c?.itad?.historyLow && <p className="help">{t("compare.notFound", { source: result.viaAugmented ? "Augmented Steam" : "IsThereAnyDeal" })}</p>}
          {!!c?.itad?.deals.length && (
            <table>
              <thead><tr><th>{t("compare.store")}</th><th className="num">{t("col.price")}</th><th className="num">{t("col.discount")}</th><th className="num">{t("compare.storeLow")}</th><th /></tr></thead>
              <tbody>
                {c.itad.deals.map((d) => (
                  <tr key={d.shopId}>
                    <td>
                      {d.shop}{d.voucher && <span className="badge">{t("compare.voucher", { code: d.voucher })}</span>}
                      {keyInfo(d.drm).key !== null && <span className="help sub-line"><KeyWords info={keyInfo(d.drm)} isDlc={isDlc} /></span>}
                    </td>
                    <td className="num">{money(d.price)}</td>
                    <td className="num">{d.cut > 0 ? `-${d.cut}%` : ""}</td>
                    <td className="num">{money(d.storeLow)}</td>
                    <td>{d.url && <button onClick={() => openUrl(d.url)}>{t("compare.open")}</button>}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
          {c?.itad?.historyLow && <p className="help">{lowAtText(t, lang, lowDetail(c.itad)!)}</p>}
          {/* Augmented Steam (temporary, remove when the ITAD key exists — item 66): credit ITAD and name the unofficial route. */}
          {result.viaAugmented
            ? <p className="help">{t("compare.dataFrom")} <button className="link" onClick={() => openUrl(c?.itad?.infoUrl || "https://isthereanydeal.com/")}>{t("compare.viaAugmented")}</button></p>
            : <p className="help">{t("compare.dataFrom")} <button className="link" onClick={() => openUrl("https://isthereanydeal.com/")}>IsThereAnyDeal</button></p>}
        </div>
      ) : (
        <p className="help">{t("compare.noItadKey")}</p>
      )}
      {fetchedAt != null && (
        <p className="help">
          {t("compare.pricesFrom", { when: formatWhen(fetchedAt, lang) })} · <button className="link" onClick={onRefresh}>{t("compare.update")}</button>
        </p>
      )}
    </>
  );
  return <tr className="compare-row"><td colSpan={cols}><div className="compare-panel">{body}<PriceHistoryChart appid={appid} c={c} /></div></td></tr>;
}
