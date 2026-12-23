import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "./api";

export type ScanAgeInfo = { scannedAt: number; maxAge: number; cheaperPct: number };

/**
 * What the notice about an old DLC scan needs, from the backend: when the last scan ran, the age
 * that counts as old, and whether the "cheaper outside / bundle" alert is on. Read again when a
 * scan or a price check ends, so the notice appears and goes away without reloading the page.
 */
export function useScanAge(): ScanAgeInfo & { reload: () => Promise<void> } {
  const [info, setInfo] = useState<ScanAgeInfo>({ scannedAt: 0, maxAge: 0, cheaperPct: 0 });
  const alive = useRef(true);
  // Resolves once the read ended (also on failure), so a page can wait for fresh data.
  const reload = useCallback(() => api.getWatch()
    .then((w) => { if (alive.current) setInfo({ scannedAt: w.scannedAt ?? 0, maxAge: w.scanMaxAge ?? 0, cheaperPct: w.cheaperPct }); })
    .catch(() => {}), []);
  useEffect(() => {
    alive.current = true;
    reload();
    const offs = [listen("scan-done", reload), listen("watch-updated", reload)];
    return () => { alive.current = false; offs.forEach((o) => o.then((f) => f())); };
  }, [reload]);
  return { ...info, reload };
}
