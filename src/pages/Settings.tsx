import { useEffect, useRef, useState, type ReactNode } from "react";
import { listen } from "@tauri-apps/api/event";
import { disable as autostartOff, enable as autostartOn, isEnabled as autostartIsOn } from "@tauri-apps/plugin-autostart";
import { formatMegabytes, formatWhen } from "../lib/format";
import type { WatchInfo } from "../lib/alerts";
import { checkResultText, summaryErrorText } from "../lib/alerts";
import { LiveStatus } from "../lib/LiveStatus";
import { BackupExtras } from "../lib/BackupExtras";
import { api, errorText, REGIONS, type BackupStatus, type CacheStatus, type KeyCheck, type KeyService } from "../lib/api";
import { isPermissionGranted, requestPermission, sendNotification } from "@tauri-apps/plugin-notification";
import { notifyState, notifyStateKey, notifyTestResult, type NotifyState } from "../lib/notifyStatus";
import { sourceErrorText } from "../lib/errors";
import { copyText } from "../lib/clipboard";
import { plural } from "../lib/ViewControls";
import { useMuted } from "../lib/useMuted";
import type { UpdaterState } from "../lib/useUpdater";
import { languages, useI18n, type LangCode } from "../i18n";
import type { TranslationKey } from "../i18n/en";
import { useExtraCost, setExtraCost } from "../lib/extraCost";
import { EXTRA_COST_MAX, EXTRA_COST_STEP } from "../lib/compare";
import { currentSectionIndex, readingLine } from "../lib/settingsIndex";

/** Section ids: the index on the left jumps to them. */
const SECTIONS = ["account", "alerts", "muted", "backup", "cache", "updates", "diag"] as const;
type Section = (typeof SECTIONS)[number];
const sectionId = (s: Section) => "set-" + s;

/** A long explanation, folded under a label that says what it is about (a real disclosure, keyboard and screen reader friendly). */
function Details({ label, children }: { label: string; children: ReactNode }) {
  return (
    <details className="hint">
      <summary>{label}</summary>
      <div className="hint-body">{children}</div>
    </details>
  );
}

/** onSaved(first): first is true when this save set the SteamID for the first time. */
export default function Settings({ onSaved, updater }: { onSaved?: (first: boolean) => void; updater: UpdaterState }) {
  const { t, lang, setLang } = useI18n();
  const [steamId, setSteamId] = useState("");
  const [region, setRegion] = useState<string>("us");
  const KEYS: KeyService[] = ["steam", "ggdeals", "itad"];
  const [keys, setKeys] = useState<Record<KeyService, string>>({ steam: "", ggdeals: "", itad: "" });
  const [has, setHas] = useState<Record<KeyService, boolean>>({ steam: false, ggdeals: false, itad: false });
  // Outcome of the last save of each key (tested, or why the test failed).
  const [checks, setChecks] = useState<Partial<Record<KeyService, KeyCheck>>>({});
  const [saving, setSaving] = useState(false);
  // Outcome of the account card's own actions (save, remove a key, Augmented Steam): shown beside them.
  const [accMsg, setAccMsg] = useState("");
  const [accErr, setAccErr] = useState("");
  // Augmented Steam (temporary, remove when the ITAD key exists — item 66)
  const [augmented, setAugmented] = useState(false);
  async function toggleAugmented(on: boolean) {
    setAccErr(""); setAccMsg("");
    try { await api.setAugmentedSteam(on); setAugmented(on); } catch (e) { setAccErr(errorText(e, t)); }
  }
  // The SteamID stored before this visit to Settings ("" on first use).
  const [savedId, setSavedId] = useState("");
  const muted = useMuted();
  const [watch, setWatch] = useState<WatchInfo | null>(null);
  const loadWatch = () => api.getWatch().then(setWatch).catch((e) => setErr(errorText(e, t)));
  // Read from the system (the login item), not from the app's settings: it is the real state.
  const [autostart, setAutostart] = useState<boolean | null>(null);
  async function toggleAutostart(on: boolean) {
    setErr(""); setMsg("");
    try {
      await (on ? autostartOn() : autostartOff());
      setAutostart(await autostartIsOn());
    } catch (e) { setErr(errorText(e, t)); }
  }
  useEffect(() => {
    autostartIsOn().then(setAutostart).catch(() => setAutostart(null));
    loadWatch();
    const refreshPerm = () => { readPerm().then(setNotifyPerm).catch(() => setNotifyPerm(null)); };
    refreshPerm();
    window.addEventListener("focus", refreshPerm);
    const off = listen("watch-updated", () => { loadWatch(); });
    return () => { off.then((f) => f()); window.removeEventListener("focus", refreshPerm); };
  }, []);

  async function saveWatch(next: Partial<Pick<WatchInfo, "intervalHours" | "notify" | "keepInTray" | "cheaperPct">>) {
    if (!watch) return;
    const w = { ...watch, ...next };
    setErr(""); setMsg("");
    try {
      await api.saveWatch(w.intervalHours, w.notify, w.keepInTray, w.cheaperPct);
      await loadWatch();
    } catch (e) { setErr(errorText(e, t)); }
  }

  async function saveRules(next: { minAlertDiscount?: number; topPriorityAlways?: number; minDlcAlertDiscount?: number | null }) {
    if (!watch) return;
    const w = { ...watch, ...next };
    setErr(""); setMsg("");
    try { await api.saveAlertRules(w.minAlertDiscount, w.topPriorityAlways, w.minDlcAlertDiscount); await loadWatch(); } catch (e) { setErr(errorText(e, t)); }
  }

  async function saveWatchSales(on: boolean) {
    setErr(""); setMsg("");
    try { await api.saveNotifySales(on); await loadWatch(); } catch (e) { setErr(errorText(e, t)); }
  }

  // Extra cost outside Steam (item 79): typed freely, saved on blur/Enter; a bad value goes back to the saved one.
  const savedExtra = useExtraCost();
  const [extraText, setExtraText] = useState(String(savedExtra));
  const [extraBad, setExtraBad] = useState(false);
  useEffect(() => { setExtraText(String(savedExtra)); setExtraBad(false); }, [savedExtra]);
  async function commitExtra() {
    const n = Number(extraText.replace(",", "."));
    if (extraText.trim() === "" || !Number.isFinite(n) || n < 0 || n > EXTRA_COST_MAX || Math.abs(n * 2 - Math.round(n * 2)) > 1e-9) {
      setExtraText(String(savedExtra));
      setExtraBad(true);
      return;
    }
    setExtraBad(false);
    if (n === savedExtra) { setExtraText(String(n)); return; }
    setErr(""); setMsg("");
    try { await setExtraCost(n); } catch (e) { setErr(errorText(e, t)); setExtraText(String(savedExtra)); }
  }

  async function checkNow() {
    setErr(""); setMsg("");
    try {
      const s = await api.checkNow();
      if (s.error) setErr(checkResultText(s, t)); else setMsg(checkResultText(s, t));
    } catch (e) { setErr(errorText(e, t)); }
    loadWatch();
  }
  const when = (secs: number) => formatWhen(secs, lang);
  const [notifyPerm, setNotifyPerm] = useState<NotifyState | null>(null);
  const [testMsg, setTestMsg] = useState<ReturnType<typeof notifyTestResult> | null>(null);
  const readPerm = async () => notifyState(await isPermissionGranted(), typeof Notification === "undefined" ? undefined : Notification.permission);
  const [testBusy, setTestBusy] = useState(false);
  async function testNotification() {
    if (testBusy) return;
    setTestBusy(true);
    setTestMsg(null);
    let state: NotifyState = "unasked";
    let failed = false;
    try {
      state = await readPerm();
      if (state !== "granted") {
        await requestPermission();
        state = await readPerm();
      }
      if (state === "granted") sendNotification({ title: "DealScout", body: t("watch.test.body") });
    } catch { failed = true; }
    setNotifyPerm(state);
    setTestMsg(notifyTestResult(state, failed));
    setTestBusy(false);
  }
  const [msg, setMsg] = useState("");
  const [err, setErr] = useState("");
  const [diagMsg, setDiagMsg] = useState("");
  const [diagErr, setDiagErr] = useState("");
  async function copyDiagnostics() {
    setDiagMsg(""); setDiagErr("");
    try {
      const ok = await copyText(await api.getDiagnostics());
      if (ok) setDiagMsg(t("diag.copied")); else setDiagErr(t("diag.copyFailed"));
    } catch (e) { setDiagErr(errorText(e, t)); }
  }
  const [backup, setBackup] = useState<BackupStatus | null>(null);
  const [backupBusy, setBackupBusy] = useState(false);
  const [backupMsg, setBackupMsg] = useState("");
  const [backupErr, setBackupErr] = useState("");
  useEffect(() => { api.getBackupStatus().then(setBackup).catch(() => {}); }, []);
  // The copy to the second folder ends on its own thread, after the command answered: read the
  // status again a few times so the card shows "last copy" or the failure without leaving the page.
  const recheckTimers = useRef<number[]>([]);
  useEffect(() => () => recheckTimers.current.forEach((id) => window.clearTimeout(id)), []);
  function recheckBackup() {
    recheckTimers.current.forEach((id) => window.clearTimeout(id));
    recheckTimers.current = [2000, 6000, 15000].map((ms) =>
      window.setTimeout(() => { api.getBackupStatus().then(setBackup).catch(() => {}); }, ms));
  }
  async function backupNow() {
    setBackupMsg(""); setBackupErr(""); setBackupBusy(true);
    try { const r = await api.backupNow(); setBackup(r.status); recheckBackup(); setBackupMsg(t(r.made ? "backup.done" : r.cleaning ? "backup.cleaning" : "backup.running")); }
    catch { setBackupErr(t("backup.failed")); }
    setBackupBusy(false);
  }
  const [cache, setCache] = useState<CacheStatus | null>(null);
  const [cacheBusy, setCacheBusy] = useState(false);
  const [cacheMsg, setCacheMsg] = useState("");
  const [cacheErr, setCacheErr] = useState("");
  useEffect(() => { api.getCacheStatus().then(setCache).catch(() => {}); }, []);
  async function cleanCache() {
    setCacheMsg(""); setCacheErr(""); setCacheBusy(true);
    try {
      const r = await api.cleanCacheNow();
      setCache(r.status);
      setCacheMsg(!r.ran ? t("cache.running") : r.removed === 1 ? t("cache.doneOne") : r.removed > 0 ? t("cache.done", { n: r.removed }) : t("cache.doneNone"));
    } catch { setCacheErr(t("cache.failed")); }
    setCacheBusy(false);
  }
  async function openBackups() {
    setBackupMsg(""); setBackupErr("");
    try { await api.openBackupDir(); } catch { setBackupErr(t("backup.openFailed")); }
  }
  async function openLog() {
    setDiagMsg(""); setDiagErr("");
    try { await api.openLogDir(); } catch { setDiagErr(t("diag.openFailed")); }
  }

  useEffect(() => {
    api.getSettings().then((s) => {
      setSteamId(s.steamId ?? "");
      setSavedId(s.steamId ?? "");
      if (s.region) setRegion(s.region);
      setHas({ steam: s.hasSteamKey, ggdeals: s.hasGgdealsKey, itad: s.hasItadKey });
      setAugmented(!!s.augmentedSteam); // item 66
    }).catch((e) => setErr(errorText(e, t)));
  }, []);

  const regionNames = new Intl.DisplayNames([lang], { type: "region" });

  /** One button for the whole account: SteamID and region first (the Steam key test needs the
   *  SteamID), then every key typed in, each tested when possible. */
  async function saveAll() {
    setAccErr(""); setAccMsg(""); setChecks({}); setSaving(true);
    try {
      const first = !savedId;
      await api.saveSettings(steamId, region);
      setSavedId(steamId.trim());
      // The account is saved from here on: the lists must be told even if a key fails below.
      let keyFailed = false;
      try {
        for (const s of KEYS) {
          if (!keys[s].trim()) continue;
          const c = await api.saveApiKey(s, keys[s]);
          setKeys((k) => ({ ...k, [s]: "" }));
          setHas((h) => ({ ...h, [s]: true }));
          setChecks((x) => ({ ...x, [s]: c }));
          keyFailed ||= !!c.error;
        }
        setAccMsg(t("settings.saved"));
      } catch (e) { keyFailed = true; setAccErr(errorText(e, t)); }
      // First setup jumps to the lists, unless a key failed and needs to be seen here.
      onSaved?.(first && !keyFailed);
    } catch (e) { setAccErr(errorText(e, t)); }
    finally { setSaving(false); }
  }

  async function removeKey(s: KeyService) {
    if (!window.confirm(t("settings.removeKeyConfirm"))) return;
    setAccErr(""); setAccMsg("");
    try {
      await api.deleteApiKey(s);
      setHas((h) => ({ ...h, [s]: false }));
      setChecks((x) => ({ ...x, [s]: undefined }));
      setAccMsg(t("settings.keyRemoved"));
    } catch (e) { setAccErr(errorText(e, t)); }
  }

  const KEY_LABEL: Record<KeyService, "settings.steamKey" | "settings.ggdealsKey" | "settings.itadKey"> =
    { steam: "settings.steamKey", ggdeals: "settings.ggdealsKey", itad: "settings.itadKey" };
  const KEY_HELP: Record<KeyService, "settings.steamKeyHelp" | "settings.ggdealsKeyHelp" | "settings.itadKeyHelp"> =
    { steam: "settings.steamKeyHelp", ggdeals: "settings.ggdealsKeyHelp", itad: "settings.itadKeyHelp" };
  function keyStatus(s: KeyService) {
    const c = checks[s];
    if (c?.error) return <p className="error" role="alert">{t("settings.keyTestFailed", { message: sourceErrorText(c.error, s, t) })}</p>;
    if (c) return <p className="help">{c.tested ? t("settings.keyWorks") : t("settings.keySaved")}</p>;
    if (has[s]) return (
      <p className="help">{t("settings.keyStored")} <button className="link" onClick={() => removeKey(s)}>{t("settings.removeKey")}</button></p>
    );
    return null;
  }

  const sectionTitle: Record<Section, string> = {
    account: t("settings.account"), alerts: t("watch.title"), muted: t("mute.title"), backup: t("backup.title"),
    cache: t("cache.title"), updates: t("update.title"), diag: t("diag.title"),
  };
  // The section being read: marked in the index (aria-current). A click wins until the reader scrolls by hand.
  const [current, setCurrent] = useState<Section>("account");
  const pinned = useRef<Section | null>(null);
  useEffect(() => {
    let raf = 0;
    const update = () => {
      raf = 0;
      if (pinned.current) return;
      const line = parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--read-line")) || 120;
      // The line slides down to the window's bottom near the end of the page, so the last sections get marked too.
      const root = document.documentElement;
      const remaining = root.scrollHeight - window.innerHeight - window.scrollY;
      const tops = SECTIONS.map((id) => document.getElementById(sectionId(id))?.getBoundingClientRect().top ?? NaN);
      setCurrent(SECTIONS[currentSectionIndex(tops, readingLine(line, window.innerHeight, remaining, window.scrollY, root.scrollHeight - window.innerHeight))]);
    };
    const onScroll = () => { if (!raf) raf = requestAnimationFrame(update); };
    const unpin = () => { pinned.current = null; };
    window.addEventListener("scroll", onScroll, { passive: true });
    window.addEventListener("resize", onScroll);
    for (const ev of ["wheel", "touchstart", "keydown"]) window.addEventListener(ev, unpin, { passive: true });
    update();
    return () => {
      window.removeEventListener("scroll", onScroll);
      window.removeEventListener("resize", onScroll);
      for (const ev of ["wheel", "touchstart", "keydown"]) window.removeEventListener(ev, unpin);
      if (raf) cancelAnimationFrame(raf);
    };
  }, []);
  // Jump to a section and put the reader's focus on its title (a plain #link would leave focus behind).
  // The card's scroll-margin keeps the title clear of the header and the sticky strips.
  function jump(e: React.MouseEvent, id: Section) {
    e.preventDefault();
    pinned.current = id;
    setCurrent(id);
    const h = document.getElementById(sectionId(id));
    h?.scrollIntoView({ block: "start" });
    h?.querySelector<HTMLElement>("h2")?.focus({ preventScroll: true });
  }
  // The strip of messages sticks under the header; the sections' scroll offset grows with it.
  const flash = !!(msg || err || muted.error);
  // A message fades on its own; an error stays until the next action.
  useEffect(() => {
    if (!msg) return;
    const id = setTimeout(() => setMsg(""), 7000);
    return () => clearTimeout(id);
  }, [msg]);
  useEffect(() => {
    if (!accMsg) return;
    const id = setTimeout(() => setAccMsg(""), 7000);
    return () => clearTimeout(id);
  }, [accMsg]);
  const heading = (id: Section) => <h2 tabIndex={-1}>{sectionTitle[id]}</h2>;
  const pctOptions = (list: number[], off: TranslationKey, one: TranslationKey) =>
    list.map((n) => <option key={n} value={n}>{n === 0 ? t(off) : t(one, { n })}</option>);

  return (
    <section className={"settings" + (flash ? " has-flash" : "")}>
      <div className="settings-layout">
      <nav className="settings-nav" aria-label={t("settings.nav")}>
        <ul>
          {SECTIONS.map((id) => <li key={id}><a href={"#" + sectionId(id)} aria-current={current === id ? "location" : undefined} onClick={(e) => jump(e, id)}>{sectionTitle[id]}</a></li>)}
        </ul>
      </nav>
      <div className="settings-body">
      {/* Messages of the sections below the account: a strip that stays under the header while the page scrolls. */}
      <div className="settings-flash">
        <LiveStatus block className="ok" text={msg} />
        {err && <p className="error" role="alert">{err}</p>}
        {muted.error && <p className="error" role="alert">{muted.error}</p>}
      </div>
      <div className="card" id={sectionId("account")}>
      {heading("account")}
      <div className="card-grid three">
        <div className="field">
          <label>
            {t("settings.language")}
            <select value={lang} onChange={(e) => setLang(e.target.value as LangCode)}>
              {languages.map((l) => <option key={l.code} value={l.code}>{l.label}</option>)}
            </select>
          </label>
        </div>
        <div className="field">
          <label>
            {t("settings.region")}
            <select value={region} onChange={(e) => setRegion(e.target.value)}>
              {REGIONS.map((c) => <option key={c} value={c}>{regionNames.of(c.toUpperCase()) ?? c}</option>)}
            </select>
          </label>
        </div>
        <div className="field">
          <label>
            {t("settings.steamId")}
            <input value={steamId} onChange={(e) => setSteamId(e.target.value)} inputMode="numeric" maxLength={17} aria-describedby="steamid-help" />
          </label>
        </div>
        <p className="help wide" id="steamid-help">{t("settings.steamIdHelp")}</p>
        {KEYS.map((s) => (
          <div key={s} className="field">
            <label>
              {t(KEY_LABEL[s])}
              <input type="password" autoComplete="off" value={keys[s]} onChange={(e) => setKeys((k) => ({ ...k, [s]: e.target.value }))} placeholder={has[s] ? "••••••••" : ""} />
            </label>
            {keyStatus(s)}
          </div>
        ))}
        <div className="wide">
          <Details label={t("settings.keysHow")}>
            {KEYS.map((s) => <p key={s} className="help"><strong>{t(KEY_LABEL[s])}:</strong> {t(KEY_HELP[s])}</p>)}
          </Details>
          {/* Augmented Steam (temporary, remove when the ITAD key exists — item 66) */}
        <div className="field wide">
          <label className="check">
            <input type="checkbox" aria-describedby="augmented-help" checked={augmented} onChange={(e) => toggleAugmented(e.target.checked)} />
            {t("settings.augmented")}
          </label>
          <Details label={t("settings.augmentedAbout")}><p className="help" id="augmented-help">{t("settings.augmentedHelp")}{has.itad && <> {t("settings.augmentedIdle")}</>}</p></Details>
        </div>
      </div>
      </div>
      <div className="card-foot">
        <button className="primary" onClick={saveAll} disabled={saving}>{saving ? t("settings.saving") : t("settings.saveAccount")}</button>
        <p className="help">{t("settings.saveNote")}</p>
      </div>
      <LiveStatus block className="ok" text={accMsg} />
      {accErr && <p className="error" role="alert">{accErr}</p>}
      </div>
      <div className="card" id={sectionId("alerts")}>
      {heading("alerts")}
      <p className="help">{t("watch.help")}</p>
      {watch && (
        <>
          <div className="switches">
            <label className="check">
              <input type="checkbox" checked={watch.notify} onChange={(e) => saveWatch({ notify: e.target.checked })} />
              {t("watch.notify")}
            </label>
            <label className="check">
              <input type="checkbox" checked={watch.keepInTray} onChange={(e) => saveWatch({ keepInTray: e.target.checked })} />
              {t("watch.keepInTray")}
            </label>
            {autostart !== null && (
              <label className="check">
                <input type="checkbox" checked={autostart} onChange={(e) => toggleAutostart(e.target.checked)} />
                {t("watch.autostart")}
              </label>
            )}
            <label className="check">
              <input type="checkbox" checked={watch.notifySales} onChange={(e) => saveWatchSales(e.target.checked)} />
              {t("watch.notifySales")}
            </label>
          </div>
          <Details label={t("watch.salesAbout")}><p className="help">{t("watch.notifySalesHelp")}</p></Details>
          <div className="button-row">
            <button onClick={checkNow} disabled={watch.running}>{t("watch.checkNow")}</button>
            <button onClick={testNotification} disabled={testBusy}>{t("watch.test.button")}</button>
          </div>
          <LiveStatus block className="help" text={notifyPerm ? t(notifyStateKey(notifyPerm)) : ""} />
          {testMsg?.error && <p className="error" role="alert">{t(testMsg.key)}</p>}
          <LiveStatus block className="ok" text={testMsg && !testMsg.error ? t(testMsg.key) : ""} />
          <p className="help">
            {watch.running ? t("watch.running") : watch.last
              ? t("watch.last", { when: when(watch.last.at), n: watch.last.checked, alerts: watch.last.alerts.length })
              : t("watch.never")}
            {!watch.running && watch.nextDue > 0 && <> · {t("watch.next", { when: when(watch.nextDue) })}</>}
          </p>
          {watch.last?.empty && <p className="help">{checkResultText(watch.last, t)}</p>}
          {watch.last?.error && <p className="error" role="alert">{summaryErrorText(watch.last, t)}</p>}
          {watch.last && watch.last.failed > 0 && <p className="help">{t("watch.failed", { n: watch.last.failed })}</p>}
          {watch.last && (watch.last.uncheckedLows ?? 0) > 0 && (
            <p className="help">{plural(t, watch.last.uncheckedLows ?? 0, "watch.uncheckedLowsOne", "watch.uncheckedLows")}</p>
          )}
          {watch.last && (watch.last.uncheckedWishes ?? 0) > 0 && (
            <p className="help">{plural(t, watch.last.uncheckedWishes ?? 0, "watch.uncheckedWishesOne", "watch.uncheckedWishes")}</p>
          )}
          <div className="settings-grid">
            <div className="field">
              <label>
                {t("watch.interval")}
                <select value={watch.intervalHours} onChange={(e) => saveWatch({ intervalHours: Number(e.target.value) })}>
                  {[3, 6, 12, 24].map((h) => <option key={h} value={h}>{t("watch.hours", { n: h })}</option>)}
                </select>
              </label>
            </div>
            <div className="field">
              <label>
                {t("watch.cheaper")}
                <select value={watch.cheaperPct} onChange={(e) => saveWatch({ cheaperPct: Number(e.target.value) })}>
                  {pctOptions([0, 10, 20, 30, 50], "watch.cheaperOff", "watch.cheaperOption")}
                </select>
              </label>
            </div>
            <div className="field">
              <label>
                {t("watch.minDiscount")}
                <select value={watch.minAlertDiscount} onChange={(e) => saveRules({ minAlertDiscount: Number(e.target.value) })}>
                  {pctOptions([0, 25, 50, 75], "watch.minDiscountOff", "watch.minDiscountOption")}
                  {![0, 25, 50, 75].includes(watch.minAlertDiscount) && <option value={watch.minAlertDiscount}>{t("watch.minDiscountOption", { n: watch.minAlertDiscount })}</option>}
                </select>
              </label>
            </div>
            <div className="field">
              <label>
                {t("watch.minDlcDiscount")}
                <select value={watch.minDlcAlertDiscount ?? "same"} onChange={(e) => saveRules({ minDlcAlertDiscount: e.target.value === "same" ? null : Number(e.target.value) })}>
                  <option value="same">{t("watch.minDlcDiscountSame")}</option>
                  {pctOptions([0, 25, 50, 75], "watch.minDiscountOff", "watch.minDiscountOption")}
                  {watch.minDlcAlertDiscount !== null && ![0, 25, 50, 75].includes(watch.minDlcAlertDiscount) && <option value={watch.minDlcAlertDiscount}>{t("watch.minDiscountOption", { n: watch.minDlcAlertDiscount })}</option>}
                </select>
              </label>
            </div>
            <div className="field">
              <label>
                {t("watch.topPriority")}
                <select value={watch.topPriorityAlways} onChange={(e) => saveRules({ topPriorityAlways: Number(e.target.value) })}>
                  {pctOptions([0, 10, 25, 50, 100], "watch.topPriorityOff", "watch.topPriorityOption")}
                </select>
              </label>
            </div>
            <div className="field">
              <label>
                {t("watch.extraCost")}
                <input type="number" min={0} max={EXTRA_COST_MAX} step={EXTRA_COST_STEP} value={extraText}
                  aria-invalid={extraBad} aria-describedby={extraBad ? "extra-cost-err" : undefined}
                  onChange={(e) => { setExtraText(e.target.value); setExtraBad(false); }} onBlur={commitExtra}
                  onKeyDown={(e) => { if (e.key === "Enter") commitExtra(); }} />
              </label>
              {extraBad && <p id="extra-cost-err" className="error" role="alert">{t("watch.extraCostInvalid", { max: EXTRA_COST_MAX })}</p>}
            </div>
          </div>
          <Details label={t("watch.rulesHow")}>
            <p className="help"><strong>{t("watch.cheaper")}:</strong> {has.ggdeals ? t("watch.cheaperHelp") : t("watch.cheaperHelpNoKey")}</p>
            <p className="help"><strong>{t("watch.minDiscount")}:</strong> {t("watch.minDiscountHelp")}</p>
            <p className="help"><strong>{t("watch.minDlcDiscount")}:</strong> {t("watch.minDlcDiscountHelp")}</p>
            <p className="help"><strong>{t("watch.topPriority")}:</strong> {t("watch.topPriorityHelp")}</p>
            <p className="help"><strong>{t("watch.extraCost")}:</strong> {t("watch.extraCostHelp")}</p>
            <p className="help">{t("watch.bundleHelp")}</p>
          </Details>
        </>
      )}
      </div>
      <div className="card" id={sectionId("muted")}>
      {heading("muted")}
      <p className="help">{t("mute.help")}</p>
      {muted.list.length === 0 ? <p className="help">{t("mute.empty")}</p> : (
        <ul className="mute-list">
          {muted.list.map((m) => (
            <li key={m.appid}>{m.name} <button className="link" onClick={() => muted.toggle(m.appid, m.name)}>{t("mute.unmuteOne")}</button></li>
          ))}
        </ul>
      )}
      </div>
      <div className="settings-grid cards">
      <div className="card wide" id={sectionId("backup")}>
      {heading("backup")}
      <p className="help">{t("backup.help")}</p>
      {backup && (
        <p>
          {backup.lastBackup ? t("backup.last", { when: formatWhen(backup.lastBackup, lang) }) : t("backup.never")}
          {" "}{t("backup.count", { n: backup.count })}
        </p>
      )}
      {backup?.failed && <p className="error" role="alert">{t("backup.autoFailed")}</p>}
      <div className="button-row">
        <button onClick={backupNow} disabled={backupBusy} aria-busy={backupBusy}>{backupBusy ? t("backup.busy") : t("backup.now")}</button>
        <button onClick={openBackups}>{t("backup.openDir")}</button>
      </div>
      <LiveStatus block className="ok" text={backupMsg} />
      {backupErr && <p className="error" role="alert">{backupErr}</p>}
      {backup && <BackupExtras backup={backup} onStatus={(s) => { setBackup(s); recheckBackup(); }} />}
      </div>
      <div className="card" id={sectionId("cache")}>
      {heading("cache")}
      <p className="help">{t("cache.help")}</p>
      {cache && (
        <p>
          {t("cache.size", { size: formatMegabytes(cache.dbBytes, lang) })}{" "}
          {cache.lastCleaned ? cache.lastRemoved === 1 ? t("cache.lastOne", { when: formatWhen(cache.lastCleaned, lang) }) : t("cache.last", { when: formatWhen(cache.lastCleaned, lang), n: cache.lastRemoved }) : t("cache.never")}
        </p>
      )}
      <div className="button-row">
        <button onClick={cleanCache} disabled={cacheBusy} aria-busy={cacheBusy}>{cacheBusy ? t("cache.busy") : t("cache.now")}</button>
      </div>
      <LiveStatus block className="ok" text={cacheMsg} />
      {cacheErr && <p className="error" role="alert">{cacheErr}</p>}
      </div>
      <div className="card" id={sectionId("updates")}>
      {heading("updates")}
      <p className="help">{t("update.help")}</p>
      {updater.version && <p>{t("update.current", { version: updater.version })}</p>}
      {updater.enabled === false ? (
        <p className="help">{t("update.off")}</p>
      ) : (
        <>
          {updater.available && (
            <>
              {updater.available.notes && <p className="help">{t("update.notes", { notes: updater.available.notes })}</p>}
            </>
          )}
          <div className="button-row">
            {!updater.installing && (
              <button onClick={updater.checkNow} disabled={updater.checking || updater.enabled === null} aria-busy={updater.checking}>{updater.checking ? t("update.checking") : t("update.check")}</button>
            )}
            {updater.available && (
              <button className="primary" onClick={updater.install} disabled={updater.installing} aria-busy={updater.installing}>{updater.installing ? t("update.installing") : t("update.install")}</button>
            )}
          </div>
          {updater.installing && (
            <progress max={100} value={updater.percent ?? undefined} aria-label={t("update.installing")} />
          )}
          <LiveStatus block className="ok" phase={updater.installing ? "install" : "check"}
            text={updater.backingUp ? t("update.backingUp") : updater.installing ? (updater.percent === null ? t("update.downloadingUnknown") : t("update.downloading", { percent: updater.percent })) : updater.available ? t("update.found", { version: updater.available.version }) : updater.upToDate ? t("update.upToDate") : ""} />
          {updater.error && <p className="error" role="alert">{updater.error === "check" ? t("update.checkFailed") : updater.error === "backup" ? t("update.backupFailed") : t("update.installFailed")}</p>}
          {updater.error === "backup" && (
            <button onClick={() => { void updater.installAnyway(); }} disabled={updater.installing}>{t("update.installAnyway")}</button>
          )}
        </>
      )}
      </div>
      <div className="card" id={sectionId("diag")}>
      {heading("diag")}
      <p className="help">{t("diag.help")}</p>
      <div className="button-row">
        <button onClick={openLog}>{t("diag.openLog")}</button>
        <button onClick={copyDiagnostics}>{t("diag.copy")}</button>
      </div>
      <LiveStatus block className="ok" text={diagMsg} />
      {diagErr && <p className="error" role="alert">{diagErr}</p>}
      </div>
      </div>
      </div>
      </div>
    </section>
  );
}
