import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { Buying, BuyState } from "./api";
import { buyTotals, dominantCurrency, markAll, markOf, MAX_BUYING, pickWithinBudget, removeMark, replaceAuto, setMark, stateOf, type BudgetResult } from "./budget";
import type { BestDeal, DealSource } from "./deals";
import { loadPref, sanitizeCents, savePref } from "./dlcView";
import type { HistoryLow } from "./compare";
import { useBuying } from "./useBuying";

const BUDGET_KEY = "dealscout_budget";
type BudgetPrefs = { cents: number; dlcs: boolean; skipped: number[] };

/** The saved budget, cleaned: a stale or edited value is dropped instead of breaking the page. */
export function loadBudget(): BudgetPrefs {
  const v = loadPref<BudgetPrefs>(BUDGET_KEY, { cents: 0, dlcs: false, skipped: [] });
  const skipped = Array.isArray(v.skipped) ? v.skipped.filter((n) => Number.isInteger(n) && n > 0) : [];
  return { cents: sanitizeCents(v.cents), dlcs: v.dlcs === true, skipped: [...new Set(skipped)].slice(0, MAX_BUYING) };
}

/** What the budget chose among: wishes only, missing DLCs only, or both. */
export type BuyScope = "wish" | "dlc" | "all";

/** What the line under the bar says; the words are made at render time (so a change of language applies). */
export type BuyNotice =
  | { kind: "markAll"; n: number }
  | { kind: "clear" }
  | { kind: "removeOff"; n: number }
  | { kind: "undone" }
  | { kind: "reconsidered" }
  | { kind: "noValue" }
  | { kind: "keptOver"; cents: number; currency: string }
  /** dlcHint: missing DLCs are on screen but the budget is not using them. */
  | { kind: "nothing"; r: BudgetResult; scope: BuyScope; dlcHint: boolean }
  | { kind: "none"; cents: number; currency: string; r: BudgetResult; scope: BuyScope }
  | { kind: "picked"; r: BudgetResult; scope: BuyScope };

/** One mark with where it stands and, when it is on sale, its deal. */
export type BuyRow = Buying & { state: BuyState; deal: BestDeal | null };

/**
 * Everything the "I will buy" bar and list need: the marks (saved at once), the total of all marks on
 * sale (also the ones a filter or the search hides), the budget and its choice, the undo.
 * `shown`: the items on screen (the budget chooses among them). `source`: the page's "From" filter.
 */
export function useBuyPlan(opts: {
  deals: BestDeal[] | null; shown: BestDeal[]; source: DealSource; lows: ReadonlyMap<number, HistoryLow>;
  isMuted: (d: BestDeal) => boolean;
}) {
  const { deals, shown, source, lows, isMuted } = opts;
  const buying = useBuying();
  const init = useMemo(loadBudget, []);
  const [cents, setCents] = useState(init.cents);
  const [dlcs, setDlcs] = useState(init.dlcs);
  const [skipped, setSkippedState] = useState<ReadonlySet<number>>(new Set(init.skipped));
  const skippedRef = useRef(skipped);
  const setSkipped = (s: ReadonlySet<number>) => { skippedRef.current = s; setSkippedState(s); };
  useEffect(() => savePref(BUDGET_KEY, { cents, dlcs, skipped: [...skipped] }), [cents, dlcs, skipped]);

  const [notice, setNotice] = useState<BuyNotice | null>(null);
  const [undo, setUndo] = useState<{ marks: Buying[]; skipped: ReadonlySet<number> } | null>(null);
  /** Asks the bar to take the keyboard focus (when the control that had it went away). */
  const [focusBar, setFocusBar] = useState(0);

  const dealById = useMemo(() => new Map((deals ?? []).map((d) => [d.appid, d])), [deals]);
  const onSaleIds = useMemo(() => new Set(dealById.keys()), [dealById]);

  const rows = useMemo<BuyRow[]>(() => {
    const out = buying.marks.map((m) => {
      const deal = dealById.get(m.appid) ?? null;
      let state = stateOf(m, onSaleIds, buying.entries);
      if (state === "onSale" && !deal) state = "offSale";
      return { ...m, state, deal: state === "onSale" ? deal : null };
    });
    // On sale first, then the ones with a word on why they are not.
    return [...out.filter((r) => r.state === "onSale"), ...out.filter((r) => r.state !== "onSale")];
  }, [buying.marks, buying.entries, dealById, onSaleIds]);

  const onSaleDeals = useMemo(() => rows.flatMap((r) => (r.deal ? [r.deal] : [])), [rows]);
  const totals = useMemo(() => buyTotals(onSaleDeals), [onSaleDeals]);
  // A mark that left the list ("gone") is not ticked on a row that comes from the scan.
  const markIds = useMemo(() => new Set(rows.filter((r) => r.state !== "gone").map((r) => r.appid)), [rows]);
  const offCount = rows.filter((r) => r.state !== "onSale").length;

  /** The budget's currency: the one most items shown are priced in. */
  const pool = useMemo(
    () => shown.filter((d) => (source === "dlc" ? d.gameName !== null : source === "wishlist" ? d.gameName === null : d.gameName === null || dlcs)),
    [shown, source, dlcs],
  );
  const currency = dominantCurrency(pool) ?? totals.currency ?? dominantCurrency(deals ?? []) ?? "";
  const spent = onSaleDeals.reduce((s, d) => s + (d.price && d.price.currency === currency ? d.price.final : 0), 0);

  /** Runs a change of the list and of `skipped` together; `undoable` keeps the list from before for "Undo". */
  function apply(next: Buying[], nextSkipped: ReadonlySet<number>, n: BuyNotice | null, undoable: boolean) {
    const before = { marks: buying.current(), skipped: skippedRef.current };
    if (!buying.set(next)) return;
    setSkipped(nextSkipped);
    setUndo(undoable ? before : null);
    setNotice(n);
  }

  /** The tick box of a row: marks by hand; unticking what the budget chose keeps it from being chosen again. */
  const toggle = useCallback((d: BestDeal, on: boolean) => {
    const cur = buying.current();
    const old = cur.find((m) => m.appid === d.appid);
    const next = new Set(skippedRef.current);
    if (on) next.delete(d.appid);
    else if (old?.auto) next.add(d.appid);
    apply(setMark(cur, markOf(d), on), next, null, false);
  }, [buying]);

  /** "Take out" in the list: same as unticking when the item is on sale. */
  const remove = useCallback((r: BuyRow) => {
    const next = new Set(skippedRef.current);
    if (r.auto && r.state === "onSale") next.add(r.appid);
    apply(removeMark(buying.current(), r.appid), next, null, false);
  }, [buying]);

  function markShown() {
    const next = new Set(skippedRef.current);
    for (const d of shown) next.delete(d.appid);
    apply(markAll(buying.current(), shown.map(markOf)), next, { kind: "markAll", n: shown.length }, true);
  }
  function clear() {
    if (buying.current().length === 0 && skippedRef.current.size === 0) return;
    apply([], new Set(), { kind: "clear" }, true);
    setFocusBar((n) => n + 1);
  }
  function removeOff() {
    const keep = buying.current().filter((m) => rows.find((r) => r.appid === m.appid)?.state === "onSale");
    const n = buying.current().length - keep.length;
    if (n === 0) return;
    apply(keep, skippedRef.current, { kind: "removeOff", n }, true);
    setFocusBar((x) => x + 1);
  }
  function reconsider() {
    setSkipped(new Set());
    setUndo(null); // the undo left would revert the earlier choice, not this
    setNotice({ kind: "reconsidered" });
    setFocusBar((n) => n + 1);
  }
  function undoLast() {
    if (!undo) return;
    if (!buying.set(undo.marks)) return;
    setSkipped(undo.skipped);
    setUndo(null);
    setNotice({ kind: "undone" });
    setFocusBar((n) => n + 1);
  }

  function pick() {
    if (!(cents > 0)) { setUndo(null); setNotice({ kind: "noValue" }); return; }
    const cur = buying.current();
    const byHand = new Set(cur.filter((m) => !m.auto).map((m) => m.appid));
    const kept = onSaleDeals.filter((d) => byHand.has(d.appid));
    // A mark that is not on sale (gone, off sale) is never chosen again: its place would be spent and then dropped.
    const blocked = new Set(rows.filter((x) => x.state !== "onSale").map((x) => x.appid));
    const r = pickWithinBudget({ pool: pool.filter((d) => !blocked.has(d.appid)), kept, cents, currency, lows, skipped: skippedRef.current, isMuted });
    if (r.keptOver) { setUndo(null); setNotice({ kind: "keptOver", cents, currency }); return; }
    const scope: BuyScope = source === "dlc" ? "dlc" : source === "wishlist" || !dlcs ? "wish" : "all";
    const n: BuyNotice = r.picked.length > 0 ? { kind: "picked", r, scope }
      : r.tooExpensive > 0 ? { kind: "none", cents, currency, r, scope }
      : { kind: "nothing", r, scope, dlcHint: scope === "wish" && shown.some((d) => d.gameName !== null) };
    const onSale = new Set(onSaleDeals.map((d) => d.appid));
    const next = replaceAuto(cur, r.picked.map(markOf), (id) => onSale.has(id));
    // Nothing changes (same list): say so, write nothing and offer no "Undo".
    if (JSON.stringify(next) === JSON.stringify(cur)) { setUndo(null); setNotice(n); return; }
    apply(next, skippedRef.current, n, true);
  }

  return {
    /** Marks that exist (ids), the rows of the list and the on-sale deals behind them. */
    marks: buying.marks, markIds, rows, onSaleDeals, offCount,
    totals, spent, currency, cents, setCents, dlcs, setDlcs, skipped, error: buying.error,
    notice, canUndo: undo !== null, focusBar,
    requestFocus: () => setFocusBar((n) => n + 1), stamp: buying.stamp, sync: buying.sync, toggle, remove, markShown, clear, removeOff, reconsider, undo: undoLast, pick, poolSize: pool.length,
    /** For the page's "More filters": the choice is limited to the source filter. */
    offerDlcs: source === "all",
  };
}
