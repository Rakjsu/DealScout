import { useState } from "react";
import { comparePrices, type CompareResult } from "./compare";
import { errorText } from "./api";
import { useI18n } from "../i18n";

/** Per-page compare state: which items are expanded and the last answer for each item. */
export function useCompare() {
  const { t } = useI18n();
  const [open, setOpen] = useState<Set<number>>(new Set());
  const [results, setResults] = useState<Map<number, CompareResult>>(new Map());
  const [loading, setLoading] = useState<Set<number>>(new Set());
  const [errors, setErrors] = useState<Map<number, string>>(new Map());

  async function fetch(ids: number[]) {
    setLoading((s) => new Set([...s, ...ids]));
    setErrors((m) => { const n = new Map(m); ids.forEach((id) => n.delete(id)); return n; });
    try {
      const r = await comparePrices(ids);
      setResults((m) => { const n = new Map(m); ids.forEach((id) => n.set(id, r)); return n; });
    } catch (e) {
      const msg = errorText(e, t);
      setErrors((m) => { const n = new Map(m); ids.forEach((id) => n.set(id, msg)); return n; });
    } finally {
      setLoading((s) => { const n = new Set(s); ids.forEach((id) => n.delete(id)); return n; });
    }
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
    fetchAll: fetch,
    /** Answers by item; a new Map only when one changes (safe as a memo dependency). */
    results,
    result: (id: number) => results.get(id) ?? null,
    isLoading: (id: number) => loading.has(id),
    error: (id: number) => errors.get(id) ?? "",
    anyLoading: loading.size > 0,
  };
}
