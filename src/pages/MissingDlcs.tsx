import { useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { listen } from "@tauri-apps/api/event";
import { api, errorText, type MissingDlc } from "../lib/api";
import { PriceCells } from "../lib/PriceCell";
import { steamLanguage, useI18n } from "../i18n";

export default function MissingDlcs() {
  const { t, lang } = useI18n();
  const [items, setItems] = useState<MissingDlc[] | null>(null);
  const [scanning, setScanning] = useState(false);
  const [progress, setProgress] = useState<{ done: number; total: number } | null>(null);
  const [err, setErr] = useState("");

  useEffect(() => {
    const un = listen<{ done: number; total: number }>("scan-progress", (e) => setProgress(e.payload));
    return () => { un.then((f) => f()); };
  }, []);

  async function scan() {
    setScanning(true); setErr(""); setProgress(null);
    try { setItems(await api.scanMissingDlcs(steamLanguage(lang))); }
    catch (e) { setErr(errorText(e, t)); }
    finally { setScanning(false); }
  }

  const groups = new Map<string, MissingDlc[]>();
  for (const m of items ?? []) groups.set(m.gameName, [...(groups.get(m.gameName) ?? []), m]);
  const sorted = [...groups.entries()].sort(([a], [b]) => a.localeCompare(b, lang));

  return (
    <section>
      <button onClick={scan} disabled={scanning}>{t("dlc.scan")}</button>
      {scanning && progress && <p>{t("scan.progress", { done: progress.done, total: progress.total })}</p>}
      {err && <p className="error">{err}</p>}
      {items && items.length === 0 && <p>{t("dlc.empty")}</p>}
      {sorted.map(([game, list]) => (
        <div key={game}>
          <h3>{game}</h3>
          <table>
            <thead><tr><th>{t("col.item")}</th><th>{t("col.price")}</th><th>{t("col.discount")}</th><th /></tr></thead>
            <tbody>
              {list.map((m) => (
                <tr key={m.dlc.appid}>
                  <td>{m.dlc.name}</td>
                  <PriceCells d={m.dlc} />
                  <td><button onClick={() => openUrl("https://store.steampowered.com/app/" + m.dlc.appid)}>{t("action.openStore")}</button></td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ))}
    </section>
  );
}
