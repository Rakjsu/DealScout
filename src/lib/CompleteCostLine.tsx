import { openUrl } from "@tauri-apps/plugin-opener";
import type { AppDetails } from "./api";
import { comparedItems, completeCost, MAX_COMPARE_IDS } from "./completeCost";
import type { CompareResult } from "./compare";
import { formatPrice } from "./format";
import { useI18n } from "../i18n";
import { useExtraCost } from "./extraCost";
import { sourceErrorText } from "./errors";

/** Under a game's header: what it costs to complete the DLCs shown, from one comparison call. */
export function CompleteCostLine({ items, results, loading, error, onRefresh }: {
  items: AppDetails[]; results: Map<number, CompareResult>; loading: boolean; error: string; onRefresh: () => void;
}) {
  const { t, lang } = useI18n();
  const extra = useExtraCost();
  const compared = comparedItems(items);
  if (loading) return <p className="help">{t("cost.loading")}</p>;
  if (error) return <p className="error" role="alert">{error} <button className="link" onClick={onRefresh}>{t("action.retry")}</button></p>;
  const r = completeCost(compared, results, extra);
  const money = (n: number) => formatPrice(n, r.currency ?? "", lang);
  const answers = compared.map((d) => results.get(d.appid)).filter((x): x is CompareResult => !!x);
  const anyKey = answers.some((a) => a.hasGgdealsKey || a.hasItadKey);
  // Some source gave an answer this time (a key with its call failing says nothing).
  const sourceOk = answers.some((a) => (a.hasGgdealsKey && !a.ggdealsError) || (a.hasItadKey && !a.itadError));
  const sourceErrorInfo = answers.map((a) => a.ggdealsError ? sourceErrorText(a.ggdealsError, "ggdeals", t) : a.itadError ? sourceErrorText(a.itadError, "itad", t) : "").find((e) => e) ?? "";
  const usedGg = compared.some((d) => results.get(d.appid)?.items[String(d.appid)]?.gg);
  if (r.counted === 0) {
    return <p className="help">{t("cost.noPrice", { n: r.noPrice })}</p>;
  }
  return (
    <div className="help">
      <p>
        {t("cost.steam", { n: r.counted, steam: money(r.steamTotal) })}
        {anyKey && sourceOk ? (
          <>
            {" · "}{t("cost.best", { best: money(r.bestTotal), saving: money(r.saving), cheaper: r.cheaperElsewhere, n: r.counted })}
            {r.keyshopTotal != null && (
              <> · {t("cost.keyshops", { total: money(r.keyshopTotal) })} <span className="badge warn" title={t("cost.keyshopWarning")}>{t("compare.keyshopBadge")}</span></>
            )}
          </>
        ) : anyKey ? (
          <> · {t("cost.sourceError", { message: sourceErrorInfo || "?" })}</>
        ) : (
          <> · {t("cost.needsKey")}</>
        )}
      </p>
      {anyKey && sourceOk && r.noData > 0 && <p>{t("cost.noData", { n: r.noData })}</p>}
      {r.notCompared > 0 && <p>{t("cost.notCompared", { n: r.notCompared })}</p>}
      {r.noPrice > 0 && <p>{t("cost.noPrice", { n: r.noPrice })}</p>}
      {r.skipped > 0 && <p>{t("cost.skipped", { n: r.skipped })}</p>}
      {items.length > MAX_COMPARE_IDS && <p>{t("cost.truncated", { max: MAX_COMPARE_IDS })}</p>}
      <p>
        <button className="link" onClick={onRefresh}>{t("cost.refresh")}</button>
        {usedGg && <> · {t("compare.dataFrom")} <button className="link" onClick={() => openUrl("https://gg.deals/")}>GG.deals</button></>}
      </p>
    </div>
  );
}
