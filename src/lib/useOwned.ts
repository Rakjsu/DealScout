import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, errorText, type OwnedMark } from "./api";
import { useI18n } from "../i18n";

/** Most marks the backend keeps (owned_marks::MAX_MARKS). */
export const MAX_OWNED = 2000;

/** What the bar at the bottom of a page says: the mark just made there, or that it was taken back. `n` makes each one new. */
export type OwnedNotice = OwnedMark & { undone: boolean; n: number };

/**
 * The DLCs marked "I have it" (item 120) as one page sees them, following changes made on other pages.
 * The page hides `ids` itself, so a row leaves at the click. `reload` reads the page's data again:
 * the backend leaves marked items out, so a mark taken back needs new data.
 */
export function useOwned(reload: () => unknown) {
  const { t } = useI18n();
  const [list, setList] = useState<OwnedMark[]>([]);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState<OwnedNotice | null>(null);
  // An answer asked before a newer one (or before a write) is dropped.
  const seq = useRef(0);
  const count = useRef(0);
  const again = useRef(reload);
  again.current = reload;
  useEffect(() => {
    const load = () => {
      const at = ++seq.current;
      api.getOwnedMarks().then((l) => { if (at === seq.current) setList(l ?? []); }).catch(() => {});
    };
    load();
    const off = listen("owned-changed", () => { load(); again.current(); });
    return () => { off.then((f) => f()); };
  }, []);
  const ids = useMemo(() => new Set(list.map((m) => m.appid)), [list]);
  // Taken back somewhere else: the bar must not keep saying it is marked.
  useEffect(() => { setNotice((c) => (c && !c.undone && !ids.has(c.appid) ? null : c)); }, [ids]);

  async function write(m: OwnedMark, owned: boolean): Promise<boolean> {
    try {
      const next = await api.setOwnedMark(m.appid, m.name, m.game, owned);
      seq.current++;
      setList(next ?? []);
      setError("");
      return true;
    } catch (e) {
      // The backend only says "invalid input" for a full list: name the real reason.
      const err = e as { code?: string; kind?: string } | null;
      const full = owned && (err?.code ?? err?.kind) === "invalidInput" && list.length >= MAX_OWNED;
      setError(full ? t("owned.full", { n: MAX_OWNED }) : `${t("owned.saveFailed")} ${errorText(e, t)}`);
      return false;
    }
  }
  /** Marks one DLC and shows the bar. False when it could not be saved (the row stays). */
  async function mark(m: OwnedMark) {
    // The backend refuses a mark without a name.
    const named = { ...m, name: m.name.trim() || `DLC ${m.appid}` };
    const ok = await write(named, true);
    if (ok) setNotice({ ...named, undone: false, n: ++count.current });
    return ok;
  }
  /** Takes a mark back from the list; resolves once the page has its data again. */
  async function unmark(m: OwnedMark) {
    const ok = await write(m, false);
    if (ok) {
      setNotice((c) => (c?.appid === m.appid ? null : c));
      await again.current();
    }
    return ok;
  }
  /** "Undo" of the bar, which then says the item is back. */
  async function undo() {
    if (!notice || !(await write(notice, false))) return false;
    setNotice({ ...notice, undone: true, n: ++count.current });
    await again.current();
    return true;
  }
  const closeNotice = useCallback(() => setNotice(null), []);
  return { list, ids, error, notice, mark, unmark, undo, closeNotice };
}
export type Owned = ReturnType<typeof useOwned>;

/**
 * Moves the keyboard inside the page that holds `from` (never to a hidden tab's controls): to
 * `selector` when it is there, else the page's first filter, the marked list's button or any button.
 * Those are far from where the user was, so they take the focus without scrolling the page to them.
 */
export function focusInPage(from: Element | null, selector: string | null) {
  const page = from?.closest("section");
  if (!page) return;
  const q = (s: string) => page.querySelector<HTMLElement>(s);
  const wanted = selector ? q(selector) : null;
  if (wanted) wanted.focus();
  else (q(".controls input, .controls select") ?? q("[data-owned-toggle]") ?? q("button"))?.focus({ preventScroll: true });
}

/** The item row after `el`'s, else the one before (an open comparison is not an item): where the focus goes when `el`'s row leaves. */
function nearRow(el: HTMLElement): Element | null {
  const row = el.closest("tr");
  for (const step of ["nextElementSibling", "previousElementSibling"] as const) {
    for (let r = row?.[step]; r; r = r[step]) if (r.querySelector(".row-actions")) return r;
  }
  return null;
}

/**
 * Marking from a flat list (Best deals, wishlist): the row leaves and the focus moves to the row
 * beside it: its same button, or its first one when that item has none (a game), never to a far row.
 */
export function useMarkRow(owned: Owned) {
  const [req, setReq] = useState<{ row: Element | null; page: Element } | null>(null);
  // After the render without the marked row; the one beside it keeps its element (rows are keyed by item).
  useEffect(() => {
    if (!req) return;
    const to = req.row?.isConnected ? req.row.querySelector<HTMLElement>("[data-own]") ?? req.row.querySelector<HTMLElement>(".row-actions button") : null;
    if (to) to.focus(); else focusInPage(req.page, null);
  }, [req]);
  return async (el: HTMLElement, m: OwnedMark) => {
    const row = nearRow(el);
    const page = el.closest("section")!;
    if (await owned.mark(m)) setReq({ row, page });
  };
}
