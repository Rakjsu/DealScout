import { useEffect, useState } from "react";
import { api, type BackupNotice } from "./lib/api";
import { formatWhen } from "./lib/format";
import { useI18n } from "./i18n";
import Wishlist from "./pages/Wishlist";
import MissingDlcs from "./pages/MissingDlcs";
import Settings from "./pages/Settings";
import Offers from "./pages/Offers";
import Deals from "./pages/Deals";
import { listen } from "@tauri-apps/api/event";
import { sendNotification } from "@tauri-apps/plugin-notification";
import { alertNotification, checkResultText, type Alert, type CheckSummary } from "./lib/alerts";
import { errorText } from "./lib/api";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { scanDoneNotification } from "./lib/scanNotice";
import { alertsExtra, sanitizeOpenTarget } from "./lib/openTarget";
import { stalledNotification } from "./lib/stalledNotice";
import { trayTooltip } from "./lib/trayTooltip";
import { useUpdater } from "./lib/useUpdater";
import { useSaleReminders } from "./lib/useSaleReminders";
import "./styles.css";

type Tab = "deals" | "wishlist" | "missingDlcs" | "offers" | "settings";

export default function App() {
  const { t, lang } = useI18n();
  const [tab, setTab] = useState<Tab>("deals");
  // Bumped when the account or region is saved: the lists remount and drop the old data.
  const [generation, setGeneration] = useState(0);
  // Set when the first SteamID is saved: the wishlist then loads at once.
  const [firstSetup, setFirstSetup] = useState(false);
  // A notification click on one item: Offers scrolls to it. `n` makes a repeated click count again.
  const [focus, setFocus] = useState<{ appid: number; n: number } | null>(null);

  // Seasonal-sale reminders (item 80): a timer in this (possibly hidden) window.
  useSaleReminders(t, lang);

  // Self-update (item 74): checks by itself, installs only on the user's click.
  const updater = useUpdater({ title: (v) => t("update.notify.title", { version: v }), body: () => t("update.notify.body") });

  // Shown once when the database was found damaged at start and was restored or reset (item 72).
  const [backupNotice, setBackupNotice] = useState<BackupNotice | null>(null);
  useEffect(() => { api.getBackupStatus().then((s) => setBackupNotice(s.notice)).catch(() => {}); }, []);
  const dismissBackupNotice = () => { setBackupNotice(null); api.dismissBackupNotice().catch(() => {}); };

  useEffect(() => {
    // First run: no SteamID yet, so send the user to Settings.
    api.getSettings().then((s) => { if (!s.steamId) setTab("settings"); }).catch(() => {});
  }, []);

  // Clicking a notification shows the window (Rust) and comes here to pick the place. The click may
  // have come before this listener existed, so the pending one is also asked for on start.
  useEffect(() => {
    const go = (raw: unknown) => {
      const target = sanitizeOpenTarget(raw);
      if (!target.tab) return;
      setTab(target.tab);
      setFocus(target.tab === "offers" && target.appid ? { appid: target.appid, n: Date.now() } : null);
    };
    const off = listen<unknown>("notification-open", (e) => {
      go(e.payload);
      api.takePendingOpen().catch(() => {}); // delivered: do not apply it again on a later start
    });
    // Not gated on cleanup: under StrictMode the first run consumes the target, the second gets null.
    api.takePendingOpen().then((p) => { if (p) go(p); }).catch(() => {});
    return () => { off.then((f) => f()); };
  }, []);

  // Tray menu in the current language (the tray exists before the UI loads).
  useEffect(() => {
    api.setTrayLabels(t("tray.open"), t("tray.offers"), t("tray.check"), t("tray.quit")).catch(() => {});
  }, [lang]);

  // Tray tooltip with the last check's counts (item 83): built here in the UI language, since the
  // hidden window still runs this code. Refreshed on start, on a language change and after each check.
  useEffect(() => {
    const refresh = () => api.getWatch()
      .then((w) => api.setTrayTooltip(trayTooltip(w.last, t, lang, Date.now())))
      .catch(() => {});
    refresh();
    const off = listen("watch-updated", refresh);
    return () => { off.then((f) => f()); };
  }, [lang]);

  // The background check reports here; the text is built in the UI language.
  useEffect(() => {
    const off = listen<Alert[]>("price-alerts", (e) => {
      const n = alertNotification(e.payload, t, lang);
      if (n) sendNotification({ ...n, extra: alertsExtra(e.payload) });
    });
    // Checks have been failing for a while (item 89): one notice per episode, a click opens Settings.
    const offStalled = listen<number>("check-stalled", (e) => {
      const n = stalledNotification(e.payload, t, lang);
      if (n) sendNotification(n);
    });
    // "Check now" from the tray: always answer, since the window may be hidden.
    const offTray = listen<{ summary?: CheckSummary; notified?: boolean; error?: unknown }>("tray-check-done", (e) => {
      const { summary, notified, error } = e.payload;
      if (notified) return;
      const body = summary ? checkResultText(summary, t) : errorText(error, t);
      sendNotification({ title: "DealScout", body, extra: alertsExtra(summary?.alerts ?? []) });
    });
    // A DLC scan ended while the window is hidden or unfocused (and notifications are on).
    const offScan = listen<{ cancelled?: boolean }>("scan-done", async (e) => {
      if (e.payload?.cancelled) return;
      try {
        const win = getCurrentWindow();
        const [visible, focused] = await Promise.all([win.isVisible(), win.isFocused()]);
        if (visible && focused) return;
        const watch = await api.getWatch();
        if (!watch.notify) return;
        let n;
        try { n = scanDoneNotification({ result: await api.lastScan() }, t); }
        catch (err) { n = scanDoneNotification({ result: null, errorMessage: errorText(err, t) }, t); }
        sendNotification({ ...n, extra: { tab: "missingDlcs" } });
      } catch { /* no notification is better than a broken listener */ }
    });
    return () => { off.then((f) => f()); offStalled.then((f) => f()); offTray.then((f) => f()); offScan.then((f) => f()); };
  }, [lang]);

  const tabs: { id: Tab; label: string }[] = [
    { id: "deals", label: t("tab.deals") },
    { id: "wishlist", label: t("tab.wishlist") },
    { id: "missingDlcs", label: t("tab.missingDlcs") },
    { id: "offers", label: t("tab.offers") },
    { id: "settings", label: t("tab.settings") },
  ];

  // Arrow keys move between tabs (roving tabindex), Home/End jump to the ends.
  const onTabKey = (e: React.KeyboardEvent) => {
    const i = tabs.findIndex((x) => x.id === tab);
    let n = -1;
    if (e.key === "ArrowRight") n = (i + 1) % tabs.length;
    else if (e.key === "ArrowLeft") n = (i - 1 + tabs.length) % tabs.length;
    else if (e.key === "Home") n = 0;
    else if (e.key === "End") n = tabs.length - 1;
    if (n < 0) return;
    e.preventDefault();
    setTab(tabs[n].id);
    document.getElementById("tab-" + tabs[n].id)?.focus();
  };

  // A narrow window may scroll the tab row: the active tab is always brought into view.
  useEffect(() => { document.getElementById("tab-" + tab)?.scrollIntoView({ block: "nearest", inline: "nearest" }); }, [tab]);

  // The page title of each tab (read by screen readers, not shown: the tab itself is the visible title).
  const title = (id: Tab) => <h1 className="sr-only">{tabs.find((x) => x.id === id)!.label}</h1>;
  const panel = (id: Tab) => ({ id: "panel-" + id, role: "tabpanel" as const, "aria-labelledby": "tab-" + id, hidden: tab !== id });

  return (
    <>
      <header className="app-header">
        <div className="app-header-inner">
          <div className="brand"><img src="/icon.svg" alt="" width={28} height={28} /><span className="brand-name">DealScout</span></div>
          <nav aria-label="DealScout">
            <div className="tabs" role="tablist" onKeyDown={onTabKey}>
              {tabs.map((x) => (
                <button
                  key={x.id} id={"tab-" + x.id} role="tab" aria-selected={tab === x.id} aria-controls={"panel-" + x.id}
                  tabIndex={tab === x.id ? 0 : -1} className={"tab" + (tab === x.id ? " active" : "")}
                  onClick={() => setTab(x.id)}
                >{x.label}</button>
              ))}
            </div>
          </nav>
        </div>
      </header>
    <main className="app">
      {backupNotice && (
        <div className="notice-banner" role="alert">
          <span>{backupNotice.kind === "restored"
            ? t("backup.notice.restored", { when: formatWhen(backupNotice.at, lang) })
            : backupNotice.kind === "restoredByUser"
            ? t("backup.notice.restoredByUser", { when: formatWhen(backupNotice.at, lang) })
            : backupNotice.kind === "restoreFailed"
            ? t("backup.notice.restoreFailed")
            : t("backup.notice.reset")}</span>
          <button onClick={dismissBackupNotice}>{t("backup.dismiss")}</button>
        </div>
      )}
      {(updater.available || updater.error === "install" || updater.error === "backup") && tab !== "settings" && (
        <div className="update-banner" role={updater.error === "install" || updater.error === "backup" ? "alert" : "status"}>
          <span>{updater.backingUp ? t("update.backingUp")
            : updater.installing
            ? (updater.percent === null ? t("update.downloadingUnknown") : t("update.downloading", { percent: updater.percent }))
            : updater.error === "install" ? t("update.installFailed")
            : updater.error === "backup" ? t("update.backupFailedBanner")
            : t("update.banner", { version: updater.available?.version ?? "" })}</span>
          <button onClick={() => setTab("settings")}>{t("update.banner.settings")}</button>
        </div>
      )}
      {/* The lists stay mounted while hidden, so switching tabs keeps them (and their comparisons). */}
      <div {...panel("wishlist")}>{title("wishlist")}<Wishlist key={generation} autoLoad={firstSetup} /></div>
      <div {...panel("missingDlcs")}>{title("missingDlcs")}<MissingDlcs key={generation} /></div>
      <div {...panel("deals")}>{title("deals")}{tab === "deals" && <Deals key={generation} onGoTo={setTab} />}</div>
      <div {...panel("offers")}>{title("offers")}{tab === "offers" && <Offers focus={focus} onHandled={() => setFocus(null)} />}</div>
      <div {...panel("settings")}>{title("settings")}{tab === "settings" && <Settings updater={updater} onSaved={(first) => {
        setGeneration((g) => g + 1);
        // Only the very first save loads the wishlist on its own; later saves wait for the button.
        setFirstSetup(first);
        if (first) setTab("wishlist");
      }} />}</div>
    </main>
    </>
  );
}
