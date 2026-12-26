import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { useI18n } from "../i18n";
import type { OwnedMark } from "./api";
import { focusInPage, type Owned } from "./useOwned";
import { plural } from "./ViewControls";

/** Marks drawn at once in the open list. */
const LIST_PAGE = 50;
/** How long the bar stays when nobody points at it or has the focus in it. */
export const BAR_MS = 12_000;

/**
 * The permanent place to take a mark back: "N marked as I have it" in a page's summary, which opens
 * the list. It stays in the page without marks (nothing drawn), so the focus has somewhere to start
 * from when the last one is taken back. `extra`: what the marks change in this page's list.
 */
export function OwnedSummary({ owned, extra }: { owned: Owned; extra?: ReactNode }) {
  const { t } = useI18n();
  const id = useId();
  const box = useRef<HTMLDivElement>(null);
  const [open, setOpen] = useState(false);
  const [limit, setLimit] = useState(LIST_PAGE);
  const [focus, setFocus] = useState<{ appid: number | null } | null>(null);
  // Newest first: what was just marked by mistake is at the top.
  const newest = [...owned.list].reverse();
  useEffect(() => { if (focus) focusInPage(box.current, focus.appid === null ? null : `[data-unown="${focus.appid}"]`); }, [focus]);

  async function remove(m: OwnedMark, i: number) {
    const near = newest[i + 1] ?? newest[i - 1];
    if (await owned.unmark(m)) setFocus({ appid: near?.appid ?? null });
  }
  const n = newest.length;
  return (
    <div ref={box} className={open && n > 0 ? "owned-box open" : "owned-box"}>
      {n > 0 && (
        <p className="help">
          {plural(t, n, "owned.countOne", "owned.count")}
          {" · "}
          <button type="button" className="link" data-owned-toggle aria-expanded={open} aria-controls={id} aria-label={t(open ? "owned.hideLabel" : "owned.showLabel")} onClick={() => setOpen((o) => !o)}>{t(open ? "owned.hide" : "owned.show")}</button>
          {extra && <> · {extra}</>}
        </p>
      )}
      {n > 0 && open && (
        <div id={id} className="owned-list" role="group" aria-label={t("owned.listLabel")}>
          <p className="help">{t("owned.note")}</p>
          <ul>
            {newest.slice(0, limit).map((m, i) => (
              <li key={m.appid}>
                <span className="owned-name">{m.name}{m.game && <span className="help"> · {m.game}</span>}</span>
                <button type="button" className="ghost small" data-unown={m.appid} aria-label={t("owned.removeOf", { name: m.name })} onClick={() => remove(m, i)}>{t("owned.remove")}</button>
              </li>
            ))}
          </ul>
          {n > limit && <p><button type="button" className="small" onClick={() => setLimit((l) => l + LIST_PAGE)}>{t("owned.more", { n: Math.min(LIST_PAGE, n - limit) })}</button></p>}
        </div>
      )}
    </div>
  );
}

/**
 * The bar at the bottom of the window after a mark, with "Undo". It lives inside its page, so a
 * hidden tab never shows it. It leaves by itself, but not while pointed at or focused. The text's
 * live region is always in the page, so a screen reader announces each change.
 */
export function OwnedBar({ owned }: { owned: Owned }) {
  const { t } = useI18n();
  const box = useRef<HTMLDivElement>(null);
  const { notice, closeNotice } = owned;
  // What had the focus before it entered the bar: closing gives it back.
  const back = useRef<HTMLElement | null>(null);
  const [hover, setHover] = useState(false);
  const [focused, setFocused] = useState(false);
  const [restored, setRestored] = useState<{ appid: number } | null>(null);
  // A removed button or bar fires no leave or blur: look again for each new message.
  useEffect(() => {
    if (!notice) setHover(false);
    setFocused(!!box.current?.contains(document.activeElement));
  }, [notice?.n]);
  useEffect(() => {
    if (!notice || hover || focused) return;
    const id = setTimeout(closeNotice, BAR_MS);
    return () => clearTimeout(id);
  }, [notice?.n, hover, focused]);
  // After "Undo" the keyboard goes back to the restored row.
  useEffect(() => { if (restored) focusInPage(box.current, `[data-own="${restored.appid}"]`); }, [restored]);

  async function undo() {
    const appid = notice!.appid;
    if (await owned.undo()) setRestored({ appid });
  }
  function close() {
    // A click focuses the button too, so this must not scroll the list away from where the user is.
    if (box.current?.contains(document.activeElement)) {
      if (back.current?.isConnected) back.current.focus({ preventScroll: true });
      else focusInPage(box.current, null);
    }
    closeNotice();
  }
  return (
    <>
      {/* Room under the last row while the bar is over the page. */}
      {notice && <div className="owned-space" aria-hidden="true" />}
      <div
        ref={box} className={notice ? "owned-bar" : undefined}
        onMouseEnter={() => setHover(true)} onMouseLeave={() => setHover(false)}
        onFocus={(e) => { setFocused(true); if (!e.currentTarget.contains(e.relatedTarget)) back.current = e.relatedTarget as HTMLElement | null; }}
        onBlur={(e) => { if (!e.currentTarget.contains(e.relatedTarget)) setFocused(false); }}
      >
        <span role="status" className="owned-bar-text">{notice ? t(notice.undone ? "owned.back" : "owned.done", { name: notice.name }) : ""}</span>
        {notice && !notice.undone && <button type="button" className="small" onClick={undo}>{t("owned.undo")}</button>}
        {notice && <button type="button" className="ghost small" onClick={close} aria-label={t("owned.close")} title={t("owned.close")}><span aria-hidden="true">×</span></button>}
      </div>
    </>
  );
}
