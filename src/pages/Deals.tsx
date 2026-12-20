import { Fragment, useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, errorText } from "../lib/api";
import { PriceCells } from "../lib/PriceCell";
import { loadPref, parseAmount, savePref } from "../lib/dlcView";
import { AmountInput, DiscountSelect, HideMutedToggle, MutedHiddenNote, SearchBox, SortSelect, isSortKey, plural } from "../lib/ViewControls";
import { useI18n } from "../i18n";
import { summaryErrorText } from "../lib/alerts";
import { ComparePanel } from "../lib/ComparePanel";
import { Cover } from "../lib/Cover";
import { useCompare } from "../lib/useCompare";
import { useMuted } from "../lib/useMuted";
import { searchByName, splitMuted } from "../lib/listFilter";
import { lowMark } from "../lib/compare";
import { LowBadge, useLows } from "../lib/useLows";
import { bestDeals, DEAL_SOURCES, DEFAULT_DEAL_FILTERS, viewDeals, type BestDeal, type DealFilters } from "../lib/deals";

const FILTERS_KEY = "dealscout_deals_filters";
/** Rows drawn at once; the rest is one click away (thousands of rows make the tab slow). */
const PAGE = 200;

/** Everything on sale now across the wishlist and the missing DLCs, in one list. */
export default function Deals({ onGoTo }: { onGoTo: (tab: "wishlist" | "missingDlcs") => void }) {
  const { t, lang } = useI18n();
  const [deals, setDeals] = useState<BestDeal[] | null>(null);
  const [err, setErr] = useState("");
  const [hasLists, setHasLists] = useState(true);
  const [limit, setLimit] = useState(PAGE);
  // Typed name filter: local and not saved between visits.
  const [query, setQuery] = useState("");
  // True while a check runs, whoever started it (this button, the tray or the automatic one).
  const [checking, setChecking] = useState(false);
  const [f, setF] = useState<DealFilters>(() => {
    const v = loadPref(FILTERS_KEY, DEFAULT_DEAL_FILTERS);
    return {
      ...v,
      sort: isSortKey(v.sort) ? v.sort : DEFAULT_DEAL_FILTERS.sort,
      source: DEAL_SOURCES.includes(v.source) ? v.source : "all",
    };
  });
  useEffect(() => savePref(FILTERS_KEY, f), [f]);
  const set = (p: Partial<DealFilters>) => { setF((x) => ({ ...x, ...p })); setLimit(PAGE); };
  const cmp = useCompare();
  const muted = useMuted();
  const lows = useLows(cmp.anyLoading);

  const load = () => bestDeals().then((r) => { setDeals(r.deals); setHasLists(r.hasLists); setErr(""); }).catch((e) => setErr(errorText(e, t)));
  async function refreshPrices() {
    setChecking(true); setErr("");
    try {
      const s = await api.checkNow(true);
      await load();
      // The check "succeeds" even when Steam failed: say so instead of looking refreshed.
      if (s.error) setErr(summaryErrorText(s, t));
      else if (s.failed > 0) setErr(t("deals.refreshPartial", { n: s.failed }));
    }
    catch (e) { setErr(errorText(e, t)); }
    finally { setChecking(false); }
  }
  useEffect(() => {
    load();
    const syncRunning = () => api.getWatch().then((w) => setChecking(w.running)).catch(() => {});
    syncRunning();
    // A price check (start and end) refreshes the prices this list uses.
    const off = listen("watch-updated", () => { load(); syncRunning(); });
    return () => { off.then((fn) => fn()); };
  }, []);

  // Name search, then the usual filters; muted items leave last so "N hidden" counts only what would show.
  const filtered = useMemo(() => viewDeals(deals ?? [], f, lows, lang), [deals, f, lows, lang]);
  const viewed = useMemo(() => searchByName(filtered, query, (d) => d.name), [filtered, query]);
  const { kept: shown, hidden: mutedHidden } = useMemo(
    () => splitMuted(viewed, (d) => muted.isMuted(d.appid, d.parent ?? d.gameAppid), f.hideMuted),
    [viewed, f.hideMuted, muted.isMuted],
  );

  if (deals && deals.length === 0 && hasLists) {
    return <section><p>{t("deals.noneOnSale")}</p><p>
        <button onClick={refreshPrices} disabled={checking} aria-busy={checking} title={t("deals.refresh.help")}>{checking ? t("deals.refreshing") : t("deals.refresh")}</button>
      </p>{err && <p className="error" role="alert">{err}</p>}{muted.error && <p className="error" role="alert">{muted.error}</p>}</section>;
  }
  if (deals && deals.length === 0) {
    return (
      <section>
        <p>{t("deals.empty")}</p>
        <p>
          <button className="link" onClick={() => onGoTo("wishlist")}>{t("tab.wishlist")}</button>{" · "}
          <button className="link" onClick={() => onGoTo("missingDlcs")}>{t("tab.missingDlcs")}</button>
        </p>
        {err && <p className="error" role="alert">{err}</p>}
      </section>
    );
  }

  return (
    <section>
      <p className="help">{t("deals.help")}</p>
      <p>
        <button onClick={refreshPrices} disabled={checking} aria-busy={checking} title={t("deals.refresh.help")}>{checking ? t("deals.refreshing") : t("deals.refresh")}</button>
      </p>
      {err && <p className="error" role="alert">{err}</p>}
      {muted.error && <p className="error" role="alert">{muted.error}</p>}
      {deals && (
        <>
          <div className="controls">
            <SearchBox value={query} onChange={(q) => { setQuery(q); setLimit(PAGE); }} />
            <SortSelect value={f.sort} onChange={(sort) => set({ sort })} />
            <label className="inline">
              {t("deals.source")}
              <select value={f.source} onChange={(e) => set({ source: e.target.value as DealFilters["source"] })}>
                {DEAL_SOURCES.map((s) => <option key={s} value={s}>{t(`deals.source.${s}`)}</option>)}
              </select>
            </label>
            <DiscountSelect value={f.minDiscount} onChange={(minDiscount) => set({ minDiscount })} />
            <AmountInput label={t("filter.maxPrice")} cents={f.maxPrice} parse={parseAmount} onChange={(maxPrice) => set({ maxPrice })} />
            <label className="check"><input type="checkbox" checked={f.onlyLow} onChange={(e) => set({ onlyLow: e.target.checked })} />{t("low.filter")}</label>
            <label className="check"><input type="checkbox" checked={f.showMusic} onChange={(e) => set({ showMusic: e.target.checked })} />{t("filter.showMusic")}</label>
            <HideMutedToggle checked={f.hideMuted} onChange={(hideMuted) => set({ hideMuted })} />
          </div>
          <p className="help">
            {plural(t, shown.length, "deals.countOne", "deals.count")}
            {deals.length > filtered.length && <> · {plural(t, deals.length - filtered.length, "dlc.filteredOutOne", "dlc.filteredOut")}</>}
            {mutedHidden > 0 && <> · <MutedHiddenNote n={mutedHidden} /></>}
          </p>
          {shown.length === 0 && <p>{query.trim() !== "" ? t("search.noMatch", { q: query.trim() }) : t("filter.noMatch")}</p>}
          {shown.length > 0 && (
            <table>
              <thead><tr>
                <th>{t("col.item")}</th><th>{t("deals.colFrom")}</th><th className="num">{t("col.price")}</th><th className="num">{t("col.discount")}</th><th />
              </tr></thead>
              <tbody>
                {shown.slice(0, limit).map((d) => (
                  <Fragment key={d.appid}>
                    <tr>
                      <td><div className="item"><Cover appid={d.appid} src={d.headerImage} /><span className="item-name">{d.name}<LowBadge mark={lowMark(d, lows.get(d.appid))} />{muted.isMuted(d.appid, d.parent ?? d.gameAppid) && <span className="badge">{t("mute.badge")}</span>}</span></div></td>
                      <td>{d.gameName === null ? t("deals.fromWishlist") : t("deals.fromDlc", { game: d.gameName })}</td>
                      <PriceCells d={d} />
                      <td className="actions">
                        <button onClick={() => openUrl("https://store.steampowered.com/app/" + d.appid)}>{t("action.openStore")}</button>
                        <button className="link" onClick={() => muted.toggle(d.appid, d.name)}>{t(muted.isMuted(d.appid) ? "mute.unmute" : "mute.button")}</button>
                        <button className="link" onClick={() => cmp.toggle(d.appid)} aria-expanded={cmp.isOpen(d.appid)}>{t("compare.button")}</button>
                      </td>
                    </tr>
                    {cmp.isOpen(d.appid) && (
                      <ComparePanel appid={d.appid} result={cmp.result(d.appid)} loading={cmp.isLoading(d.appid)} error={cmp.error(d.appid)} cols={5} onRefresh={() => cmp.refresh(d.appid)} />
                    )}
                  </Fragment>
                ))}
              </tbody>
            </table>
          )}
          {shown.length > limit && (
            <p><button onClick={() => setLimit((n) => n + PAGE)}>{t("deals.more", { n: Math.min(PAGE, shown.length - limit) })}</button></p>
          )}
        </>
      )}
    </section>
  );
}
