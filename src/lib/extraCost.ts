import { useEffect, useSyncExternalStore } from "react";
import { invoke } from "@tauri-apps/api/core";

/**
 * The "extra cost when paying outside Steam" setting (percent, 0 = off), shared by every page that
 * compares prices. The database is the source of truth (the Rust side reads it too); this is only
 * its in-memory copy, loaded on first use and updated when Settings saves.
 */
let value = 0;
let loaded = false;
const listeners = new Set<() => void>();
const emit = () => listeners.forEach((l) => l());

export const getExtraCost = () => invoke<number>("get_extra_cost");
export const saveExtraCost = (pct: number) => invoke<void>("save_extra_cost", { pct });

/** Saves the value and tells every listener (rejects with the backend error when invalid). */
export async function setExtraCost(pct: number): Promise<void> {
  await saveExtraCost(pct);
  value = pct;
  loaded = true;
  emit();
}

async function load() {
  if (loaded) return;
  loaded = true;
  try { value = await getExtraCost(); emit(); } catch { loaded = false; }
}

export function useExtraCost(): number {
  useEffect(() => { void load(); }, []);
  return useSyncExternalStore(
    (cb) => { listeners.add(cb); return () => { listeners.delete(cb); }; },
    () => value,
  );
}
