import { useEffect, useState } from "react";
import { api } from "./lib/api";
import { useI18n } from "./i18n";
import Wishlist from "./pages/Wishlist";
import MissingDlcs from "./pages/MissingDlcs";
import Settings from "./pages/Settings";
import Offers from "./pages/Offers";
import Deals from "./pages/Deals";
import { listen } from "@tauri-apps/api/event";
import { sendNotification } from "@tauri-apps/plugin-notification";
import { alertNotification, type Alert } from "./lib/alerts";
import "./styles.css";

type Tab = "deals" | "wishlist" | "missingDlcs" | "offers" | "settings";

export default function App() {
  const { t, lang } = useI18n();
  const [tab, setTab] = useState<Tab>("deals");
  // Bumped when the account or region is saved: the lists remount and drop the old data.
  const [generation, setGeneration] = useState(0);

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
    { id: "deals", label: t("tab.deals") },
    { id: "wishlist", label: t("tab.wishlist") },
    { id: "missingDlcs", label: t("tab.missingDlcs") },
    { id: "offers", label: t("tab.offers") },
    { id: "settings", label: t("tab.settings") },
  ];

  return (
    <main className="app">
      <nav>
        {tabs.map((x) => (
          <button key={x.id} className={tab === x.id ? "active" : ""} onClick={() => setTab(x.id)}>{x.label}</button>
        ))}
      </nav>
      {/* The lists stay mounted while hidden, so switching tabs keeps them (and their comparisons). */}
      <div hidden={tab !== "wishlist"}><Wishlist key={generation} /></div>
      <div hidden={tab !== "missingDlcs"}><MissingDlcs key={generation} /></div>
      {tab === "deals" && <Deals key={generation} onGoTo={setTab} />}
      {tab === "offers" && <Offers />}
      {tab === "settings" && <Settings onSaved={() => setGeneration((g) => g + 1)} />}
    </main>
  );
}
