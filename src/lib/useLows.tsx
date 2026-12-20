import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { historyLows, type HistoryLow, type LowMark } from "./compare";
import { useI18n } from "../i18n";

/** Cached historical lows, reloaded after a price check and when `refreshKey` changes. */
export function useLows(refreshKey: unknown): Map<number, HistoryLow> {
  const [lows, setLows] = useState<Map<number, HistoryLow>>(new Map());
  const load = () =>
    historyLows()
      .then((r) => setLows(new Map(Object.entries(r).map(([k, v]) => [Number(k), v]))))
      .catch(() => {});
  useEffect(() => { load(); }, [refreshKey]);
  useEffect(() => {
    const off = listen("watch-updated", () => { load(); });
    return () => { off.then((f) => f()); };
  }, []);
  return lows;
}

export function LowBadge({ mark }: { mark: LowMark }) {
  const { t } = useI18n();
  if (!mark) return null;
  return (
    <span className={mark === "low" ? "badge low" : "badge near"} title={t("low.help")}>
      {t(mark === "low" ? "low.at" : "low.near")}
    </span>
  );
}
