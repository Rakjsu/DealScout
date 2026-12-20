import { useEffect, useRef, useState } from "react";
import { nextAnnounceStep, type Announced } from "./liveAnnounce";

/**
 * Shows `text` and announces it to screen readers politely, at most every few seconds within
 * one `phase` (a new phase, or clearing the text, is announced at once). The visible copy is
 * aria-hidden; the visually hidden live region is always mounted so readers pick up changes.
 * `silent` skips the visible copy (the text is already on screen elsewhere); `block` renders it as a paragraph.
 */
export function LiveStatus({ text, phase = "", className, silent = false, block = false }: { text: string; phase?: string; className?: string; silent?: boolean; block?: boolean }) {
  const [said, setSaid] = useState("");
  const last = useRef<Announced | null>(null);
  useEffect(() => {
    const now = Date.now();
    const next = { text, key: phase };
    const say = () => { last.current = { ...next, at: Date.now() }; setSaid(text); };
    const step = nextAnnounceStep(last.current, next, now);
    if (step.do === "now") { say(); return; }
    if (step.do === "none") return;
    const id = setTimeout(say, step.ms);
    return () => clearTimeout(id);
  }, [text, phase]);
  return (
    <>
      {text && !silent && (block
        ? <p className={className} aria-hidden="true">{text}</p>
        : <span className={className} aria-hidden="true"> {text}</span>)}
      <span className="sr-only" role="status" aria-live="polite" aria-atomic="true">{said}</span>
    </>
  );
}
