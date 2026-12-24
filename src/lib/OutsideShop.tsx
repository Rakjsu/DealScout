import { openUrl } from "@tauri-apps/plugin-opener";
import { useI18n } from "../i18n";
import { outsideOffer, type Comparison, type KeyInfo } from "./compare";

/** Where an offer's key activates, in words; nothing when the source did not say. `isDlc` adds what that means for a DLC. */
export function KeyWords({ info, isDlc = false }: { info: KeyInfo; isDlc?: boolean }) {
  const { t } = useI18n();
  if (info.key === null) return null;
  if (info.key === "steam") return <>{t("shop.keySteam")}</>;
  const text = info.key === "other"
    ? t(isDlc ? "shop.activatesOnDlc" : "shop.activatesOn", { on: info.on! })
    : t(isDlc ? "shop.noKeyDlc" : "shop.noKey");
  return <strong className="key-warn">{text}</strong>;
}

/**
 * The line under an item's name saying where the cheaper price is. Only for a row that saves over
 * Steam (`saving` is the row's own, so it already counts the extra cost).
 */
export function OutsideShop({ c, saving, name, isDlc }: { c: Comparison | undefined; saving: object | null; name: string; isDlc: boolean }) {
  const { t } = useI18n();
  const o = saving ? outsideOffer(c) : null;
  if (!o) return null;
  const link = (url: string, text: string, label: string) => (
    <button type="button" className="link shop-link" aria-label={label} onClick={() => openUrl(url)}>{text}{"\u00a0"}<span aria-hidden="true">↗</span></button>
  );
  if ("gg" in o) {
    return <span className="help shop-line">{o.gg ? link(o.gg, t("shop.ggSee"), t("shop.ggLabel", { item: name })) : t("shop.ggOnly")}</span>;
  }
  return (
    <span className="help shop-line">
      {o.url ? link(o.url, o.shop, t("shop.openLabel", { shop: o.shop, item: name })) : o.shop}
      {o.key !== null && <> ·{"\u00a0"}<KeyWords info={o} isDlc={isDlc} /></>}
      {o.voucher && <> <span className="shop-part">· {t("shop.voucher", { code: o.voucher })}</span></>}
    </span>
  );
}
