import { useEffect, useMemo, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, errorText, type AppDetails } from "../lib/api";
import { PriceCells } from "../lib/PriceCell";
import { discountOf, loadPref, savePref, sortItems, type SortKey } from "../lib/dlcView";
import { DiscountSelect, SortSelect, isSortKey, plural } from "../lib/ViewControls";
import { steamLanguage, useI18n } from "../i18n";

const VIEW_KEY = "dealscout_wishlist_view";

export default function Wishlist() {
  const { t, lang } = useI18n();
  const [items, setItems] = useState<AppDetails[] | null>(null);
  const [failed, setFailed] = useState(0);
  const [loading, setLoading] = useState(false);
  const [err, setErr] = useState("");
  const [view, setView] = useState(() => {
    const v = loadPref(VIEW_KEY, { sort: "discount" as SortKey, minDiscount: 0 });
    return { ...v, sort: isSortKey(v.sort) ? v.sort : ("discount" as SortKey) };
  });
  useEffect(() => savePref(VIEW_KEY, view), [view]);

  async function load() {
    setLoading(true); setErr(""); setFailed(0);
    try {
      const r = await api.getWishlist(steamLanguage(lang));
      setItems(r.items); setFailed(r.failed);
    }
    catch (e) { setErr(errorText(e, t)); }
    finally { setLoading(false); }
  }

  const shown = useMemo(
    () => sortItems((items ?? []).filter((d) => view.minDiscount === 0 || discountOf(d) >= view.minDiscount), view.sort, lang),
    [items, view, lang],
  );

  return (
    <section>
      <button onClick={load} disabled={loading}>{t("wishlist.load")}</button>
      {err && <p className="error">{err}</p>}
      {!loading && failed > 0 && (
        <p className="error">
          {plural(t, failed, "scan.failedOne", "scan.failed")}{" "}
          <button className="link" onClick={load}>{t("action.retry")}</button>
        </p>
      )}
      {items && items.length === 0 && <p>{t("wishlist.empty")}</p>}
      {items && items.length > 0 && (
        <>
          <div className="controls">
            <SortSelect value={view.sort} onChange={(sort) => setView((v) => ({ ...v, sort }))} />
            <DiscountSelect value={view.minDiscount} onChange={(minDiscount) => setView((v) => ({ ...v, minDiscount }))} />
          </div>
          {items.length > shown.length && <p className="help">{plural(t, items.length - shown.length, "dlc.filteredOutOne", "dlc.filteredOut")}</p>}
          {shown.length === 0 && <p>{t("filter.noMatch")}</p>}
          {shown.length > 0 && (
            <table>
              <thead><tr><th>{t("col.item")}</th><th>{t("col.price")}</th><th>{t("col.discount")}</th><th /></tr></thead>
              <tbody>
                {shown.map((d) => (
                  <tr key={d.appid}>
                    <td>{d.name}</td>
                    <PriceCells d={d} />
                    <td><button onClick={() => openUrl("https://store.steampowered.com/app/" + d.appid)}>{t("action.openStore")}</button></td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </>
      )}
    </section>
  );
}
