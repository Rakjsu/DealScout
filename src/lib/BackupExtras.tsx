import { useEffect, useRef, useState } from "react";
import { api, type BackupStatus, type RestoreItem, type RestoreList, type RestoreOutcome } from "./api";
import { formatMegabytes, formatWhen } from "./format";
import { LiveStatus } from "./LiveStatus";
import { useI18n } from "../i18n";
import type { TranslationKey } from "../i18n/en";

/** A backup older than this makes the first price check after restoring a quiet one (see the Rust side). */
export const QUIET_AFTER_SECS = 86_400;

export const outcomeKey = (o: Exclude<RestoreOutcome, "started">): TranslationKey => `backup.restore.out.${o}`;

/**
 * The second backup folder and the restore list, inside the Backup card. The front end only holds
 * ids: the folder picker opens from the Rust side and the restore takes an id from the list.
 */
export function BackupExtras({ backup, onStatus }: { backup: BackupStatus; onStatus: (s: BackupStatus) => void }) {
  const { t, lang } = useI18n();
  const [msg, setMsg] = useState("");
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const [list, setList] = useState<RestoreList | null>(null);
  const [open, setOpen] = useState(false);
  const [loading, setLoading] = useState(false);
  const [chosen, setChosen] = useState<RestoreItem | null>(null);
  const [working, setWorking] = useState(false);
  const m = backup.mirror;
  const confirmRef = useRef<HTMLElement>(null);
  const pickedFrom = useRef<HTMLButtonElement | null>(null);
  // The confirmation opens below a scrolling list: move the focus to it so a keyboard or screen
  // reader user lands on what is being replaced, and give it back to the row on cancel.
  useEffect(() => { if (chosen) confirmRef.current?.focus(); }, [chosen]);
  function cancelChoice() { setChosen(null); pickedFrom.current?.focus(); }

  async function choose() {
    setMsg(""); setErr(""); setBusy(true);
    try {
      const r = await api.chooseBackupMirror();
      onStatus(r.status);
      if (r.result === "chosen") setMsg(t("backup.mirror.chosen"));
      else if (r.result === "rejected" && r.reason) setErr(t(`backup.mirror.reject.${r.reason}`));
    } catch { setErr(t("backup.mirror.error")); }
    setBusy(false);
  }
  async function stop() {
    setMsg(""); setErr(""); setBusy(true);
    try { onStatus(await api.stopBackupMirror()); setMsg(t("backup.mirror.stopped")); }
    catch { setErr(t("backup.mirror.error")); }
    setBusy(false);
  }
  async function toggleList() {
    setMsg(""); setErr(""); setChosen(null);
    if (open) { setOpen(false); return; }
    setOpen(true); setLoading(true); setList(null);
    try { setList(await api.listRestorePoints()); } catch { setErr(t("backup.restore.listFailed")); }
    setLoading(false);
  }
  async function restore(item: RestoreItem) {
    setMsg(""); setErr(""); setWorking(true);
    try {
      const o = await api.restoreBackup(item.id);
      if (o === "started") { setMsg(t("backup.restore.working")); return; }
      setErr(t(outcomeKey(o))); setChosen(null);
    } catch { setErr(t("backup.restore.out.failed")); setChosen(null); }
    setWorking(false);
  }

  const where = (i: RestoreItem) => i.origin === "other" ? t("backup.restore.where.other", { pc: (i.pc ?? "").replace(/^DealScout - /, "") }) : t(`backup.restore.where.${i.origin}`);
  const quietNeeded = (i: RestoreItem) => Date.now() / 1000 - i.at > QUIET_AFTER_SECS;

  return (
    <>
      <h3 className="sub">{t("backup.mirror.title")}</h3>
      <p className="help">{t("backup.mirror.help", { folder: m.folder })}</p>
      {m.dir ? (
        <>
          <p className="mirror-dir"><span>{t("backup.mirror.on", { dir: "" })}</span><code>{m.dir}</code></p>
          {m.failedAt ? <p className="error" role="alert">{t("backup.mirror.failed", { when: formatWhen(m.failedAt, lang) })}</p>
            : m.lastOk ? <p className="help">{t("backup.mirror.lastOk", { when: formatWhen(m.lastOk, lang) })}</p> : null}
        </>
      ) : <p className="help">{t("backup.mirror.off")}</p>}
      <div className="button-row">
        <button onClick={choose} disabled={busy} aria-busy={busy}>{m.dir ? t("backup.mirror.change") : t("backup.mirror.choose")}</button>
        {m.dir && <button onClick={stop} disabled={busy}>{t("backup.mirror.stop")}</button>}
      </div>
      <h3 className="sub">{t("backup.restore.heading")}</h3>
      <div className="button-row">
        <button onClick={toggleList} aria-expanded={open} aria-controls="restore-list">{open ? t("backup.restore.close") : t("backup.restore.open")}</button>
      </div>
      {open && (
        <div id="restore-list" className="restore-box">
          <h3 className="sub">{t("backup.restore.title")}</h3>
          {loading && <p className="help">{t("backup.restore.loading")}</p>}
          {list?.mirrorUnavailable && <p className="help">{t("backup.restore.mirrorDown")}</p>}
          {list && list.items.length === 0 && <p className="help">{t("backup.restore.empty")}</p>}
          {list && list.items.length > 0 && (
            <ul className="restore-list">
              {list.items.map((i) => (
                <li key={i.id} className={i.state === "ok" ? "" : "unusable"}>
                  <span className="when">{formatWhen(i.at, lang)}</span>
                  <span className="kind">{t(`backup.restore.kind.${i.kind}`)}</span>
                  <span className="where">{where(i)}</span>
                  <span className="size">{formatMegabytes(i.bytes, lang)}</span>
                  <span className="tag">{i.state === "ok" ? "" : i.state === "damaged" ? t("backup.restore.damaged") : t("backup.restore.newer")}</span>
                  <button onClick={(e) => { setErr(""); pickedFrom.current = e.currentTarget; setChosen(i); }} disabled={i.state !== "ok" || working}
                    aria-label={t("backup.restore.pickFor", { when: formatWhen(i.at, lang), kind: t(`backup.restore.kind.${i.kind}`), where: where(i) })}>{t("backup.restore.pick")}</button>
                </li>
              ))}
            </ul>
          )}
          {chosen && (
            <div className="restore-confirm" role="alertdialog" aria-labelledby="restore-confirm-title" aria-describedby="restore-confirm-text">
              <strong id="restore-confirm-title" ref={confirmRef} tabIndex={-1}>{t("backup.restore.confirmTitle", { when: formatWhen(chosen.at, lang) })}</strong>
              <p id="restore-confirm-text">{t("backup.restore.confirm")}{quietNeeded(chosen) ? " " + t("backup.restore.quiet") : ""}</p>
              <div className="button-row">
                <button className="primary" onClick={() => restore(chosen)} disabled={working} aria-busy={working}>{t("backup.restore.yes")}</button>
                <button onClick={cancelChoice} disabled={working}>{t("backup.restore.cancel")}</button>
              </div>
            </div>
          )}
        </div>
      )}
      <LiveStatus block className="ok" text={msg} />
      {err && <p className="error" role="alert">{err}</p>}
    </>
  );
}
