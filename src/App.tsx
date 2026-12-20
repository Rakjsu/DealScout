import { useEffect, useState } from "react";
import { api } from "./lib/api";
import { useI18n } from "./i18n";
import Wishlist from "./pages/Wishlist";
import MissingDlcs from "./pages/MissingDlcs";
import Settings from "./pages/Settings";
import Coupons from "./pages/Coupons";
import { listen } from "@tauri-apps/api/event";
import { sendNotification } from "@tauri-apps/plugin-notification";
import { alertNotification, type Alert } from "./lib/alerts";
import "./styles.css";

type Tab = "wishlist" | "missingDlcs" | "coupons" | "settings";

export default function App() {
  const { t, lang } = useI18n();
  const [tab, setTab] = useState<Tab>("wishlist");

  useEffect(() => {
    // First run: no SteamID yet, so send the user to Settings.
    api.getSettings().then((s) => { if (!s.steamId) setTab("settings"); }).catch(() => {});
  }, []);

  // Tray menu in the current language (the tray exists before the UI loads).
  useEffect(() => {
    api.setTrayLabels(t("tray.open"), t("tray.check"), t("tray.quit")).catch(() => {});
  }, [lang]);

  // The background check reports here; the text is built in the UI language.
  useEffect(() => {
    const off = listen<Alert[]>("price-alerts", (e) => {
      const n = alertNotification(e.payload, t, lang);
      if (n) sendNotification(n);
    });
    return () => { off.then((f) => f()); };
  }, [lang]);

  const tabs: { id: Tab; label: string }[] = [
    { id: "wishlist", label: t("tab.wishlist") },
    { id: "missingDlcs", label: t("tab.missingDlcs") },
    { id: "coupons", label: t("tab.coupons") },
    { id: "settings", label: t("tab.settings") },
  ];

  return (
    <main className="app">
      <nav>
        {tabs.map((x) => (
          <button key={x.id} className={tab === x.id ? "active" : ""} onClick={() => setTab(x.id)}>{x.label}</button>
        ))}
      </nav>
      {tab === "wishlist" && <Wishlist />}
      {tab === "missingDlcs" && <MissingDlcs />}
      {tab === "coupons" && <Coupons />}
      {tab === "settings" && <Settings />}
    </main>
  );
}
