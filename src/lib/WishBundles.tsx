import { useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { useI18n } from "../i18n";
import type { WishBundle } from "./api";
import { formatPrice } from "./format";
import { bundleUrl, maxSaving } from "./wishBundleList";
import { plural } from "./ViewControls";

/** Item names shown per bundle before "and N more" (some bundles hold dozens of wishlist items). */
export const NAMES_SHOWN = 5;

/**
 * One line "N bundles save up to X" over the wishlist table (item 95); opens the list of official
 * Steam bundles that cost less than buying the wishlist items in them separately. Not drawn
 * without bundles. `focus` scrolls to one bundle (the "in bundle" badge of an item).
 */
export function WishBundles({ bundles, open, onToggle, nameOf, focus }: {
  bundles: WishBundle[]; open: boolean; onToggle: () => void; nameOf: (appid: number) => string; focus: { id: number; n: number } | null;
}) {
  const { t, lang } = useI18n();
  useEffect(() => {
    if (!open || focus == null) return;
    const el = document.getElementById("wish-bundle-" + focus.id);
    el?.scrollIntoView({ block: "nearest" });
    el?.focus({ preventScroll: true });
  }, [open, focus]);
  // Bundles whose whole list of items was asked for.
  const [full, setFull] = useState<ReadonlySet<number>>(new Set());
  if (bundles.length === 0) return null;
  const money = (c: number, b: WishBundle) => formatPrice(c, b.currency, lang);
  const top = bundles[0];
  return (
    <div className="wish-bundles">
      <button type="button" className="link wb-strip" aria-expanded={open} aria-controls="wish-bundles-list" onClick={onToggle}>
        <span aria-hidden="true">{open ? "▾" : "▸"}</span>{" "}
        {t(bundles.length === 1 ? "wishBundles.strip1" : "wishBundles.strip", { n: bundles.length, saving: money(maxSaving(bundles), top) })}
      </button>
      {open && (
        <div id="wish-bundles-list" className="wb-list">
          <p className="help">{t("dlc.bundleApprox")}</p>
          <ul>
            {bundles.map((b) => (
              <li key={b.bundleid} id={"wish-bundle-" + b.bundleid} tabIndex={-1} className={b.bundleid === focus?.id ? "wb-focus" : undefined}>
                <div className="wb-main">
                  <strong>{b.name}</strong>
                  <span className="help wb-items"> · {(full.has(b.bundleid) ? b.wanted : b.wanted.slice(0, NAMES_SHOWN)).map(nameOf).join(", ")}</span>
                  {b.wanted.length > NAMES_SHOWN && !full.has(b.bundleid) && (
                    <>{" "}<button type="button" className="link" onClick={() => setFull((s) => new Set(s).add(b.bundleid))} aria-label={`${plural(t, b.wanted.length - NAMES_SHOWN, "wishBundles.moreItems1", "wishBundles.moreItems")}: ${b.name}`}>{plural(t, b.wanted.length - NAMES_SHOWN, "wishBundles.moreItems1", "wishBundles.moreItems")}</button></>
                  )}
                </div>
                <div className="help wb-sub">
                  {t("wishBundles.row", { separate: money(b.separate, b), paid: money(b.paid, b), saving: money(b.saving, b), pct: b.savingPct })}
                  {b.extra > 0 && plural(t, b.extra, "wishBundles.extra1", "wishBundles.extra")}
                  {b.wholeOnly && t("wishBundles.whole")}
                  {" "}
                  <button type="button" className="link" onClick={() => openUrl(bundleUrl(b.bundleid))} aria-label={`${t("dlc.bundleLink")}: ${b.name}`}>{t("dlc.bundleLink")}</button>
                </div>
              </li>
            ))}
          </ul>
        </div>
      )}
    </div>
  );
}
