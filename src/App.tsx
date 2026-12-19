import { useEffect, useState } from "react";
import { api } from "./lib/api";
import { useI18n } from "./i18n";
import Wishlist from "./pages/Wishlist";
import MissingDlcs from "./pages/MissingDlcs";
import Settings from "./pages/Settings";
import "./styles.css";

type Tab = "wishlist" | "missingDlcs" | "settings";

export default function App() {
  const { t } = useI18n();
  const [tab, setTab] = useState<Tab>("wishlist");

  useEffect(() => {
    // First run: no SteamID yet, so send the user to Settings.
    api.getSettings().then((s) => { if (!s.steamId) setTab("settings"); }).catch(() => {});
  }, []);

  const tabs: { id: Tab; label: string }[] = [
    { id: "wishlist", label: t("tab.wishlist") },
    { id: "missingDlcs", label: t("tab.missingDlcs") },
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
      {tab === "settings" && <Settings />}
    </main>
  );
}
