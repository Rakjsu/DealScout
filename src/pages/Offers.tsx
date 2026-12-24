import { AlertModeSelect, CompareButton, FilterBar, HelpDetails, HideMutedToggle, MutedHiddenNote, OnlyLowBadge, OpenStoreButton, SearchBox, plural } from "../lib/ViewControls";
import { Fragment, useDeferredValue, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, errorText, type LoggedAlert } from "../lib/api";
import { lowGapText } from "../lib/alerts";
import { formatPrice, formatWhen, formatWhenShort } from "../lib/format";
import { useI18n } from "../i18n";
import { ComparePanel } from "../lib/ComparePanel";
import { Cover } from "../lib/Cover";
import { useCompare } from "../lib/useCompare";
import { useMuted } from "../lib/useMuted";
import { DEFAULT_OFFER_FILTERS, OFFER_KINDS, filterOffers, focusExpired, isOfferKind, offerKindCounts, offersFiltered, offersHidden, type OfferFilters, type OfferKindFilter } from "../lib/offersFilter";
import type { TranslationKey } from "../i18n/en";

/** Rows drawn at once; older ones are one click away (a long history makes the tab slow). */
const PAGE = 100;

const KIND_LABEL: Record<Exclude<OfferKindFilter, "all">, TranslationKey> = {
  sale: "offers.kindSale", low: "offers.kindLow", free: "offers.kindFree",
  cheaper: "offers.kindCheaper", bundle: "offers.kindBundle", released: "offers.kindReleased",
};

/** The type of an alert: the badge (or plain text) and, under it, how far the price is from the lowest ever. */
function OfferKind({ a }: { a: LoggedAlert }) {
  const { t, lang } = useI18n();
  const gap = lowGapText(a, t, lang);
  return (
    <>
      {a.kind === "low" ? <span className="badge low">{t("offers.kindLow")}</span> : a.kind === "free" ? <span className="badge free">{t("offers.kindFree")}</span> : a.kind === "cheaper" ? <span className="badge near">{t("offers.kindCheaper")}</span> : a.kind === "bundle" ? <span className="badge near">{t("offers.kindBundle")}</span> : a.kind === "released" ? <span className="badge">{t("offers.kindReleased")}</span> : <span className="kind-sale">{t("offers.kindSale")}</span>}
      {gap && <span className="help kind-note">{gap}</span>}
    </>
  );
}

/** Everything the background price check found, newest first, so a missed notification is not lost. */
export default function Offers({ focus = null, onHandled }: { focus?: { appid: number; n: number } | null; onHandled?: () => void }) {
  const { t, lang } = useI18n();
  const [log, setLog] = useState<LoggedAlert[] | null>(null);
  const [err, setErr] = useState("");
  const cmp = useCompare();
  const muted = useMuted();
  // The open comparison, by row (the same item can be listed by several checks).
  const [openRow, setOpenRow] = useState<string | null>(null);
  const rowKey = (a: LoggedAlert) => `${a.at}-${a.appid}-${a.kind}-${a.url ?? ""}`;
  function toggleCompare(a: LoggedAlert) {
    const k = rowKey(a);
    if (openRow === k) { setOpenRow(null); return; }
    setOpenRow(k);
    if (!cmp.result(a.appid) && !cmp.isLoading(a.appid)) cmp.fetchAll([a.appid]);
  }

  // Display-only filters: local state, not saved. Nothing is hidden until the user asks.
  const [filters, setFilters] = useState<OfferFilters>(DEFAULT_OFFER_FILTERS);
  // The list follows the typed text a beat later, so typing stays light on a long history.
  const deferredQuery = useDeferredValue(filters.query);
  const listFilters = useMemo(() => (deferredQuery === filters.query ? filters : { ...filters, query: deferredQuery }), [filters, deferredQuery]);
  const [limit, setLimit] = useState(PAGE);
  // Any change made by the user starts again from the newest rows (the notification focus below does not).
  const changeFilters = (update: (f: OfferFilters) => OfferFilters) => { setFilters(update); setLimit(PAGE); };
  const shown = useMemo(() => (log ? filterOffers(log, listFilters, (id) => muted.isMuted(id)) : []), [log, listFilters, muted.isMuted]);
  const hidden = useMemo(() => offersHidden(log ?? [], listFilters, (id) => muted.isMuted(id)), [log, listFilters, muted.isMuted]);
  const counts = useMemo(() => offerKindCounts(log ?? [], listFilters, (id) => muted.isMuted(id)), [log, listFilters, muted.isMuted]);

  // A notification click names one item: scroll to its newest row and mark it for a moment.
  const [flash, setFlash] = useState<string | null>(null);
  const handled = useRef(0);
  const flashTimer = useRef<number | undefined>(undefined);
  useEffect(() => {
    if (!focus || handled.current === focus.n) return;
    // An old click (the notice came long ago): drop it without touching the filters or the scroll.
    if (focusExpired(focus.n, Date.now())) {
      handled.current = focus.n;
      onHandled?.();
      return;
    }
    if (!log) return;
    const row = log.find((a) => a.appid === focus.appid);
    if (!row) return; // the list may still be loading; no match leaves the list as it is
    // The filters hide this row: clear them and wait for the next render, where the row is in the
    // DOM (setState is asynchronous), instead of scrolling to nothing and consuming the focus.
    if (!shown.includes(row)) {
      if (offersFiltered(filters)) setFilters(DEFAULT_OFFER_FILTERS);
      return;
    }
    // The row is past the rows drawn so far: draw up to it first, then scroll on the next render.
    const at = shown.indexOf(row);
    if (at >= limit) { setLimit(at + 1); return; }
    handled.current = focus.n;
    onHandled?.(); // consumed: a later visit to this tab must not scroll and flash again
    const k = rowKey(row);
    setFlash(k);
    const reduce = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
    document.getElementById("offer-" + k.replace(/[^A-Za-z0-9_-]/g, "_"))
      ?.scrollIntoView({ block: "center", behavior: reduce ? "auto" : "smooth" });
    window.clearTimeout(flashTimer.current);
    flashTimer.current = window.setTimeout(() => setFlash(null), 3000);
  }, [focus, log, shown, limit]);
  useEffect(() => () => window.clearTimeout(flashTimer.current), []);

  const load = () => api.getAlertLog().then((l) => { setLog(l); setErr(""); }).catch((e) => setErr(errorText(e, t)));
  useEffect(() => {
    load();
    // A finished check (or a cleared history) changes the list.
    const off = listen("watch-updated", () => { load(); });
    return () => { off.then((f) => f()); };
  }, []);

  async function clear() {
    if (!window.confirm(t("offers.clearConfirm"))) return;
    try { await api.clearAlertLog(); } catch (e) { setErr(errorText(e, t)); }
  }

  return (
    <section>
      {err && <p className="error" role="alert">{err}</p>}
      {muted.error && <p className="error" role="alert">{muted.error}</p>}
      {log && log.length === 0 && <p>{t("offers.empty")}</p>}
      {log && log.length > 0 && (
        <>
          <FilterBar end={<button className="ghost small" onClick={clear}>{t("offers.clear")}</button>}>
            <SearchBox value={filters.query} onChange={(query) => changeFilters((f) => ({ ...f, query }))} />
            <label className="inline">
              {t("offers.filterKind")}
              <select value={filters.kind} onChange={(e) => changeFilters((f) => ({ ...f, kind: isOfferKind(e.target.value) ? e.target.value : "all" }))}>
                <option value="all">{t("offers.kindOption", { label: t("offers.kindAll"), n: counts.all })}</option>
                {OFFER_KINDS.map((k) => <option key={k} value={k}>{t("offers.kindOption", { label: t(KIND_LABEL[k]), n: counts[k] })}</option>)}
              </select>
            </label>
            <HideMutedToggle checked={filters.hideMuted} onChange={(hideMuted) => changeFilters((f) => ({ ...f, hideMuted }))} />
          </FilterBar>
          <div className="summary">
            <p className="help">
              {plural(t, shown.length, "offers.countOne", "offers.count")}
              {hidden.filtered > 0 && <> · {plural(t, hidden.filtered, "dlc.filteredOutOne", "dlc.filteredOut")}</>}
              {hidden.muted > 0 && <> · <MutedHiddenNote n={hidden.muted} onShow={() => changeFilters((f) => ({ ...f, hideMuted: false }))} /></>}
            </p>
            <HelpDetails>{t("offers.help")}</HelpDetails>
          </div>
          {shown.length === 0 && <p>{deferredQuery.trim() !== "" ? t("search.noMatch", { q: deferredQuery.trim() }) : t("filter.noMatch")}</p>}
          {shown.length > 0 && (
          <table className="offers">
            <thead><tr>
              <th className="when">{t("offers.colWhen")}</th><th>{t("col.item")}</th><th className="kind">{t("offers.colAlert")}</th>
              <th className="num">{t("col.discount")}</th><th className="num">{t("offers.colPrice")}</th><th className="alerts">{t("col.alerts")}</th><th><span className="sr-only">{t("col.actions")}</span></th>
            </tr></thead>
            <tbody>
              {shown.slice(0, limit).map((a) => (
                <Fragment key={rowKey(a)}>
                  <tr id={"offer-" + rowKey(a).replace(/[^A-Za-z0-9_-]/g, "_")} className={flash === rowKey(a) ? "row-flash" : undefined}>
                    <td className="when"><time dateTime={new Date(a.at * 1000).toISOString()} title={formatWhen(a.at, lang)}>{formatWhenShort(a.at, lang)}</time></td>
                    <td><div className="item"><Cover appid={a.appid} /><span className="item-name">{a.name}<time className="help when-inline" dateTime={new Date(a.at * 1000).toISOString()} title={formatWhen(a.at, lang)}>{formatWhenShort(a.at, lang)}</time><span className="kind-inline"><OfferKind a={a} /></span>{a.kind === "bundle" && a.bundleName && <span className="help"> · {a.bundleName}</span>}{muted.isMuted(a.appid) && <span className="badge">{t("mute.badge")}</span>}<OnlyLowBadge show={muted.modeOf(a.appid) === "onlyLow"} /></span></div></td>
                    <td className="kind"><OfferKind a={a} /></td>
                    <td className="num">{a.kind === "cheaper" ? t("offers.vsSteam", { n: a.discount }) : a.kind === "bundle" ? t("offers.bundleSaving", { n: a.discount }) : a.kind === "released" ? "" : <span className="disc">{`-${a.discount}%`}</span>}</td>
                    <td className="num price">{a.currency ? formatPrice(a.price, a.currency, lang) : ""}</td>
                    <td className="alerts"><AlertModeSelect mode={muted.modeOf(a.appid)} name={a.name} hides={filters.hideMuted} onChange={(m) => muted.setMode(a.appid, a.name, m)} /></td>
                    <td className="actions"><div className="row-actions">
                      <OpenStoreButton name={a.name} onClick={() => openUrl(a.kind === "bundle" && a.url ? a.url : "https://store.steampowered.com/app/" + a.appid)} />
                      {a.url && a.kind !== "bundle" && <button className="ghost small" onClick={() => openUrl(a.url!)} title={t("offers.openGgdeals")} aria-label={`${t("offers.openGgdeals")}: ${a.name}`}>GG.deals</button>}
                      <CompareButton name={a.name} open={openRow === rowKey(a)} onClick={() => toggleCompare(a)} />
                    </div></td>
                  </tr>
                  {openRow === rowKey(a) && (
                    <ComparePanel appid={a.appid} result={cmp.result(a.appid)} loading={cmp.isLoading(a.appid)} error={cmp.error(a.appid)} cols={7} onRefresh={() => cmp.refresh(a.appid)} />
                  )}
                </Fragment>
              ))}
            </tbody>
          </table>
          )}
          {shown.length > limit && (
            <p><button onClick={() => setLimit((n) => n + PAGE)}>{t("deals.more", { n: Math.min(PAGE, shown.length - limit) })}</button></p>
          )}
          {log.some((a) => a.kind === "cheaper") && (
            <p className="help">{t("compare.dataFrom")} <button className="link" onClick={() => openUrl("https://gg.deals/")}>GG.deals</button></p>
          )}
        </>
      )}
    </section>
  );
}
