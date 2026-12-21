import { useState, useEffect } from "react";
import { useI18n } from "../i18n";
import type { TranslationKey } from "../i18n/en";
import { SORT_KEYS, type SortKey } from "./dlcView";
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
 * (the mute list). `hides`: muting takes the row out of the list (the "hide muted" filter is on), so the option says so. `mode` is the item's own mode; `name` labels it for screen readers.
 */
export function AlertModeSelect({ mode, name, onChange, hides = false, inherited = false, locked = false }: { mode: AlertMode; name: string; onChange: (m: AlertMode) => void; hides?: boolean; inherited?: boolean; locked?: boolean }) {
  const { t } = useI18n();
  return (
    <select className="alert-mode" value={mode} onChange={(e) => onChange(e.target.value as AlertMode)}
      aria-label={`${t("alertMode.label")}: ${name}`} disabled={locked} title={inherited ? t("alertMode.inherited") : t("alertMode.help")}>
      <option value="any">{t("alertMode.any")}</option>
      <option value="onlyLow">{t("alertMode.onlyLow")}</option>
      <option value="muted">{t(hides ? "alertMode.mutedHide" : "alertMode.muted")}</option>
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
    <span className="inline">
      <label className="inline">
        {t("search.label")}
        <input
          type="text" className="search-input" value={value} autoComplete="off" spellCheck={false}
          onChange={(e) => onChange(e.target.value)}
          onKeyDown={(e) => { if (e.key === "Escape" && value !== "") { e.preventDefault(); onChange(""); } }}
        />
      </label>
      {value !== "" && <button type="button" className="link" onClick={() => onChange("")}>{t("search.clear")}</button>}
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
