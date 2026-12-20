import type { MissingDlc } from "./api";

/** Lowercase, no accents (NFD minus combining marks) and single spaces: how names are compared. */
export function normalizeText(s: string): string {
  return s.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase().replace(/\s+/g, " ").trim();
}

/** A predicate for "does this name match the typed text"; null when the text is empty (everything matches). */
export function nameMatcher(query: string): ((name: string) => boolean) | null {
  const q = normalizeText(query);
  return q === "" ? null : (name) => normalizeText(name).includes(q);
}

/** True when the name contains the typed text, ignoring case, accents and extra spaces. Empty text matches all. */
export function matchesQuery(name: string, query: string): boolean {
  const m = nameMatcher(query);
  return m ? m(name) : true;
}

/** Items whose name matches the typed text (all of them when it is empty). */
export function searchByName<T>(items: T[], query: string, nameOf: (t: T) => string): T[] {
  const m = nameMatcher(query);
  return m ? items.filter((i) => m(nameOf(i))) : items;
}

/**
 * Missing DLCs matching the text by the DLC name or by its base game's name. A match on the game
 * keeps all of that game's DLCs; otherwise only the DLCs whose own name matches.
 */
export function searchMissing(list: MissingDlc[], query: string): MissingDlc[] {
  const m = nameMatcher(query);
  if (!m) return list;
  return list.filter((x) => m(x.gameName) || m(x.dlc.name));
}

/** Splits off the muted items when `hide` is on. `hidden` counts what was taken out (0 when `hide` is off). */
export function splitMuted<T>(items: T[], isMuted: (t: T) => boolean, hide: boolean): { kept: T[]; hidden: number } {
  if (!hide) return { kept: items, hidden: 0 };
  const kept = items.filter((i) => !isMuted(i));
  return { kept, hidden: items.length - kept.length };
}

/**
 * How many items the muted filter takes out of what would show: `countShown` is the number the view
 * shows for a list (the view's own filters applied). Skips the second count when nothing was split off.
 */
export function mutedHiddenCount<T>(all: T[], kept: T[], countShown: (list: T[]) => number): number {
  if (kept.length === all.length) return 0;
  return Math.max(0, countShown(all) - countShown(kept));
}
