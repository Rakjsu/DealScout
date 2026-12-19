import { useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, errorText, type AppDetails } from "../lib/api";
import { PriceCells } from "../lib/PriceCell";
import { steamLanguage, useI18n } from "../i18n";

export default function Wishlist() {
  const { t, lang } = useI18n();
  const [items, setItems] = useState<AppDetails[] | null>(null);
  const [loading, setLoading] = useState(false);
  const [err, setErr] = useState("");

  async function load() {
    setLoading(true); setErr("");
    try { setItems(await api.getWishlist(steamLanguage(lang))); }
    catch (e) { setErr(errorText(e, t)); }
    finally { setLoading(false); }
  }

  return (
    <section>
      <button onClick={load} disabled={loading}>{t("wishlist.load")}</button>
      {err && <p className="error">{err}</p>}
      {items && items.length === 0 && <p>{t("wishlist.empty")}</p>}
      {items && items.length > 0 && (
        <table>
          <thead><tr><th>{t("col.item")}</th><th>{t("col.price")}</th><th>{t("col.discount")}</th><th /></tr></thead>
          <tbody>
            {items.map((d) => (
              <tr key={d.appid}>
                <td>{d.name}</td>
                <PriceCells d={d} />
                <td><button onClick={() => openUrl("https://store.steampowered.com/app/" + d.appid)}>{t("action.openStore")}</button></td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </section>
  );
}
