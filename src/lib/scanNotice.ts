import type { MissingDlc, ScanResult } from "./api";
import type { TranslationKey } from "../i18n/en";
import { plural } from "./ViewControls";

type T = (k: TranslationKey, p?: Record<string, string | number>) => string;

/** DLCs still worth buying (not covered, sold in the region) and the games they belong to. */
export function scanCounts(items: MissingDlc[]): { dlcs: number; games: number } {
  const open = items.filter((m) => (m.coveredBy ?? []).length === 0 && !m.dlc.regionLocked);
  return { dlcs: open.length, games: new Set(open.map((m) => m.gameAppid)).size };
}

/** Text of the "scan finished" notification: the counts, or why the scan failed. */
export function scanDoneNotification(
  outcome: { result: ScanResult | null; errorMessage?: string }, t: T,
): { title: string; body: string } {
  const title = t("scanDone.title");
  if (!outcome.result) return { title, body: t("scanDone.failedBody", { message: outcome.errorMessage ?? "" }) };
  const { dlcs, games } = scanCounts(outcome.result.items);
  return {
    title,
    body: t("scanDone.body", {
      dlcs: plural(t, dlcs, "count.dlcOne", "count.dlcs"),
      games: plural(t, games, "count.gameOne", "count.games"),
    }),
  };
}
