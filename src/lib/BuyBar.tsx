import { useEffect, useId, useRef, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { useI18n } from "../i18n";
import { parseAmount } from "./dlcView";
import { formatPrice } from "./format";
import type { BudgetResult } from "./budget";
import type { BuyNotice, BuyRow, useBuyPlan } from "./useBuyPlan";
import { AmountInput, OpenStoreButton, plural } from "./ViewControls";

type Plan = ReturnType<typeof useBuyPlan>;
type T = ReturnType<typeof useI18n>["t"];

/** Rows of the open list drawn at once. */
const LIST_PAGE = 50;

/** "R$" for BRL, "$" for USD: the short sign for the label of the amount field. */
export function currencySign(currency: string, lang: string): string {
  if (!currency) return "";
  try {
    return new Intl.NumberFormat(lang, { style: "currency", currency, currencyDisplay: "narrowSymbol" }).formatToParts(0).find((p) => p.type === "currency")?.value ?? currency;
  } catch { return currency; }
}

/** The sentence of the bar: how many items, the total and the saving, all of the marks on sale. */
export function summaryText(plan: Pick<Plan, "marks" | "onSaleDeals" | "totals">, t: T, lang: string): string {
  const { marks, onSaleDeals, totals } = plan;
  if (marks.length === 0) return t("buy.nothing");
  if (onSaleDeals.length === 0) return t("buy.noneOnSale");
  const count = plural(t, onSaleDeals.length, "buy.countOne", "buy.count");
  if (totals.counted === 0 || totals.currency === null) return t("buy.summaryCount", { count });
  const total = formatPrice(totals.total, totals.currency, lang);
  return totals.saving > 0
    ? t("buy.summary", { count, total, saving: formatPrice(totals.saving, totals.currency, lang) })
    : t("buy.summaryNoSaving", { count, total });
}

/** What the line under the bar says about the last thing done, and whether it offers "Consider again". */
export function noticeText(n: BuyNotice, t: T, lang: string): { text: string; reconsider: boolean } {
  const extras = (r: BudgetResult) => [
    r.noBase > 0 ? plural(t, r.noBase, "buy.b.noBaseOne", "buy.b.noBase") : "",
    r.overlap > 0 ? plural(t, r.overlap, "buy.b.overlapOne", "buy.b.overlap") : "",
    r.skipped > 0 ? plural(t, r.skipped, "buy.b.skippedOne", "buy.b.skipped") : "",
  ].filter(Boolean);
  const join = (first: string, r: BudgetResult) => [first, ...extras(r)].join(" ");
  switch (n.kind) {
    case "markAll": return { text: plural(t, n.n, "buy.did.markAllOne", "buy.did.markAll"), reconsider: false };
    case "clear": return { text: t("buy.did.clear"), reconsider: false };
    case "removeOff": return { text: plural(t, n.n, "buy.did.removeOffOne", "buy.did.removeOff"), reconsider: false };
    case "undone": return { text: t("buy.did.undone"), reconsider: false };
    case "reconsidered": return { text: t("buy.did.reconsidered"), reconsider: false };
    case "noValue": return { text: t("buy.b.noValue"), reconsider: false };
    case "keptOver": return { text: t("buy.b.kept", { amount: formatPrice(n.cents, n.currency, lang) }), reconsider: false };
    case "nothing": return { text: join(t(`buy.b.nothing.${n.scope}`), n.r) + (n.dlcHint ? " " + t("buy.b.dlcHint") : ""), reconsider: n.r.skipped > 0 };
    case "none": {
      const amount = formatPrice(n.cents, n.currency, lang);
      const head = n.r.considered === 1 ? t("buy.b.noneOne", { amount }) : t("buy.b.none", { amount, among: t(`buy.b.among.${n.scope}`, { total: n.r.considered }) });
      return { text: join(head, n.r), reconsider: n.r.skipped > 0 };
    }
    case "picked": {
      const r = n.r;
      const k = r.picked.length;
      const head = r.considered === 1
        ? t(`buy.b.pickedOnly.${n.scope}`)
        : t("buy.b.pickedOf", { n: k, among: t(`buy.b.among.${n.scope}`, { total: r.considered }) });
      const disc = k - r.atLow;
      const one = k === 1 ? "One" : "";
      const tail = r.atLow === 0 ? t(`buy.b.onlyDisc${one}`) : disc === 0 ? t(`buy.b.onlyLow${one}`) : t("buy.b.both", { low: r.atLow, disc });
      return { text: join(head + tail, r), reconsider: r.skipped > 0 };
    }
  }
}

/**
 * The "I'll buy" bar: the total of the marks (always all of them, whatever a filter or the search
 * hides), the amount the user has with "Choose for me", and the buttons for the list and "Clear".
 * It is one line in a normal window; it lives in the page's fixed filter block (or alone, when
 * nothing is on sale: then `budget` is false, there is nothing to choose from).
 */
export function BuyBar({ plan, listOpen, onToggleList, listId, budget = true }: { plan: Plan; listOpen: boolean; onToggleList: () => void; listId: string; budget?: boolean }) {
  const { t, lang } = useI18n();
  const ref = useRef<HTMLSpanElement>(null);
  // The control that had the focus went away (Clear, Undo): the keyboard lands on the sentence, not on the page top.
  useEffect(() => { if (plan.focusBar > 0) ref.current?.focus(); }, [plan.focusBar]);
  const has = plan.marks.length > 0;
  const gap = plan.cents - plan.spent;
  const left = budget && has && plan.cents > 0 && plan.onSaleDeals.length > 0
    ? (gap >= 0 ? t("buy.left", { amount: formatPrice(gap, plan.currency, lang) }) : t("buy.over", { amount: formatPrice(-gap, plan.currency, lang) }))
    : "";
  const summary = summaryText(plan, t, lang);
  return (
    <div className="buy-row">
      <span ref={ref} tabIndex={-1} role="status" className="buy-total">
        {summary}
        {plan.totals.leftOut > 0 && <> · <span title={t("buy.leftOut.help")}>{t("buy.leftOut", { n: plan.totals.leftOut })}</span></>}
        {left && <> · <span className={gap < 0 ? "buy-over" : "buy-left"} aria-live="off">{left}</span></>}
      </span>
      {budget && <AmountInput label={t("buy.have", { cur: currencySign(plan.currency, lang) })} cents={plan.cents} parse={parseAmount} onChange={plan.setCents} />}
      {budget && <button type="button" className="small" onClick={plan.pick} title={t("buy.pick.help")}>{t("buy.pick")}</button>}
      {has && <button type="button" className="ghost small" aria-expanded={listOpen} aria-controls={listId} onClick={onToggleList}>{t(listOpen ? "buy.listClose" : "buy.listOpen", { n: plan.marks.length })}</button>}
      {has && <button type="button" className="ghost small" onClick={plan.clear}>{t("buy.clear")}</button>}
    </div>
  );
}

/**
 * Brings what a button of the fixed bar just changed into view: the bar works from anywhere in the
 * list, but its answer and its list sit at the top of the page. Nothing moves when it is in view.
 */
function reveal(el: HTMLElement | null) {
  if (!el) return;
  const top = el.getBoundingClientRect().top;
  const covered = parseFloat(getComputedStyle(el).scrollMarginTop) || 0; // the height of the fixed bars
  if (top < covered || top > window.innerHeight - 40) el.scrollIntoView?.({ block: "start" });
}

/** The line under the bar: what the last action did, with "Undo" and, for the budget, "Consider again". Always in the page so a screen reader announces its changes. */
export function BuyNote({ plan }: { plan: Plan }) {
  const { t, lang } = useI18n();
  const n = plan.notice ? noticeText(plan.notice, t, lang) : null;
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => { if (plan.notice || plan.error) reveal(ref.current); }, [plan.notice, plan.error]);
  return (
    <div ref={ref} className="buy-note-box">
      {plan.error && <p className="error" role="alert">{plan.error}</p>}
      <p role="status" className="help buy-note">
        {n?.text}
        {n?.reconsider && <>{" "}<button type="button" className="link" onClick={plan.reconsider}>{t("buy.b.reconsider")}</button></>}
        {n && plan.canUndo && <>{" "}<button type="button" className="link" onClick={plan.undo}>{t("buy.undo")}</button></>}
      </p>
    </div>
  );
}

function reasonOf(r: BuyRow, t: T): string {
  return r.state === "gone" ? t("buy.gone") : t("buy.off");
}

/** The open list: on sale first, then the dimmed ones with the reason written. Not fixed; at most 50 at a time. */
export function BuyList({ plan, id }: { plan: Plan; id: string }) {
  const { t, lang } = useI18n();
  const [limit, setLimit] = useState(LIST_PAGE);
  const want = useRef<number | null>(null);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => reveal(box.current), []); // just opened
  const shown = plan.rows.slice(0, limit);
  // After "Remove" the keyboard goes to the next row's button (the one before it for the last), not to the page top.
  useEffect(() => {
    const w = want.current;
    if (w === null) return;
    want.current = null;
    const el = document.querySelector<HTMLElement>(`[data-buy-remove="${w}"]`);
    if (el) el.focus();
    else document.getElementById(id)?.focus();
  }, [plan.rows, id]);
  function remove(r: BuyRow, i: number) {
    const next = plan.rows[i + 1] ?? plan.rows[i - 1];
    want.current = next ? next.appid : null;
    plan.remove(r);
    if (!next) plan.requestFocus();
  }
  return (
    <div ref={box} id={id} tabIndex={-1} className="buy-list" role="group" aria-label={t("buy.listLabel")}>
      {plan.offCount > 0 && (
        <p className="buy-list-head"><button type="button" className="small" onClick={plan.removeOff}>{t("buy.removeOff")}</button></p>
      )}
      <ul>
        {shown.map((r, i) => (
          <li key={r.appid} className={r.state === "onSale" ? undefined : "off"}>
            <span className="buy-name">
              {r.name}
              {r.auto && r.state === "onSale" && <span className="badge" title={t("buy.auto.help")}>{t("buy.auto")}</span>}
            </span>
            {r.deal?.price
              ? <span className="buy-price">{formatPrice(r.deal.price.final, r.deal.price.currency, lang)} <span className="disc">-{r.deal.price.discountPercent}%</span></span>
              : <span className="buy-reason">{reasonOf(r, t)}</span>}
            <span className="buy-actions">
              <OpenStoreButton name={r.name} onClick={() => openUrl("https://store.steampowered.com/app/" + r.appid)} />
              <button type="button" className="ghost small" data-buy-remove={r.appid} aria-label={t("buy.removeOf", { name: r.name })} onClick={() => remove(r, i)}>{t("buy.remove")}</button>
            </span>
          </li>
        ))}
      </ul>
      {plan.rows.length > limit && <p><button type="button" className="small" onClick={() => setLimit((n) => n + LIST_PAGE)}>{t("buy.more", { n: Math.min(LIST_PAGE, plan.rows.length - limit) })}</button></p>}
    </div>
  );
}

/** A stable id for the list, for aria-controls. */
export function useBuyListId(): string {
  return useId();
}
