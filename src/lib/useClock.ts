import { useSyncExternalStore } from "react";
import { clockStore } from "./clock";

/** The current time in ms, refreshed by the shared clock (see `clockStore`). */
export function useClock(): number {
  return useSyncExternalStore(clockStore.subscribe, clockStore.snapshot);
}
