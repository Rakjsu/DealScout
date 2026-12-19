import { useEffect, useState } from "react";
import { api, errorText, REGIONS } from "../lib/api";
import { languages, useI18n, type LangCode } from "../i18n";

export default function Settings({ onSaved }: { onSaved?: () => void }) {
  const { t, lang, setLang } = useI18n();
  const [steamId, setSteamId] = useState("");
  const [region, setRegion] = useState<string>("us");
  const [key, setKey] = useState("");
  const [hasKey, setHasKey] = useState(false);
  const [msg, setMsg] = useState("");
  const [err, setErr] = useState("");

  useEffect(() => {
    api.getSettings().then((s) => {
      setSteamId(s.steamId ?? "");
      if (s.region) setRegion(s.region);
      setHasKey(s.hasSteamKey);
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
      {msg && <p className="ok">{msg}</p>}
      {err && <p className="error">{err}</p>}
    </section>
  );
}
