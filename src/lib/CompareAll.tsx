import { openUrl } from "@tauri-apps/plugin-opener";
import { useI18n } from "../i18n";
import type { useCompare } from "./useCompare";

type Cmp = ReturnType<typeof useCompare>;

/** One "Compare all" run goes through at most this many items (the backend caps one call at 1000 ids). */
export const MAX_COMPARE_ALL = 1000;

/** "Compare all" button with its progress label and "Cancel" while a chunked run is going. */
export function CompareAllButton({ cmp, onClick, disabled = false }: { cmp: Cmp; onClick: () => void; disabled?: boolean }) {
  const { t } = useI18n();
  return (
    <>
      <button onClick={onClick} disabled={!!cmp.progress || disabled}>
        {cmp.progress ? t("compare.allProgress", { done: cmp.progress.done, total: cmp.progress.total }) : t("compare.all")}
      </button>
      {cmp.progress && (cmp.cancelling
        ? <span className="help">{t("compare.cancelling")}</span>
        : <button className="link" onClick={cmp.cancel}>{t("compare.cancel")}</button>)}
    </>
  );
}

/** Notices under a "Compare all" run: why it stopped, missing keys, per-source errors and data credits. */
export function CompareNotices({ cmp, ids }: { cmp: Cmp; ids: number[] }) {
  const { t } = useI18n();
  const r = cmp.latest;
  const e = cmp.stopMessage || ids.map((id) => cmp.error(id)).find(Boolean);
  const errLine = e ? <p className="error">{e}</p> : null;
  if (!r) return errLine;
  if (!r.hasGgdealsKey && !r.hasItadKey) return <>{errLine}<p className="help">{t("compare.noKeys")}</p></>;
  return (
    <>{errLine}<p className="help">
      {r.ggdealsError && <span className="error">{t("compare.sourceError", { source: "GG.deals", message: r.ggdealsError })} </span>}
      {r.itadError && <span className="error">{t("compare.sourceError", { source: "IsThereAnyDeal", message: r.itadError })} </span>}
      {t("compare.colKeyshopHelp")} · {t("compare.dataFrom")}{" "}
      {r.hasGgdealsKey && <button className="link" onClick={() => openUrl("https://gg.deals/")}>GG.deals</button>}
      {r.hasItadKey && <button className="link" onClick={() => openUrl("https://isthereanydeal.com/")}>IsThereAnyDeal</button>}
    </p></>
  );
}
