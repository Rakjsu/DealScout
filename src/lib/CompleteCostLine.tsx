import type { ReactNode } from "react";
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
 * After a comparison a list or a selection shows two lines (the Steam total, the best combination)
 * and folds the rest under "Details". `sourceNote` goes in there (the page's single credit to the
 * data source); without it, `credit` decides whether the line cites GG.deals itself.
 */
export function CompleteCostLine<T extends AppDetails>({ items, results, steamOnly, loading = false, error = "", onRefresh, scope = "dlc", compared: didCompare = true, sourceNote, credit = true }: {
  items: T[]; results: Map<number, CompareResult>; loading?: boolean; error?: string; onRefresh?: () => void;
  /** Which items need the Steam game: for them a store that does not activate on Steam is no saving. */
  steamOnly: (d: T) => boolean;
  scope?: "dlc" | "list" | "selection"; compared?: boolean; sourceNote?: ReactNode; credit?: boolean;
}) {
  const { t, lang } = useI18n();
  const extra = useExtraCost();
  const compared = comparedItems(items);
  if (loading) return <p className="help">{t("cost.loading")}</p>;
  if (error) return <p className="error" role="alert">{error} {onRefresh && <button className="link" onClick={onRefresh}>{t("action.retry")}</button>}</p>;
  const r = completeCost(compared, results, steamOnly, extra);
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
    // Nothing priced: still say where the data comes from when the page hands in its credit.
    const credit1 = didCompare && !isDlc && sourceNote ? sourceNote : null;
    if (leftOut === 0 && !credit1) return null;
    return <p className="help">{leftOut > 0 && (isDlc ? t("cost.noPrice", { n: r.noPrice }) : leftText(leftOut))}{leftOut > 0 && credit1 && " · "}{credit1}</p>;
  }
  const truncated = items.length > MAX_COMPARE_IDS;
  const steamKey = isDlc ? "cost.steam" : scope === "selection" ? "total.steamSelected" : "total.steam";
  // A total over the first MAX_COMPARE_IDS only says so in its own sentence, whatever else is shown.
  const cutFrame = truncated && !isDlc;
  const steamText = () => cutFrame
    ? t("total.steamCut", { max: new Intl.NumberFormat(lang).format(MAX_COMPARE_IDS), steam: money(r.steamTotal) })
    : t(r.counted === 1 && steamKey === "total.steam" ? "total.steamOne" : steamKey, { n: r.counted, steam: money(r.steamTotal) });
  const bestKey = isDlc ? "cost.best" : "total.best";
  if (!didCompare && !isDlc) {
    // Before any comparison: the Steam total in a short line. The invitation and the cap notes come
    // after "Compare all" (the button says it already, and nothing is fetched on its own).
    return <p className="help">{steamText()}{leftOut > 0 && <> · {leftText(leftOut)}</>}</p>;
  }
  if (!didCompare) {
    return (
      <div className="help">
        <p>{steamText()} · {t("total.invite")}</p>
        {!isDlc && leftOut > 0 && <p>{leftText(leftOut)}</p>}
        {truncated && isDlc && <p>{t("total.cut", { max: MAX_COMPARE_IDS })}</p>}
      </div>
    );
  }
  const bestText = anyKey && sourceOk
    ? t(bestKey, { best: money(r.bestTotal), saving: money(r.saving), cheaper: r.cheaperElsewhere, n: r.counted })
    : anyKey ? t("cost.sourceError", { message: sourceErrorInfo || "?" }) : t("cost.needsKey");
  const elsewhere = anyKey && sourceOk && r.elsewhereOnly > 0
    ? t(r.elsewhereOnly === 1 ? "cost.elsewhereOnlyOne" : "cost.elsewhereOnly", { n: r.elsewhereOnly }) : "";
  const keyshops = r.keyshopTotal != null && anyKey && sourceOk
    ? <>{t("cost.keyshops", { total: money(r.keyshopTotal) })} <span className="badge warn" title={t("cost.keyshopWarning")}>{t("compare.keyshopBadge")}</span></>
    : null;
  if (!isDlc) {
    // Two lines, the rest folded: what a long comparison would otherwise push down the page.
    const rest = [
      keyshops && <p key="keys">{keyshops}</p>,
      elsewhere && <p key="elsewhere">{elsewhere}</p>,
      anyKey && sourceOk && r.noData > 0 && <p key="nodata">{t("cost.noData", { n: r.noData })}</p>,
      r.notCompared > 0 && <p key="notc">{t("cost.notCompared", { n: r.notCompared })}</p>,
      leftOut > 0 && <p key="left">{leftText(leftOut)}</p>,
      truncated && <p key="cut">{t("total.truncated", { max: new Intl.NumberFormat(lang).format(MAX_COMPARE_IDS) })}</p>,
      (onRefresh || sourceNote || (credit && usedGg)) && (
        <p key="src">
          {onRefresh && <button className="link" onClick={onRefresh}>{t("cost.refresh")}</button>}
          {sourceNote ?? (credit && usedGg ? <>{onRefresh && " · "}{t("compare.dataFrom")} <button className="link" onClick={() => openUrl("https://gg.deals/")}>GG.deals</button></> : null)}
        </p>
      ),
    ].filter(Boolean);
    return (
      <div className="help cost-line">
        <p>{steamText()}</p>
        <p>{bestText}</p>
        {rest.length > 0 && <details className="cost-details"><summary>{t("total.details")}</summary><div>{rest}</div></details>}
      </div>
    );
  }
  return (
    <div className="help">
      <p>
        {steamText()}
        {" · "}{bestText}
        {keyshops && <> · {keyshops}</>}
      </p>
      {elsewhere && <p>{elsewhere}</p>}
      {anyKey && sourceOk && r.noData > 0 && <p>{t("cost.noData", { n: r.noData })}</p>}
      {r.notCompared > 0 && <p>{t("cost.notCompared", { n: r.notCompared })}</p>}
      {r.noPrice > 0 && <p>{t("cost.noPrice", { n: r.noPrice })}</p>}
      {r.skipped > 0 && <p>{t("cost.skipped", { n: r.skipped })}</p>}
      {truncated && <p>{t("cost.truncated", { max: MAX_COMPARE_IDS })}</p>}
      <p>
        {onRefresh && <button className="link" onClick={onRefresh}>{t("cost.refresh")}</button>}
        {usedGg && <>{onRefresh && " · "}{t("compare.dataFrom")} <button className="link" onClick={() => openUrl("https://gg.deals/")}>GG.deals</button></>}
      </p>
    </div>
  );
}
