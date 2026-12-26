import { Fragment, memo, useDeferredValue, useEffect, useMemo, useRef, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, errorText, type AppDetails, type WishBundle, type WishlistEntry } from "../lib/api";
import { PriceCells } from "../lib/PriceCell";
import { OutsideShop } from "../lib/OutsideShop";
import { ReleaseBadge } from "../lib/ReleaseBadge";
import { discountOf, loadPref, needsSteamGame, parseAmount, passesLimits, sanitizeCents, savePref } from "../lib/dlcView";
import { WISH_SORT_KEYS, entryMap, isWishSortKey, newerSavedList, sortWishlist, type WishSortKey } from "../lib/wishlistOrder";
import { AlertModeSelect, AmountInput, CompareButton, DiscountSelect, FilterBar, HideMutedToggle, MutedHiddenNote, OnlyLowBadge, OpenStoreButton, OwnedButton, SearchBox, SortSelect, plural } from "../lib/ViewControls";
import { steamLanguage, useI18n } from "../i18n";
import { ComparePanel } from "../lib/ComparePanel";
import { Cover } from "../lib/Cover";
import { useCompare } from "../lib/useCompare";
import { useMuted } from "../lib/useMuted";
import { useMarkRow, useOwned } from "../lib/useOwned";
import { OwnedBar, OwnedSummary } from "../lib/Owned";
import { searchByName, splitMuted } from "../lib/listFilter";
import { useExtraCost } from "../lib/extraCost";
import { bestOfficial, lowMark, savingVsSteam } from "../lib/compare";
import { LowBadge, useLows } from "../lib/useLows";
import { formatWhen } from "../lib/format";
import { LiveStatus } from "../lib/LiveStatus";
import { listen } from "@tauri-apps/api/event";
import { CompleteCostLine } from "../lib/CompleteCostLine";
import { WishBundles } from "../lib/WishBundles";
import { bundleByItem } from "../lib/wishBundleList";
import { CompareAllButton, CompareCells, CompareNotices, CompareSourceNote, hasSourceKey, MAX_COMPARE_ALL } from "../lib/CompareAll";

const VIEW_KEY = "dealscout_wishlist_view";
/** Rows drawn at once; the rest is one click away (a wishlist of hundreds makes the tab slow). */
const PAGE = 100;
const BUNDLES_KEY = "dealscout_wishlist_bundles";
/** A DLC on the wishlist needs the Steam game: stores that do not activate there are no saving. */
const steamOnly = (d: AppDetails) => needsSteamGame(d, false);

/** autoLoad: load at once even with nothing saved (right after the first SteamID is saved). */
function Wishlist({ autoLoad = false }: { autoLoad?: boolean }) {
  const { t, lang } = useI18n();
  const [items, setItems] = useState<AppDetails[] | null>(null);
  const [entries, setEntries] = useState<WishlistEntry[]>([]);
  const entryById = useMemo(() => entryMap(entries), [entries]);
  const [failed, setFailed] = useState(0);
  const cmp = useCompare();
  const extra = useExtraCost();
  const muted = useMuted();
  // "I have it" (item 120): the saved list keeps marked items, so this page leaves them out itself.
  // The bundles come already without them and are read again; so is the list itself, which loses
  // the DLCs Steam confirmed as bought (item 121) without getting a newer date.
  const owned = useOwned(() => Promise.all([loadBundles(), takeSaved(true)]));
  const markRow = useMarkRow(owned);
  const listed = useMemo(() => items?.filter((d) => !owned.ids.has(d.appid)) ?? null, [items, owned.ids]);
  const [compared, setCompared] = useState(false);
  // Typed name filter: local and not saved between visits.
  const [query, setQuery] = useState("");
  // The list follows the typed text a beat later, so typing stays light on a long list.
  const deferredQuery = useDeferredValue(query);
  const [limit, setLimit] = useState(PAGE);
  async function compareAll() {
    if (!listed?.length) return;
    setCompared(true);
    // The backend caps one call at 1000 ids; a wishlist rarely gets near it.
    await cmp.fetchChunked(listed.slice(0, MAX_COMPARE_ALL).map((d) => d.appid));
  }
  const [loading, setLoading] = useState(false);
  const [err, setErr] = useState("");
  const [savedAt, setSavedAt] = useState(0);
  // Read by the watch-updated listener, which is set up once (item 109).
  const live = useRef({ loading: false, savedAt: 0 });
  live.current = { loading, savedAt };
  const [view, setView] = useState(() => {
    const v = loadPref(VIEW_KEY, { sort: "discount" as WishSortKey, minDiscount: 0, onlyLow: false, byOutside: false, hideMuted: true, maxPrice: 0, hideComingSoon: false });
    return { ...v, sort: isWishSortKey(v.sort) ? v.sort : ("discount" as WishSortKey), maxPrice: sanitizeCents(v.maxPrice) };
  });
  useEffect(() => savePref(VIEW_KEY, view), [view]);

  // Official bundles that save money on wishlist items (item 95): the strip over the table. They
  // do not follow the filter or the search; a finished check (watch-updated) reloads them.
  const [bundles, setBundles] = useState<WishBundle[]>([]);
  const [bundlesOpen, setBundlesOpen] = useState(() => loadPref(BUNDLES_KEY, { open: false }).open);
  const [focusBundle, setFocusBundle] = useState<{ id: number; n: number } | null>(null);
  useEffect(() => savePref(BUNDLES_KEY, { open: bundlesOpen }), [bundlesOpen]);
  const loadBundles = () => api.wishlistBundles().then(setBundles).catch(() => {});
  // Shows the saved list when it is newer than the one shown (`same`: or just as new) and nothing is loading.
  const takeSaved = (same = false) => api.lastWishlist().then((r) => {
    if (!newerSavedList(r, { ...live.current, savedAt: live.current.savedAt - (same ? 1 : 0) })) return;
    setItems(r!.items); setEntries(r!.entries ?? []); setFailed(r!.failed); setSavedAt(r!.savedAt);
  }).catch(() => {});
  useEffect(() => {
    loadBundles();
    // The price check keeps the saved list up to date (item 109): take it when it is newer than
    // the one shown and nothing is loading. Only items, order and date change: search, filters,
    // "show more", scroll, the comparison and open panels stay as they are.
    const off = listen("watch-updated", () => {
      loadBundles();
      takeSaved();
    });
    return () => { off.then((f) => f()); };
  }, []);
  const inBundle = useMemo(() => bundleByItem(bundles), [bundles]);
  const nameById = useMemo(() => new Map((items ?? []).map((d) => [d.appid, d.name])), [items]);
  // A new search or filter starts again from the first rows.
  useEffect(() => setLimit(PAGE), [deferredQuery, view]);

  const [progress, setProgress] = useState<{ done: number; total: number } | null>(null);
  useEffect(() => {
    const off = listen<{ done: number; total: number }>("wishlist-progress", (e) => setProgress(e.payload));
    return () => { off.then((f) => f()); };
  }, []);

  async function load(fresh = false) {
    setLoading(true); setErr(""); setFailed(0); setProgress(null);
    try {
      const r = await api.getWishlist(steamLanguage(lang), fresh);
      setItems(r.items); setEntries(r.entries ?? []); setFailed(r.failed); setSavedAt(r.savedAt);
      loadBundles();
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
      setEntries((cur) => (cur.length ? cur : r.entries ?? []));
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
    if (compared) for (const d of listed ?? []) m.set(d.appid, savingVsSteam(d, bestOfficial(cmp.results.get(d.appid)?.items[d.appid], steamOnly(d), extra)));
    return m;
  }, [listed, compared, cmp.results, extra]);
  const saving = (d: AppDetails) => savings.get(d.appid) ?? null;
  const filtered = useMemo(() => {
    const list = sortWishlist(
      (listed ?? []).filter((d) =>
        (view.minDiscount === 0 || discountOf(d) >= view.minDiscount) &&
        passesLimits(d, view) &&
        (!view.onlyLow || lowMark(d, lows.get(d.appid)) !== null)),
      entryById, view.sort, lang,
    );
    if (!(compared && view.byOutside)) return list;
    // Biggest saving outside Steam first; items with none keep their order after them (stable sort).
    return [...list].sort((a, b) => (saving(b)?.amount ?? -1) - (saving(a)?.amount ?? -1));
  }, [listed, view, lang, lows, compared, savings, entryById]);
  const viewed = useMemo(() => searchByName(filtered, deferredQuery, (d) => d.name), [filtered, deferredQuery]);
  // Muted items leave last so "N hidden" counts only what would otherwise show.
  const { kept: shown, hidden: mutedHidden } = useMemo(
    () => splitMuted(viewed, (d) => muted.isMuted(d.appid, d.parent), view.hideMuted),
    [viewed, view.hideMuted, muted.isMuted],
  );

  // Rare switches live under "More filters"; the count says how many differ from the default.
  const moreActive = [view.hideComingSoon, view.onlyLow, compared && view.byOutside, !view.hideMuted].filter(Boolean).length;

  const empty = listed !== null && listed.length === 0;
  const marked = (items?.length ?? 0) - (listed?.length ?? 0);

  return (
    <section>
      <div className="status-strip">
        <button className="primary" onClick={() => load()} disabled={loading} title={t("wishlist.refresh.help")}>{t(items ? "wishlist.refresh" : "wishlist.load")}</button>
        <button className="ghost small" onClick={() => load(true)} disabled={loading} title={t("wishlist.refreshNow.help")}>{t("wishlist.refreshNow")}</button>
        <LiveStatus className="help" phase={progress && progress.total > 0 ? "progress" : "loading"} text={
          !loading ? "" : progress && progress.total > 0 ? t("wishlist.progress", { done: progress.done, total: progress.total })
            : items ? t("wishlist.refreshing") : t("wishlist.loading")} />
        {!loading && items && savedAt > 0 && <span className="help">{t("wishlist.savedAt", { when: formatWhen(savedAt, lang) })}</span>}
      </div>
      {!loading && !items && !err && <p className="help">{t("wishlist.firstHelp")}</p>}
      {err && <p className="error" role="alert">{err}</p>}
      {muted.error && <p className="error" role="alert">{muted.error}</p>}
      {owned.error && <p className="error" role="alert">{owned.error}</p>}
      {!loading && failed > 0 && (
        <p className="error" role="alert">
          {plural(t, failed, "scan.failedOne", "scan.failed")}{" "}
          <button className="link" onClick={() => load()}>{t("action.retry")}</button>
        </p>
      )}
      {empty && <p>{t(marked > 0 ? "owned.allWish" : "wishlist.empty")}</p>}
      {listed && !empty && (
          <FilterBar end={<CompareAllButton cmp={cmp} onClick={compareAll} />} more={{
            count: moreActive,
            children: (
              <>
                <label className="check"><input type="checkbox" checked={view.hideComingSoon} onChange={(e) => setView((v) => ({ ...v, hideComingSoon: e.target.checked }))} />{t("filter.hideComingSoon")}</label>
                <label className="check"><input type="checkbox" checked={view.onlyLow} onChange={(e) => setView((v) => ({ ...v, onlyLow: e.target.checked }))} />{t("low.filter")}</label>
                {compared && <label className="check"><input type="checkbox" checked={view.byOutside} onChange={(e) => setView((v) => ({ ...v, byOutside: e.target.checked }))} />{t("compare.sortOutside")}</label>}
                <HideMutedToggle checked={view.hideMuted} onChange={(hideMuted) => setView((v) => ({ ...v, hideMuted }))} />
              </>
            ),
          }}>
            <SearchBox value={query} onChange={setQuery} />
            <SortSelect value={view.sort} keys={WISH_SORT_KEYS} onChange={(sort) => setView((v) => ({ ...v, sort }))} />
            <DiscountSelect value={view.minDiscount} onChange={(minDiscount) => setView((v) => ({ ...v, minDiscount }))} />
            <AmountInput label={t("filter.maxPrice")} cents={view.maxPrice} parse={parseAmount} onChange={(maxPrice) => setView((v) => ({ ...v, maxPrice }))} />
          </FilterBar>
      )}
      <div className="summary">
        {listed && !empty && (
          <>
            {(listed.length > filtered.length || mutedHidden > 0) && (
              <p className="help">
                {listed.length > filtered.length && plural(t, listed.length - filtered.length, "dlc.filteredOutOne", "dlc.filteredOut")}
                {listed.length > filtered.length && mutedHidden > 0 && " · "}
                <MutedHiddenNote n={mutedHidden} />
              </p>
            )}
            {shown.length > 0 && <CompleteCostLine scope="list" items={shown} steamOnly={steamOnly} results={cmp.results} compared={compared} sourceNote={hasSourceKey(cmp) ? <CompareSourceNote cmp={cmp} legend={false} /> : undefined} />}
          </>
        )}
        <OwnedSummary owned={owned} extra={marked > 0 ? plural(t, marked, "owned.wishOne", "owned.wish") : null} />
      </div>
      {listed && !empty && (
        <>
          <WishBundles bundles={bundles} open={bundlesOpen} onToggle={() => { setFocusBundle(null); setBundlesOpen((o) => !o); }} nameOf={(id) => nameById.get(id) ?? "#" + id} focus={focusBundle} />
          {shown.length === 0 && <p>{deferredQuery.trim() !== "" ? t("search.noMatch", { q: deferredQuery.trim() }) : t("filter.noMatch")}</p>}
          {(compared || cmp.stopMessage) && <CompareNotices cmp={cmp} ids={listed.map((d) => d.appid)} hideSource />}
          {shown.length > 0 && (
            <div className="table-wrap">
            <table className={compared ? "compared" : undefined}>
              <thead><tr>
                <th>{t("col.item")}</th><th className="num">{t("col.price")}</th><th className="num">{t("col.discount")}</th>
                {compared && <><th className="num out-w">{t("compare.colOfficial")}</th><th className="num out-w">{t("compare.colSaving")}</th><th className="num out-w">{t("compare.colKeyshop")}</th><th className="num out-n">{t("compare.colOutside")}</th></>}
                <th className="alerts">{t("col.alerts")}</th><th><span className="sr-only">{t("col.actions")}</span></th>
              </tr></thead>
              <tbody>
                {shown.slice(0, limit).map((d) => {
                  const c = cmp.result(d.appid)?.items[d.appid];
                  const s = compared ? saving(d) : null;
                  const only = steamOnly(d);
                  return (
                    <Fragment key={d.appid}>
                      <tr>
                        <td><div className="item"><Cover appid={d.appid} src={d.headerImage} /><span className="item-name">{d.name}<LowBadge mark={lowMark(d, lows.get(d.appid))} /><ReleaseBadge d={d} />{inBundle.has(d.appid) && <button type="button" className="badge wb-badge" title={t("wishBundles.badgeHelp")} onClick={() => { setFocusBundle((f) => ({ id: inBundle.get(d.appid)!, n: (f?.n ?? 0) + 1 })); setBundlesOpen(true); }}>{t("wishBundles.badge")}</button>}{muted.isMuted(d.appid, d.parent) && <span className="badge">{t("mute.badge")}</span>}<OnlyLowBadge show={muted.modeOf(d.appid, d.parent) === "onlyLow"} />{(entryById.get(d.appid)?.dateAdded ?? 0) > 0 && <span className="help sub-line">{t("wishlist.addedOn", { date: new Date(entryById.get(d.appid)!.dateAdded * 1000).toLocaleDateString(lang, { dateStyle: "short" }) })}</span>}<OutsideShop c={compared ? c : undefined} d={d} saving={s} name={d.name} steamOnly={only} /></span></div></td>
                        <PriceCells d={d} />
                        {compared && <CompareCells d={d} c={c} steamOnly={only} saving={s} freshSecs={cmp.result(d.appid)?.freshSecs} />}
                        <td className="alerts"><AlertModeSelect mode={muted.modeOf(d.appid, d.parent)} name={d.name} hides={view.hideMuted} onChange={(m) => muted.setMode(d.appid, d.name, m)} /></td>
                        <td className="actions"><div className="row-actions">
                          <div className="row-stack">
                            <OpenStoreButton name={d.name} onClick={() => openUrl("https://store.steampowered.com/app/" + d.appid)} />
                            {d.kind === "dlc" && <OwnedButton appid={d.appid} name={d.name} onClick={(el) => markRow(el, { appid: d.appid, name: d.name, game: null })} />}
                          </div>
                          <CompareButton name={d.name} open={cmp.isOpen(d.appid)} onClick={() => cmp.toggle(d.appid)} />
                        </div></td>
                      </tr>
                      {cmp.isOpen(d.appid) && (
                        <ComparePanel appid={d.appid} result={cmp.result(d.appid)} loading={cmp.isLoading(d.appid)} error={cmp.error(d.appid)} cols={compared ? 8 : 5} isDlc={only} onRefresh={() => cmp.refresh(d.appid)} />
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
      <OwnedBar owned={owned} />
    </section>
  );
}

// The page stays mounted while hidden: memo keeps a tab switch from redrawing its rows.
export default memo(Wishlist);
