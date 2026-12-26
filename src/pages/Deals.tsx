import { Fragment, useDeferredValue, useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, errorText } from "../lib/api";
import { PriceCells } from "../lib/PriceCell";
import { OutsideShop } from "../lib/OutsideShop";
import { loadPref, needsSteamGame, parseAmount, savePref } from "../lib/dlcView";
import { AlertModeSelect, CompareButton, FilterBar, HelpDetails, OnlyLowBadge, OpenStoreButton, OwnedButton, AmountInput, DiscountSelect, HideMutedToggle, MutedHiddenNote, SearchBox, SortSelect, isSortKey, plural } from "../lib/ViewControls";
import { useI18n } from "../i18n";
import { summaryErrorText, type CheckSummary } from "../lib/alerts";
import { agoText, failedOutright, priceAge, unpricedItems, whenText } from "../lib/priceAge";
import { ComparePanel } from "../lib/ComparePanel";
import { Cover } from "../lib/Cover";
import { useCompare } from "../lib/useCompare";
import { useMuted } from "../lib/useMuted";
import { useMarkRow, useOwned } from "../lib/useOwned";
import { OwnedBar, OwnedSummary } from "../lib/Owned";
import { searchByName, splitMuted } from "../lib/listFilter";
import { useExtraCost } from "../lib/extraCost";
import { bestOfficial, lowMark, outsideSavings, savingVsSteam } from "../lib/compare";
import { CompareAllButton, CompareCells, CompareNotices, CompareSourceNote, hasSourceKey, MAX_COMPARE_ALL } from "../lib/CompareAll";
import { CompleteCostLine } from "../lib/CompleteCostLine";
import { BuyBar, BuyList, BuyNote, useBuyListId } from "../lib/BuyBar";
import { useBuyPlan } from "../lib/useBuyPlan";
import { LowBadge, useLows } from "../lib/useLows";
import { SalesBanner } from "../lib/SalesBanner";
import { ScanAgeNotice } from "../lib/ScanAgeNotice";
import { useScanAge } from "../lib/useScanAge";
import { bestDeals, compareOrder, DEAL_SOURCES, DEFAULT_DEAL_FILTERS, viewDeals, type BestDeal, type DealFilters } from "../lib/deals";

const FILTERS_KEY = "dealscout_deals_filters";
/** Rows drawn at once; the rest is one click away (thousands of rows make the tab slow). */
const PAGE = 200;
/** A DLC (from the scan or the wishlist) needs the Steam game: stores that do not activate there are no saving. */
const steamOnly = (d: BestDeal) => needsSteamGame(d, d.gameName !== null);

/**
 * "Prices from 14:30 (2 h ago)" with the refresh button. It has its own one-minute clock, so the
 * "ago" text moves on without re-rendering the list; past twice the check interval it says
 * "outdated" in words (not only color).
 */
function PricesHeader({ last, intervalHours, checking, onRefresh }: {
  last: CheckSummary | null; intervalHours: number; checking: boolean; onRefresh: () => void;
}) {
  const { t, lang } = useI18n();
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const id = setInterval(() => setNow(Date.now()), 60_000);
    return () => clearInterval(id);
  }, []);
  const age = priceAge(last, now, intervalHours);
  const unpriced = unpricedItems(last);
  return (
    <div className="prices-header">
      <p role="status">
        <span>{age.kind === "never"
          ? t("deals.age.never")
          : t("deals.age", { when: whenText(age.at, now, lang), ago: agoText(age.at, now, t) })}</span>
        {age.kind === "known" && age.stale && <> <span className="badge warn">{t("deals.stale")}</span></>}
        {failedOutright(last) && <> · {t("deals.checkFailed")}</>}
        {unpriced > 0 && <> · {plural(t, unpriced, "deals.unpricedOne", "deals.unpriced")}</>}
        {" "}
        <button className="small" onClick={onRefresh} disabled={checking} aria-busy={checking} title={t("deals.refresh.help")}>{checking ? t("deals.refreshing") : t("deals.refresh")}</button>
      </p>
    </div>
  );
}

/** Everything on sale now across the wishlist and the missing DLCs, in one list. */
export default function Deals({ onGoTo }: { onGoTo: (tab: "wishlist" | "missingDlcs") => void }) {
  const { t, lang } = useI18n();
  const [deals, setDeals] = useState<BestDeal[] | null>(null);
  const [err, setErr] = useState("");
  const [hasLists, setHasLists] = useState(true);
  const [limit, setLimit] = useState(PAGE);
  // Typed name filter: local and not saved between visits.
  const [query, setQuery] = useState("");
  const deferredQuery = useDeferredValue(query);
  // True while a check runs, whoever started it (this button, the tray or the automatic one).
  const [checking, setChecking] = useState(false);
  // The last check and the interval, for the age of the prices.
  const [watchInfo, setWatchInfo] = useState<{ last: CheckSummary | null; intervalHours: number }>({ last: null, intervalHours: 6 });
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
  const extra = useExtraCost();
  const muted = useMuted();
  const lows = useLows(cmp.anyLoading);
  const scanAge = useScanAge();
  // "I have it" (item 120): marked items leave at the click; the reload brings back the ones unmarked.
  const owned = useOwned(() => load());
  const markRow = useMarkRow(owned);
  const listed = useMemo(() => deals?.filter((d) => !owned.ids.has(d.appid)) ?? null, [deals, owned.ids]);
  // Outside-Steam columns and filters appear only after "Compare all": a single row's result must not
  // filter the whole list by data that only exists for that row.
  const [compared, setCompared] = useState(false);
  // The "I'll buy" list is saved at once; the bar and the list under it show it.
  const [listOpen, setListOpen] = useState(false);
  const listId = useBuyListId();
  async function compareAll() {
    if (!listed?.length) return;
    setCompared(true);
    // One run compares at most 1000 items: the ones on screen first, in the order shown.
    await cmp.fetchChunked(compareOrder(shown, listed, MAX_COMPARE_ALL));
  }
  // Saving outside Steam per item, from the same results the columns use.
  const outside = useMemo(
    () => (compared ? outsideSavings(listed ?? [], cmp.results, steamOnly, extra) : null),
    [listed, compared, cmp.results, extra],
  );

  const load = () => { const asked = plan.stamp(); return bestDeals().then((r) => { plan.sync(r.buying, asked); setDeals(r.deals); setHasLists(r.hasLists); setErr(""); }).catch((e) => setErr(errorText(e, t))); };
  const syncRunning = () => api.getWatch().then((w) => {
    setChecking(w.running);
    setWatchInfo({ last: w.last, intervalHours: w.intervalHours });
  }).catch(() => {});
  async function refreshPrices() {
    // The button is disabled while a check runs; this also covers a double click before the render.
    if (checking) return;
    setChecking(true); setErr("");
    let keepChecking = false;
    try {
      const s = await api.checkNow(true);
      await load();
      // The check "succeeds" even when Steam failed: say so instead of looking refreshed.
      if (s.error) setErr(summaryErrorText(s, t));
      else if (s.failed > 0) setErr(t("deals.refreshPartial", { n: s.failed }));
    }
    catch (e) {
      // Already running (started elsewhere and not seen yet): not an error, follow it instead.
      if ((e as { code?: string } | null)?.code === "checkInProgress") { keepChecking = true; syncRunning(); }
      else setErr(errorText(e, t));
    }
    finally { if (!keepChecking) setChecking(false); }
  }
  useEffect(() => {
    load();
    syncRunning();
    // A price check (start and end) refreshes the prices this list uses.
    const off = listen("watch-updated", () => { load(); syncRunning(); });
    // The DLC list here comes from the saved scan, so a finished scan changes it too.
    const offScan = listen("scan-done", () => { load(); });
    return () => { off.then((fn) => fn()); offScan.then((fn) => fn()); };
  }, []);

  // Name search, then the usual filters; muted items leave last so "N hidden" counts only what would show.
  const filtered = useMemo(() => viewDeals(listed ?? [], f, lows, lang, outside), [listed, f, lows, lang, outside]);
  const viewed = useMemo(() => searchByName(filtered, deferredQuery, (d) => d.name), [filtered, deferredQuery]);
  const { kept: shown, hidden: mutedHidden } = useMemo(
    () => splitMuted(viewed, (d) => muted.isMuted(d.appid, d.parent ?? d.gameAppid), f.hideMuted),
    [viewed, f.hideMuted, muted.isMuted],
  );

  // The marks count whole (a filter or the search never hides one from the total); the budget chooses among what is shown.
  const plan = useBuyPlan({ deals: listed, shown, source: f.source, lows, isMuted: (d) => muted.isMuted(d.appid, d.parent ?? d.gameAppid) });
  // What the budget chose is spread over a long list: open the marks so the user sees it at once.
  useEffect(() => { if (plan.notice?.kind === "picked") setListOpen(true); }, [plan.notice]);
  // An emptied list closes: else the next tick would open it by itself and push the table away.
  const noMarks = plan.marks.length === 0;
  useEffect(() => { if (noMarks) setListOpen(false); }, [noMarks]);
  const buyBar = <BuyBar plan={plan} listOpen={listOpen && plan.marks.length > 0} onToggleList={() => setListOpen((o) => !o)} listId={listId} />;
  const buyList = listOpen && plan.marks.length > 0 ? <BuyList plan={plan} id={listId} /> : null;

  // Nothing on sale but marks exist: the bar and the list stay, or the marks would look lost.
  const keptMarks = plan.marks.length > 0 || plan.canUndo ? <><div className="controls buy-alone"><BuyBar plan={plan} listOpen={listOpen} onToggleList={() => setListOpen((o) => !o)} listId={listId} budget={false} /></div><BuyNote plan={plan} />{buyList}</> : null;
  const empty = listed !== null && listed.length === 0;
  const errors = <>{err && <p className="error" role="alert">{err}</p>}{muted.error && <p className="error" role="alert">{muted.error}</p>}{owned.error && <p className="error" role="alert">{owned.error}</p>}</>;

  // Where an item comes from; narrow windows show it under the name instead of in its own column.
  const from = (d: BestDeal) => (d.gameName === null ? t("deals.fromWishlist") : t("deals.fromDlc", { game: d.gameName }));
  // Rare switches live under "More filters"; the count says how many differ from the default.
  const moreActive = [f.source !== "all", f.onlyLow, f.showMusic, compared && f.onlyOutside, compared && f.byOutside, !f.hideMuted, f.source === "all" && plan.dlcs].filter(Boolean).length;

  // One <section> for every state, with the marked list and the bar in fixed places: neither is
  // drawn anew (losing its focus or message) when the last offer is marked or one comes back.
  return (
    <section>
      {!empty ? (
        <>
          <div className="status-strip">
            <PricesHeader last={watchInfo.last} intervalHours={watchInfo.intervalHours} checking={checking} onRefresh={refreshPrices} />
            <HelpDetails>{t("deals.help")}</HelpDetails>
            <SalesBanner />
          </div>
          <ScanAgeNotice info={scanAge} onGoTo={() => onGoTo("missingDlcs")} />
          {errors}
        </>
      ) : hasLists ? (
        <><p>{t("deals.noneOnSale")}</p><PricesHeader last={watchInfo.last} intervalHours={watchInfo.intervalHours} checking={checking} onRefresh={refreshPrices} /><ScanAgeNotice info={scanAge} onGoTo={() => onGoTo("missingDlcs")} />{errors}</>
      ) : (
        <>
          <p>{t("deals.empty")}</p>
          <p>
            <button className="link" onClick={() => onGoTo("wishlist")}>{t("tab.wishlist")}</button>{" · "}
            <button className="link" onClick={() => onGoTo("missingDlcs")}>{t("tab.missingDlcs")}</button>
          </p>
          {errors}
        </>
      )}
      {listed && !empty && (
          <FilterBar end={<CompareAllButton cmp={cmp} onClick={compareAll} />} second={buyBar} more={{
            count: moreActive,
            children: (
              <>
                <label className="inline">
                  {t("deals.source")}
                  <select value={f.source} onChange={(e) => set({ source: e.target.value as DealFilters["source"] })}>
                    {DEAL_SOURCES.map((s) => <option key={s} value={s}>{t(`deals.source.${s}`)}</option>)}
                  </select>
                </label>
                <label className="check"><input type="checkbox" checked={f.onlyLow} onChange={(e) => set({ onlyLow: e.target.checked })} />{t("low.filter")}</label>
                <label className="check"><input type="checkbox" checked={f.showMusic} onChange={(e) => set({ showMusic: e.target.checked })} />{t("filter.showMusic")}</label>
                {compared && <label className="check"><input type="checkbox" checked={f.onlyOutside} onChange={(e) => set({ onlyOutside: e.target.checked })} />{t("compare.onlyOutside")}</label>}
                {compared && <label className="check"><input type="checkbox" checked={f.byOutside} onChange={(e) => set({ byOutside: e.target.checked })} />{t("compare.sortOutside")}</label>}
                <HideMutedToggle checked={f.hideMuted} onChange={(hideMuted) => set({ hideMuted })} />
                {f.source === "all" && <label className="check"><input type="checkbox" checked={plan.dlcs} onChange={(e) => plan.setDlcs(e.target.checked)} />{t("buy.dlcs")}</label>}
              </>
            ),
          }}>
            <SearchBox value={query} onChange={(q) => { setQuery(q); setLimit(PAGE); }} />
            <SortSelect value={f.sort} onChange={(sort) => set({ sort })} />
            <DiscountSelect value={f.minDiscount} onChange={(minDiscount) => set({ minDiscount })} />
            <AmountInput label={t("filter.maxPrice")} cents={f.maxPrice} parse={parseAmount} onChange={(maxPrice) => set({ maxPrice })} />
          </FilterBar>
      )}
      <div className="summary">
        {listed && !empty && (
          <>
            <p className="help">
              {plural(t, shown.length, "deals.countOne", "deals.count")}
              {listed.length > filtered.length && <> · {plural(t, listed.length - filtered.length, "dlc.filteredOutOne", "dlc.filteredOut")}</>}
              {mutedHidden > 0 && <> · <MutedHiddenNote n={mutedHidden} /></>}
            </p>
            {shown.length > 0 && <CompleteCostLine scope="list" items={shown} steamOnly={steamOnly} results={cmp.results} compared={compared} sourceNote={hasSourceKey(cmp) ? <CompareSourceNote cmp={cmp} legend={false} /> : undefined} />}
            {shown.length > 0 && <p className="help"><button className="link" onClick={plan.markShown}>{t("buy.markAll")}</button></p>}
          </>
        )}
        <OwnedSummary owned={owned} />
      </div>
      {listed && !empty && (
        <>
          {(compared || cmp.stopMessage) && <CompareNotices cmp={cmp} ids={listed.map((d) => d.appid)} hideSource />}
          <BuyNote plan={plan} />
          {buyList}
          {compared && plan.onSaleDeals.length > 0 && <CompleteCostLine scope="selection" items={plan.onSaleDeals} steamOnly={steamOnly} results={cmp.results} compared={compared} credit={false} />}
          {shown.length === 0 && <p>{deferredQuery.trim() !== "" ? t("search.noMatch", { q: deferredQuery.trim() }) : t("filter.noMatch")}</p>}
          {shown.length > 0 && (
            <div className="table-wrap">
            <table className={compared ? "compared" : undefined}>
              <thead><tr>
                <th><span className="sr-only">{t("buy.col")}</span></th><th>{t("col.item")}</th><th className="from">{t("deals.colFrom")}</th><th className="num">{t("col.price")}</th><th className="num">{t("col.discount")}</th>
                {compared && <><th className="num out-w">{t("compare.colOfficial")}</th><th className="num out-w">{t("compare.colSaving")}</th><th className="num out-w">{t("compare.colKeyshop")}</th><th className="num out-n">{t("compare.colOutside")}</th></>}
                <th className="alerts">{t("col.alerts")}</th><th><span className="sr-only">{t("col.actions")}</span></th>
              </tr></thead>
              <tbody>
                {shown.slice(0, limit).map((d) => {
                  const c = cmp.result(d.appid)?.items[d.appid];
                  const only = steamOnly(d);
                  const s = compared ? savingVsSteam(d, bestOfficial(c, only, extra)) : null;
                  return (
                  <Fragment key={d.appid}>
                    <tr>
                      <td className="check-cell"><input type="checkbox" checked={plan.markIds.has(d.appid)} onChange={(e) => plan.toggle(d, e.target.checked)} aria-label={`${t("buy.col")}: ${d.name}`} /></td>
                      <td><div className="item"><Cover appid={d.appid} src={d.headerImage} /><span className="item-name">{d.name}<LowBadge mark={lowMark(d, lows.get(d.appid))} />{muted.isMuted(d.appid, d.parent ?? d.gameAppid) && <span className="badge">{t("mute.badge")}</span>}<OnlyLowBadge show={muted.modeOf(d.appid, d.parent ?? d.gameAppid) === "onlyLow"} /><span className="help from-inline">{from(d)}</span><OutsideShop c={compared ? c : undefined} d={d} saving={s} name={d.name} steamOnly={only} /></span></div></td>
                      <td className="from">{from(d)}</td>
                      <PriceCells d={d} />
                      {compared && <CompareCells d={d} c={c} steamOnly={only} saving={s} freshSecs={cmp.result(d.appid)?.freshSecs} />}
                      <td className="alerts"><AlertModeSelect mode={muted.modeOf(d.appid, d.parent ?? d.gameAppid)} name={d.name} hides={f.hideMuted} onChange={(m) => muted.setMode(d.appid, d.name, m)} /></td>
                      <td className="actions"><div className="row-actions">
                        <div className="row-stack">
                          <OpenStoreButton name={d.name} onClick={() => openUrl("https://store.steampowered.com/app/" + d.appid)} />
                          {(d.gameName !== null || d.kind === "dlc") && <OwnedButton appid={d.appid} name={d.name} onClick={(el) => markRow(el, { appid: d.appid, name: d.name, game: d.gameName })} />}
                        </div>
                        <CompareButton name={d.name} open={cmp.isOpen(d.appid)} onClick={() => cmp.toggle(d.appid)} />
                      </div></td>
                    </tr>
                    {cmp.isOpen(d.appid) && (
                      <ComparePanel appid={d.appid} result={cmp.result(d.appid)} loading={cmp.isLoading(d.appid)} error={cmp.error(d.appid)} cols={compared ? 10 : 7} isDlc={only} onRefresh={() => cmp.refresh(d.appid)} />
                    )}
                  </Fragment>
                  );
                })}
              </tbody>
            </table>
            </div>
          )}
          {shown.length > limit && (
            <p><button onClick={() => setLimit((n) => n + PAGE)}>{t("deals.more", { n: Math.min(PAGE, shown.length - limit) })}</button></p>
          )}
        </>
      )}
      {empty && keptMarks}
      <OwnedBar owned={owned} />
    </section>
  );
}
