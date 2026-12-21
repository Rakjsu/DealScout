/** Row selection of a list (ids of the rows ticked). Pure helpers: the page keeps the Set in memory only. */

export function toggleId(sel: ReadonlySet<number>, id: number): Set<number> {
  const n = new Set(sel);
  if (!n.delete(id)) n.add(id);
  return n;
}

/** Adds every id (the "select all shown" button); the rest of the selection stays. */
export function addAll(sel: ReadonlySet<number>, ids: Iterable<number>): Set<number> {
  const n = new Set(sel);
  for (const id of ids) n.add(id);
  return n;
}

/**
 * The selected items among the ones in view, in view order. A selected item that a filter or the
 * search hides is not in `visible`, so it never counts in a total the user cannot see.
 */
export function selectedOf<T extends { appid: number }>(visible: readonly T[], sel: ReadonlySet<number>): T[] {
  return sel.size === 0 ? [] : visible.filter((d) => sel.has(d.appid));
}

/** The items that are not muted (a muted DLC is neither fetched nor counted in a cost line). */
export function withoutMuted<T extends { appid: number }>(items: readonly T[], isMuted: (appid: number) => boolean): T[] {
  return items.filter((d) => !isMuted(d.appid));
}
