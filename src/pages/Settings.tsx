import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { disable as autostartOff, enable as autostartOn, isEnabled as autostartIsOn } from "@tauri-apps/plugin-autostart";
import { formatWhen } from "../lib/format";
import type { WatchInfo } from "../lib/alerts";
import { api, errorText, REGIONS } from "../lib/api";
import { languages, useI18n, type LangCode } from "../i18n";

export default function Settings({ onSaved }: { onSaved?: () => void }) {
  const { t, lang, setLang } = useI18n();
  const [steamId, setSteamId] = useState("");
  const [region, setRegion] = useState<string>("us");
  const [key, setKey] = useState("");
  const [hasKey, setHasKey] = useState(false);
  const [ggKey, setGgKey] = useState("");
  const [itadKey, setItadKey] = useState("");
  const [has, setHas] = useState({ ggdeals: false, itad: false });
  const [watch, setWatch] = useState<WatchInfo | null>(null);
  const loadWatch = () => api.getWatch().then(setWatch).catch((e) => setErr(errorText(e, t)));
  // Read from the system (the login item), not from the app's settings: it is the real state.
  const [autostart, setAutostart] = useState<boolean | null>(null);
  async function toggleAutostart(on: boolean) {
    setErr(""); setMsg("");
    try {
      await (on ? autostartOn() : autostartOff());
      setAutostart(await autostartIsOn());
    } catch (e) { setErr(t("error.generic", { message: String(e) })); }
  }
  useEffect(() => {
    autostartIsOn().then(setAutostart).catch(() => setAutostart(null));
    loadWatch();
    const off = listen("watch-updated", () => { loadWatch(); });
    return () => { off.then((f) => f()); };
  }, []);

  async function saveWatch(next: Partial<Pick<WatchInfo, "intervalHours" | "notify" | "keepInTray">>) {
    if (!watch) return;
    const w = { ...watch, ...next };
    setErr(""); setMsg("");
    try {
      await api.saveWatch(w.intervalHours, w.notify, w.keepInTray);
      await loadWatch();
    } catch (e) { setErr(errorText(e, t)); }
  }

  async function checkNow() {
    setErr(""); setMsg("");
    try {
      const s = await api.checkNow();
      setMsg(s.alerts.length ? t("watch.foundAlerts", { n: s.alerts.length }) : t("watch.noAlerts"));
    } catch (e) { setErr(errorText(e, t)); }
    loadWatch();
  }
  const when = (secs: number) => formatWhen(secs, lang);
  const [msg, setMsg] = useState("");
  const [err, setErr] = useState("");

  useEffect(() => {
    api.getSettings().then((s) => {
      setSteamId(s.steamId ?? "");
      if (s.region) setRegion(s.region);
      setHasKey(s.hasSteamKey);
      setHas({ ggdeals: s.hasGgdealsKey, itad: s.hasItadKey });
    }).catch((e) => setErr(errorText(e, t)));
  }, []);

  const regionNames = new Intl.DisplayNames([lang], { type: "region" });

  async function saveGeneral() {
    setErr(""); setMsg("");
    try {
      await api.saveSettings(steamId, region);
      setMsg(t("settings.saved"));
      onSaved?.();
    } catch (e) { setErr(errorText(e, t)); }
  }

  async function saveKey() {
    setErr(""); setMsg("");
    try {
      await api.saveSteamKey(key);
      setKey("");
      setHasKey(true);
      setMsg(t("settings.keySaved"));
    } catch (e) { setErr(errorText(e, t)); }
  }

  async function saveSourceKey(service: "ggdeals" | "itad", value: string, clear: () => void) {
    setErr(""); setMsg("");
    try {
      await api.saveApiKey(service, value);
      clear();
      setHas((h) => ({ ...h, [service]: true }));
      setMsg(t("settings.keySaved"));
    } catch (e) { setErr(errorText(e, t)); }
  }

  return (
    <section>
      <label>
        {t("settings.language")}
        <select value={lang} onChange={(e) => setLang(e.target.value as LangCode)}>
          {languages.map((l) => <option key={l.code} value={l.code}>{l.label}</option>)}
        </select>
      </label>
      <label>
        {t("settings.region")}
        <select value={region} onChange={(e) => setRegion(e.target.value)}>
          {REGIONS.map((c) => <option key={c} value={c}>{regionNames.of(c.toUpperCase()) ?? c}</option>)}
        </select>
      </label>
      <label>
        {t("settings.steamId")}
        <input value={steamId} onChange={(e) => setSteamId(e.target.value)} inputMode="numeric" maxLength={17} />
      </label>
      <button onClick={saveGeneral}>{t("settings.save")}</button>
      <label>
        {t("settings.steamKey")}
        <input type="password" autoComplete="off" value={key} onChange={(e) => setKey(e.target.value)} placeholder={hasKey ? "••••••••" : ""} />
      </label>
      <p className="help">{t("settings.steamKeyHelp")}</p>
      <button onClick={saveKey} disabled={!key.trim()}>{t("settings.save")}</button>
      <label>
        {t("settings.ggdealsKey")}
        <input type="password" autoComplete="off" value={ggKey} onChange={(e) => setGgKey(e.target.value)} placeholder={has.ggdeals ? "••••••••" : ""} />
      </label>
      <p className="help">{t("settings.ggdealsKeyHelp")}</p>
      <button onClick={() => saveSourceKey("ggdeals", ggKey, () => setGgKey(""))} disabled={!ggKey.trim()}>{t("settings.save")}</button>
      <label>
        {t("settings.itadKey")}
        <input type="password" autoComplete="off" value={itadKey} onChange={(e) => setItadKey(e.target.value)} placeholder={has.itad ? "••••••••" : ""} />
      </label>
      <p className="help">{t("settings.itadKeyHelp")}</p>
      <button onClick={() => saveSourceKey("itad", itadKey, () => setItadKey(""))} disabled={!itadKey.trim()}>{t("settings.save")}</button>
      <h3>{t("watch.title")}</h3>
      <p className="help">{t("watch.help")}</p>
      {watch && (
        <>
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
          <label>
            {t("watch.interval")}
            <select value={watch.intervalHours} onChange={(e) => saveWatch({ intervalHours: Number(e.target.value) })}>
              {[3, 6, 12, 24].map((h) => <option key={h} value={h}>{t("watch.hours", { n: h })}</option>)}
            </select>
          </label>
          <p className="help">
            {watch.running ? t("watch.running") : watch.last
              ? t("watch.last", { when: when(watch.last.at), n: watch.last.checked, alerts: watch.last.alerts.length })
              : t("watch.never")}
            {!watch.running && watch.nextDue > 0 && <> · {t("watch.next", { when: when(watch.nextDue) })}</>}
          </p>
          {watch.last?.error && <p className="error">{t("error.generic", { message: watch.last.error })}</p>}
          {watch.last && watch.last.failed > 0 && <p className="help">{t("watch.failed", { n: watch.last.failed })}</p>}
          <button onClick={checkNow} disabled={watch.running}>{t("watch.checkNow")}</button>
        </>
      )}
      {msg && <p className="ok">{msg}</p>}
      {err && <p className="error">{err}</p>}
    </section>
  );
}
