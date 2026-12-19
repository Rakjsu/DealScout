import { useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { listen } from "@tauri-apps/api/event";
import { api, errorText, type MissingDlc, type ScanProgress } from "../lib/api";
import { PriceCells } from "../lib/PriceCell";
import { steamLanguage, useI18n } from "../i18n";

export default function MissingDlcs() {
  const { t, lang } = useI18n();
  const [items, setItems] = useState<MissingDlc[] | null>(null);
  const [scanning, setScanning] = useState(false);
  const [progress, setProgress] = useState<ScanProgress | null>(null);
  const [err, setErr] = useState("");

  // The backend owns the outcome: load the last stored result (also after a remount).
  async function loadLast() {
    setScanning(false); setProgress(null);
    try {
      const r = await api.lastScan();
      if (r) { setItems(r); setErr(""); }
    } catch (e) { setItems(null); setErr(errorText(e, t)); }
  }

  useEffect(() => {
    const unProgress = listen<ScanProgress>("scan-progress", (e) => setProgress(e.payload));
    const unDone = listen("scan-done", () => { loadLast(); });
    api.isScanning().then((r) => {
      if (!r) { loadLast(); return; }
      setScanning(true);
      // Show the scan's last progress right away; a newer event that already arrived wins.
      api.scanProgress().then((p) => { if (p) setProgress((cur) => cur ?? p); }).catch(() => {});
    }).catch(() => {});
    return () => { unProgress.then((f) => f()); unDone.then((f) => f()); };
  }, []);

  async function scan() {
    setScanning(true); setErr(""); setProgress(null);
    try { await api.scanMissingDlcs(steamLanguage(lang)); }
    catch (e) {
      setErr(errorText(e, t));
      // A scan already running elsewhere keeps the spinner; anything else ends it.
      if ((e as { kind?: string } | null)?.kind !== "scanInProgress") setScanning(false);
    }
  }

  const groups = new Map<number, { name: string; list: MissingDlc[] }>();
  for (const m of items ?? []) {
    const g = groups.get(m.gameAppid) ?? { name: m.gameName, list: [] };
    g.list.push(m);
    groups.set(m.gameAppid, g);
  }
  const sorted = [...groups.entries()].sort(([, a], [, b]) => a.name.localeCompare(b.name, lang));

  return (
    <section>
      <button onClick={scan} disabled={scanning}>{t("dlc.scan")}</button>
      {scanning && progress && <p>{t(progress.phase === "dlcs" ? "scan.progressDlcs" : "scan.progress", { done: progress.done, total: progress.total })}</p>}
      {err && <p className="error">{err}</p>}
      {items && items.length === 0 && <p>{t("dlc.empty")}</p>}
      {sorted.map(([appid, { name, list }]) => (
        <div key={appid}>
          <h3>{name}</h3>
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
