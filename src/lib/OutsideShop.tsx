import { openUrl } from "@tauri-apps/plugin-opener";
import { useI18n } from "../i18n";
import type { AppDetails } from "./api";
import { leftOutOffer, outsideOffer, type Comparison, type KeyInfo } from "./compare";
import { useExtraCost } from "./extraCost";
import { formatPrice } from "./format";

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
 * The line under an item's name saying where the cheaper price is. For a row that saves over Steam
 * (`saving` is the row's own, so it already counts the extra cost) it names that store. An item that
 * needs the Steam game (`steamOnly`) and is cheaper only where the key is useless to it still says
 * where, with the price, so the missing saving is understood. `c` is undefined before comparing.
 */
export function OutsideShop({ c, d, saving, name, steamOnly }: { c: Comparison | undefined; d: AppDetails; saving: object | null; name: string; steamOnly: boolean }) {
  const { t, lang } = useI18n();
  const extra = useExtraCost();
  const link = (url: string, text: string, label: string) => (
    <button type="button" className="link shop-link" aria-label={label} onClick={() => openUrl(url)}>{text}{"\u00a0"}<span aria-hidden="true">↗</span></button>
  );
  const o = saving ? outsideOffer(c, steamOnly) : null;
  const left = !saving && steamOnly ? leftOutOffer(c, d, extra) : null;
  if (o && "gg" in o) {
    return <span className="help shop-line">{o.gg ? link(o.gg, t("shop.ggSee"), t("shop.ggLabel", { item: name })) : t("shop.ggOnly")}</span>;
  }
  const shop = o ?? left;
  if (!shop) return null;
  return (
    <span className="help shop-line" title={left ? t("shop.notCounted") : undefined}>
      {shop.url ? link(shop.url, shop.shop, t("shop.openLabel", { shop: shop.shop, item: name })) : shop.shop}
      {left && <> ·{"\u00a0"}{formatPrice(left.price.amount, left.price.currency, lang)}</>}
      {shop.key !== null && <> ·{"\u00a0"}<KeyWords info={shop} isDlc={steamOnly} /></>}
      {shop.voucher && <> <span className="shop-part">· {t("shop.voucher", { code: shop.voucher })}</span></>}
    </span>
  );
}
