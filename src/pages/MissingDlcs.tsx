import { Fragment, memo, useDeferredValue, useEffect, useMemo, useRef, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { listen } from "@tauri-apps/api/event";
import { LiveStatus } from "../lib/LiveStatus";
import { api, errorText, type AlertMode, type AppDetails, type GameBundle, type MissingDlc, type RecheckResult, type ScanProgress } from "../lib/api";
import { PriceCells } from "../lib/PriceCell";
import { OutsideShop } from "../lib/OutsideShop";
import { ReleaseBadge } from "../lib/ReleaseBadge";
import { formatPrice, formatWhen } from "../lib/format";
import { withoutMuted } from "../lib/selection";
import {
  buildDlcView, DEFAULT_FILTERS, isComingSoon, loadPref, needsSteamGame, parseAmount, savePref, type Filters, type GameGroup, type SortKey,
} from "../lib/dlcView";
import { AlertModeSelect, CompareButton, FilterBar, OnlyLowBadge, OpenStoreButton, OwnedButton, AmountInput, DiscountSelect, HideMutedToggle, MutedHiddenNote, SearchBox, SortSelect, isSortKey, plural } from "../lib/ViewControls";
import { steamLanguage, useI18n } from "../i18n";
import { ComparePanel } from "../lib/ComparePanel";
import { Cover } from "../lib/Cover";
import { useCompare } from "../lib/useCompare";
import { useMuted } from "../lib/useMuted";
import { useOwned } from "../lib/useOwned";
import { OwnedBar, OwnedSummary } from "../lib/Owned";
import { mutedHiddenCount, searchMissing, splitMuted } from "../lib/listFilter";
import { useExtraCost } from "../lib/extraCost";
import { bestOfficial, lowMark, outsideSavings, savingVsSteam } from "../lib/compare";
import { CompareAllButton, CompareCells, CompareNotices, MAX_COMPARE_ALL } from "../lib/CompareAll";
import { LowBadge, useLows } from "../lib/useLows";
import { CompleteCostLine } from "../lib/CompleteCostLine";
import { pendingIds } from "../lib/chunks";
import { MAX_COMPARE_IDS } from "../lib/completeCost";
import { gameBundleValues, MAX_BUNDLES_SHOWN } from "../lib/bundleValue";
import { ScanAgeNotice } from "../lib/ScanAgeNotice";
import { useScanAge } from "../lib/useScanAge";
import { useClock } from "../lib/useClock";

const FILTERS_KEY = "dealscout_dlc_filters";
const SORT_KEY = "dealscout_dlc_sort";
/** Games drawn at once; the rest is one click away (hundreds of games with their DLCs make the tab slow).
 * Closed rows are cheap, so they come in bigger batches than open games with their tables. */
const GAMES_PAGE_CLOSED = 50;
const GAMES_PAGE_OPEN = 25;
/** Remembered choice of "Expand all" / "Collapse all" (anything but true means collapsed). */
const EXPAND_ALL_KEY = "dealscout_dlc_expand_all";
const HIDDEN_KEY = "dealscout_hidden_games";
const ONLY_LOW_KEY = "dealscout_dlc_only_low";
const ONLY_OUTSIDE_KEY = "dealscout_dlc_only_outside";
const HIDE_MUTED_KEY = "dealscout_dlc_hide_muted";
/** Everything a scan lists but games, demos and soundtracks needs the Steam game: other stores' keys are no saving. */
const steamOnly = (d: AppDetails) => needsSteamGame(d, true);

function initialSort(): SortKey {
  const s = loadPref(SORT_KEY, { sort: "discount" as SortKey }).sort;
  return isSortKey(s) ? s : "discount";
}
function initialHidden(): Set<number> {
  const ids = loadPref(HIDDEN_KEY, { ids: [] as number[] }).ids;
  return new Set(Array.isArray(ids) ? ids.filter((n) => Number.isInteger(n)) : []);
}

/** DLC names spelled out in the answer of "Check purchases"; the rest is a count. */
const MAX_NAMES = 5;
function recheckText(r: RecheckResult, t: ReturnType<typeof useI18n>["t"]): string {
  if (r.asked === 0) return t("recheck.nothing");
  const n = r.owned.length;
  if (n === 0) return t("recheck.none");
  const first = r.owned.slice(0, MAX_NAMES).map((d) => d.name.trim() || `DLC ${d.appid}`).join(", ");
  const names = n > MAX_NAMES ? t("recheck.more", { names: first, n: n - MAX_NAMES }) : first;
  return n === 1 ? t("recheck.one", { names }) : t("recheck.some", { n, names });
}

function MissingDlcs() {
  const { t, lang } = useI18n();
  const [items, setItems] = useState<MissingDlc[] | null>(null);
  const [bundles, setBundles] = useState<GameBundle[]>([]);
  const [failed, setFailed] = useState(0);
  const [scannedAt, setScannedAt] = useState(0);
  const cmp = useCompare();
  const extra = useExtraCost();
  const muted = useMuted();
  const scanAge = useScanAge();
  const [scanning, setScanning] = useState(false);
  // True from the end of a scan until the notice's data is read again, so the old age never flashes.
  const [ageSettling, setAgeSettling] = useState(false);
  const [progress, setProgress] = useState<ScanProgress | null>(null);
  const [err, setErr] = useState("");
  const [cancelled, setCancelled] = useState(false);
  const [filters, setFilters] = useState<Filters>(() => loadPref(FILTERS_KEY, DEFAULT_FILTERS));
  const [sort, setSort] = useState<SortKey>(initialSort);
  const [hidden, setHidden] = useState<Set<number>>(initialHidden);
  // Every game starts as one closed row, unless "Expand all" was chosen last time (saved).
  const [allOpen, setAllOpen] = useState(() => loadPref(EXPAND_ALL_KEY, { all: false }).all === true);
  useEffect(() => savePref(EXPAND_ALL_KEY, { all: allOpen }), [allOpen]);
  // Per-game open/close done by the user, this session only. While a search is typed the matches are open
  // and the user's choices go to their own map, so clearing the search goes back to what it was.
  const [open, setOpen] = useState<Map<number, boolean>>(new Map());
  const [searchOpen, setSearchOpen] = useState<Map<number, boolean>>(new Map());
  // Closed games whose actions strip ("⋯") is showing.
  const [actionsOpen, setActionsOpen] = useState<Set<number>>(new Set());

  useEffect(() => savePref(FILTERS_KEY, filters), [filters]);
  useEffect(() => savePref(SORT_KEY, { sort }), [sort]);
  useEffect(() => savePref(HIDDEN_KEY, { ids: [...hidden] }), [hidden]);
  const [onlyLow, setOnlyLow] = useState(() => loadPref(ONLY_LOW_KEY, { on: false }).on);
  useEffect(() => savePref(ONLY_LOW_KEY, { on: onlyLow }), [onlyLow]);
  const [onlyOutside, setOnlyOutside] = useState(() => loadPref(ONLY_OUTSIDE_KEY, { on: false }).on);
  useEffect(() => savePref(ONLY_OUTSIDE_KEY, { on: onlyOutside }), [onlyOutside]);
  const [hideMuted, setHideMuted] = useState(() => loadPref(HIDE_MUTED_KEY, { on: true }).on);
  useEffect(() => savePref(HIDE_MUTED_KEY, { on: hideMuted }), [hideMuted]);
  // Typed name filter (game or DLC name): local and not saved between visits.
  const [query, setQuery] = useState("");
  // The list follows the typed text a beat later, so typing stays light on a long list.
  const deferredQuery = useDeferredValue(query);
  const searching = deferredQuery.trim() !== "";
  const pageSize = allOpen || searching ? GAMES_PAGE_OPEN : GAMES_PAGE_CLOSED;
  const [gamesLimit, setGamesLimit] = useState(pageSize);
  // Columns and the outside filter appear once any answer exists (compare all, one row or a game's cost).
  const hasResults = cmp.results.size > 0;
  // Reloaded when a comparison ends: it may have cached new historical lows.
  const lows = useLows(cmp.anyLoading);

  // After a mark changes (item 120) only the lists are read again: a running scan keeps its progress
  // and messages, and the open games, search and comparisons stay.
  const reloadItems = () => api.lastScan().then((r) => { if (r) { setItems(r.items); setBundles(r.bundles ?? []); } }).catch(() => {});
  const owned = useOwned(reloadItems);
  // Marked DLCs leave at the click, before the reload answers.
  const listed = useMemo(() => items?.filter((m) => !owned.ids.has(m.dlc.appid)) ?? null, [items, owned.ids]);
  const page = useRef<HTMLElement>(null);

  // The backend owns the outcome: load the last stored result (also after a remount).
  async function loadLast() {
    setScanning(false); setProgress(null);
    try {
      const r = await api.lastScan();
      if (r) { setItems(r.items); setBundles(r.bundles ?? []); setFailed(r.failedGames + r.failedItems); setScannedAt(r.scannedAt); setErr(""); }
    } catch (e) { setItems(null); setFailed(0); setErr(errorText(e, t)); }
  }

  useEffect(() => {
    const unProgress = listen<ScanProgress>("scan-progress", (e) => setProgress(e.payload));
    const unDone = listen<{ cancelled?: boolean }>("scan-done", (e) => {
      setCancelled(!!e.payload?.cancelled);
      setAgeSettling(true);
      scanAge.reload().finally(() => setAgeSettling(false));
      loadLast();
    });
    api.isScanning().then((r) => {
      if (!r) { loadLast(); return; }
      setScanning(true);
      // Show the scan's last progress right away; a newer event that already arrived wins.
      api.scanProgress().then((p) => { if (p) setProgress((cur) => cur ?? p); }).catch(() => {});
    }).catch(() => {});
    return () => { unProgress.then((f) => f()); unDone.then((f) => f()); };
  }, []);

  // "Check purchases" (item 121): the lists reload through "owned-changed"; here only its answer is kept.
  const [checking, setChecking] = useState(false);
  const [checked, setChecked] = useState<RecheckResult | null>(null);
  const [checkErr, setCheckErr] = useState("");
  const checkBusy = useRef(false);
  // A scan started meanwhile makes the answer old news.
  const scans = useRef(0);
  async function checkPurchases() {
    if (checkBusy.current) return;
    checkBusy.current = true;
    const at = scans.current;
    setChecking(true); setChecked(null); setCheckErr("");
    try {
      const r = await api.recheckOwned();
      if (at === scans.current) setChecked(r);
    } catch (e) {
      if (at === scans.current) setCheckErr(errorText(e, t));
    } finally { checkBusy.current = false; setChecking(false); }
  }

  async function scan(fresh = false) {
    scans.current++;
    setChecked(null); setCheckErr("");
    setScanning(true); setErr(""); setFailed(0); setProgress(null); setCancelled(false);
    try { await api.scanMissingDlcs(steamLanguage(lang), fresh); }
    catch (e) {
      setErr(errorText(e, t));
      // A scan already running elsewhere keeps the spinner; anything else ends it.
      if ((e as { kind?: string } | null)?.kind !== "scanInProgress") setScanning(false);
    }
  }

  // Saving outside Steam per DLC, from the same results map as the columns and the game cost line.
  const outside = useMemo(
    () => (hasResults ? outsideSavings((listed ?? []).map((m) => m.dlc), cmp.results, steamOnly, extra) : new Map<number, number>()),
    [listed, hasResults, cmp.results, extra],
  );
  // Same criterion as "only lows": the name search and the muted filter narrow the list the view is built from,
  // so the totals, "Compare all" and the cost lines follow what is on screen.
  const searched = useMemo(() => {
    const all = searchMissing(listed ?? [], deferredQuery);
    return onlyLow ? all.filter((m) => lowMark(m.dlc, lows.get(m.dlc.appid)) !== null) : all;
  }, [listed, deferredQuery, onlyLow, lows]);
  // A DLC is muted by its own id or through its base game.
  const base = useMemo(
    () => splitMuted(searched, (m) => muted.isMuted(m.dlc.appid, m.gameAppid), hideMuted).kept,
    [searched, hideMuted, muted.isMuted],
  );
  const outsideOrNull = onlyOutside && hasResults ? outside : null;
  const view = useMemo(
    () => buildDlcView(base, filters, sort, hidden, lang, outsideOrNull),
    [base, filters, sort, hidden, lang, outsideOrNull],
  );
  // How many DLCs the muted filter removes from what would show (the same view without it).
  const mutedHidden = useMemo(() => {
    if (!hideMuted) return 0;
    return mutedHiddenCount(searched, base, (l) => (l === base ? view.shown : buildDlcView(l, filters, sort, hidden, lang, outsideOrNull).shown));
  }, [hideMuted, base, searched, filters, sort, hidden, lang, outsideOrNull, view]);
  // "Compare all" works on the DLCs that pass the other filters, not only on those already known
  // to be cheaper outside Steam (that filter needs the results this run produces).
  const runView = useMemo(
    () => (onlyOutside && hasResults ? buildDlcView(base, filters, sort, hidden, lang, null) : view),
    [base, filters, sort, hidden, lang, onlyOutside, hasResults, view],
  );
  // Every DLC to compare, once each (the same DLC can belong to two games), capped for one run.
  const viewIds = useMemo(() => [...new Set(runView.groups.flatMap((g) => g.items.filter((d) => !(isComingSoon(d) && !d.price)).map((d) => d.appid)))], [runView]);
  const runIds = viewIds.slice(0, MAX_COMPARE_ALL);
  const now = useClock();
  const [compared, setCompared] = useState(false);
  const [allDone, setAllDone] = useState(false);
  async function compareAll() {
    if (runIds.length === 0) return;
    if (pendingIds(runIds, cmp.results, now).length === 0) { setAllDone(true); return; }
    setAllDone(false);
    setCompared(true);
    await cmp.fetchChunked(runIds);
  }
  // Totals, "Compare all" and the cost lines above work on every game; only the drawing is cut.
  const shownGroups = useMemo(() => view.groups.slice(0, gamesLimit), [view, gamesLimit]);
  // A new search, order or filter starts again from the first games. Hiding or muting, collapsing,
  // comparing or reloading the data never does: the list must not shrink under the reader.
  useEffect(() => setGamesLimit(pageSize), [deferredQuery, filters, sort, onlyLow, onlyOutside, hideMuted]);
  useEffect(() => { if (!searching) setSearchOpen(new Map()); }, [searching]);
  // Bundles per game, from every scanned item of the game (filters do not hide items from the math).
  const bundleLines = useMemo(() => {
    const out = new Map<number, ReturnType<typeof gameBundleValues>>();
    for (const g of shownGroups) {
      const v = gameBundleValues(g.appid, bundles, listed ?? []);
      if (v.length > 0) out.set(g.appid, v);
    }
    return out;
  }, [shownGroups, bundles, listed]);
  const set = (p: Partial<Filters>) => setFilters((f) => ({ ...f, ...p }));
  // Rare switches live under "More filters"; the count says how many differ from the default.
  const moreActive = [onlyLow, hasResults && onlyOutside, filters.showMusic, filters.showNoPrice, filters.hideComingSoon, filters.showApps, filters.showCovered, !hideMuted].filter(Boolean).length;
  const isOpen = (g: GameGroup) => (searching ? searchOpen : open).get(g.appid) ?? (searching || allOpen);
  const toggle = (g: GameGroup) => {
    (searching ? setSearchOpen : setOpen)((m) => new Map(m).set(g.appid, !isOpen(g)));
    // The "⋯" strip is only for closed rows: it must not come back by itself when the game closes again.
    setActionsOpen((s) => { if (!s.has(g.appid)) return s; const n = new Set(s); n.delete(g.appid); return n; });
  };
  // While a search shows its matches open, "Collapse all" must close those too: the choice goes to every match.
  const setAll = (on: boolean) => {
    setAllOpen(on); setOpen(new Map());
    setSearchOpen(searching ? new Map(view.groups.map((g) => [g.appid, on] as const)) : new Map());
  };
  const toggleActions = (g: GameGroup) => setActionsOpen((s) => { const n = new Set(s); if (!n.delete(g.appid)) n.add(g.appid); return n; });
  // Games whose cost to complete was asked for.
  const [costOpen, setCostOpen] = useState<Set<number>>(new Set());
  // Muted DLCs are neither fetched nor counted in the cost line.
  const costItems = (g: GameGroup) => withoutMuted(g.items, (id) => muted.isMuted(id, g.appid));
  const costIds = (g: GameGroup) => costItems(g).slice(0, MAX_COMPARE_IDS).map((d) => d.appid);
  function askCost(g: GameGroup, refresh: boolean) {
    setCostOpen((s) => new Set(s).add(g.appid));
    const ids = costIds(g);
    // A call already in flight for any of these ids covers them: no second one.
    // While "Compare all" runs its chunks pace the quota; the effect below fetches the rest afterwards.
    if (cmp.progress || ids.some((id) => cmp.isLoading(id))) return;
    if (refresh || ids.some((id) => !cmp.results.has(id))) cmp.fetchAll(ids);
  }
  // Filters can add DLCs to an open line after its comparison: fetch the ones never compared.
  useEffect(() => {
    if (cmp.progress) return;
    for (const g of view.groups) {
      if (!costOpen.has(g.appid)) continue;
      const ids = costIds(g);
      const missing = ids.filter((id) => !cmp.results.has(id) && !cmp.isLoading(id) && !cmp.error(id));
      if (missing.length > 0) cmp.fetchAll(missing);
    }
  }, [view, costOpen, cmp.results, cmp.anyLoading, cmp.progress]);
  // Mutes (or unmutes) every DLC scanned for a game in one backend write, not only the ones the filters show.
  const gameDlcs = (gameAppid: number) => {
    const seen = new Map<number, string>();
    for (const m of listed ?? []) if (m.gameAppid === gameAppid) seen.set(m.dlc.appid, m.dlc.name.trim() || `DLC ${m.dlc.appid}`);
    return [...seen].map(([appid, name]) => ({ appid, name }));
  };
  const allDlcsMuted = (gameAppid: number) => {
    const d = gameDlcs(gameAppid);
    return d.length > 0 && d.every((x) => muted.isMuted(x.appid, gameAppid));
  };
  const hideGame = (g: GameGroup) => {
    // The game leaves the list: keyboard focus goes to the neighbouring game's header (see the focus effect).
    const gi = view.groups.findIndex((x) => x.appid === g.appid);
    const nextGame = (view.groups[gi + 1] ?? view.groups[gi - 1])?.appid ?? null;
    setHidden((h) => new Set(h).add(g.appid));
    setFocusReq((r) => ({ dlc: null, game: g.appid, next: nextGame, n: (r?.n ?? 0) + 1 }));
  };
  // Keyboard focus after a DLC leaves the list because it was muted or marked as owned: the same
  // control (`own`: the "I have it" button, else the alerts menu) of the next row, else of the
  // previous one, else its game's header, else the header of the neighbouring game (the game itself
  // leaves when that was its last DLC), else the first control (a native select per row, no per-row
  // state). `next` is that neighbour, taken from the list as it was before the change.
  const [focusReq, setFocusReq] = useState<{ dlc: number | null; game: number; next: number | null; n: number; own?: boolean } | null>(null);
  const focusDone = useRef(0);
  const [announce, setAnnounce] = useState("");
  // Where the focus can go when `d` leaves, taken from the list as it is now.
  const around = (g: GameGroup, d: MissingDlc["dlc"]) => {
    const i = g.items.findIndex((x) => x.appid === d.appid);
    const gi = view.groups.findIndex((x) => x.appid === g.appid);
    return { dlc: (g.items[i + 1] ?? g.items[i - 1])?.appid ?? null, game: g.appid, next: (view.groups[gi + 1] ?? view.groups[gi - 1])?.appid ?? null };
  };
  async function markOwned(g: GameGroup, d: MissingDlc["dlc"]) {
    const to = around(g, d);
    if (await owned.mark({ appid: d.appid, name: d.name, game: g.name })) setFocusReq((r) => ({ ...to, own: true, n: (r?.n ?? 0) + 1 }));
  }
  async function changeDlcMode(g: GameGroup, d: MissingDlc["dlc"], m: AlertMode) {
    const to = around(g, d);
    const ok = await muted.setMode(d.appid, d.name, m);
    if (ok && m === "muted" && hideMuted) {
      // Cleared first so announcing the same DLC again is a change the live region speaks.
      setAnnounce("");
      setTimeout(() => setAnnounce(t("mute.dlcSilenced", { name: d.name })), 60);
      setFocusReq((r) => ({ ...to, n: (r?.n ?? 0) + 1 }));
    }
  }
  // "Show more games" can remove its own button (last batch) while it has focus: the focus moves to the
  // first game that just came in, and the live region says how many were added.
  const [moreReq, setMoreReq] = useState<{ from: number; added: number } | null>(null);
  function showMoreGames() {
    const added = Math.min(pageSize, view.groups.length - gamesLimit);
    setMoreReq({ from: gamesLimit, added });
    setGamesLimit((n) => n + pageSize);
  }
  useEffect(() => {
    if (!moreReq) return;
    const g = view.groups[moreReq.from];
    if (!g || moreReq.from >= gamesLimit) return;
    const el = document.querySelector<HTMLElement>(`[data-group-head="${g.appid}"]`);
    if (!el) return;
    setMoreReq(null);
    setAnnounce("");
    setTimeout(() => setAnnounce(plural(t, moreReq.added, "dlc.gamesAddedOne", "dlc.gamesAdded")), 60);
    el.focus();
  }, [moreReq, view, gamesLimit]);
  useEffect(() => {
    if (!focusReq || focusDone.current === focusReq.n) return;
    // Inside this page only: the other tabs stay mounted and have controls of their own.
    const q = (sel: string) => page.current?.querySelector<HTMLElement>(sel) ?? null;
    const stillListed = (game: number) => view.groups.some((x) => x.appid === game);
    const { dlc, game, own } = focusReq;
    let el: HTMLElement | null = dlc == null ? null : q(own ? `[data-group="${game}"] [data-own="${dlc}"]` : `[data-dlc-mode="${dlc}"] select`);
    if (!el && stillListed(focusReq.game)) el = q(`[data-group-head="${focusReq.game}"]`);
    if (!el && focusReq.next != null) {
      const at = view.groups.findIndex((x) => x.appid === focusReq.next);
      // The neighbour is past the games drawn so far: draw up to it first, then focus on the next render.
      if (at >= gamesLimit) { setGamesLimit(at + 1); return; }
      el = q(`[data-group-head="${focusReq.next}"]`);
    }
    el ??= q(".controls input, .controls select") ?? q("[data-owned-toggle]");
    focusDone.current = focusReq.n;
    el?.focus();
  }, [focusReq, view, gamesLimit]);

  const empty = listed !== null && listed.length === 0;

  return (
    <section ref={page}>
      <div className="status-strip">
        <button className="primary" onClick={() => scan()} disabled={scanning} title={t("dlc.scan.help")}>{t("dlc.scan")}</button>
        <button className="ghost small" onClick={() => scan(true)} disabled={scanning} title={t("dlc.scanFresh.help")}>{t("dlc.scanFresh")}</button>
        {items && (
          <button className="ghost small" onClick={(e) => { if (e.detail <= 1) checkPurchases(); }} onKeyDown={(e) => { if (e.key === "Enter" && e.repeat) e.preventDefault(); }}
            disabled={scanning || checking} aria-busy={checking} title={t("recheck.help")}>{t(checking ? "recheck.running" : "recheck.button")}</button>
        )}
        {!scanning && items && scannedAt > 0 && <span className="help">{t("dlc.scannedAt", { when: formatWhen(scannedAt, lang) })}</span>}
        <LiveStatus phase={progress?.phase ?? ""} text={scanning && progress ? t(progress.phase === "dlcpage" ? "scan.progressDlcPage" : progress.phase === "dlcs" ? "scan.progressDlcs" : progress.phase === "passes" ? "scan.progressPasses" : progress.phase === "bundles" ? "scan.progressBundles" : "scan.progress", { done: progress.done, total: progress.total }) : ""} />
        {scanning && <button className="link" onClick={() => { api.cancelScan().catch(() => {}); }}>{t("scan.cancel")}</button>}
      </div>
      <ScanAgeNotice info={scanAge} hidden={scanning || ageSettling} />
      <LiveStatus block className="help" text={!scanning && cancelled && !err ? t("scan.cancelled") : ""} />
      <LiveStatus block className="help" text={checked ? recheckText(checked, t) : ""} />
      {checkErr && <p className="error" role="alert">{checkErr}</p>}
      {err && <p className="error" role="alert">{err}</p>}
      {muted.error && <p className="error" role="alert">{muted.error}</p>}
      {owned.error && <p className="error" role="alert">{owned.error}</p>}
      {!scanning && failed > 0 && (
        <p className="error" role="alert">
          {plural(t, failed, "scan.failedOne", "scan.failed")}{" "}
          <button className="link" onClick={() => scan()}>{t("action.retry")}</button>
        </p>
      )}
      {!scanning && !items && !err && <p className="help">{t("dlc.firstHelp")}</p>}
      {empty && <p>{t("dlc.empty")}</p>}

      {listed && !empty && (
          <FilterBar end={<CompareAllButton cmp={cmp} onClick={compareAll} disabled={runIds.length === 0} />} more={{
            count: moreActive,
            children: (
              <>
                <label className="check"><input type="checkbox" checked={onlyLow} onChange={(e) => setOnlyLow(e.target.checked)} />{t("low.filter")}</label>
                {hasResults && <label className="check"><input type="checkbox" checked={onlyOutside} onChange={(e) => setOnlyOutside(e.target.checked)} />{t("compare.onlyOutside")}</label>}
                <label className="check"><input type="checkbox" checked={filters.showMusic} onChange={(e) => set({ showMusic: e.target.checked })} />{t("filter.showMusic")}</label>
                <label className="check"><input type="checkbox" checked={filters.showNoPrice} onChange={(e) => set({ showNoPrice: e.target.checked })} />{t("filter.showNoPrice")}</label>
                <label className="check"><input type="checkbox" checked={filters.hideComingSoon} onChange={(e) => set({ hideComingSoon: e.target.checked })} />{t("filter.hideComingSoon")}</label>
                <label className="check"><input type="checkbox" checked={filters.showApps} onChange={(e) => set({ showApps: e.target.checked })} />{t("filter.showApps")}</label>
                <label className="check"><input type="checkbox" checked={filters.showCovered} onChange={(e) => set({ showCovered: e.target.checked })} />{t("filter.showCovered")}</label>
                <HideMutedToggle checked={hideMuted} onChange={setHideMuted} />
              </>
            ),
          }}>
            <SearchBox value={query} onChange={setQuery} />
            <SortSelect value={sort} onChange={setSort} />
            <DiscountSelect value={filters.minDiscount} onChange={(n) => set({ minDiscount: n })} />
            <AmountInput label={t("filter.maxPrice")} cents={filters.maxPrice} parse={parseAmount} onChange={(maxPrice) => set({ maxPrice })} />
          </FilterBar>

      )}

      {/* Always here, so the marked list keeps its place (and focus) when the last DLC is marked or comes back. */}
      <div className="summary">
        {listed && !empty && (
          <>
            <p className="help">
              {t("dlc.summary", {
                dlcs: plural(t, view.shown, "count.dlcOne", "count.dlcs"),
                games: plural(t, view.groups.length, "count.gameOne", "count.games"),
              })}
              {view.filteredOut > 0 && <> · {plural(t, view.filteredOut, "dlc.filteredOutOne", "dlc.filteredOut")}</>}
              {mutedHidden > 0 && <> · <MutedHiddenNote n={mutedHidden} onShow={() => setHideMuted(false)} /></>}
              {view.hiddenCovered > 0 && <> ({plural(t, view.hiddenCovered, "dlc.hiddenCoveredOne", "dlc.hiddenCovered")})</>}
              {view.hiddenPresent > 0 && (
                <> · {t("dlc.hiddenGames", {
                  games: plural(t, view.hiddenPresent, "count.hiddenGameOne", "count.hiddenGames"),
                  items: plural(t, view.inHiddenGames, "count.itemOne", "count.items"),
                })}{" "}
                  <button className="link" onClick={() => setHidden(new Set())}>{t("action.showHiddenGames")}</button>
                </>
              )}
            </p>
            <p className="help expand-all">
              <button className="link" onClick={() => setAll(true)}>{t("dlc.expandAll")}</button>
              {" · "}
              <button className="link" onClick={() => setAll(false)}>{t("dlc.collapseAll")}</button>
            </p>
          </>
        )}
        <OwnedSummary owned={owned} />
      </div>

      {listed && !empty && (
        <>
          <LiveStatus silent text={announce} phase="dlc-muted" />
          {view.shown === 0 && <p>{deferredQuery.trim() !== "" ? t("search.noMatch", { q: deferredQuery.trim() }) : t("filter.noMatch")}</p>}
          <LiveStatus block className="help" text={allDone && !cmp.progress && pendingIds(runIds, cmp.results, now).length === 0 ? t("compare.allDone") : ""} />
          {viewIds.length > MAX_COMPARE_ALL && <p className="help">{t("compare.capped", { n: MAX_COMPARE_ALL, total: viewIds.length })}</p>}
          {(compared || cmp.stopMessage) && <CompareNotices cmp={cmp} ids={runIds} />}

          {shownGroups.map((g) => {
            const gOpen = isOpen(g);
            const showActions = gOpen || actionsOpen.has(g.appid);
            const bundleSaves = bundleLines.get(g.appid)?.some((x) => x.value.saving > 0) ?? false;
            return (
            <div key={g.appid} data-group={g.appid} className={gOpen ? "group" : "group closed"}>
              {/* A click on free space of the row toggles it; buttons, selects and links inside keep their own job.
                  The title button stays the keyboard and screen reader control. */}
              <div className="group-head" onClick={(e) => { if (!(e.target as HTMLElement).closest("button, select, a, input, label")) toggle(g); }}>
                <Cover appid={g.appid} />
                <div className="group-name">
                  <h2 className="group-title">
                    <button className="link" data-group-head={g.appid} title={g.name} onClick={() => toggle(g)} aria-expanded={gOpen}>
                      <span aria-hidden="true">{gOpen ? "▾" : "▸"}</span> <strong>{g.name}</strong>
                    </button>
                  </h2>
                  {muted.isMuted(g.appid) && <span className="badge">{t("mute.badge")}</span>}
                  <OnlyLowBadge show={muted.modeOf(g.appid) === "onlyLow"} />
                  {!gOpen && bundleSaves && <span className="badge" title={t("dlc.bundleSavesHelp")}>{t("dlc.bundleSaves")}</span>}
                </div>
                <span className="help g-count">{t("group.count", { count: g.items.length })}</span>
                <span className="g-disc">{g.bestDiscount > 0 && <span className="disc">{t("group.bestDiscount", { discount: g.bestDiscount })}</span>}</span>
                <span className="help g-total">{g.currency && g.total > 0 ? t("group.total", { total: formatPrice(g.total, g.currency, lang) }) : ""}</span>
                <span className="g-more">
                  {!gOpen && <button className="ghost small" onClick={() => toggleActions(g)} aria-expanded={actionsOpen.has(g.appid)} aria-label={t("dlc.rowActions", { name: g.name })} title={t("dlc.rowActions", { name: g.name })}>⋯</button>}
                </span>
              </div>
              {showActions && (
                <div className="group-actions">
                  <button className="link" onClick={() => askCost(g, false)} disabled={costItems(g).length === 0 || costIds(g).some((id) => cmp.isLoading(id))}>{t("cost.button")}</button>
                  <AlertModeSelect prefixed mode={muted.modeOf(g.appid)} name={g.name} hides={hideMuted} onChange={(m) => muted.setMode(g.appid, g.name, m)} />
                  <button className="link" onClick={() => muted.setMany(gameDlcs(g.appid), !allDlcsMuted(g.appid))} aria-label={`${t(allDlcsMuted(g.appid) ? "mute.unmuteAllDlcs" : "mute.allDlcs")}: ${g.name}`}>{t(allDlcsMuted(g.appid) ? "mute.unmuteAllDlcs" : "mute.allDlcs")}</button>
                  <button className="link" onClick={() => hideGame(g)} aria-label={`${t("action.hideGame")}: ${g.name}`}>{t("action.hideGame")}</button>
                </div>
              )}
              {gOpen && bundleLines.has(g.appid) && (() => {
                const all = bundleLines.get(g.appid)!;
                return (
                  <div className="help info-row">
                    <strong>{t("dlc.bundles")}</strong> <span>({t("dlc.bundleApprox")})</span>
                    {all.slice(0, MAX_BUNDLES_SHOWN).map(({ bundle: b, value: v }) => {
                      const money = (c: number) => formatPrice(c, v.currency, lang);
                      const head = b.mustPurchaseAsSet
                        ? t(v.count === 1 ? "dlc.bundleSetOne" : "dlc.bundleSet", { name: b.name, n: v.count, separate: money(v.separate), price: money(b.finalPrice) })
                        : t(v.count === 1 ? "dlc.bundleOne" : "dlc.bundle", { name: b.name, n: v.count, separate: money(v.separate), estimate: money(v.estimate), pct: b.bundleDiscountPct });
                      return (
                        <div key={b.bundleid}>
                          {head}
                          {!v.incomplete && (v.saving > 0 ? t("dlc.bundleSaving", { saving: money(v.saving) }) : t("dlc.bundleNoSaving"))}
                          {v.otherUnowned > 0 && t(v.otherUnowned === 1 ? "dlc.bundleExtraOne" : "dlc.bundleExtra", { k: v.otherUnowned })}
                          {v.unpriced > 0 && t(v.unpriced === 1 ? "dlc.bundleUnpricedOne" : "dlc.bundleUnpriced", { k: v.unpriced })}
                          {" "}
                          <button className="link" onClick={() => openUrl("https://store.steampowered.com/bundle/" + b.bundleid)}>{t("dlc.bundleLink")}</button>
                        </div>
                      );
                    })}
                    {all.length > MAX_BUNDLES_SHOWN && <div>{t("dlc.bundleMore", { n: all.length - MAX_BUNDLES_SHOWN })}</div>}
                  </div>
                );
              })()}
              {costOpen.has(g.appid) && (
                <CompleteCostLine
                  items={costItems(g)} steamOnly={steamOnly} results={cmp.results}
                  loading={costIds(g).some((id) => cmp.isLoading(id))}
                  error={costIds(g).map((id) => cmp.error(id)).find((e) => e) ?? ""}
                  onRefresh={() => askCost(g, true)}
                />
              )}
              {gOpen && (
                <table className={hasResults ? "with-compare compared" : undefined}>
                  <thead><tr>
                    <th>{t("col.item")}</th><th className="num c-price">{t("col.price")}</th><th className="num c-disc">{t("col.discount")}</th>
                    {hasResults && <><th className="num c-off out-w">{t("compare.colOfficial")}</th><th className="num c-sav out-w">{t("compare.colSaving")}</th><th className="num c-key out-w">{t("compare.colKeyshop")}</th><th className="num c-out out-n">{t("compare.colOutside")}</th></>}
                    <th className="alerts">{t("col.alerts")}</th><th className="c-act"><span className="sr-only">{t("col.actions")}</span></th>
                  </tr></thead>
                  <tbody>
                    {g.items.map((d) => (
                      <Fragment key={d.appid}>
                      <tr>
                        <td>
                          <div className="item"><Cover appid={d.appid} src={d.headerImage} /><div className="item-name">
                          {d.name}
                          <LowBadge mark={lowMark(d, lows.get(d.appid))} />
                          {d.regionLocked && <span className="badge">{t("dlc.regionLocked")}</span>}
                          <ReleaseBadge d={d} />
                          {muted.isMuted(d.appid, g.appid) && !muted.isMuted(g.appid) && <span className="badge">{t("mute.badge")}</span>}
                          <OnlyLowBadge show={muted.modeOf(d.appid, g.appid) === "onlyLow" && muted.modeOf(g.appid) !== "onlyLow"} />
                          {g.coveredBy.has(d.appid) && (
                            <span className="badge">{t("dlc.covered", { names: g.coveredBy.get(d.appid)!.join(", ") })}</span>
                          )}
                          {g.includedIn.get(d.appid)?.map((pass) => (
                            <span key={pass} className="badge">{t("dlc.alsoIn", { pass })}</span>
                          ))}
                          {g.passValues.has(d.appid) && (() => {
                            const v = g.passValues.get(d.appid)!;
                            const money = (c: number) => formatPrice(c, v.currency, lang);
                            return (
                              <div className="help">
                                {v.unpriced > 0 && v.saving <= 0
                                  ? t("dlc.passValuePartial", { n: v.count, separate: money(v.separate), pass: money(v.passPrice) })
                                  : v.saving > 0
                                    ? t("dlc.passValue", { n: v.count, separate: money(v.separate), pass: money(v.passPrice), saving: money(v.saving) })
                                    : v.saving === 0
                                      ? t("dlc.passValueSame", { n: v.count, separate: money(v.separate), pass: money(v.passPrice) })
                                      : t("dlc.passValueWorse", { n: v.count, separate: money(v.separate), pass: money(v.passPrice), diff: money(-v.saving) })}
                              </div>
                            );
                          })()}
                          {hasResults && (() => {
                            const c = cmp.result(d.appid)?.items[d.appid];
                            return <OutsideShop c={c} d={d} saving={savingVsSteam(d, bestOfficial(c, steamOnly(d), extra))} name={d.name} steamOnly={steamOnly(d)} />;
                          })()}
                          </div></div>
                        </td>
                        <PriceCells d={d} />
                        {hasResults && (() => {
                          const c = cmp.result(d.appid)?.items[d.appid];
                          return <CompareCells d={d} c={c} steamOnly={steamOnly(d)} saving={savingVsSteam(d, bestOfficial(c, steamOnly(d), extra))} freshSecs={cmp.result(d.appid)?.freshSecs} />;
                        })()}
                        <td className="alerts"><span data-dlc-mode={d.appid}><AlertModeSelect mode={muted.modeOf(d.appid, g.appid)} name={d.name} hides={hideMuted} inherited={muted.modeOf(g.appid) !== "any" && muted.modeOf(d.appid, g.appid) === muted.modeOf(g.appid)} locked={muted.modeOf(g.appid) === "muted"} onChange={(m) => changeDlcMode(g, d, m)} /></span></td>
                        <td className="actions"><div className="row-actions">
                          <div className="row-stack">
                            <OpenStoreButton name={d.name} onClick={() => openUrl("https://store.steampowered.com/app/" + d.appid)} />
                            <OwnedButton appid={d.appid} name={d.name} onClick={() => markOwned(g, d)} />
                          </div>
                          <CompareButton name={d.name} open={cmp.isOpen(d.appid)} onClick={() => cmp.toggle(d.appid)} />
                        </div></td>
                      </tr>
                      {cmp.isOpen(d.appid) && (
                        <ComparePanel appid={d.appid} result={cmp.result(d.appid)} loading={cmp.isLoading(d.appid)} error={cmp.error(d.appid)} cols={hasResults ? 8 : 5} isDlc={steamOnly(d)} onRefresh={() => cmp.refresh(d.appid)} />
                      )}
                      </Fragment>
                    ))}
                  </tbody>
                </table>
              )}
            </div>
            );
          })}
          {view.groups.length > gamesLimit && (
            <p><button onClick={showMoreGames}>{t("dlc.moreGames", { n: Math.min(pageSize, view.groups.length - gamesLimit) })}</button></p>
          )}
        </>
      )}
      <OwnedBar owned={owned} />
    </section>
  );
}

// The page stays mounted while hidden: memo keeps a tab switch from redrawing its groups.
export default memo(MissingDlcs);
