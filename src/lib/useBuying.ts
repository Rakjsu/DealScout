import { useCallback, useEffect, useRef, useState } from "react";
import { api, errorText, type Buying, type BuyingEntry } from "./api";
import { MAX_BUYING } from "./budget";
import { useI18n } from "../i18n";

/**
 * The "I will buy" list, saved at once (the whole list in one write). A change shows on screen first
 * and is written in the order it was made; if a write fails, the list goes back to what is saved and
 * the error is shown. An answer of `best_deals` that arrives while a write is going on does not touch
 * the marks (it could undo the click), and neither does one asked before a change (`stamp`); it only brings where each mark stands.
 */
export function useBuying() {
  const { t } = useI18n();
  const [marks, setMarks] = useState<Buying[]>([]);
  const [entries, setEntries] = useState<ReadonlyMap<number, BuyingEntry>>(new Map());
  const [error, setError] = useState("");
  /** What the screen shows right now (also between two clicks that happen before a render). */
  const latest = useRef<Buying[]>([]);
  /** What is written. */
  const saved = useRef<Buying[]>([]);
  const pending = useRef(0);
  const chain = useRef<Promise<void>>(Promise.resolve());
  const alive = useRef(true);
  // Set again on mount: under StrictMode (dev) the effect runs, cleans up and runs again.
  useEffect(() => { alive.current = true; return () => { alive.current = false; }; }, []);
  /** Counts the changes made by the user; an answer asked before a change must not overwrite it. */
  const gen = useRef(0);
  /** Call before asking `best_deals`; give the result to `sync`. */
  const stamp = useCallback(() => gen.current, []);

  /** Takes in the list of an answer of `best_deals`; `asked` is the `stamp()` from before it was asked. */
  const sync = useCallback((list: readonly BuyingEntry[] | undefined, asked?: number) => {
    const l = list ?? [];
    setEntries(new Map(l.map((e) => [e.appid, e])));
    if (pending.current > 0 || (asked !== undefined && asked !== gen.current)) return;
    const next = l.map(({ appid, name, dlc, auto }) => ({ appid, name, dlc, auto }));
    saved.current = next;
    latest.current = next;
    setMarks(next);
  }, []);

  /** Shows `next` and writes it. False when the list would be too big (nothing changes). */
  const set = useCallback((next: Buying[]): boolean => {
    if (next.length > MAX_BUYING) { setError(t("buy.full", { n: MAX_BUYING })); return false; }
    latest.current = next;
    gen.current++;
    setMarks(next);
    setError("");
    pending.current++;
    chain.current = chain.current.then(async () => {
      try {
        await api.saveBuying(next);
        saved.current = next;
        // A later write that holds this change too has just fixed an earlier failure.
        if (alive.current && latest.current === next) setError("");
      } catch (e) {
        if (alive.current) setError(`${t("buy.saveFailed")} ${errorText(e, t)}`);
      } finally {
        pending.current--;
        if (pending.current === 0 && latest.current !== saved.current) {
          latest.current = saved.current;
          if (alive.current) setMarks(saved.current);
        }
      }
    });
    return true;
  }, [t]);

  /** Changes the list from what is on screen now. */
  const update = useCallback((f: (cur: Buying[]) => Buying[]) => set(f(latest.current)), [set]);
  const current = useCallback(() => latest.current, []);

  return { marks, entries, error, stamp, sync, set, update, current };
}
