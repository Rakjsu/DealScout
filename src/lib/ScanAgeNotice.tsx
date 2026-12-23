import { useState } from "react";
import { useI18n } from "../i18n";
import { plural } from "./ViewControls";
import { readSnooze, saveSnooze, scanAgeDays, scanIsOld, snoozeActive } from "./scanAge";
import { useClock } from "./useClock";
import type { ScanAgeInfo } from "./useScanAge";

/**
 * Says the DLC scan is old (item 110): the checks stop warning about DLC bundles, new DLCs are
 * missing and bought ones may still be listed. Nothing here starts a scan: it is manual (the Steam
 * client must be open). On Best deals it is a quiet strip with a shortcut and a 7-day snooze; on
 * the Missing DLCs tab (`onGoTo` absent) it points at the scan button right above instead.
 */
export function ScanAgeNotice({ info, onGoTo, hidden = false }: { info: ScanAgeInfo; onGoTo?: () => void; hidden?: boolean }) {
  const { t } = useI18n();
  const now = useClock();
  const [until, setUntil] = useState(() => readSnooze(Date.now()));
  if (hidden || !scanIsOld(info.scannedAt, info.maxAge, now)) return null;
  // The snooze only exists on Best deals (the tab with the buttons).
  if (onGoTo && snoozeActive(until, now)) return null;
  const days = plural(t, scanAgeDays(info.scannedAt, now), "scanAge.dayOne", "scanAge.days");
  return (
    <p className="help scan-age">
      <span>
        {t("scanAge.text", { days })}
        {info.cheaperPct > 0 && <> {t("scanAge.paused")}</>}
        {!onGoTo && <> {t("scanAge.action")}</>}
      </span>
      {onGoTo && (
        <span className="scan-age-actions">
          <button className="link" onClick={onGoTo}>{t("scanAge.go")}</button>
          <button className="link" onClick={() => setUntil(saveSnooze(Date.now()))} title={t("scanAge.snoozeHelp")}>{t("scanAge.snooze")}</button>
        </span>
      )}
    </p>
  );
}
