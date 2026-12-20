import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, errorText, type Muted } from "./api";
import { useI18n } from "../i18n";

/** The games and items muted in the background price check; follows changes made on other pages. */
export function useMuted() {
  const { t } = useI18n();
  const [list, setList] = useState<Muted[]>([]);
  /** Text of the last failed change (e.g. the list is full); empty when the last one worked. */
  const [error, setError] = useState("");
  useEffect(() => {
    const load = () => api.getMuted().then(setList).catch(() => {});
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
  /** Muted by its own id (not only through its base game). */
  const isOwnMuted = useCallback((appid: number) => ids.has(appid), [list]);
  return { list, isMuted, isOwnMuted, toggle, setMany, error };
}
