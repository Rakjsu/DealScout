import { useEffect, useMemo, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, errorText, type AppDetails } from "../lib/api";
import { PriceCells } from "../lib/PriceCell";
import { discountOf, loadPref, savePref, sortItems, type SortKey } from "../lib/dlcView";
import { DiscountSelect, SortSelect, isSortKey, plural } from "../lib/ViewControls";
import { steamLanguage, useI18n } from "../i18n";
import { ComparePanel } from "../lib/ComparePanel";
import { Cover } from "../lib/Cover";
import { useCompare } from "../lib/useCompare";
import { useMuted } from "../lib/useMuted";
import { bestKeyshop, bestOfficial, lowMark, savingVsSteam, type Money } from "../lib/compare";
import { LowBadge, useLows } from "../lib/useLows";
import { formatPrice, formatWhen } from "../lib/format";
import { Fragment } from "react";
import { listen } from "@tauri-apps/api/event";

const VIEW_KEY = "dealscout_wishlist_view";

/** autoLoad: load at once even with nothing saved (right after the first SteamID is saved). */
export default function Wishlist({ autoLoad = false }: { autoLoad?: boolean }) {
  const { t, lang } = useI18n();
  const [items, setItems] = useState<AppDetails[] | null>(null);
  const [failed, setFailed] = useState(0);
  const cmp = useCompare();
  const muted = useMuted();
  const [compared, setCompared] = useState(false);
  const money = (m: Money | null) => (m ? formatPrice(m.amount, m.currency, lang) : "—");
  async function compareAll() {
    if (!items?.length) return;
    setCompared(true);
    // The backend caps one call at 1000 ids; a wishlist rarely gets near it.
    await cmp.fetchChunked(items.slice(0, 1000).map((d) => d.appid));
  }
  const [loading, setLoading] = useState(false);
  const [err, setErr] = useState("");
  const [savedAt, setSavedAt] = useState(0);
  const [view, setView] = useState(() => {
    const v = loadPref(VIEW_KEY, { sort: "discount" as SortKey, minDiscount: 0, onlyLow: false, byOutside: false });
    return { ...v, sort: isSortKey(v.sort) ? v.sort : ("discount" as SortKey) };
  });
  useEffect(() => savePref(VIEW_KEY, view), [view]);

  const [progress, setProgress] = useState<{ done: number; total: number } | null>(null);
  useEffect(() => {
    const off = listen<{ done: number; total: number }>("wishlist-progress", (e) => setProgress(e.payload));
    return () => { off.then((f) => f()); };
  }, []);

  async function load(fresh = false) {
    setLoading(true); setErr(""); setFailed(0); setProgress(null);
    try {
      const r = await api.getWishlist(steamLanguage(lang), fresh);
      setItems(r.items); setFailed(r.failed); setSavedAt(r.savedAt);
    }
    catch (e) { setErr(errorText(e, t)); }
    finally { setLoading(false); }
  }

  // Show the list saved last time at once, then refresh it in the background. With nothing
  // saved yet (first use), wait for the button: the SteamID may not be set.
  useEffect(() => {
    let live = true;
    api.lastWishlist().then((r) => {
      if (!live) return;
      if (!r) { if (autoLoad) load(); return; }
      setItems((cur) => cur ?? r.items);
      setFailed((f) => f || r.failed);
      setSavedAt((s) => s || r.savedAt);
      load();
    }).catch(() => {});
    return () => { live = false; };
  }, []);

  // Reloaded when a comparison ends: it may have cached new historical lows.
  const lows = useLows(cmp.anyLoading);
  // Computed once per new comparison answer, not on every render (the sort and the column use it).
  const savings = useMemo(() => {
    const m = new Map<number, ReturnType<typeof savingVsSteam>>();
    if (compared) for (const d of items ?? []) m.set(d.appid, savingVsSteam(d, bestOfficial(cmp.results.get(d.appid)?.items[d.appid])));
    return m;
  }, [items, compared, cmp.results]);
  const saving = (d: AppDetails) => savings.get(d.appid) ?? null;
  const shown = useMemo(() => {
    const list = sortItems(
      (items ?? []).filter((d) =>
        (view.minDiscount === 0 || discountOf(d) >= view.minDiscount) &&
        (!view.onlyLow || lowMark(d, lows.get(d.appid)) !== null)),
      view.sort, lang,
    );
    if (!(compared && view.byOutside)) return list;
    // Biggest saving outside Steam first; items with none keep their order after them (stable sort).
    return [...list].sort((a, b) => (saving(b)?.amount ?? -1) - (saving(a)?.amount ?? -1));
  }, [items, view, lang, lows, compared, savings]);

  return (
    <section>
      <button className="primary" onClick={() => load()} disabled={loading}>{t(items ? "wishlist.refresh" : "wishlist.load")}</button>
      {" "}<button onClick={() => load(true)} disabled={loading} title={t("wishlist.refreshNow.help")}>{t("wishlist.refreshNow")}</button>
      {loading && items && !progress && <span className="help"> {t("wishlist.refreshing")}</span>}
      {loading && progress && progress.total > 0 && <span className="help"> {t("wishlist.progress", { done: progress.done, total: progress.total })}</span>}
      {loading && !items && !progress && <span className="help"> {t("wishlist.loading")}</span>}
      {!loading && !items && !err && <p className="help">{t("wishlist.firstHelp")}</p>}
      {!loading && items && savedAt > 0 && <span className="help"> {t("wishlist.savedAt", { when: formatWhen(savedAt, lang) })}</span>}
      {err && <p className="error">{err}</p>}
      {muted.error && <p className="error">{muted.error}</p>}
      {!loading && failed > 0 && (
        <p className="error">
          {plural(t, failed, "scan.failedOne", "scan.failed")}{" "}
          <button className="link" onClick={() => load()}>{t("action.retry")}</button>
        </p>
      )}
      {items && items.length === 0 && <p>{t("wishlist.empty")}</p>}
      {items && items.length > 0 && (
        <>
          <div className="controls">
            <SortSelect value={view.sort} onChange={(sort) => setView((v) => ({ ...v, sort }))} />
            <DiscountSelect value={view.minDiscount} onChange={(minDiscount) => setView((v) => ({ ...v, minDiscount }))} />
            <label className="check"><input type="checkbox" checked={view.onlyLow} onChange={(e) => setView((v) => ({ ...v, onlyLow: e.target.checked }))} />{t("low.filter")}</label>
            {compared && <label className="check"><input type="checkbox" checked={view.byOutside} onChange={(e) => setView((v) => ({ ...v, byOutside: e.target.checked }))} />{t("compare.sortOutside")}</label>}
            <button onClick={compareAll} disabled={!!cmp.progress}>
              {cmp.progress ? t("compare.allProgress", { done: cmp.progress.done, total: cmp.progress.total }) : t("compare.all")}
            </button>
            {cmp.progress && (cmp.cancelling
              ? <span className="help">{t("compare.cancelling")}</span>
              : <button className="link" onClick={cmp.cancel}>{t("compare.cancel")}</button>)}
          </div>
          {items.length > shown.length && <p className="help">{plural(t, items.length - shown.length, "dlc.filteredOutOne", "dlc.filteredOut")}</p>}
          {shown.length === 0 && <p>{t("filter.noMatch")}</p>}
          {compared && (() => {
            const r = cmp.latest;
            const e = cmp.stopMessage || items.map((d) => cmp.error(d.appid)).find(Boolean);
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
          })()}
          {shown.length > 0 && (
            <table>
              <thead><tr>
                <th>{t("col.item")}</th><th className="num">{t("col.price")}</th><th className="num">{t("col.discount")}</th>
                {compared && <><th className="num">{t("compare.colOfficial")}</th><th className="num">{t("compare.colSaving")}</th><th className="num">{t("compare.colKeyshop")}</th></>}
                <th />
              </tr></thead>
              <tbody>
                {shown.map((d) => {
                  const c = cmp.result(d.appid)?.items[d.appid];
                  const s = compared ? saving(d) : null;
                  return (
                    <Fragment key={d.appid}>
                      <tr>
                        <td><div className="item"><Cover appid={d.appid} src={d.headerImage} /><span className="item-name">{d.name}<LowBadge mark={lowMark(d, lows.get(d.appid))} />{muted.isMuted(d.appid, d.parent) && <span className="badge">{t("mute.badge")}</span>}</span></div></td>
                        <PriceCells d={d} />
                        {compared && <>
                          <td className="num">{money(bestOfficial(c))}</td>
                          <td className={s ? "num saving" : "num"}>{s ? t("compare.saving", { amount: formatPrice(s.amount, d.price!.currency, lang), percent: s.percent }) : "—"}</td>
                          <td className="num">{money(bestKeyshop(c))}</td>
                        </>}
                        <td className="actions">
                          <button onClick={() => openUrl("https://store.steampowered.com/app/" + d.appid)}>{t("action.openStore")}</button>
                          <button className="link" onClick={() => muted.toggle(d.appid, d.name)}>{t(muted.isMuted(d.appid) ? "mute.unmute" : "mute.button")}</button>
                          <button className="link" onClick={() => cmp.toggle(d.appid)} aria-expanded={cmp.isOpen(d.appid)}>{t("compare.button")}</button>
                        </td>
                      </tr>
                      {cmp.isOpen(d.appid) && (
                        <ComparePanel appid={d.appid} result={cmp.result(d.appid)} loading={cmp.isLoading(d.appid)} error={cmp.error(d.appid)} cols={compared ? 7 : 4} onRefresh={() => cmp.refresh(d.appid)} />
                      )}
                    </Fragment>
                  );
                })}
              </tbody>
            </table>
          )}
        </>
      )}
    </section>
  );
}
