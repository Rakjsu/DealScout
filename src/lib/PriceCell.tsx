import type { AppDetails } from "./api";
import { formatPrice, releaseText } from "./format";
import { useI18n } from "../i18n";
import { isFreeNow } from "./freeNow";

export function priceText(d: AppDetails, t: ReturnType<typeof useI18n>["t"], lang: string): string {
  if (d.isFree) return t("price.free");
  if (!d.price) return t("price.unavailable");
  return formatPrice(d.price.final, d.price.currency, lang);
}

export function PriceCells({ d }: { d: AppDetails }) {
  const { t, lang } = useI18n();
  if (d.comingSoon && !d.price) {
    const soon = t("release.soon");
    const when = releaseText(d.release, lang, t);
    return (
      <>
        <td className="num price"><span className="badge">{soon}</span>{when && when !== soon && <div className="help">{when}</div>}</td>
        <td className="num" />
      </>
    );
  }
  return (
    <>
      <td className="num price">{isFreeNow(d) && <span className="badge free" title={t("free.badge.help")}>{t("free.badge")}</span>}{priceText(d, t, lang)}</td>
      <td className="num">{d.price && d.price.discountPercent > 0 ? <span className="disc">{`-${d.price.discountPercent}%`}</span> : ""}</td>
    </>
  );
}
