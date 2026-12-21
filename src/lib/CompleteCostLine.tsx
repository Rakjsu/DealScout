import { openUrl } from "@tauri-apps/plugin-opener";
import type { AppDetails } from "./api";
import { comparedItems, completeCost, MAX_COMPARE_IDS } from "./completeCost";
import type { CompareResult } from "./compare";
import { formatPrice } from "./format";
import { useI18n } from "../i18n";
import { useExtraCost } from "./extraCost";
import { sourceErrorText } from "./errors";

/**
 * What a list of items costs, from comparison answers already loaded (the sum is `completeCost`).
 * scope "dlc" (default): under a game's header, the DLCs shown. "list" / "selection": a whole page
 * list or the ticked rows; with `compared` false only the Steam total shows (and an invitation to
 * compare: no call is made here). `onRefresh` omitted hides the "Update" button.
 */
export function CompleteCostLine({ items, results, loading = false, error = "", onRefresh, scope = "dlc", compared: didCompare = true }: {
  items: AppDetails[]; results: Map<number, CompareResult>; loading?: boolean; error?: string; onRefresh?: () => void;
  scope?: "dlc" | "list" | "selection"; compared?: boolean;
}) {
  const { t, lang } = useI18n();
  const extra = useExtraCost();
  const compared = comparedItems(items);
  if (loading) return <p className="help">{t("cost.loading")}</p>;
  if (error) return <p className="error" role="alert">{error} {onRefresh && <button className="link" onClick={onRefresh}>{t("action.retry")}</button>}</p>;
  const r = completeCost(compared, results, extra);
  const money = (n: number) => formatPrice(n, r.currency ?? "", lang);
  const answers = compared.map((d) => results.get(d.appid)).filter((x): x is CompareResult => !!x);
  const anyKey = answers.some((a) => a.hasGgdealsKey || a.hasItadKey);
  // Some source gave an answer this time (a key with its call failing says nothing).
  const sourceOk = answers.some((a) => (a.hasGgdealsKey && !a.ggdealsError) || (a.hasItadKey && !a.itadError));
  const sourceErrorInfo = answers.map((a) => a.ggdealsError ? sourceErrorText(a.ggdealsError, "ggdeals", t) : a.itadError ? sourceErrorText(a.itadError, "itad", t) : "").find((e) => e) ?? "";
  const usedGg = compared.some((d) => results.get(d.appid)?.items[String(d.appid)]?.gg);
  const isDlc = scope === "dlc";
  const leftOut = r.noPrice + r.skipped;
  const leftText = (n: number) => t(n === 1 ? "total.leftOne" : "total.left", { n });
  if (r.counted === 0) {
    if (leftOut === 0) return null;
    return <p className="help">{isDlc ? t("cost.noPrice", { n: r.noPrice }) : leftText(leftOut)}</p>;
  }
  const truncated = items.length > MAX_COMPARE_IDS;
  const steamKey = isDlc ? "cost.steam" : scope === "selection" ? "total.steamSelected" : "total.steam";
  const steamText = () => t(r.counted === 1 && steamKey === "total.steam" ? "total.steamOne" : steamKey, { n: r.counted, steam: money(r.steamTotal) });
  const bestKey = isDlc ? "cost.best" : "total.best";
  if (!didCompare) {
    return (
      <div className="help">
        <p>{steamText()} · {t("total.invite")}</p>
        {!isDlc && leftOut > 0 && <p>{leftText(leftOut)}</p>}
        {truncated && <p>{t("total.cut", { max: MAX_COMPARE_IDS })}</p>}
      </div>
    );
  }
  return (
    <div className="help">
      <p>
        {steamText()}
        {anyKey && sourceOk ? (
          <>
            {" · "}{t(bestKey, { best: money(r.bestTotal), saving: money(r.saving), cheaper: r.cheaperElsewhere, n: r.counted })}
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
      {isDlc && r.noPrice > 0 && <p>{t("cost.noPrice", { n: r.noPrice })}</p>}
      {isDlc && r.skipped > 0 && <p>{t("cost.skipped", { n: r.skipped })}</p>}
      {!isDlc && leftOut > 0 && <p>{leftText(leftOut)}</p>}
      {truncated && <p>{t(isDlc ? "cost.truncated" : "total.truncated", { max: MAX_COMPARE_IDS })}</p>}
      <p>
        {onRefresh && <button className="link" onClick={onRefresh}>{t("cost.refresh")}</button>}
        {usedGg && <>{onRefresh && " · "}{t("compare.dataFrom")} <button className="link" onClick={() => openUrl("https://gg.deals/")}>GG.deals</button></>}
      </p>
    </div>
  );
}
