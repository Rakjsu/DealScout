import type { AppDetails } from "./api";
import { releaseText } from "./format";
import { useI18n } from "../i18n";

/** "Pre-order" badge with the release date, for an unreleased item that is already for sale. */
export function ReleaseBadge({ d }: { d: AppDetails }) {
  const { t, lang } = useI18n();
  if (!d.comingSoon || !d.price) return null;
  const when = releaseText(d.release, lang, t);
  return <span className="badge" title={when || undefined}>{t("release.preorder")}{when ? ` · ${when}` : ""}</span>;
}
