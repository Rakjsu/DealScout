import { useEffect, useRef, useState } from "react";
import { comparePrices, type CompareResult } from "./compare";
import { advance, afterChunk, chunk, pendingIds } from "./chunks";
import { errorText } from "./api";
import { sourceErrorText } from "./errors";
import { useI18n } from "../i18n";

/** Items per call of "compare all": small enough that columns fill in every ~12 s (600 ms per id). */
export const CHUNK_SIZE = 20;

/** Per-page compare state: which items are expanded and the last answer for each item. */
export function useCompare() {
  const { t } = useI18n();
  const [open, setOpen] = useState<Set<number>>(new Set());
  const [results, setResults] = useState<Map<number, CompareResult>>(new Map());
  const [loading, setLoading] = useState<Set<number>>(new Set());
  const [errors, setErrors] = useState<Map<number, string>>(new Map());
  // The newest answer of any call: its key flags and source errors feed the page-level notices.
  const [latest, setLatest] = useState<CompareResult | null>(null);
  const [progress, setProgress] = useState<{ done: number; total: number } | null>(null);
  const [cancelling, setCancelling] = useState(false);
  const [stopMessage, setStopMessage] = useState("");
  const cancelRef = useRef(false);
  const resultsRef = useRef(results);
  resultsRef.current = results;
  // Leaving the page stops a chunked run after the chunk in flight (no more quota spent).
  useEffect(() => () => { cancelRef.current = true; }, []);

  /** One call for `ids`; `fresh` makes the backend skip its caches. Returns the answer or the error text. */
  async function fetch(ids: number[], fresh = false): Promise<{ result: CompareResult | null; error: string | null }> {
    setLoading((s) => new Set([...s, ...ids]));
    setErrors((m) => { const n = new Map(m); ids.forEach((id) => n.delete(id)); return n; });
    try {
      const r = await comparePrices(ids, fresh);
      setResults((m) => { const n = new Map(m); ids.forEach((id) => n.set(id, r)); return n; });
      setLatest(r);
      return { result: r, error: null };
    } catch (e) {
      const msg = errorText(e, t);
      setErrors((m) => { const n = new Map(m); ids.forEach((id) => n.set(id, msg)); return n; });
      return { result: null, error: msg };
    } finally {
      setLoading((s) => { const n = new Set(s); ids.forEach((id) => n.delete(id)); return n; });
    }
  }

  /**
   * Compares many items chunk by chunk so the columns fill in as answers arrive. Items with a
   * clean answer are skipped unless `refresh`. Stops on a GG.deals rate limit or a rejected call;
   * `cancel()` stops after the chunk in flight (the backend call itself cannot be aborted).
   */
  async function fetchChunked(ids: number[], opts: { chunkSize?: number; refresh?: boolean } = {}) {
    if (progress) return;
    const todo = opts.refresh ? [...new Set(ids)] : pendingIds(ids, resultsRef.current);
    cancelRef.current = false;
    setCancelling(false);
    setStopMessage("");
    let p = { done: 0, total: todo.length };
    setProgress(p);
    try {
      for (const part of chunk(todo, opts.chunkSize ?? CHUNK_SIZE)) {
        if (cancelRef.current) break;
        const { result, error } = await fetch(part, opts.refresh);
        p = advance(p.done, part.length, p.total);
        setProgress(p);
        const next = afterChunk(result, error, (e) => sourceErrorText(e, "ggdeals", t));
        if (next.stop) { setStopMessage(next.message); break; }
      }
    } finally {
      setProgress(null);
      setCancelling(false);
      cancelRef.current = false;
    }
  }

  function cancel() {
    if (!progress) return;
    cancelRef.current = true;
    setCancelling(true);
  }

  /** Opens (fetching once) or closes the comparison under one item. */
  function toggle(id: number) {
    const willOpen = !open.has(id);
    setOpen((s) => { const n = new Set(s); if (willOpen) n.add(id); else n.delete(id); return n; });
    if (willOpen && !results.has(id) && !loading.has(id)) fetch([id]);
  }

  return {
    isOpen: (id: number) => open.has(id),
    toggle,
    fetchAll: (ids: number[]) => fetch(ids).then(() => undefined),
    fetchChunked,
    cancel,
    /** Refetches one item ignoring the caches (the panel's "Try again" / "Update"). */
    refresh: (id: number) => fetch([id], true).then(() => undefined),
    /** {done,total} in items while a chunked run is going; null otherwise. */
    progress,
    cancelling,
    /** Why the last chunked run stopped early (rate limit, rejected call); "" otherwise. */
    stopMessage,
    latest,
    /** Answers by item; a new Map only when one changes (safe as a memo dependency). */
    results,
    result: (id: number) => results.get(id) ?? null,
    isLoading: (id: number) => loading.has(id),
    error: (id: number) => errors.get(id) ?? "",
    anyLoading: loading.size > 0,
  };
}
