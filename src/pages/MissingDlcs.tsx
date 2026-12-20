import { useEffect, useMemo, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { listen } from "@tauri-apps/api/event";
import { api, errorText, type GameBundle, type MissingDlc, type ScanProgress } from "../lib/api";
import { PriceCells } from "../lib/PriceCell";
import { formatPrice, formatWhen } from "../lib/format";
import {
  buildDlcView, COLLAPSE_OVER, DEFAULT_FILTERS, loadPref, parseAmount, savePref, type Filters, type GameGroup, type SortKey,
} from "../lib/dlcView";
import { AmountInput, DiscountSelect, SortSelect, isSortKey, plural } from "../lib/ViewControls";
import { steamLanguage, useI18n } from "../i18n";
import { ComparePanel } from "../lib/ComparePanel";
import { Cover } from "../lib/Cover";
import { useCompare } from "../lib/useCompare";
import { useMuted } from "../lib/useMuted";
import { lowMark } from "../lib/compare";
import { LowBadge, useLows } from "../lib/useLows";
import { Fragment } from "react";
import { CompleteCostLine } from "../lib/CompleteCostLine";
import { MAX_COMPARE_IDS } from "../lib/completeCost";
import { gameBundleValues, MAX_BUNDLES_SHOWN } from "../lib/bundleValue";

const FILTERS_KEY = "dealscout_dlc_filters";
const SORT_KEY = "dealscout_dlc_sort";
const HIDDEN_KEY = "dealscout_hidden_games";
const ONLY_LOW_KEY = "dealscout_dlc_only_low";

function initialSort(): SortKey {
  const s = loadPref(SORT_KEY, { sort: "discount" as SortKey }).sort;
  return isSortKey(s) ? s : "discount";
}
function initialHidden(): Set<number> {
  const ids = loadPref(HIDDEN_KEY, { ids: [] as number[] }).ids;
  return new Set(Array.isArray(ids) ? ids.filter((n) => Number.isInteger(n)) : []);
}

export default function MissingDlcs() {
  const { t, lang } = useI18n();
  const [items, setItems] = useState<MissingDlc[] | null>(null);
  const [bundles, setBundles] = useState<GameBundle[]>([]);
  const [failed, setFailed] = useState(0);
  const [scannedAt, setScannedAt] = useState(0);
  const cmp = useCompare();
  const muted = useMuted();
  const [scanning, setScanning] = useState(false);
  const [progress, setProgress] = useState<ScanProgress | null>(null);
  const [err, setErr] = useState("");
  const [cancelled, setCancelled] = useState(false);
  const [filters, setFilters] = useState<Filters>(() => loadPref(FILTERS_KEY, DEFAULT_FILTERS));
  const [sort, setSort] = useState<SortKey>(initialSort);
  const [hidden, setHidden] = useState<Set<number>>(initialHidden);
  // Per-game expand/collapse chosen by the user; otherwise big groups start collapsed.
  const [open, setOpen] = useState<Map<number, boolean>>(new Map());

  useEffect(() => savePref(FILTERS_KEY, filters), [filters]);
  useEffect(() => savePref(SORT_KEY, { sort }), [sort]);
  useEffect(() => savePref(HIDDEN_KEY, { ids: [...hidden] }), [hidden]);
  const [onlyLow, setOnlyLow] = useState(() => loadPref(ONLY_LOW_KEY, { on: false }).on);
  useEffect(() => savePref(ONLY_LOW_KEY, { on: onlyLow }), [onlyLow]);
  // Reloaded when a comparison ends: it may have cached new historical lows.
  const lows = useLows(cmp.anyLoading);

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
    const unDone = listen<{ cancelled?: boolean }>("scan-done", (e) => { setCancelled(!!e.payload?.cancelled); loadLast(); });
    api.isScanning().then((r) => {
      if (!r) { loadLast(); return; }
      setScanning(true);
      // Show the scan's last progress right away; a newer event that already arrived wins.
      api.scanProgress().then((p) => { if (p) setProgress((cur) => cur ?? p); }).catch(() => {});
    }).catch(() => {});
    return () => { unProgress.then((f) => f()); unDone.then((f) => f()); };
  }, []);

  async function scan(fresh = false) {
    setScanning(true); setErr(""); setFailed(0); setProgress(null); setCancelled(false);
    try { await api.scanMissingDlcs(steamLanguage(lang), fresh); }
    catch (e) {
      setErr(errorText(e, t));
      // A scan already running elsewhere keeps the spinner; anything else ends it.
      if ((e as { kind?: string } | null)?.kind !== "scanInProgress") setScanning(false);
    }
  }

  const view = useMemo(() => {
    const all = items ?? [];
    const base = onlyLow ? all.filter((m) => lowMark(m.dlc, lows.get(m.dlc.appid)) !== null) : all;
    return buildDlcView(base, filters, sort, hidden, lang);
  }, [items, filters, sort, hidden, lang, onlyLow, lows]);
  // Bundles per game, from every scanned item of the game (filters do not hide items from the math).
  const bundleLines = useMemo(() => {
    const out = new Map<number, ReturnType<typeof gameBundleValues>>();
    for (const g of view.groups) {
      const v = gameBundleValues(g.appid, bundles, items ?? []);
      if (v.length > 0) out.set(g.appid, v);
    }
    return out;
  }, [view, bundles, items]);
  const set = (p: Partial<Filters>) => setFilters((f) => ({ ...f, ...p }));
  const isOpen = (g: GameGroup) => open.get(g.appid) ?? g.size <= COLLAPSE_OVER;
  const toggle = (g: GameGroup) => setOpen((m) => new Map(m).set(g.appid, !isOpen(g)));
  // Games whose cost to complete was asked for.
  const [costOpen, setCostOpen] = useState<Set<number>>(new Set());
  const costIds = (g: GameGroup) => g.items.slice(0, MAX_COMPARE_IDS).map((d) => d.appid);
  function askCost(g: GameGroup, refresh: boolean) {
    setCostOpen((s) => new Set(s).add(g.appid));
    const ids = costIds(g);
    // A call already in flight for any of these ids covers them: no second one.
    if (ids.some((id) => cmp.isLoading(id))) return;
    if (refresh || ids.some((id) => !cmp.results.has(id))) cmp.fetchAll(ids);
  }
  // Filters can add DLCs to an open line after its comparison: fetch the ones never compared.
  useEffect(() => {
    for (const g of view.groups) {
      if (!costOpen.has(g.appid)) continue;
      const ids = costIds(g);
      const missing = ids.filter((id) => !cmp.results.has(id) && !cmp.isLoading(id) && !cmp.error(id));
      if (missing.length > 0) cmp.fetchAll(missing);
    }
  }, [view, costOpen, cmp.results, cmp.anyLoading]);
  const hideGame = (appid: number) => setHidden((h) => new Set(h).add(appid));

  return (
    <section>
      <button className="primary" onClick={() => scan()} disabled={scanning}>{t("dlc.scan")}</button>
      {" "}<button onClick={() => scan(true)} disabled={scanning} title={t("dlc.scanFresh.help")}>{t("dlc.scanFresh")}</button>
      {!scanning && items && scannedAt > 0 && <span className="help"> {t("dlc.scannedAt", { when: formatWhen(scannedAt, lang) })}</span>}
      {scanning && progress && <p>{t(progress.phase === "dlcs" ? "scan.progressDlcs" : progress.phase === "passes" ? "scan.progressPasses" : progress.phase === "bundles" ? "scan.progressBundles" : "scan.progress", { done: progress.done, total: progress.total })}</p>}
      {scanning && <> <button className="link" onClick={() => { api.cancelScan().catch(() => {}); }}>{t("scan.cancel")}</button></>}
      {!scanning && cancelled && !err && <p className="help">{t("scan.cancelled")}</p>}
      {err && <p className="error">{err}</p>}
      {muted.error && <p className="error">{muted.error}</p>}
      {!scanning && failed > 0 && (
        <p className="error">
          {plural(t, failed, "scan.failedOne", "scan.failed")}{" "}
          <button className="link" onClick={() => scan()}>{t("action.retry")}</button>
        </p>
      )}
      {!scanning && !items && !err && <p className="help">{t("dlc.firstHelp")}</p>}
      {items && items.length === 0 && <p>{t("dlc.empty")}</p>}

      {items && items.length > 0 && (
        <>
          <div className="controls">
            <SortSelect value={sort} onChange={setSort} />
            <DiscountSelect value={filters.minDiscount} onChange={(n) => set({ minDiscount: n })} />
            <AmountInput label={t("filter.maxPrice")} cents={filters.maxPrice} parse={parseAmount} onChange={(maxPrice) => set({ maxPrice })} />
            <label className="check"><input type="checkbox" checked={onlyLow} onChange={(e) => setOnlyLow(e.target.checked)} />{t("low.filter")}</label>
            <label className="check"><input type="checkbox" checked={filters.showMusic} onChange={(e) => set({ showMusic: e.target.checked })} />{t("filter.showMusic")}</label>
            <label className="check"><input type="checkbox" checked={filters.showNoPrice} onChange={(e) => set({ showNoPrice: e.target.checked })} />{t("filter.showNoPrice")}</label>
            <label className="check"><input type="checkbox" checked={filters.showApps} onChange={(e) => set({ showApps: e.target.checked })} />{t("filter.showApps")}</label>
            <label className="check"><input type="checkbox" checked={filters.showCovered} onChange={(e) => set({ showCovered: e.target.checked })} />{t("filter.showCovered")}</label>
          </div>

          <p className="help">
            {t("dlc.summary", {
              dlcs: plural(t, view.shown, "count.dlcOne", "count.dlcs"),
              games: plural(t, view.groups.length, "count.gameOne", "count.games"),
            })}
            {view.filteredOut > 0 && <> · {plural(t, view.filteredOut, "dlc.filteredOutOne", "dlc.filteredOut")}</>}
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
          {view.shown === 0 && <p>{t("filter.noMatch")}</p>}

          {view.groups.map((g) => (
            <div key={g.appid} className="group">
              <div className="group-head">
                <Cover appid={g.appid} />
                <button className="link" onClick={() => toggle(g)} aria-expanded={isOpen(g)}>
                  <span aria-hidden="true">{isOpen(g) ? "▾" : "▸"}</span> <strong>{g.name}</strong>
                </button>
                {muted.isMuted(g.appid) && <span className="badge">{t("mute.badge")}</span>}
                <span className="help">
                  {t("group.count", { count: g.items.length })}
                  {g.currency && g.total > 0 && <> · {t("group.total", { total: formatPrice(g.total, g.currency, lang) })}</>}
                  {g.bestDiscount > 0 && <> · {t("group.bestDiscount", { discount: g.bestDiscount })}</>}
                </span>
                <span className="spacer" />
                <button className="link" onClick={() => askCost(g, false)} disabled={g.items.length === 0 || costIds(g).some((id) => cmp.isLoading(id))}>{t("cost.button")}</button>
                <button className="link" onClick={() => toggle(g)} aria-expanded={isOpen(g)} aria-label={`${isOpen(g) ? t("action.collapse") : t("action.expand")}: ${g.name}`}>
                  {isOpen(g) ? t("action.collapse") : t("action.expand")}
                </button>
                <button className="link" onClick={() => muted.toggle(g.appid, g.name)} aria-label={`${t(muted.isMuted(g.appid) ? "mute.unmute" : "mute.button")}: ${g.name}`}>{t(muted.isMuted(g.appid) ? "mute.unmute" : "mute.button")}</button>
                <button className="link" onClick={() => hideGame(g.appid)} aria-label={`${t("action.hideGame")}: ${g.name}`}>{t("action.hideGame")}</button>
              </div>
              {bundleLines.has(g.appid) && (() => {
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
                  items={g.items} results={cmp.results}
                  loading={costIds(g).some((id) => cmp.isLoading(id))}
                  error={costIds(g).map((id) => cmp.error(id)).find((e) => e) ?? ""}
                  onRefresh={() => askCost(g, true)}
                />
              )}
              {isOpen(g) && (
                <table>
                  <thead><tr><th>{t("col.item")}</th><th className="num">{t("col.price")}</th><th className="num">{t("col.discount")}</th><th /></tr></thead>
                  <tbody>
                    {g.items.map((d) => (
                      <Fragment key={d.appid}>
                      <tr>
                        <td>
                          <div className="item"><Cover appid={d.appid} src={d.headerImage} /><div className="item-name">
                          {d.name}
                          <LowBadge mark={lowMark(d, lows.get(d.appid))} />
                          {d.regionLocked && <span className="badge">{t("dlc.regionLocked")}</span>}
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
                          </div></div>
                        </td>
                        <PriceCells d={d} />
                        <td className="actions">
                          <button onClick={() => openUrl("https://store.steampowered.com/app/" + d.appid)}>{t("action.openStore")}</button>
                          <button className="link" onClick={() => cmp.toggle(d.appid)} aria-expanded={cmp.isOpen(d.appid)}>{t("compare.button")}</button>
                        </td>
                      </tr>
                      {cmp.isOpen(d.appid) && (
                        <ComparePanel appid={d.appid} result={cmp.result(d.appid)} loading={cmp.isLoading(d.appid)} error={cmp.error(d.appid)} cols={4} onRefresh={() => cmp.refresh(d.appid)} />
                      )}
                      </Fragment>
                    ))}
                  </tbody>
                </table>
              )}
            </div>
          ))}
        </>
      )}
    </section>
  );
}
