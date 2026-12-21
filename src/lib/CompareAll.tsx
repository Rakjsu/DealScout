import { openUrl } from "@tauri-apps/plugin-opener";
import { useI18n } from "../i18n";
import { LiveStatus } from "./LiveStatus";
import { bestKeyshop, bestOfficial, savingVsSteam, type Comparison, type Money } from "./compare";
import { useExtraCost } from "./extraCost";
import { formatPrice } from "./format";
import type { AppDetails } from "./api";
import { sourceErrorText } from "./errors";
import type { useCompare } from "./useCompare";

type Cmp = ReturnType<typeof useCompare>;

/** One "Compare all" run goes through at most this many items (the backend caps one call at 1000 ids). */
export const MAX_COMPARE_ALL = 1000;

/** "Compare all" button with its progress label and "Cancel" while a chunked run is going. */
export function CompareAllButton({ cmp, onClick, disabled = false }: { cmp: Cmp; onClick: () => void; disabled?: boolean }) {
  const { t } = useI18n();
  return (
    <>
      <button onClick={onClick} disabled={!!cmp.progress || disabled} aria-busy={!!cmp.progress}>
        {cmp.progress ? t("compare.allProgress", { done: cmp.progress.done, total: cmp.progress.total }) : t("compare.all")}
      </button>
      {/* The button label is the visible progress; this announces it (throttled) and shows "Cancelling…". */}
      <LiveStatus className="help" phase={cmp.cancelling ? "cancelling" : "progress"}
        text={cmp.progress && cmp.cancelling ? t("compare.cancelling") : ""} />
      <LiveStatus silent phase="progress"
        text={cmp.progress && !cmp.cancelling ? t("compare.allProgress", { done: cmp.progress.done, total: cmp.progress.total }) : ""} />
      {cmp.progress && !cmp.cancelling && <button className="link" onClick={cmp.cancel}>{t("compare.cancel")}</button>}
    </>
  );
}

/** Notices under a "Compare all" run: why it stopped, missing keys, per-source errors and data credits. */
export function CompareNotices({ cmp, ids }: { cmp: Cmp; ids: number[] }) {
  const { t } = useI18n();
  const r = cmp.latest;
  const e = cmp.stopMessage || ids.map((id) => cmp.error(id)).find(Boolean);
  const errLine = e ? <p className="error" role="alert">{e}</p> : null;
  if (!r) return errLine;
  if (!r.hasGgdealsKey && !r.hasItadKey) return <>{errLine}<p className="help">{t("compare.noKeys")}</p></>;
  return (
    <>{errLine}<p className="help">
      {r.ggdealsError && <span className="error" role="alert">{sourceErrorText(r.ggdealsError, "ggdeals", t)} </span>}
      {r.itadError && <span className="error" role="alert">{sourceErrorText(r.itadError, "itad", t)} </span>}
      {t("compare.colKeyshopHelp")} · {t("compare.dataFrom")}{" "}
      {r.hasGgdealsKey && <button className="link" onClick={() => openUrl("https://gg.deals/")}>GG.deals</button>}
      {/* Augmented Steam (temporary, remove when the ITAD key exists — item 66) */}
      {r.hasItadKey && <button className="link" onClick={() => openUrl("https://isthereanydeal.com/")}>{r.viaAugmented ? t("compare.viaAugmented") : "IsThereAnyDeal"}</button>}
    </p></>
  );
}

/** The three outside-Steam cells of a row (best official price, saving vs Steam, best keyshop). */
/** `saving` must come from bestOfficial(c, extra), i.e. already on the effective price. */
export function CompareCells({ d, c, saving }: { d: AppDetails; c: Comparison | undefined; saving: ReturnType<typeof savingVsSteam> }) {
  const { t, lang } = useI18n();
  const extra = useExtraCost();
  const money = (m: Money | null) => (m ? formatPrice(m.amount, m.currency, lang) : "—");
  // With an extra cost set, the store price is shown with what it really costs (the saving already counts it).
  const withCost = (raw: Money | null, eff: Money | null) => {
    if (!raw || !eff || extra <= 0) return money(raw);
    const title = t("compare.extraTitle", { pct: extra });
    return <span title={title}>{money(raw)} <span className="help">{t("compare.extraEffective", { amount: money(eff) })}</span></span>;
  };
  return (
    <>
      <td className="num">{withCost(bestOfficial(c), bestOfficial(c, extra))}</td>
      <td className={saving ? "num saving" : "num"}>{saving ? t("compare.saving", { amount: formatPrice(saving.amount, d.price!.currency, lang), percent: saving.percent }) : "—"}</td>
      <td className="num">{withCost(bestKeyshop(c), bestKeyshop(c, extra))}</td>
    </>
  );
}
