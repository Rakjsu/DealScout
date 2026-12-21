import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, errorText, type AlertMode, type Muted } from "./api";
import { useI18n } from "../i18n";

/** The games and items muted in the background price check; follows changes made on other pages. */
export function useMuted() {
  const { t } = useI18n();
  const [list, setList] = useState<Muted[]>([]);
  /** Items set to "only the lowest price ever" (a separate list; muted items are never in it). */
  const [onlyLow, setOnlyLow] = useState<number[]>([]);
  /** Text of the last failed change (e.g. the list is full); empty when the last one worked. */
  const [error, setError] = useState("");
  useEffect(() => {
    const load = () => {
      api.getMuted().then(setList).catch(() => {});
      api.getOnlyLow().then(setOnlyLow).catch(() => {});
    };
    load();
    const off = listen("muted-changed", load);
    return () => { off.then((f) => f()); };
  }, []);
  const ids = new Set(list.map((m) => m.appid));
  /** parent: the base game of a DLC (muting the game mutes its DLCs). */
  const isMuted = useCallback((appid: number, parent?: number | null) => ids.has(appid) || (parent != null && ids.has(parent)), [list]);
  /** Mutes the item, or unmutes it when it is muted by its own id. */
  const toggle = useCallback(async (appid: number, name: string) => {
    const on = !list.some((m) => m.appid === appid);
    try {
      setList(await api.setMuted(appid, name, on));
      setError("");
    } catch (e) { setError(errorText(e, t)); }
  }, [list, t]);
  /** Mutes or unmutes many items in one backend write (all the DLCs of a game). */
  const setMany = useCallback(async (items: Muted[], on: boolean) => {
    try {
      setList(await api.setMutedMany(items, on));
      setError("");
    } catch (e) { setError(errorText(e, t)); }
  }, [t]);
  /** The mode of an item as the page shows it: muted wins over "only low"; the base game counts for its DLCs. */
  const modeOf = useCallback((appid: number, parent?: number | null): AlertMode => {
    if (ids.has(appid) || (parent != null && ids.has(parent))) return "muted";
    if (onlyLow.includes(appid) || (parent != null && onlyLow.includes(parent))) return "onlyLow";
    return "any";
  }, [list, onlyLow]);
  /** Sets how one item alerts; reloads both lists through the "muted-changed" event. True when the change worked. */
  const setMode = useCallback(async (appid: number, name: string, mode: AlertMode) => {
    try {
      await api.setAlertMode(appid, name, mode);
      setList(await api.getMuted());
      setOnlyLow(await api.getOnlyLow());
      setError("");
      return true;
    } catch (e) { setError(errorText(e, t)); return false; }
  }, [t]);
  /** Muted by its own id (not only through its base game). */
  const isOwnMuted = useCallback((appid: number) => ids.has(appid), [list]);
  return { list, isMuted, isOwnMuted, toggle, setMany, modeOf, setMode, onlyLow, error };
}
