import { openUrl } from "@tauri-apps/plugin-opener";
import { useI18n } from "../i18n";
import { LiveStatus } from "./LiveStatus";
import { bestKeyshop, bestOfficial, savingVsSteam, type Comparison, type Money } from "./compare";
import { useExtraCost } from "./extraCost";
import { formatPrice, formatWhen } from "./format";
import { agoText } from "./priceAge";
import { freshHours, freshSecsOf, rowAge, staleCount } from "./priceFresh";
import { useClock } from "./useClock";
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
      <button onClick={onClick} disabled={!!cmp.progress || disabled} aria-busy={!!cmp.progress} title={cmp.progress ? undefined : t("total.invite")}>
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

/** What the credit says about the data: the keyshop legend and where the prices come from (null before an answer with a key). */
export function CompareSourceNote({ cmp, legend = true }: { cmp: Cmp; legend?: boolean }) {
  const { t } = useI18n();
  const r = cmp.latest;
  if (!r || (!r.hasGgdealsKey && !r.hasItadKey)) return null;
  return (
    <>
      {legend && <>{t("compare.colKeyshopHelp")} · </>}{t("compare.dataFrom")}{" "}
      {r.hasGgdealsKey && <button className="link" onClick={() => openUrl("https://gg.deals/")}>GG.deals</button>}
      {/* Augmented Steam (temporary, remove when the ITAD key exists - item 66) */}
      {r.hasItadKey && <button className="link" onClick={() => openUrl("https://isthereanydeal.com/")}>{r.viaAugmented ? t("compare.viaAugmented") : "IsThereAnyDeal"}</button>}
    </>
  );
}

/** True once an answer exists from a source with a key (what makes the keyshop legend and the credit meaningful). */
export function hasSourceKey(cmp: Cmp): boolean {
  const r = cmp.latest;
  return !!r && (r.hasGgdealsKey || r.hasItadKey);
}

/**
 * Notices under a "Compare all" run: why it stopped, missing keys, per-source errors and data credits.
 * `hideSource`: the page shows the credit itself (inside the cost line's details), so it is not repeated here;
 * the keyshop legend stays visible here, outside any fold.
 */
export function CompareNotices({ cmp, ids, hideSource = false }: { cmp: Cmp; ids: number[]; hideSource?: boolean }) {
  const { t } = useI18n();
  const now = useClock();
  const r = cmp.latest;
  // Old answers (item 111): said while nothing is running, and gone once "Compare all" renewed them.
  const stale = cmp.progress ? 0 : staleCount(ids, cmp.results, now);
  const staleNote = stale > 0
    ? <p className="help">{t(stale === 1 ? "compare.staleNoteOne" : "compare.staleNote", { n: stale, h: freshHours(freshSecsOf(r)) })}</p>
    : null;
  const e = cmp.stopMessage || ids.map((id) => cmp.error(id)).find(Boolean);
  const errLine = e ? <p className="error" role="alert">{e}</p> : null;
  if (!r) return errLine;
  if (!r.hasGgdealsKey && !r.hasItadKey) return <>{errLine}<p className="help">{t("compare.noKeys")}</p></>;
  const sourceErrors = (r.ggdealsError || r.itadError) ? (
    <>
      {r.ggdealsError && <span className="error" role="alert">{sourceErrorText(r.ggdealsError, "ggdeals", t)} </span>}
      {r.itadError && <span className="error" role="alert">{sourceErrorText(r.itadError, "itad", t)} </span>}
    </>
  ) : null;
  if (hideSource) return <>{errLine}<p className="help">{sourceErrors}{t("compare.colKeyshopHelp")}</p>{staleNote}</>;
  return <>{errLine}<p className="help">{sourceErrors}<CompareSourceNote cmp={cmp} /></p>{staleNote}</>;
}

/** The three outside-Steam cells of a row (best official price, saving vs Steam, best keyshop). */
/** `saving` must come from bestOfficial(c, steamOnly, extra), i.e. already on the effective price. */
/** `freshSecs` (from the answer): a shown price older than that says how old it is, under the price it belongs to. */
export function CompareCells({ d, c, steamOnly, saving, freshSecs }: { d: AppDetails; c: Comparison | undefined; steamOnly: boolean; saving: ReturnType<typeof savingVsSteam>; freshSecs?: number }) {
  const { t, lang } = useI18n();
  const extra = useExtraCost();
  const now = useClock();
  const age = rowAge(c, steamOnly, freshSecs ?? freshSecsOf(null), now);
  // Short text in the column ("2 d ago"), the exact moment and the way to renew it in the tooltip.
  const ageLine = (cell: "official" | "keyshop") => age?.cell === cell
    ? <span className="help sub-line price-age" title={t("compare.ageTitle", { when: formatWhen(age.at, lang) })}>{agoText(age.at, now, t)}</span> : null;
  const money = (m: Money | null) => (m ? formatPrice(m.amount, m.currency, lang) : "—");
  // With an extra cost set, the store price is shown with what it really costs (the saving already counts it).
  const withCost = (raw: Money | null, eff: Money | null) => {
    if (!raw || !eff || extra <= 0) return money(raw);
    const title = t("compare.extraTitle", { pct: extra });
    return <span title={title}>{money(raw)} <span className="help sub-line">{t("compare.extraEffective", { amount: money(eff) })}</span></span>;
  };
  const official = bestOfficial(c, steamOnly);
  const keyshop = bestKeyshop(c);
  const savingText = saving ? t("compare.saving", { amount: formatPrice(saving.amount, d.price!.currency, lang), percent: saving.percent }) : "";
  // Below 1080 px the three columns fold into one ("out-n"); both forms stay in the DOM and CSS shows one,
  // so a screen reader only reads the visible one.
  return (
    <>
      <td className="num out-w">{withCost(official, bestOfficial(c, steamOnly, extra))}{ageLine("official")}</td>
      <td className={saving ? "num saving out-w" : "num out-w"}>{savingText || "—"}</td>
      <td className="num out-w">{withCost(keyshop, bestKeyshop(c, extra))}{ageLine("keyshop")}</td>
      <td className="num out-n">
        <span className="out-line">{withCost(official, bestOfficial(c, steamOnly, extra))}</span>
        {ageLine("official")}
        {saving && <span className="out-line saving" title={savingText}>{`-${saving.percent}%`}</span>}
        {keyshop && <span className="out-line out-key">{t("compare.colKeyshop")} {withCost(keyshop, bestKeyshop(c, extra))}</span>}
        {ageLine("keyshop")}
      </td>
    </>
  );
}
