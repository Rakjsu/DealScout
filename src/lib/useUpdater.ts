import { useCallback, useEffect, useRef, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { sendNotification } from "@tauri-apps/plugin-notification";
import type { Update } from "@tauri-apps/plugin-updater";
import { api } from "./api";
import { FIRST_CHECK_DELAY_MS, TICK_MS, progressPercent, readLastNotified, saveLastNotified, shortNotes, shouldCheck, shouldNotifyVersion } from "./updater";

export type UpdaterState = {
  /** null until the backend answered. false: no real signing key yet, so updates are off. */
  enabled: boolean | null;
  version: string;
  checking: boolean;
  /** An update was found (never installed without the user's click). */
  available: { version: string; notes: string } | null;
  /** Last manual or periodic check finished without an update. */
  upToDate: boolean;
  /** 0..100 while downloading, null when not downloading or the size is unknown. */
  percent: number | null;
  installing: boolean;
  /** The database backup that comes before the download is running. */
  backingUp: boolean;
  /** i18n-free error marker; the UI translates it. "backup": nothing was installed because the backup failed. */
  error: "check" | "install" | "backup" | null;
  checkNow: () => Promise<void>;
  /** Backs up the database, then downloads and installs. Ignores its arguments, so it is safe as an onClick handler. */
  install: () => Promise<void>;
  /** Installs without a backup (offered after the backup failed). */
  installAnyway: () => Promise<void>;
};

/**
 * Owns the whole update flow: a first check a little after start, then one every 24 h (hourly tick + shouldCheck) while the app
 * runs in the tray; a manual check; and the user-triggered download + install + relaunch.
 * Errors (no network, ...) are only logged on the periodic path and retried at the next tick.
 */
export function useUpdater(notify: { title: (v: string) => string; body: (v: string) => string }): UpdaterState {
  const [enabled, setEnabled] = useState<boolean | null>(null);
  const [version, setVersion] = useState("");
  const [checking, setChecking] = useState(false);
  const [available, setAvailable] = useState<UpdaterState["available"]>(null);
  const [upToDate, setUpToDate] = useState(false);
  const [percent, setPercent] = useState<number | null>(null);
  const [installing, setInstalling] = useState(false);
  const [backingUp, setBackingUp] = useState(false);
  const [error, setError] = useState<UpdaterState["error"]>(null);
  const update = useRef<Update | null>(null);
  const busy = useRef(false);
  const lastNotified = useRef<string | null>(readLastNotified());
  const lastCheckAt = useRef<number | null>(null);
  const notifyRef = useRef(notify);
  notifyRef.current = notify;

  const check = useCallback(async (manual: boolean) => {
    if (busy.current) return;
    busy.current = true;
    lastCheckAt.current = Date.now();
    setChecking(true);
    if (manual) { setError(null); setUpToDate(false); }
    try {
      const { check: checkUpdate } = await import("@tauri-apps/plugin-updater");
      const found = await checkUpdate();
      if (!found) { update.current = null; setAvailable(null); setUpToDate(true); setError(null); return; }
      update.current = found;
      setAvailable({ version: found.version, notes: shortNotes(found.body) });
      setUpToDate(false);
      setError(null);
      if (shouldNotifyVersion(found.version, lastNotified.current)) {
        lastNotified.current = found.version;
        saveLastNotified(found.version);
        try {
          if ((await api.getWatch()).notify) {
            sendNotification({ title: notifyRef.current.title(found.version), body: notifyRef.current.body(found.version), extra: { tab: "settings" } });
          }
        } catch { /* the in-app notice is enough */ }
      }
    } catch (e) {
      console.warn("update check failed", e);
      if (manual) setError("check");
    } finally {
      busy.current = false;
      setChecking(false);
    }
  }, []);

  useEffect(() => {
    let cancelled = false;
    let first: ReturnType<typeof setTimeout> | undefined;
    let every: ReturnType<typeof setInterval> | undefined;
    getVersion().then((v) => { if (!cancelled) setVersion(v); }).catch(() => {});
    api.updaterEnabled().then((on) => {
      if (cancelled) return;
      setEnabled(on);
      if (!on) return;
      first = setTimeout(() => { void check(false); }, FIRST_CHECK_DELAY_MS);
      every = setInterval(() => { if (shouldCheck(true, lastCheckAt.current, Date.now())) void check(false); }, TICK_MS);
    }).catch(() => { if (!cancelled) setEnabled(false); });
    return () => { cancelled = true; clearTimeout(first); clearInterval(every); };
  }, [check]);

  // The Windows installer may close the app before relaunch, so the backup must be done before the download starts.
  const runInstall = useCallback(async (skipBackup: boolean) => {
    const u = update.current;
    if (!u || busy.current) return;
    busy.current = true;
    setInstalling(true);
    setError(null);
    setPercent(null);
    if (!skipBackup) {
      setBackingUp(true);
      try {
        await api.ensureUpdateBackup();
      } catch (e) {
        console.warn("backup before the update failed", e);
        setError("backup");
        setInstalling(false);
        setBackingUp(false);
        busy.current = false;
        return;
      }
      setBackingUp(false);
    }
    try {
      let done = 0;
      let total: number | null = null;
      await u.downloadAndInstall((ev) => {
        if (ev.event === "Started") { total = ev.data.contentLength ?? null; setPercent(progressPercent(0, total)); }
        else if (ev.event === "Progress") { done += ev.data.chunkLength; setPercent(progressPercent(done, total)); }
      });
      const { relaunch } = await import("@tauri-apps/plugin-process");
      await relaunch();
    } catch (e) {
      console.warn("update install failed", e);
      setError("install");
      setInstalling(false);
      setPercent(null);
    } finally {
      busy.current = false;
    }
  }, []);

  // Never pass the click event on: it would be read as a choice.
  const install = useCallback(() => runInstall(false), [runInstall]);
  const installAnyway = useCallback(() => runInstall(true), [runInstall]);

  return { enabled, version, checking, available, upToDate, percent, installing, backingUp, error, checkNow: () => check(true), install, installAnyway };
}
