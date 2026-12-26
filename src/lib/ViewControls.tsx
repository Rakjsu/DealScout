import { useState, useEffect, useId, useRef, type ReactNode } from "react";
import { useI18n } from "../i18n";
import type { TranslationKey } from "../i18n/en";
import { SORT_KEYS, loadPref, savePref, type SortKey } from "./dlcView";
import type { AlertMode } from "./api";
import type { WishSortKey } from "./wishlistOrder";

const DISCOUNT_STEPS = [0, 1, 50, 75];

/** `keys`: the orders offered (the wishlist adds Steam's own order and the date added). */
export function SortSelect<K extends SortKey | WishSortKey = SortKey>({ value, onChange, keys }: { value: K; onChange: (k: K) => void; keys?: readonly K[] }) {
  const { t } = useI18n();
  const list = keys ?? (SORT_KEYS as readonly string[] as readonly K[]);
  return (
    <label className="inline">
      {t("view.sort")}
      <select value={value} onChange={(e) => onChange(e.target.value as K)}>
        {list.map((k) => <option key={k} value={k}>{t(`sort.${k}`)}</option>)}
      </select>
    </label>
  );
}

/**
 * How one item alerts, in one compact select: global rules, only the lowest price ever, or muted
 * (the mute list). In a table it sits in its own "Alerts" column, so the options are plain words;
 * `prefixed` (a game's header, which has no column) adds the "Alerts:" prefix instead.
 * `hides`: muting takes the row out of the list (the "hide muted" filter is on), which the muted
 * option's title and the select's description say. `mode` is the item's own mode; `name` labels it
 * for screen readers.
 */
export function AlertModeSelect({ mode, name, onChange, hides = false, inherited = false, locked = false, prefixed = false }: { mode: AlertMode; name: string; onChange: (m: AlertMode) => void; hides?: boolean; inherited?: boolean; locked?: boolean; prefixed?: boolean }) {
  const { t } = useI18n();
  const text = (m: AlertMode) => t(prefixed ? (`alertMode.${m}` as const) : (`alertMode.opt.${m}` as const));
  const mutedWords = t(hides ? "alertMode.opt.mutedHides" : "alertMode.opt.muted");
  const help = inherited ? t("alertMode.inherited") : hides ? `${t("alertMode.help")} ${t("alertMode.hidesNote")}` : t("alertMode.help");
  return (
    <select className={prefixed ? "alert-mode" : "alert-mode in-column"} value={mode} onChange={(e) => onChange(e.target.value as AlertMode)}
      aria-label={`${t("alertMode.label")}: ${name}`} disabled={locked} title={help}>
      <option value="any">{text("any")}</option>
      <option value="onlyLow">{text("onlyLow")}</option>
      <option value="muted" title={mutedWords} aria-label={prefixed ? `${t("alertMode.muted")}${hides ? `. ${t("alertMode.hidesNote")}` : ""}` : mutedWords}>{text("muted")}</option>
    </select>
  );
}

/** The discreet marker next to an item that alerts only at its lowest price ever. */
export function OnlyLowBadge({ show }: { show: boolean }) {
  const { t } = useI18n();
  return show ? <span className="badge" title={t("alertMode.help")}>{t("alertMode.onlyLowBadge")}</span> : null;
}

/** 0 = any, 1 = any active discount, otherwise "n% or more". */
export function DiscountSelect({ value, onChange }: { value: number; onChange: (n: number) => void }) {
  const { t } = useI18n();
  const label = (n: number) => (n === 0 ? t("filter.anyDiscount") : n === 1 ? t("filter.onSale") : t("filter.discountAtLeast", { n }));
  return (
    <label className="inline">
      {t("filter.discount")}
      <select value={value} onChange={(e) => onChange(Number(e.target.value))}>
        {DISCOUNT_STEPS.map((n) => <option key={n} value={n}>{label(n)}</option>)}
      </select>
    </label>
  );
}

export function isSortKey(v: unknown): v is SortKey {
  return typeof v === "string" && (SORT_KEYS as string[]).includes(v);
}

type T = ReturnType<typeof useI18n>["t"];
/** Picks the singular key when n is 1 (the plural key gets {n}). */
export function plural(t: T, n: number, one: TranslationKey, many: TranslationKey): string {
  return n === 1 ? t(one) : t(many, { n });
}

/**
 * Amount field that keeps what the user types ("0", "0,", "1.5") instead of rewriting it, and
 * reports cents (0 = no limit) through `parse`. Accepts comma or dot as decimal separator.
 */
export function AmountInput({ cents, onChange, parse, label }: {
  cents: number; onChange: (cents: number) => void; parse: (text: string) => number; label: string;
}) {
  const [text, setText] = useState(cents > 0 ? String(cents / 100) : "");
  // Follow outside changes (e.g. prefs reset) without fighting the user's typing.
  useEffect(() => { if (parse(text) !== cents) setText(cents > 0 ? String(cents / 100) : ""); }, [cents]);
  return (
    <label className="inline">
      {label}
      <input
        type="text" inputMode="decimal" className="price-input" value={text}
        onChange={(e) => { setText(e.target.value); onChange(parse(e.target.value)); }}
      />
    </label>
  );
}

/** Local name filter: labelled input, Esc or the button clears it. */
export function SearchBox({ value, onChange }: { value: string; onChange: (v: string) => void }) {
  const { t } = useI18n();
  return (
    <span className="search-field">
      <label className="inline">
        {t("search.label")}
        <input
          type="text" className="search-input" value={value} autoComplete="off" spellCheck={false}
          onChange={(e) => onChange(e.target.value)}
          onKeyDown={(e) => { if (e.key === "Escape" && value !== "") { e.preventDefault(); onChange(""); } }}
        />
      </label>
      {/* Inside the field (absolute): clearing never makes the sticky bar taller. */}
      {value !== "" && <button type="button" className="search-clear" onClick={() => onChange("")} title={t("search.clear")} aria-label={t("search.clear")}><span aria-hidden="true">×</span></button>}
    </span>
  );
}

/** The "Hide muted" switch. */
export function HideMutedToggle({ checked, onChange }: { checked: boolean; onChange: (on: boolean) => void }) {
  const { t } = useI18n();
  return <label className="check"><input type="checkbox" checked={checked} onChange={(e) => onChange(e.target.checked)} />{t("mute.hideToggle")}</label>;
}

/** "N hidden (muted)"; nothing when N is 0. */
export function MutedHiddenNote({ n, onShow }: { n: number; onShow?: () => void }) {
  const { t } = useI18n();
  if (n <= 0) return null;
  return <>{plural(t, n, "mute.hiddenOne", "mute.hidden")}{onShow && <>{" "}<button type="button" className="link" onClick={onShow}>{t("mute.showHidden")}</button></>}</>;
}

const MORE_KEY = "dealscout_more_filters_open";

/**
 * The filters of a page. The main row (`children`, the "More filters" button and `end`) stays under
 * the header while the list scrolls; it tells its page (the nearest <section>) how tall it is
 * through --sticky-filters, so the table header sits right under it and a focused control never
 * hides behind it. Small windows let it scroll with the page instead.
 * `second`: a second line inside the same fixed block (the page's own running total), measured with it.
 * `more`: the rarely used switches, one click away; `count` is how many differ from their default,
 * so a hidden filter is never a surprise. The panel comes after the row in the DOM (and on screen),
 * is not sticky, and open or closed is remembered.
 */
export function FilterBar({ children, end, more, second }: { children: ReactNode; end?: ReactNode; second?: ReactNode; more?: { count: number; children: ReactNode } }) {
  const { t } = useI18n();
  const id = useId();
  const ref = useRef<HTMLDivElement>(null);
  const [open, setOpen] = useState(() => loadPref(MORE_KEY, { open: false }).open);
  useEffect(() => savePref(MORE_KEY, { open }), [open]);
  useEffect(() => {
    const el = ref.current;
    const host = el?.closest("section");
    if (!el || !host) return;
    const sync = () => host.style.setProperty("--sticky-filters", getComputedStyle(el).position === "sticky" ? `${el.offsetHeight}px` : "0px");
    sync();
    window.addEventListener("resize", sync);
    const ro = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(sync);
    ro?.observe(el);
    return () => { ro?.disconnect(); window.removeEventListener("resize", sync); host.style.removeProperty("--sticky-filters"); };
  }, []);
  return (
    <>
      <div ref={ref} className="controls filter-bar" role="group" aria-label={t("filters.bar")}>
        {children}
        {more && (
          <button type="button" className="ghost small" aria-expanded={open} aria-controls={id} onClick={() => setOpen((o) => !o)}>
            {more.count > 0 ? t("filters.moreCount", { n: more.count }) : t("filters.more")}
          </button>
        )}
        {end && <div className="bar-end">{end}</div>}
        {second && <div className="filter-bar-second">{second}</div>}
      </div>
      {more && <div id={id} className="controls more-filters" role="group" aria-label={t("filters.more")} hidden={!open}>{more.children}</div>}
    </>
  );
}

/** The long explanation of a page, folded away under "About this list" (a real disclosure: keyboard and screen readers). */
export function HelpDetails({ children }: { children: ReactNode }) {
  const { t } = useI18n();
  return (
    <details className="help-details">
      <summary>{t("help.summary")}</summary>
      <div className="help">{children}</div>
    </details>
  );
}

/** "Steam" button of a row: short on screen, the full action and the item's name for screen readers. */
export function OpenStoreButton({ name, onClick }: { name: string; onClick: () => void }) {
  const { t } = useI18n();
  return (
    <button className="small" onClick={onClick} title={t("action.openStore")} aria-label={`${t("action.openStore")}: ${name}`}>
      <span aria-hidden="true">↗</span><span className="open-txt"> {t("action.openStoreShort")}</span>
    </button>
  );
}

/**
 * Enter still held after a press repeats on whatever has the focus next: swallow the repeats until
 * the key is let go (or another press starts).
 */
function ignoreHeldKey() {
  const stop = () => { window.removeEventListener("keydown", onDown, true); window.removeEventListener("keyup", stop, true); };
  const onDown = (e: KeyboardEvent) => { if (e.repeat) e.preventDefault(); else stop(); };
  window.addEventListener("keydown", onDown, true);
  window.addEventListener("keyup", stop, true);
}

/**
 * "I have it" button of a DLC row (item 120): words on screen, only the check mark where the row is
 * tight. The row leaves at the click and the next one takes its place and the focus, so the second
 * click of a double click and a held Enter are ignored: they would mark an item nobody chose.
 */
export function OwnedButton({ appid, name, onClick }: { appid: number; name: string; onClick: (button: HTMLElement) => void }) {
  const { t } = useI18n();
  return (
    <button type="button" className="ghost small own-btn" data-own={appid} title={t("owned.help")} aria-label={t("owned.buttonOf", { name })}
      onClick={(e) => { if (e.detail <= 1) onClick(e.currentTarget); }}
      onKeyDown={(e) => { if (e.key !== "Enter") return; if (e.repeat) e.preventDefault(); else ignoreHeldKey(); }}>
      <span aria-hidden="true">✓</span><span className="own-txt"> {t("owned.button")}</span>
    </button>
  );
}

/** "Compare" button of a row, with the item's name for screen readers. */
export function CompareButton({ name, open, onClick }: { name: string; open: boolean; onClick: () => void }) {
  const { t } = useI18n();
  return <button className="ghost small" onClick={onClick} aria-expanded={open} aria-label={`${t("compare.button")}: ${name}`}>{t("compare.button")}</button>;
}
